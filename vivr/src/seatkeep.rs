//! (`veh_seat_keep`) Each car's seat, kept from one start of the game to the next.
//!
//! Where the character's head rests in a model's seat (car.rs `Seats`) and where the steering wheel is from it
//! (eyewheel.rs) were measured anew after every start: the first ride in each car began at the usual
//! place of a seat, and the eyes went to their own once the head and the wheel had been seen. Kept in a
//! small file beside the mod's settings, a car known from another day has its place from the first moment.
//!
//! What is kept is measured apart from what the ride itself goes by, and more strictly:
//! - the seat from [`car::SEAT_LOOKS`] looks that agree, two seconds apart, with the engine on and only
//!   while the player has driven quietly for [`QUIET_US`]: no hit, not ducking or looking back, not getting
//!   in or out, no weapon wheel or menu, not from behind;
//! - the wheel only once it has been looked at again after some driving and the looks agree.
//!
//! A model that is known is changed only by a clear difference ([`SEAT_NEW_M`]) that two such rows of looks
//! have alike. The view in the ride going on is never moved by it: it is for the next getting in.
//!
//! The way in by the door uses it before the character is in (lib.rs `by_the_door`), so the character's own place
//! in the vehicle is kept with it.
//!
//! The file ([`FILE`]) is read once as the mod starts, and written from the timer only after a change, standing
//! still or on foot if that comes soon. Its first line has its version and the game's build; with
//! another of either all of it is ignored. A line that cannot be right is left out. The player's own Seat height and
//! Seat forward are not in it.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};

use viper_rt::math::Vec3;

use crate::{car, eyewheel, memok, ride, rim};

/// In the mod's own folder, `mods\vivr\`.
pub const FILE: &str = "seats.txt";
const VERSION: u32 = 1;
const ABOUT: &str = "# The seats of the cars you have driven (model, the head's place in the character's axes, the character's in the car's, the wheel's top, the roof, how far ahead the wheel is; m). Written by the mod; to forget them delete this file with the game closed.\n";
/// So many models at most; the one not used for the longest time goes first.
pub const MOST: usize = 64;
/// A file longer than this (bytes) is not one of ours ([`MOST`] lines have some 6,000).
const LONGEST: usize = 32 * 1024;

/// A place that differs by this much (m) from the one kept is another one; two rows of looks at a place
/// are alike within this (m).
const SEAT_NEW_M: f32 = 0.02;
const SEAT_ALIKE_M: f32 = 0.015;
/// The same for the wheel's height, and for how far ahead it and how high the roof is (m).
const RIM_NEW_M: f32 = 0.01;
const FAR_NEW_M: f32 = 0.03;

/// The character sits no further than this (m) from its vehicle's middle.
const ROOT_MOST_M: f32 = 12.0;

/// Nothing has shaken or moved the character for this long (us) before a look at it counts.
pub const QUIET_US: u64 = 3_000_000;
/// Calls further apart than this (us) are no quiet ride.
const GAP_US: u64 = 250_000;
/// The file waits for a stop for no longer than this (us).
const WAIT_US: u64 = 30_000_000;
/// Slower than this (m/s) it stands.
const STANDS_MPS: f32 = 0.5;

/// A change waits to be written: looked at by the timer before it takes any lock.
static WAITS: AtomicBool = AtomicBool::new(false);

/// The steering wheel: the heights of its rim's top and of the roof, and how far ahead the first is (the
/// character's axes, m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    pub rim: f32,
    pub roof: Option<f32>,
    pub ahead: Option<f32>,
}

/// One model's driver's seat: where the character's head rests in it (its own axes, m), where the character's
/// own place is then (the vehicle's axes, m), and the wheel if seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kept {
    pub model: u64,
    pub seat: Vec3,
    pub root: Vec3,
    pub wheel: Option<Wheel>,
}

