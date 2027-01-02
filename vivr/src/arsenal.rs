//! What is known of each of the game's guns beforehand: what kind it is (so how hard it kicks and
//! how it feels), where its rounds go, and how the left hand's fingers lie on it.
//!
//! The list: a gun's number, its name, its kind and how it is loaded are facts of game 1.0.2.1. The
//! first 27 were checked with the game: this mod's log has each one's number with the name and the
//! weapon group the game itself gives it (`vr holster ... carried:`, runs 43 to 63). The other 26
//! are as told by others' tables (VI-vr-port by dariulone through larp-vr 0.9.34) until a log shows
//! them: [`check`] compares the whole list with the game's own once a run. The groups do not say
//! which rifles are the heavy ones, nor how a gun is loaded: magazine.rs looks for the magazine
//! among the gun's own bones and says so in the log if there is none.
//!
//! The fingers are in holds.rs. How hard each kind kicks is from **larp-vr** 0.9.34 by
//! egaliTechnology (https://github.com/egaliTechnology/larp-vr, `gunplay.rs`, GPL-3.0-or-later),
//! with the work of Rivas1985's LarpCity VR. Changed for this mod (25-12-2026; 1-1-2027: a list of
//! its own without finger poses for each gun).

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};

use crate::holds;

/// Five fingers (thumb first, then from the index outwards), four angles each in degrees: to the
/// side, then the three joints (the thumb: out of the palm, to the side, its two joints).
pub type Fingers = [[f32; 4]; 5];

/// Where a gun's rounds go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Load {
    Magazine,
    Tube,
    Cylinder,
    Barrels,
}
use Load::{Barrels, Cylinder, Magazine, Tube};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Pistol,
    Revolver,
    Smg,
    Rifle,
    /// One for a full rifle round: it kicks harder.
    BigRifle,
    Shotgun,
    Sniper,
    MachineGun,
    Launcher,
}
use Kind::{BigRifle, Launcher, MachineGun, Pistol, Revolver, Rifle, Shotgun, Smg, Sniper};

impl Kind {
    /// The game's groups (VIper's names for them) that such a gun can be in. (An empty name: a group
    /// VIper has none for.)
    fn groups(self) -> &'static [&'static str] {
        match self {
            Pistol => &["Pistol", "Stun gun", ""],
            Revolver => &["Revolver"],
            Smg => &["SMG"],
            Rifle | BigRifle => &["Rifle"],
            Shotgun => &["Shotgun"],
            Sniper => &["Sniper"],
            MachineGun => &["Heavy", "Machine gun"],
            Launcher => &["Heavy", ""],
        }
    }

    /// How far a shot throws it up (degrees) and back (m), in one hand.
    fn kick(self) -> [f32; 2] {
        match self {
            Pistol => [13.0, 0.022],
            Revolver => [20.0, 0.030],
            Smg => [3.5, 0.010],
            Rifle => [5.5, 0.018],
            BigRifle => [10.0, 0.030],
            Shotgun => [20.0, 0.050],
            Sniper => [17.0, 0.055],
            MachineGun => [4.5, 0.015],
            Launcher => [14.0, 0.040],
        }
    }

    /// Its number in the host's rumble.rs.
    fn feel(self) -> u32 {
        match self {
            Pistol => 1,
            Revolver => 2,
            Smg => 3,
            Rifle => 4,
            BigRifle => 5,
            Shotgun => 6,
            Sniper => 7,
            MachineGun => 8,
            Launcher => 9,
        }
    }
}

struct Entry {
    hash: u32,
    name: &'static str,
    kind: Kind,
    load: Load,
}

const fn gun(hash: u32, name: &'static str, kind: Kind, load: Load) -> Entry {
    Entry {
        hash,
        name,
        kind,
        load,
    }
}

