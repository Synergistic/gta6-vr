//! (`minigame_log`) What the game is given of the pad, and what rumble it asks for, while the player is at a
//! vehicle's lock, its key or its wires (shm.rs `minigame`): one block in the log as it is over. It is to
//! tell how those games read the sticks: which one, its direction only or its strength too, how long it is held, whether
//! the rumble grows near the right place, and how a success ends. The mod's own lines
//! (`vr minigame:`, vivr.log) say which game it was. Filled on the game's pad calls: no
//! allocation and no line until the end, and then a thread of its own makes the block and writes it.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use crate::padmap::Pad;

/// A sample each this many ms.
const EACH_MS: u64 = 50;
/// The last 60 s of it.
const KEPT: usize = 1200;
/// Shorter than this is nothing to tell of (ms).
const LEAST_MS: u64 = 400;
/// Lines of the table at most.
const LINES: usize = 60;
/// A stick pushed less than this has no direction to speak of.
const PUSHED: f32 = 0.15;
/// The strongest rumble is told for each part of the circle this wide (deg).
const SECTOR: usize = 15;

/// What was going on besides: in a vehicle with its engine off; the phone is out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Place {
    pub wires: bool,
    pub phone: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Sample {
    at_ms: u32,
    left: [i16; 2],
    right: [i16; 2],
    triggers: [u8; 2],
    buttons: u16,
    /// The most the game asked of each motor (low, high) since the sample before.
    rumble: [u16; 2],
    place: Place,
}

const NONE: Sample = Sample {
    at_ms: 0,
    left: [0; 2],
    right: [0; 2],
    triggers: [0; 2],
    buttons: 0,
    rumble: [0; 2],
    place: Place {
        wires: false,
        phone: false,
    },
};

struct Ring {
    on: bool,
    from_ms: u64,
    last_ms: u64,
    samples: [Sample; KEPT],
    /// All samples so far: the ring's place is this modulo its length.
    n: usize,
}

static RING: Mutex<Ring> = Mutex::new(Ring::NEW);
/// The motors' highest since the last sample, and as they are now: low motor in the high half.
static LOW: AtomicU32 = AtomicU32::new(0);
static HIGH: AtomicU32 = AtomicU32::new(0);

/// The game asks for this rumble on the player's pad (0 to 65535 each).
pub(crate) fn rumble(low: u16, high: u16) {
    LOW.fetch_max(u32::from(low), Ordering::Relaxed);
    HIGH.fetch_max(u32::from(high), Ordering::Relaxed);
}

/// One read of the pad by the game: what it is given.
pub(crate) fn given(pad: &Pad, rumble_now: [u16; 2], place: Place, now_ms: u64) {
    let on = crate::config::get().minigame_log && crate::shm::minigame();
    let Ok(mut ring) = RING.try_lock() else {
        return;
    };
    if !on && !ring.on {
        return;
    }
    let peak = || {
        [
            LOW.swap(rumble_now[0].into(), Ordering::Relaxed) as u16,
            HIGH.swap(rumble_now[1].into(), Ordering::Relaxed) as u16,
        ]
    };
    let Some(over) = ring.step(on, pad, peak, place, now_ms) else {
        return;
    };
    drop(ring);
    // (The pad's lock is held here, and the game waits for this call.)
    let made = std::thread::Builder::new()
        .name("vivr_host minilog".into())
        .spawn(move || crate::guarded("minigame_log", || crate::log!("{}", over.text())));
    if let Err(e) = made {
        crate::log!("minigame: no thread to write it: {e}");
    }
}

/// A game that is over: its samples, and how long it was (ms).
#[derive(Debug, PartialEq)]
struct Over(Vec<Sample>, u64);

impl Over {
    fn text(&self) -> String {
        table(&self.0, self.1)
    }
}

impl Ring {
    const NEW: Ring = Ring {
        on: false,
        from_ms: 0,
        last_ms: 0,
        samples: [NONE; KEPT],
        n: 0,
    };

    /// What the block for the log is made of, once, as it is over.
    fn step(
        &mut self,
        on: bool,
        pad: &Pad,
        peak: impl FnOnce() -> [u16; 2],
        place: Place,
        now_ms: u64,
    ) -> Option<Over> {
        if !on {
            let was = std::mem::replace(&mut self.on, false);
            let long = self.last_ms.saturating_sub(self.from_ms) >= LEAST_MS;
            return (was && long).then(|| self.told());
        }
        let begins = !self.on;
        if begins {
            (self.on, self.from_ms, self.n) = (true, now_ms, 0);
        } else if now_ms.saturating_sub(self.last_ms) < EACH_MS {
            return None;
        }
        // (What was asked for before it began is not this game's.)
        let rumble = if begins {
            peak();
            [0; 2]
        } else {
            peak()
        };
        self.last_ms = now_ms;
        self.samples[self.n % KEPT] = Sample {
            at_ms: now_ms.saturating_sub(self.from_ms) as u32,
            left: [pad.lx, pad.ly],
            right: [pad.rx, pad.ry],
            triggers: [pad.lt, pad.rt],
            buttons: pad.buttons,
            rumble,
            place,
        };
        self.n += 1;
        None
    }