impl Kept {
    /// Numbers that a seat can have.
    fn sane(&self) -> bool {
        let s = self.seat;
        let wheel = self.wheel.is_none_or(|w| {
            eyewheel::RIM_M.contains(&(w.rim - s.z))
                && w.roof.is_none_or(|r| (-0.2..3.0).contains(&(r - s.z)))
                && w.ahead.is_none_or(|a| (0.05..1.2).contains(&(a - s.y)))
        });
        self.model != 0
            && car::seat_sane(s)
            && s.x.abs() <= car::SEAT_ASIDE_M
            && s.y.abs() < 1.0
            && self.root.is_finite()
            && self.root.length() < ROOT_MOST_M
            && wheel
    }
}

/// The model's hash, the same at every start (0: not read).
pub fn model(veh: usize) -> u64 {
    let at = ride::model(veh);
    if at == 0 || !memok::readable(at + viper_rt::layout::game::archetype::MODEL_HASH, 8) {
        return 0;
    }
    // SAFETY: just checked readable. (`archetype::MODEL_HASH`: VIper's, for build 1.0.2.1.)
    unsafe {
        core::ptr::read_unaligned(
            (at + viper_rt::layout::game::archetype::MODEL_HASH) as *const u64,
        )
    }
}

fn head(build: u32) -> String {
    format!("vivr seats {VERSION}, game {build:08x}")
}

/// The file's text, the newest last.
fn text(cars: &[Kept], build: u32) -> String {
    let mut out = head(build);
    out.push('\n');
    out.push_str(ABOUT);
    for c in cars {
        let or_none = |v: Option<f32>| v.map_or(String::from("-"), |v| format!("{v:.4}"));
        out.push_str(&format!(
            "{:016x} {:.4} {:.4} {:.4} {:.4} {:.4} {:.4} {} {} {}\n",
            c.model,
            c.seat.x,
            c.seat.y,
            c.seat.z,
            c.root.x,
            c.root.y,
            c.root.z,
            or_none(c.wheel.map(|w| w.rim)),
            or_none(c.wheel.and_then(|w| w.roof)),
            or_none(c.wheel.and_then(|w| w.ahead)),
        ));
    }
    out
}

fn line(s: &str) -> Option<Kept> {
    let mut words = s.split_ascii_whitespace();
    let model = words.next().filter(|w| w.len() == 16)?;
    let model = u64::from_str_radix(model, 16).ok()?;
    let mut n = [None; 9];
    for n in &mut n {
        *n = match words.next()? {
            "-" => None,
            w => Some(w.parse::<f32>().ok().filter(|v| v.is_finite())?),
        };
    }
    let [x, y, z, rx, ry, rz, rim, roof, ahead] = n;
    let kept = Kept {
        model,
        seat: Vec3::new(x?, y?, z?),
        root: Vec3::new(rx?, ry?, rz?),
        wheel: rim.map(|rim| Wheel { rim, roof, ahead }),
    };
    (words.next().is_none() && kept.sane()).then_some(kept)
}

/// What a file has: the seats, and how many lines were left out. `None`: not a file of this version and build.
fn parse(data: &[u8], build: u32) -> Option<(Vec<Kept>, usize)> {
    let whole = data.len() <= LONGEST;
    let text = core::str::from_utf8(data).ok().filter(|_| whole)?;
    let mut lines = text.lines();
    if lines.next()?.trim() != head(build) {
        return None;
    }
    let (mut cars, mut bad) = (Vec::<Kept>::with_capacity(MOST), 0);
    for s in lines.map(str::trim) {
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        match line(s).filter(|k| !cars.iter().any(|c| c.model == k.model)) {
            Some(k) => {
                if cars.len() == MOST {
                    cars.remove(0);
                }
                cars.push(k);
            }
            None => bad += 1,
        }
    }
    Some((cars, bad))
}

pub struct Keeper {
    /// Has room for [`MOST`] once the file was looked for, so that nothing is allocated in a ride. The one
    /// used last is the last.
    cars: Vec<Kept>,
    /// Since when a change waits for the file (us; 0: none).
    waits_us: u64,
    /// This ride: its getting in and its model, the looks at the head, a place that differs from the one
    /// kept and was seen once, and the wheel.
    of: (u32, u64),
    rests: car::Rests,
    other: Option<Vec3>,
    wheel: Option<Wheel>,
    jolts: rim::Jolts,
    /// Quiet since (us; 0: it is not), and the last call.
    quiet_us: u64,
    last_us: u64,
    stands: bool,
    /// What this run of the game has learnt is forgotten at the next getting in too.
    pub anew: bool,
}