static GUNS: [Entry; 53] = [
    // Number, name and group seen in the log.
    gun(0x362C_337E, "Girardi ES9", Pistol, Magazine),
    gun(0xB46F_4EFE, "Girardi ES18", Pistol, Magazine),
    gun(0x5875_B5DC, "Klose K17", Pistol, Magazine),
    gun(0x6370_1876, "Duke 1922", Pistol, Magazine),
    gun(0x29EB_8AE0, "Fairview Kalinga .50", Pistol, Magazine),
    gun(0xA0F6_D6A7, "Scorpio Nipper .38", Pistol, Magazine),
    gun(0xB094_2FB7, "Hawk & Little .38", Revolver, Cylinder),
    gun(0xA96D_4140, "Scorpio Akulus", Revolver, Cylinder),
    gun(0x9B87_7501, "Vom Feuer VF5", Smg, Magazine),
    gun(0xEDDA_1BF8, "Vom Feuer VF5C", Smg, Magazine),
    gun(0x42A2_194A, "Schlamm DW-9", Smg, Magazine),
    gun(0x241C_85A2, "Wortham W-10", Smg, Magazine),
    gun(0x817F_229B, "Zhang Wu Type 9", Smg, Magazine),
    gun(0x298D_4E30, "Duke 556", Rifle, Magazine),
    gun(0x5DD5_E66D, "Kozlov KZ-59", Rifle, Magazine),
    gun(0xD20C_3144, "AdB FRA", Rifle, Magazine),
    gun(0xB371_B958, "Vom Feuer VF-G1", Rifle, Magazine),
    gun(0x7708_0F3E, "Wortham W-14", BigRifle, Magazine),
    gun(0xE685_E32F, "Hawk & Little Mediator", BigRifle, Magazine),
    gun(0xF238_661C, "Fortune & Son Moreland 850", Shotgun, Tube),
    gun(0x73C0_E6BD, "Fortune & Son Gorse 425", Shotgun, Tube),
    gun(0x6231_5124, "Kozlov KVGA-12", Shotgun, Magazine),
    gun(0x3A7F_4DE1, "Shrewsbury Drifter", Shotgun, Barrels),
    gun(0xF6A4_9C8C, "Shrewsbury Hobo", Shotgun, Barrels),
    gun(0x3DB0_3763, "Shrewsbury SM-69", Sniper, Tube),
    gun(0x13A8_DC79, "Fortune & Son Laird 350", Sniper, Tube),
    gun(0xF2FB_85F4, "Goodwin LMG 6", MachineGun, Magazine),
    // Not seen yet.
    gun(0x58A6_DAA2, "Klose K17 MCD", Pistol, Magazine),
    gun(0x9FCA_D864, "Schlamm DRX", Pistol, Magazine),
    gun(0x6390_0E61, "Duke Mustang .357", Revolver, Cylinder),
    gun(0x40C2_BFB8, "Wortham WCR1", Revolver, Cylinder),
    gun(0x78F7_8BAD, "AdB PD-90", Smg, Magazine),
    gun(0x3B20_9582, "Deever Tech DSG", Smg, Magazine),
    gun(0x5EA6_E528, "BZI Vatra", Smg, Magazine),
    gun(0x01B4_2DD9, "Kozlov Hind", Rifle, Magazine),
    gun(0x1CDD_313E, "Hillinger Heathen", Rifle, Magazine),
    gun(0xACBF_3E81, "Hillinger M306", BigRifle, Magazine),
    gun(0xCF33_9C0D, "Hillinger M306 TMR", BigRifle, Magazine),
    gun(0xA4C5_1AAE, "Girardi Super400", Shotgun, Tube),
    gun(0x8A47_693C, "Goodwin Comshot 12", Shotgun, Tube),
    gun(0x218C_BD7D, "Girardi Verro", Shotgun, Tube),
    gun(0x2E40_179C, "Girardi AZ1200", Shotgun, Tube),
    gun(0x6EE1_85AC, "Mason & Keen Longshot", Shotgun, Barrels),
    gun(0xDD26_FA33, "Mason & Keen Shortstraw", Shotgun, Barrels),
    gun(0x2F82_4957, "Fairview FF-SR", Sniper, Magazine),
    gun(0xF6F0_83A9, "Fairview FF-50", Sniper, Magazine),
    gun(0xC4E9_D4ED, "Shrewsbury SMS-01", Sniper, Magazine),
    gun(0xD188_2243, "AdB M350", MachineGun, Magazine),
    gun(0x7115_D13A, "Deever Tech GLR40", Launcher, Cylinder),
    gun(0x9A60_5B86, "Hillinger Boomer", Launcher, Barrels),
    gun(0x5694_B416, "Wortham W-22", BigRifle, Magazine),
    gun(0xCECD_88AB, "Arras Flasher", Pistol, Barrels),
    gun(0xF591_E1D5, "Coil Shocker", Pistol, Magazine),
];

