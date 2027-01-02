//! When the game gives the player's character other render data, for the log, with the phone out.
//!
//! Run 65, a recording with the phone out (hunt_033 no. 12 and 13): one picture without the hand and its
//! sleeve, one with the hand but no sleeve, then both again. By the code of handsonly.rs a plan made anew
//! would have shown the whole body, not nothing. What fits (not proved): the game put other render data in
//! the character's place and drew none of it for a picture, and then the loose cloth was left out for one
//! more, as the data was not the plan's. The log could not tell.
//!
//! So these are noted, and told a second later in one line: other data, or another draw handler, in the
//! character; cloth left out for that reason; and the longest time without any part of the player drawn in
//! the main picture, which is a line of its own if it was a picture or more. Nothing is changed.
//!
//! What is noted as the character is drawn ([`drawn`], [`cloth_left_out`]) neither allocates, logs nor waits.

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// A part of the player was drawn in the main picture: when last (us), and the longest time between two such
/// (us) since the timer took it.
static PART_US: AtomicU64 = AtomicU64::new(0);
static GAP_US: AtomicU32 = AtomicU32::new(0);
/// Cloth left out because the character's render data is not the plan's.
static CLOTH: AtomicU32 = AtomicU32::new(0);

/// (handsonly.rs, as it is drawn)
pub fn drawn(now: u64) {
    let last = PART_US.fetch_max(now, Ordering::Relaxed);
    let gap = now.saturating_sub(last);
    if last != 0 && u64::from(GAP_US.load(Ordering::Relaxed)) < gap {
        GAP_US.fetch_max(gap.min(u64::from(u32::MAX)) as u32, Ordering::Relaxed);
    }
}

/// (handsonly.rs, as it is drawn)
pub fn cloth_left_out() {
    CLOTH.fetch_add(1, Ordering::Relaxed);
}

/// Told this long after it began; nothing is believed of the gaps for as long after the start, a menu or a
/// scene; and the phone counts as out for so long after it was (us).
const AFTER_US: u64 = 1_000_000;
const PHONE_US: u64 = 2_000_000;
/// Without a part for so long (us) a picture was without the player: at 24 pictures a second they are 42 ms
/// apart. A hitch of the game is told too: the line says how long its own pictures were apart.
const MISSED_US: u32 = 62_000;
/// Lines in all.
const LINES: u32 = 20;

/// What the timer finds: the draw handler and the render data, as made and as drawn (zeros: none).
pub type Data = [usize; 3];

pub struct State {
    last: Option<Data>,
    /// Since when it has been looked at without a break, and when it was last.
    since_us: u64,
    ran_us: u64,
    phone_us: u64,
    /// What is waiting to be told: since when.
    began_us: u64,
    handlers: u32,
    made: u32,
    drawn: u32,
    none: u32,
    gap: u32,
    /// The longest time between two runs of the timer meanwhile: one run a picture.
    run: u32,
    cloth: u32,
    lines: u32,
    /// Seen with the phone away: only counted.
    other: u32,
}

impl State {
    pub const fn new() -> State {
        State {
            last: None,
            since_us: 0,
            ran_us: 0,
            phone_us: 0,
            began_us: 0,
            handlers: 0,
            made: 0,
            drawn: 0,
            none: 0,
            gap: 0,
            run: 0,
            cloth: 0,
            lines: 0,
            other: 0,
        }
    }

    /// Every run of the timer while the parts are drawn by a plan.
    pub fn tick(&mut self, data: Option<Data>, phone: bool, now: u64) -> Option<String> {
        let seen = [&GAP_US, &CLOTH].map(|c| c.swap(0, Ordering::Relaxed));
        self.run(data, phone, seen, now)
    }