    fn told(&self) -> Over {
        let kept = self.n.min(KEPT);
        let all = (self.n - kept..self.n)
            .map(|i| self.samples[i % KEPT])
            .collect();
        Over(all, self.last_ms.saturating_sub(self.from_ms))
    }
}

/// Which way a stick points (deg, 0 up, 90 to the right, 0 to 360) and how far it is pushed.
fn polar(stick: [i16; 2]) -> (f32, f32) {
    let [x, y] = stick.map(|v| (f32::from(v) / 32767.0).max(-1.0));
    (x.atan2(y).to_degrees().rem_euclid(360.0), x.hypot(y))
}

fn motor(v: u16) -> f32 {
    f32::from(v) / 65535.0
}

/// How much two samples of one line may differ: stick (0 to 1), rumble (0 to 1), trigger.
const LEVELS: [(f32, f32, u8); 5] = [
    (0.08, 0.04, 24),
    (0.15, 0.08, 48),
    (0.25, 0.15, 80),
    (0.40, 0.25, 128),
    (0.60, 0.40, 255),
];

fn alike(a: &Sample, b: &Sample, (stick, rumble, trigger): (f32, f32, u8)) -> bool {
    let near = |a: [i16; 2], b: [i16; 2]| {
        let d = |i: usize| (f32::from(a[i]) - f32::from(b[i])) / 32767.0;
        d(0).hypot(d(1)) <= stick
    };
    a.place == b.place
        && a.buttons == b.buttons
        && near(a.left, b.left)
        && near(a.right, b.right)
        && (0..2).all(|i| {
            a.triggers[i].abs_diff(b.triggers[i]) <= trigger
                && (motor(a.rumble[i]) - motor(b.rumble[i])).abs() <= rumble
        })
}

/// Runs of samples like the first of each: where each begins, and the end of the last.
fn runs(all: &[Sample], level: (f32, f32, u8)) -> Vec<usize> {
    let mut at = vec![0];
    for i in 1..all.len() {
        if !alike(&all[at[at.len() - 1]], &all[i], level) {
            at.push(i);
        }
    }
    at.push(all.len());
    at
}

/// For each part of the circle a stick pointed to: the mean and the strongest rumble, and how long.
fn by_direction(all: &[Sample], stick: impl Fn(&Sample) -> [i16; 2]) -> String {
    let mut parts = [(0u32, 0.0f32, 0.0f32); 360 / SECTOR];
    for s in all {
        let (deg, push) = polar(stick(s));
        if push < PUSHED {
            continue;
        }
        let p = &mut parts[(deg / SECTOR as f32) as usize % (360 / SECTOR)];
        let r = motor(s.rumble[0].max(s.rumble[1]));
        *p = (p.0 + 1, p.1 + r, p.2.max(r));
    }
    let told: Vec<String> = parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.0 > 0)
        .map(|(i, (n, sum, most))| {
            format!(
                "{}: {:.2}/{:.2} {:.1}s",
                i * SECTOR,
                sum / *n as f32,
                most,
                *n as f32 * EACH_MS as f32 * 1e-3
            )
        })
        .collect();
    if told.is_empty() {
        "never pushed".into()
    } else {
        told.join(", ")
    }
}