pub struct Gun {
    pub hash: u32,
    pub name: &'static str,
    /// A pistol or a revolver.
    pub short: bool,
    /// Its rounds are in a magazine that comes out.
    pub magazine: bool,
    /// It has no magazine: shells in a tube, a cylinder, or barrels that tip open.
    pub load: Load,
    /// How far a shot throws it up (degrees) and back (m), in one hand.
    pub kick: [f32; 2],
    /// How it feels in the controllers when fired (the host's rumble.rs has each one's pulse).
    pub feel: u32,
    /// From the palm to where its magazine locks, in the hand (m), where the usual is wrong.
    pub in_hand: Option<f32>,
    /// Where its loose round's bone is in the hand that pinches it (m). (Each gun's round is drawn
    /// its own way off that bone; measured in the game, 25-12-2026.)
    pub round: [f32; 3],
    /// The left hand's fingers on it when it holds it up, and on its magazine or its loose round.
    pub support: &'static Fingers,
    pub on_magazine: &'static Fingers,
}

/// Guns held up by an upright handle (twohand.rs, `HANDLES`): the fingers close round it.
const HANDLED: [u32; 2] = [0x7115_d13a, 0x3b20_9582];

/// Magazines that do not reach the fist when held as the others (seen in the game, 25-12-2026).
const IN_HAND: [(u32, f32); 9] = [
    (0xd188_2243, 0.000),
    (0xf2fb_85f4, 0.015),
    (0xcf33_9c0d, 0.040),
    (0x7708_0f3e, 0.035),
    (0xe685_e32f, 0.045),
    (0x2f82_4957, 0.020),
    (0xf6f0_83a9, 0.055),
    (0xc4e9_d4ed, -0.025),
    (0x5694_b416, 0.020),
];

/// Where a loose round's bone is in the hand that pinches it. Bolt rifles too have no magazine to
/// take out (seen in the game): round by round, through the open bolt, as into a tube.
const ROUND: [f32; 3] = [0.085, -0.002, 0.080];
const ROUND_AT: [(u32, [f32; 3]); 4] = [
    (0x6390_0e61, [0.093, -0.004, 0.084]),
    (0xb094_2fb7, [0.093, -0.004, 0.084]),
    (0xa96d_4140, [0.093, -0.004, 0.084]),
    (0x40c2_bfb8, [0.093, -0.004, 0.084]),
];

fn known(e: &Entry) -> Gun {
    let short = matches!(e.kind, Pistol | Revolver);
    Gun {
        hash: e.hash,
        name: e.name,
        short,
        magazine: e.load == Magazine,
        load: e.load,
        kick: e.kind.kick(),
        feel: e.kind.feel(),
        in_hand: IN_HAND.iter().find(|v| v.0 == e.hash).map(|v| v.1),
        round: ROUND_AT
            .iter()
            .find(|v| v.0 == e.hash)
            .map_or(ROUND, |v| v.1),
        support: if short {
            &holds::FIST
        } else if HANDLED.contains(&e.hash) {
            &holds::UPRIGHT
        } else {
            &holds::FORE_END
        },
        on_magazine: match (e.load, e.kind) {
            (Magazine, Pistol | Smg) => &holds::NARROW,
            (Magazine, MachineGun) => &holds::BOX,
            (Magazine, _) => &holds::DEEP,
            (_, Launcher) => &holds::GRENADE,
            (_, Shotgun | Pistol) => &holds::SHELL,
            _ => &holds::CARTRIDGE,
        },
    }
}

/// Makes the list (home thread, once; it stays for good).
pub fn start() {
    if LEN.load(Ordering::Acquire) != 0 {
        return;
    }
    viper::log!("vr arsenal: {} guns known", fill());
}

static LIST: AtomicPtr<Gun> = AtomicPtr::new(core::ptr::null_mut());
static LEN: AtomicUsize = AtomicUsize::new(0);