impl Keeper {
    pub const NEW: Keeper = Keeper {
        cars: Vec::new(),
        waits_us: 0,
        of: (0, 0),
        rests: car::Rests::NEW,
        other: None,
        wheel: None,
        jolts: rim::Jolts::NEW,
        quiet_us: 0,
        last_us: 0,
        stands: false,
        anew: false,
    };

    /// The file as the mod starts (`None`: there is none). A line for the log.
    pub fn load(&mut self, data: Option<&[u8]>, build: u32) -> String {
        let got = data.map(|d| parse(d, build));
        let line = match &got {
            None => String::from("no file yet"),
            Some(None) => String::from(
                "the file is of another version or another build of the game, or broken: ignored",
            ),
            Some(Some((cars, 0))) => format!("{} models read", cars.len()),
            Some(Some((cars, bad))) => {
                format!("{} models read, {bad} broken lines left out", cars.len())
            }
        };
        self.cars = got
            .flatten()
            .map_or_else(|| Vec::with_capacity(MOST), |(cars, _)| cars);
        format!("veh_seat_keep: mods\\vivr\\{FILE}: {line}")
    }

    pub fn of(&self, model: u64) -> Option<Kept> {
        self.cars
            .iter()
            .find(|c| c.model == model && model != 0)
            .copied()
    }

    /// A call in a vehicle: whether a ride begins (the getting in `ins` with this model) that was not
    /// told before.
    pub fn begins(&mut self, ins: u32, model: u64) -> bool {
        if model == 0 || self.of == (ins, model) {
            return false;
        }
        self.of = (ins, model);
        self.clear();
        // (In the memory alone: the order is no reason to write the file.)
        if let Some(i) = self.cars.iter().position(|c| c.model == model) {
            self.cars[i..].rotate_left(1);
        }
        true
    }

    fn clear(&mut self) {
        self.rests = car::Rests::NEW;
        (self.other, self.wheel) = (None, None);
        self.quiet_us = 0;
    }

    /// Each call seated. `calm`: the player drives, sits upright, and nothing else has the view or the
    /// character. `v`: the vehicle's velocity (m/s).
    pub fn rides(&mut self, now_us: u64, calm: bool, v: Option<Vec3>) {
        let gap = now_us.saturating_sub(self.last_us) > GAP_US;
        self.last_us = now_us;
        self.stands = v.is_some_and(|v| v.length() < STANDS_MPS);
        let hit = !self.jolts.step(now_us, v);
        if hit {
            (self.rests, self.other) = (car::Rests::NEW, None);
        }
        if hit || gap || !calm || v.is_none() {
            self.quiet_us = 0;
        } else if self.quiet_us == 0 {
            self.quiet_us = now_us.max(1);
        }
    }

    fn quiet(&self, now_us: u64) -> bool {
        self.quiet_us != 0
            && now_us.saturating_sub(self.last_us) < GAP_US
            && now_us.saturating_sub(self.quiet_us) >= QUIET_US
    }

    /// A look at the head at rest, one each two seconds (the character's axes), with the character's own place
    /// (the vehicle's axes). A line for the log when a seat is kept.
    pub fn look(&mut self, now_us: u64, place: Vec3, root: Vec3) -> Option<String> {
        if !self.quiet(now_us) {
            return None;
        }
        let seat = self.rests.look(place)?;
        // (The next answer has looks of its own.)
        self.rests = car::Rests::NEW;
        let kept = Kept {
            model: self.of.1,
            seat,
            root,
            wheel: self.wheel,
        };
        let Some(i) = self.cars.iter().position(|c| c.model == kept.model) else {
            return self.put(now_us, None, kept);
        };
        let was = self.cars[i];
        if away(was.seat, seat).max(away(was.root, root)) < SEAT_NEW_M {
            self.other = None;
            return None;
        }
        if self.other.is_none_or(|o| away(o, seat) > SEAT_ALIKE_M) {
            self.other = Some(seat);
            return None;
        }
        self.other = None;
        let wheel = self.wheel.or(was.wheel);
        self.put(now_us, Some(i), Kept { wheel, ..kept })
    }