fn table(all: &[Sample], long_ms: u64) -> String {
    use std::fmt::Write;
    let secs =
        |f: fn(&Sample) -> bool| all.iter().filter(|s| f(s)).count() as f32 * EACH_MS as f32 * 1e-3;
    let (level, at) = LEVELS
        .iter()
        .enumerate()
        .map(|(i, l)| (i, runs(all, *l)))
        .find(|(i, at)| at.len() - 1 <= LINES || *i == LEVELS.len() - 1)
        .unwrap_or_default();
    let mut s = format!(
        "minigame: over after {:.1} s ({} samples kept; {:.1} s in the seat with the engine off = the wires, {:.1} s on foot with the phone out = the key, {:.1} s neither = the lock; vivr.log's `vr minigame:` lines name it)",
        long_ms as f32 * 1e-3,
        all.len(),
        secs(|s| s.place.wires),
        secs(|s| s.place.phone && !s.place.wires),
        secs(|s| !s.place.phone && !s.place.wires),
    );
    let _ = write!(
        s,
        "\n  rumble by the stick's direction (deg, 0 up, 90 right: mean/strongest of both motors, time there), right stick: {}\n  left stick: {}\n  from s, for s | left stick deg@push (at the line's end) | right | LT RT | buttons | low, high motor (strongest) | place; like ones joined within {:.2} of a stick, {:.2} of a motor",
        by_direction(all, |s| s.right),
        by_direction(all, |s| s.left),
        LEVELS[level].0,
        LEVELS[level].1,
    );
    let lines = at.len().saturating_sub(1);
    // (More than fit: the end is what matters most.)
    let head = if lines > LINES { LINES / 4 } else { lines };
    for (i, w) in at.windows(2).enumerate() {
        if i >= head && i < lines - (LINES - LINES / 4).min(lines) && lines > LINES {
            if i == head {
                let _ = write!(s, "\n  ... {} lines left out", lines - LINES);
            }
            continue;
        }
        let run = &all[w[0]..w[1]];
        let (first, last) = (&run[0], &run[run.len() - 1]);
        let stick = |a: [i16; 2], b: [i16; 2]| {
            let ((d0, p0), (d1, p1)) = (polar(a), polar(b));
            if p0.max(p1) < PUSHED {
                "-".to_string()
            } else {
                format!("{d0:.0}@{p0:.2} ({d1:.0}@{p1:.2})")
            }
        };
        let most = |i: usize| run.iter().map(|s| s.rumble[i]).max().unwrap_or(0);
        let _ = write!(
            s,
            "\n  {:6.2} {:5.2} | {} | {} | {} {} | {:04x} | {:.2} {:.2} | {}",
            first.at_ms as f32 * 1e-3,
            (last.at_ms - first.at_ms + EACH_MS as u32) as f32 * 1e-3,
            stick(first.left, last.left),
            stick(first.right, last.right),
            run.iter().map(|s| s.triggers[0]).max().unwrap_or(0),
            run.iter().map(|s| s.triggers[1]).max().unwrap_or(0),
            first.buttons,
            motor(most(0)),
            motor(most(1)),
            match (first.place.wires, first.place.phone) {
                (true, _) => "wires",
                (_, true) => "phone",
                _ => "lock",
            },
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(rx: i16, ry: i16) -> Pad {
        Pad {
            rx,
            ry,
            ..Pad::default()
        }
    }

    const KEY: Place = Place {
        wires: false,
        phone: true,
    };

    #[test]
    fn a_game_is_told_once_as_it_is_over_with_its_runs_joined() {
        let mut r = Box::new(Ring::NEW);
        // 90 reads a second: the stick up for a second, then to the right with the rumble grown.
        for i in 0..180u64 {
            let ms = 1000 + i * 1000 / 90;
            let (p, low) = if i < 90 {
                (pad(0, 32767), 6553)
            } else {
                (pad(32767, 0), 65535)
            };
            assert_eq!(r.step(true, &p, || [low, 0], KEY, ms), None);
        }
        assert!((33..=41).contains(&r.n), "{}", r.n);
        let over = r.step(false, &pad(0, 0), || [0; 2], KEY, 3000).unwrap();
        let text = over.text();
        assert!(text.contains("right stick: 0: 0.09/0.10"), "{text}");
        assert!(text.contains("90: 1.00/1.00"), "{text}");
        assert!(text.contains("left stick: never pushed"), "{text}");
        // (The first sample, whose rumble is not known, and the two halves.)
        assert_eq!(text.lines().count(), 4 + 3, "{text}");
        assert_eq!(r.step(false, &pad(0, 0), || [0; 2], KEY, 3100), None);
        // A moment of it is not told of.
        assert_eq!(r.step(true, &pad(0, 0), || [0; 2], KEY, 4000), None);
        assert_eq!(r.step(false, &pad(0, 0), || [0; 2], KEY, 4050), None);
    }

    #[test]
    fn a_long_and_restless_game_keeps_its_last_minute_and_the_table_its_length() {
        let mut r = Box::new(Ring::NEW);
        for i in 0..3000u64 {
            let p = pad(
                (i * 9973 % 65535) as u16 as i16,
                (i * 7919 % 65535) as u16 as i16,
            );
            r.step(true, &p, || [(i * 4001 % 65536) as u16, 0], KEY, i * 50);
        }
        assert_eq!(r.n, 3000);
        let over = r.step(false, &pad(0, 0), || [0; 2], KEY, 150_000).unwrap();
        let text = over.text();
        assert!(text.contains("1200 samples") && text.contains("left out"));
        assert_eq!(text.lines().count(), 4 + LINES + 1);
        // Its end is there.
        assert!(text.lines().last().unwrap().contains("149.9"), "{text}");
        // And nothing of it goes on into the next.
        r.step(true, &pad(0, 0), || [9; 2], KEY, 200_000);
        assert_eq!(
            (r.n, r.samples[0].at_ms, r.samples[0].rumble),
            (1, 0, [0; 2])
        );
    }

    #[test]
    fn directions_are_a_clocks() {
        for (stick, deg) in [
            ([0, 32767], 0.0),
            ([32767, 0], 90.0),
            ([0, -32768], 180.0),
            ([-32768, 0], 270.0),
        ] {
            let (d, p) = polar(stick);
            assert!(
                (d - deg).abs() < 0.1 && (p - 1.0).abs() < 1e-3,
                "{stick:?}: {d} {p}"
            );
        }
    }
}