/// The list made and kept; how many guns.
pub(crate) fn fill() -> usize {
    let list = Box::leak(
        GUNS.iter()
            .map(known)
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    );
    LIST.store(list.as_mut_ptr(), Ordering::Release);
    LEN.store(list.len(), Ordering::Release);
    list.len()
}

/// Once a run (home thread): the list against the game's own, each weapon's number with the name
/// and the group the game gives it. Only says in the log what is different.
pub fn check<'a>(game: impl Iterator<Item = (u32, &'a str, &'a str)> + Clone) {
    static DONE: AtomicBool = AtomicBool::new(false);
    // (Its groups may not be loaded yet: then another time.)
    if DONE.load(Ordering::Relaxed) || !game.clone().any(|w| w.2 == "Pistol") {
        return;
    }
    DONE.store(true, Ordering::Relaxed);
    viper::log!("vr arsenal: {}", differences(game));
}

fn differences<'a>(game: impl Iterator<Item = (u32, &'a str, &'a str)> + Clone) -> String {
    let (mut same, mut out) = (0, String::new());
    for e in &GUNS {
        match game.clone().find(|w| w.0 == e.hash) {
            Some((_, name, group)) if name == e.name && e.kind.groups().contains(&group) => {
                same += 1;
            }
            Some((_, name, group)) => {
                let _ = write!(
                    out,
                    "; {:#010x} {} ({:?}) is {name} [{group}]",
                    e.hash, e.name, e.kind
                );
            }
            None => {
                let _ = write!(out, "; {:#010x} {} is not in it", e.hash, e.name);
            }
        }
    }
    for (hash, name, group) in game {
        let gun = !matches!(group, "" | "Melee" | "Thrown");
        if gun && GUNS.iter().all(|e| e.hash != hash) {
            let _ = write!(out, "; {hash:#010x} {name} [{group}] is not in ours");
        }
    }
    alloc::format!(
        "{same} of {} guns are as in the game's own list{out}",
        GUNS.len()
    )
}

/// Whether it has a telescopic sight (all the sniper rifles do; seen in the game).
pub fn has_scope(hash: u32) -> bool {
    of(hash).is_some_and(|g| g.feel == 7)
}