    fn run(&mut self, data: Option<Data>, phone: bool, seen: [u32; 2], now: u64) -> Option<String> {
        let apart = now.saturating_sub(self.ran_us);
        self.ran_us = now;
        if self.since_us == 0 || apart > AFTER_US / 2 {
            // (The first after the start, a menu or a scene.)
            *self = State {
                since_us: now.max(1),
                ran_us: now,
                last: data,
                lines: self.lines,
                other: self.other,
                ..State::new()
            };
            return None;
        }
        if phone {
            self.phone_us = now;
        }
        let was = core::mem::replace(&mut self.last, data);
        if now - self.since_us < AFTER_US {
            return None;
        }
        let differs = |i: usize| match (was, data) {
            (Some(a), Some(b)) => a[i] != b[i],
            _ => false,
        };
        let found = [
            differs(0),
            differs(1),
            differs(2),
            was.is_some() && data.is_none(),
        ];
        let [gap, cloth] = seen;
        let new = found[0] || found[1] || found[3] || cloth != 0 || gap >= MISSED_US;
        if self.began_us == 0 {
            if !new {
                return None;
            }
            if self.phone_us == 0 || now - self.phone_us > PHONE_US {
                self.other = self.other.saturating_add(1);
                return None;
            }
            self.began_us = now;
            (self.handlers, self.made, self.drawn, self.none) = (0, 0, 0, 0);
            (self.gap, self.run, self.cloth) = (0, 0, 0);
        }
        let counts = [
            &mut self.handlers,
            &mut self.made,
            &mut self.drawn,
            &mut self.none,
        ];
        for (n, f) in counts.into_iter().zip(found) {
            *n += u32::from(f);
        }
        self.cloth += cloth;
        self.gap = self.gap.max(gap);
        self.run = self.run.max(apart as u32);
        if now - self.began_us < AFTER_US {
            return None;
        }
        let began = core::mem::replace(&mut self.began_us, 0);
        if self.lines >= LINES {
            return None;
        }
        self.lines += 1;
        Some(format!(
            "with the phone out, from {:.1} s ago: other render data {} times (as drawn {}), another draw handler {}, none {}; cloth left out for that {} times; longest without a part of the player drawn {} ms, with the game's pictures {} ms apart at most; with the phone away such things {} times so far{}",
            (now - began) as f32 * 1e-6,
            self.made,
            self.drawn,
            self.handlers,
            self.none,
            self.cloth,
            self.gap / 1000,
            self.run / 1000,
            self.other,
            if self.lines == LINES { " (the last line of this)" } else { "" }
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Option<Data> = Some([1, 2, 2]);
    const B: Option<Data> = Some([1, 3, 2]);
    const PICTURE: u64 = 33_000;

    /// So many pictures with nothing new; what was told.
    fn calm(
        s: &mut State,
        n: u64,
        data: Option<Data>,
        phone: bool,
        at: &mut u64,
    ) -> Option<String> {
        let mut told = None;
        for _ in 0..n {
            *at += PICTURE;
            told = told.or(s.run(data, phone, [33_000, 0], *at));
        }
        told
    }

    #[test]
    fn other_data_is_told_once_with_what_came_of_it() {
        let (mut s, mut at) = (State::new(), 5_000_000);
        assert_eq!(calm(&mut s, 60, A, true, &mut at), None);
        at += PICTURE;
        assert_eq!(s.run(B, true, [66_000, 0], at), None);
        at += PICTURE;
        assert_eq!(s.run(B, true, [33_000, 2], at), None);
        let line = calm(&mut s, 60, B, true, &mut at).unwrap();
        assert!(line.contains("other render data 1 times"), "{line}");
        assert!(line.contains("left out for that 2 times"), "{line}");
        assert!(line.contains("drawn 66 ms"), "{line}");
        assert_eq!(calm(&mut s, 90, B, true, &mut at), None);
    }

    #[test]
    fn with_the_phone_away_it_is_only_counted() {
        let (mut s, mut at) = (State::new(), 5_000_000);
        calm(&mut s, 60, A, false, &mut at);
        assert_eq!(calm(&mut s, 60, B, false, &mut at), None);
        assert_eq!((s.other, s.lines), (1, 0));
    }

    #[test]
    fn after_a_menu_nothing_is_believed_at_first() {
        let (mut s, mut at) = (State::new(), 5_000_000);
        calm(&mut s, 60, A, true, &mut at);
        at += 8_000_000;
        assert_eq!(s.run(B, true, [8_000_000, 1], at), None);
        assert_eq!(calm(&mut s, 90, B, true, &mut at), None);
    }

    #[test]
    fn there_are_so_many_lines_and_no_more() {
        let (mut s, mut at) = (State::new(), 5_000_000);
        calm(&mut s, 60, A, true, &mut at);
        let mut told = 0;
        for i in 0..2 * LINES {
            let data = if i % 2 == 0 { B } else { A };
            told += u32::from(calm(&mut s, 60, data, true, &mut at).is_some());
        }
        assert_eq!(told, LINES);
    }
}