    /// The wheel, looked at again after some driving. A line for the log when it is kept (it waits for the
    /// seat if that is not known yet).
    pub fn wheel(&mut self, now_us: u64, w: Wheel) -> Option<String> {
        if !self.quiet(now_us) {
            return None;
        }
        self.wheel = Some(w);
        let i = self.cars.iter().position(|c| c.model == self.of.1)?;
        let was = self.cars[i];
        // (Where this look did not see the roof or the distance, what was known of them stays.)
        let new = Wheel {
            roof: w.roof.or(was.wheel.and_then(|k| k.roof)),
            ahead: w.ahead.or(was.wheel.and_then(|k| k.ahead)),
            ..w
        };
        let far = |a: Option<f32>, b: Option<f32>| match (a, b) {
            (Some(a), Some(b)) => (a - b).abs() > FAR_NEW_M,
            (a, _) => a.is_some(),
        };
        let same = was.wheel.is_some_and(|k| {
            (k.rim - new.rim).abs() <= RIM_NEW_M
                && !far(new.ahead, k.ahead)
                && !far(new.roof, k.roof)
        });
        if same {
            return None;
        }
        let wheel = Some(new);
        self.put(now_us, Some(i), Kept { wheel, ..was })
    }

    fn put(&mut self, now_us: u64, at: Option<usize>, kept: Kept) -> Option<String> {
        // (No room: the file was never looked for.)
        if !kept.sane() || self.cars.capacity() < MOST {
            return None;
        }
        let was = at.map(|i| self.cars.remove(i));
        if self.cars.len() >= MOST {
            self.cars.remove(0);
        }
        self.cars.push(kept);
        if self.waits_us == 0 {
            self.waits_us = now_us.max(1);
        }
        WAITS.store(true, Ordering::Release);
        let wheel = |w: Option<Wheel>| {
            w.map_or(String::from("no wheel"), |w| {
                format!("the wheel's top at {:.3}", w.rim)
            })
        };
        Some(format!(
            "veh_seat_keep: this model's seat is kept for the next time ({:016x}): the head at ({:.3}, {:.3}, {:.3}), {}; {}",
            kept.model,
            kept.seat.x,
            kept.seat.y,
            kept.seat.z,
            wheel(kept.wheel),
            was.map_or(String::from("a new one"), |w| format!(
                "until now ({:.3}, {:.3}, {:.3}), {}",
                w.seat.x,
                w.seat.y,
                w.seat.z,
                wheel(w.wheel)
            ))
        ))
    }

    /// (The VR menu) All kept seats are forgotten, and at the next getting in what this run has learnt: the
    /// view does not move now. How many there were.
    pub fn forget(&mut self) -> usize {
        let n = self.cars.len();
        self.cars.clear();
        self.clear();
        self.anew = true;
        self.waits_us = 0;
        WAITS.store(false, Ordering::Release);
        n
    }

    /// The timer, once a second while [`waits`]: what is to be written now, if anything (`at_once`: the
    /// game is about to be closed).
    pub fn due(&mut self, now_us: u64, at_once: bool) -> Option<Vec<Kept>> {
        let waited = now_us.saturating_sub(self.waits_us);
        // (Not seated, or standing.)
        let still = self.stands || now_us.saturating_sub(self.last_us) > GAP_US;
        if self.waits_us == 0 || !(at_once || still || waited > WAIT_US) {
            return None;
        }
        self.waits_us = 0;
        WAITS.store(false, Ordering::Release);
        Some(self.cars.clone())
    }
}

/// How far two places are apart along the axis they differ on most (m).
fn away(a: Vec3, b: Vec3) -> f32 {
    let d = a - b;
    d.x.abs().max(d.y.abs()).max(d.z.abs())
}

/// Whether a change waits for the file.
pub fn waits() -> bool {
    WAITS.load(Ordering::Acquire)
}