/// The gun called `hash` (any thread, no waiting); `None`: not in the table, or not read yet.
pub fn of(hash: u32) -> Option<&'static Gun> {
    let n = LEN.load(Ordering::Acquire);
    let p = LIST.load(Ordering::Acquire);
    if n == 0 || p.is_null() || hash == 0 {
        return None;
    }
    // SAFETY: leaked by `start` with that length, and never changed again.
    unsafe { core::slice::from_raw_parts(p, n) }
        .iter()
        .find(|g| g.hash == hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every gun the mod knew before its list was its own (0.9.34 of larp-vr): number, how it feels
    /// (its kind), how it is loaded (M, T, C, B).
    const BEFORE: [(u32, u32, char); 53] = [
        (0x362C_337E, 1, 'M'),
        (0xB46F_4EFE, 1, 'M'),
        (0x5875_B5DC, 1, 'M'),
        (0x58A6_DAA2, 1, 'M'),
        (0x6370_1876, 1, 'M'),
        (0x29EB_8AE0, 1, 'M'),
        (0x9FCA_D864, 1, 'M'),
        (0xA0F6_D6A7, 1, 'M'),
        (0x6390_0E61, 2, 'C'),
        (0xB094_2FB7, 2, 'C'),
        (0xA96D_4140, 2, 'C'),
        (0x40C2_BFB8, 2, 'C'),
        (0x9B87_7501, 3, 'M'),
        (0xEDDA_1BF8, 3, 'M'),
        (0x78F7_8BAD, 3, 'M'),
        (0x3B20_9582, 3, 'M'),
        (0x42A2_194A, 3, 'M'),
        (0x241C_85A2, 3, 'M'),
        (0x817F_229B, 3, 'M'),
        (0x5EA6_E528, 3, 'M'),
        (0x298D_4E30, 4, 'M'),
        (0x5DD5_E66D, 4, 'M'),
        (0x01B4_2DD9, 4, 'M'),
        (0xD20C_3144, 4, 'M'),
        (0xB371_B958, 4, 'M'),
        (0x1CDD_313E, 4, 'M'),
        (0xACBF_3E81, 5, 'M'),
        (0xCF33_9C0D, 5, 'M'),
        (0x7708_0F3E, 5, 'M'),
        (0xE685_E32F, 5, 'M'),
        (0xF238_661C, 6, 'T'),
        (0x73C0_E6BD, 6, 'T'),
        (0xA4C5_1AAE, 6, 'T'),
        (0x8A47_693C, 6, 'T'),
        (0x6231_5124, 6, 'M'),
        (0x218C_BD7D, 6, 'T'),
        (0x2E40_179C, 6, 'T'),
        (0x6EE1_85AC, 6, 'B'),
        (0xDD26_FA33, 6, 'B'),
        (0x3A7F_4DE1, 6, 'B'),
        (0xF6A4_9C8C, 6, 'B'),
        (0x3DB0_3763, 7, 'T'),
        (0x2F82_4957, 7, 'M'),
        (0xF6F0_83A9, 7, 'M'),
        (0x13A8_DC79, 7, 'T'),
        (0xC4E9_D4ED, 7, 'M'),
        (0xD188_2243, 8, 'M'),
        (0xF2FB_85F4, 8, 'M'),
        (0x7115_D13A, 9, 'C'),
        (0x9A60_5B86, 9, 'B'),
        (0x5694_B416, 5, 'M'),
        (0xCECD_88AB, 1, 'B'),
        (0xF591_E1D5, 1, 'M'),
    ];

    #[test]
    fn every_gun_that_was_known_still_is() {
        fill();
        assert_eq!(GUNS.len(), BEFORE.len());
        for (hash, feel, load) in BEFORE {
            let g = of(hash).unwrap_or_else(|| panic!("{hash:#010x}"));
            let want = match load {
                'M' => Magazine,
                'T' => Tube,
                'C' => Cylinder,
                _ => Barrels,
            };
            assert_eq!((g.feel, g.load), (feel, want), "{}", g.name);
            assert_eq!(g.short, feel < 3);
            assert_eq!(g.magazine, want == Magazine);
            assert!(!g.name.is_empty() && g.kick[0] > 0.0);
        }
        assert!(of(0).is_none() && of(0x77).is_none());
    }

    #[test]
    fn the_hand_fits_what_the_gun_is_loaded_with() {
        fill();
        let on = |h: u32| of(h).unwrap();
        assert_eq!(on(0x362C_337E).on_magazine, &holds::NARROW);
        assert_eq!(on(0x362C_337E).support, &holds::FIST);
        assert_eq!(on(0x298D_4E30).on_magazine, &holds::DEEP);
        assert_eq!(on(0x298D_4E30).support, &holds::FORE_END);
        assert_eq!(on(0xF2FB_85F4).on_magazine, &holds::BOX);
        assert_eq!(on(0xF238_661C).on_magazine, &holds::SHELL);
        assert_eq!(on(0xB094_2FB7).on_magazine, &holds::CARTRIDGE);
        assert_eq!(on(0x3DB0_3763).on_magazine, &holds::CARTRIDGE);
        assert_eq!(on(0x9A60_5B86).on_magazine, &holds::GRENADE);
        for h in HANDLED {
            assert_eq!(on(h).support, &holds::UPRIGHT);
        }
        // What is said of single guns is said of guns there are.
        assert!(IN_HAND.iter().all(|v| on(v.0).magazine));
        assert!(ROUND_AT.iter().all(|v| !on(v.0).magazine));
    }

    #[test]
    fn what_differs_from_the_games_list_is_told() {
        let mut game: Vec<(u32, &str, &str)> = GUNS
            .iter()
            .map(|e| (e.hash, e.name, e.kind.groups()[0]))
            .collect();
        let told = differences(game.iter().copied());
        assert_eq!(told, "53 of 53 guns are as in the game's own list");
        game[0].1 = "Other";
        game[1].2 = "SMG";
        game.pop();
        game.push((0x77, "New", "Rifle"));
        game.push((0x78, "Knife", "Melee"));
        let told = differences(game.iter().copied());
        assert!(told.starts_with("50 of 53"), "{told}");
        assert!(told.contains("is Other [Pistol]") && told.contains("[SMG]"));
        assert!(told.contains("is not in it") && told.contains("New [Rifle] is not in ours"));
        assert!(!told.contains("Knife"));
    }
}