/// Writes them. A line for the log.
pub fn write(g: &viper::Game<'_>, cars: &[Kept], build: u32) -> String {
    let n = cars.len();
    match g.write_mod_file(FILE, text(cars, build).as_bytes()) {
        Ok(()) => format!("veh_seat_keep: {n} models written to mods\\vivr\\{FILE}"),
        Err(e) => format!("veh_seat_keep: mods\\vivr\\{FILE} could not be written ({e}): the seats are known until the game is closed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUILD: u32 = 0x6af7_83d4;
    const S: u64 = 1_000_000;
    const ROOT: Vec3 = Vec3::new(-0.38, 0.12, -0.21);

    fn wheel(rim: f32) -> Wheel {
        Wheel {
            rim,
            roof: Some(0.71),
            ahead: None,
        }
    }

    fn car(model: u64, y: f32) -> Kept {
        Kept {
            model,
            seat: Vec3::new(0.012, y, 0.5612),
            root: ROOT,
            wheel: Some(wheel(0.455)),
        }
    }

    /// Driven on for `s` seconds with the head at `at`, a look every two seconds; the lines said.
    fn drive(k: &mut Keeper, now: &mut u64, s: u32, at: Vec3, calm: bool) -> Vec<String> {
        let mut said = Vec::new();
        for n in 1..=s * 30 {
            *now += 33_333;
            k.rides(*now, calm, Some(Vec3::new(0.0, 12.0, 0.0)));
            if n % 60 == 0 {
                said.extend(k.look(*now, at, ROOT));
            }
        }
        said
    }

    fn keeper() -> Keeper {
        let mut k = Keeper::NEW;
        assert!(k.load(None, BUILD).contains("no file yet"));
        k
    }

    #[test]
    fn what_is_written_is_read_again() {
        let mut cars = alloc::vec![car(0xf1f7_ff01_f23f_e089, -0.0761), car(7, 0.137)];
        cars[1].wheel = None;
        let file = text(&cars, BUILD);
        assert_eq!(parse(file.as_bytes(), BUILD), Some((cars.clone(), 0)));
        // (Edited with an editor of Windows.)
        let edited = file.replace('\n', "\r\n");
        assert_eq!(parse(edited.as_bytes(), BUILD), Some((cars, 0)));
        let none = text(&[], BUILD);
        assert_eq!(parse(none.as_bytes(), BUILD), Some((Vec::new(), 0)));
    }

    #[test]
    fn another_version_or_build_is_ignored() {
        let file = text(&[car(5, 0.1)], BUILD);
        assert_eq!(parse(file.as_bytes(), BUILD + 1), None);
        let old = file.replace("seats 1", "seats 0");
        let long = alloc::vec![b'#'; 40_000];
        for data in [old.as_bytes(), b"", b"\n\n", b"\xff\xfe\x00v", &long] {
            assert_eq!(parse(data, BUILD), None);
            let mut k = Keeper::NEW;
            assert!(k.load(Some(data), BUILD).contains("ignored"));
            // And it is ready for new ones.
            assert!(k.cars.is_empty() && k.cars.capacity() >= MOST);
        }
    }

    #[test]
    fn a_broken_line_is_left_out() {
        let good = text(&[car(5, 0.1)], BUILD);
        for bad in [
            "garbage",
            "0000000000000009",
            "0000000000000009 0 0 0.55 0 0 0 - -",
            "0000000000000009 0 0 0.55 0 0 0 - - - 1",
            "0000000000000009 NaN 0 0.55 0 0 0 - - -",
            "0000000000000009 inf 0 0.55 0 0 0 - - -",
            "0000000000000009 - 0 0.55 0 0 0 - - -",
            "0000000000000009 0 0 5.5 0 0 0 - - -",
            "0000000000000009 0.3 0 0.55 0 0 0 - - -",
            "0000000000000009 0 0 0.55 0 99 0 - - -",
            "0000000000000009 0 0 0.55 0 - 0 - - -",
            "0000000000000009 0 0 0.55 0 0 0 1.5 - -",
            "0000000000000009 0 0 0.55 0 0 0 0.45 - 9",
            "0000000000000000 0 0 0.55 0 0 0 - - -",
            "zzzzzzzzzzzzzzzz 0 0 0.55 0 0 0 - - -",
            "9 0 0 0.55 0 0 0 - - -",
            // The same model again.
            "0000000000000005 0 0 0.55 0 0 0 - - -",
            "\u{1F697}\u{1F697}\u{1F697}\u{1F697} 0 0 0.55 0 0 0 - - -",
        ] {
            let file = format!("{good}{bad}\n0000000000000006 0 0 0.55 0 0 0 - - -\n");
            let (cars, n) = parse(file.as_bytes(), BUILD).unwrap();
            assert_eq!((cars.len(), n, cars[0]), (2, 1, car(5, 0.1)), "{bad}");
        }
        // Cut off anywhere.
        for n in 0..good.len() {
            if let Some((cars, _)) = parse(&good.as_bytes()[..n], BUILD) {
                assert!(cars.iter().all(Kept::sane));
            }
        }
    }

    #[test]
    fn a_seat_is_kept_once_it_has_settled() {
        let mut k = keeper();
        let (mut now, at) = (10 * S, Vec3::new(0.01, 0.137, 0.562));
        assert!(k.begins(1, 7) && !k.begins(1, 7) && !k.begins(2, 0));
        // Not in the first seconds, and not from a few looks.
        assert!(drive(&mut k, &mut now, 13, at, true).is_empty() && k.cars.is_empty());
        let said = drive(&mut k, &mut now, 4, at, true);
        assert!(said.len() == 1 && said[0].contains("a new one"), "{said:?}");
        let kept = k.of(7).unwrap();
        assert!(kept.seat == at && kept.root == ROOT);
        // Nothing more to write while it stays so.
        assert!(drive(&mut k, &mut now, 120, at, true).is_empty());
        assert!(k.of(8).is_none() && k.of(0).is_none());
    }

    #[test]
    fn nothing_is_kept_from_a_rough_or_busy_ride() {
        let (at, bent) = (Vec3::new(0.01, 0.1, 0.56), Vec3::new(0.09, 0.2, 0.50));
        let mut now = 10 * S;
        let mut k = keeper();
        k.begins(1, 7);
        // Ducking, from behind, a passenger.
        assert!(drive(&mut k, &mut now, 60, at, false).is_empty());
        assert!(k.wheel(now, wheel(0.45)).is_none() && k.wheel.is_none());
        // Bent over to a side.
        assert!(drive(&mut k, &mut now, 60, bent, true).is_empty());
        // A hit every ten seconds.
        for _ in 0..12 {
            assert!(drive(&mut k, &mut now, 10, at, true).is_empty());
            for _ in 0..3 {
                now += 33_333;
                k.rides(now, true, Some(Vec3::new(0.0, 2.0, 0.0)));
            }
        }
        // A look at a time when no call came for a while.
        assert!(k.look(now + 5 * S, at, ROOT).is_none());
        assert!(k.cars.is_empty() && k.waits_us == 0);
    }

    #[test]
    fn a_clear_difference_seen_twice_replaces_it() {
        let mut k = keeper();
        let mut now = 10 * S;
        let (a, near, b) = (
            Vec3::new(0.0, 0.10, 0.56),
            Vec3::new(0.01, 0.115, 0.55),
            Vec3::new(0.0, 0.16, 0.56),
        );
        k.begins(1, 7);
        assert_eq!(drive(&mut k, &mut now, 20, a, true).len(), 1);
        assert!(drive(&mut k, &mut now, 30, near, true).is_empty());
        // (Each ride has looks of its own.) Once is no reason.
        k.begins(2, 7);
        assert!(drive(&mut k, &mut now, 20, b, true).is_empty() && k.other == Some(b));
        k.begins(3, 7);
        assert!(drive(&mut k, &mut now, 40, a, true).is_empty() && k.other.is_none());
        assert_eq!(k.of(7).unwrap().seat, a);
        // The wheel stays with it.
        assert!(k.wheel(now, wheel(0.45)).unwrap().contains("no wheel"));
        k.begins(4, 7);
        let said = drive(&mut k, &mut now, 50, b, true);
        assert!(said.len() == 1 && said[0].contains("until now"), "{said:?}");
        assert_eq!((k.of(7).unwrap().seat, k.cars.len()), (b, 1));
        assert_eq!(k.of(7).unwrap().wheel, Some(wheel(0.45)));
    }

    #[test]
    fn the_wheel_waits_for_the_seat_and_small_changes_are_none() {
        let mut k = keeper();
        let (mut now, at) = (10 * S, Vec3::new(0.0, 0.1, 0.56));
        k.begins(1, 7);
        drive(&mut k, &mut now, 8, at, true);
        assert!(k.wheel(now, wheel(0.45)).is_none() && k.cars.is_empty());
        assert_eq!(drive(&mut k, &mut now, 20, at, true).len(), 1);
        assert_eq!(k.of(7).unwrap().wheel, Some(wheel(0.45)));
        assert!(k.wheel(now, wheel(0.458)).is_none());
        // What this look did not see is not lost, and is no change.
        let blind = Wheel {
            roof: None,
            ..wheel(0.45)
        };
        assert!(k.wheel(now, blind).is_none());
        assert!(k.wheel(now, wheel(0.48)).is_some());
        let far = Wheel {
            ahead: Some(0.55),
            ..blind
        };
        assert!(k.wheel(now, far).is_some());
        let roof = Some(0.71);
        assert_eq!(k.of(7).unwrap().wheel, Some(Wheel { roof, ..far }));
    }

    #[test]
    fn there_is_a_limit_and_the_oldest_goes() {
        let mut k = keeper();
        let mut now = 10 * S;
        let room = k.cars.as_ptr();
        for n in 1..=MOST as u64 {
            assert!(k.put(now, None, car(n, 0.1)).is_some());
        }
        // (Model 1 is ridden again: 2 is the oldest then.)
        k.begins(9, 1);
        k.begins(10, 1000);
        let said = drive(&mut k, &mut now, 20, Vec3::new(0.0, 0.1, 0.56), true);
        assert_eq!(said.len(), 1);
        assert!(k.cars.len() == MOST && k.of(1).is_some() && k.of(2).is_none());
        // Nothing was allocated for it in the ride; and a longer file is cut.
        assert_eq!(k.cars.as_ptr(), room);
        let mut many = k.cars.clone();
        many.insert(0, car(5000, 0.1));
        let (cars, bad) = parse(text(&many, BUILD).as_bytes(), BUILD).unwrap();
        assert!(cars.len() == MOST && bad == 0 && cars[0].model == 3);
        assert!(text(&many, BUILD).len() < LONGEST / 2);
    }

    #[test]
    fn it_is_written_once_after_a_change_and_not_at_speed() {
        let mut k = keeper();
        let (mut now, at) = (10 * S, Vec3::new(0.01, 0.1, 0.56));
        assert!(k.due(now, true).is_none());
        k.begins(1, 7);
        drive(&mut k, &mut now, 17, at, true);
        assert!(k.waits_us != 0 && k.due(now, false).is_none());
        // It stands.
        now += 33_333;
        k.rides(now, true, Some(Vec3::new(0.0, 0.1, 0.0)));
        assert_eq!(k.due(now, false).unwrap().len(), 1);
        assert!(k.due(now, false).is_none() && k.due(now, true).is_none());
        // A long way without a stop; out of it; the game closes.
        for (s, later, at_once) in [(32, 0, false), (1, S, false), (1, 0, true)] {
            k.cars.clear();
            k.put(now, None, car(7, 0.1));
            drive(&mut k, &mut now, s, at, true);
            assert!(k.due(now + later, at_once).is_some());
        }
        // Forgotten: nothing waits, and what this run knows goes at the next getting in.
        k.put(now, None, car(8, 0.1));
        assert!(k.forget() > 0 && k.anew && k.cars.is_empty());
        assert!(k.due(now + 99 * S, true).is_none());
    }
}
