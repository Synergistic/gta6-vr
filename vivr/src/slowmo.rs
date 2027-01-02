//! The game's slow-motion shot after a crash in a vehicle (`crash_cinematic`).
//!
//! After a hard crash the game slows its clock and wants a camera of its own on the screen, with
//! black bars above and below. The VR camera is a script camera and keeps the screen
//! (`keep_screen`, screen.rs), so in the headset only the bars and the slow motion were left: the
//! view stayed first person with the bars across it.
//!
//! VIper's table has no command for that camera, and nothing in this mod reads it (no game
//! address for it is known for build 1.0.2.1). What can be seen without one is the clock: the
//! game's timer (`GET_GAME_TIMER`) against the real one. [`Clock`] does that, from the mod's
//! timer: seated in a vehicle, with no menu and no weapon wheel, a game clock that runs at well
//! under its usual rate for half a second is taken for it.
//!
//! - `crash_cinematic = true` (as it comes; "show" reads the same): the VR camera is given up
//!   while the clock is slow, as for the game's menu: the game's own camera has the screen, the
//!   host shows it flat in front of the player, and the VR view goes on when the clock runs as
//!   usual again, at most 15 s later, or at once when the player leaves the vehicle, dies or
//!   opens a menu. If the clock is never seen slow, nothing changes.
//! - `crash_cinematic = false` ("off"): first person stays, and the game is asked for its normal
//!   speed while the clock is seen slow and for a moment after ([`Cancel`]), with VIper's own
//!   call for it (the script time scale back to 1.0: it cannot make the game faster than normal,
//!   and nothing is held once this stops asking). If the crash's slow motion is another time
//!   warp of the game's than the script's, this does nothing: the log says which, a second
//!   after it first asked.
//!
//! A slow clock alone is not a crash: the player's own slow motion (both sticks pressed) slows it
//! the same (seen 31-12-2026: every one of eight "shots" in a minute was that, at 0.40 of the
//! usual rate). [`Evidence`] keeps what the timer saw just before: the vehicle's velocity changing
//! by metres a second at once (a crash; braking does not), and both sticks pressed. Only a slow
//! clock right after such a jolt, with no press of the sticks before it, is the crash's
//! ([`Kind::Crash`]); anything else is the player's, and nothing is done about it: the VR view
//! stays and the game's speed is left alone, until the clock runs as usual again, also if the
//! player crashes meanwhile.
//!
//! The log says when the clock was seen slow, whatever the settings.
//!
//! No game calls here: lib.rs gives the numbers (tested below).

/// The word of the settings files for `crash_cinematic`: whether the game's shot is shown.
pub fn parse(word: &str) -> Option<bool> {
    let w = word.trim().trim_matches('"').trim();
    let is = |names: &[&str]| names.iter().any(|n| w.eq_ignore_ascii_case(n));
    if is(&["off", "false", "0", "no", "first"]) {
        Some(false)
    } else if is(&["show", "on", "true", "1", "flat"]) {
        Some(true)
    } else {
        None
    }
}

/// The word written to the settings files.
pub const fn word(show: bool) -> &'static str {
    if show {
        "true"
    } else {
        "false"
    }
}

/// The clock is looked at over this long (us) at a time.
const WINDOW_US: u64 = 250_000;
/// A timer run counts for no more than this of real time (us): the game does not make up for a
/// frame that took longer, so a slow frame must not read as a slow clock.
const RUN_MOST_US: u64 = 33_334;
/// The usual rate is the highest of this many looks at first, then follows slowly.
const LEARN: u32 = 4;
const FOLLOW: f32 = 0.1;
/// Slow: under this part of the usual rate, this many looks in a row. As usual again: over that
/// part, as many looks.
const SLOW: f32 = 0.55;
const USUAL: f32 = 0.8;
const IN_A_ROW: u32 = 2;
/// A clock that stays slow longer than this (us) is not a shot: it counts as over, and that rate
/// is the usual one from then on.
const MOST_US: u64 = 15_000_000;
/// A step of the game's timer larger than this (ms) between two runs is not a rate (a load).
const JUMP_MS: u32 = 5_000;

/// What a run of the timer found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    /// The clock went slow: its rate now and its usual one (game ms per real ms).
    Began { rate: f32, usual: f32 },
    /// It runs as usual again (or no longer counts), after this long (ms).
    Over { ms: u64 },
}

/// The game's clock against the real one.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    last: Option<(u64, u32)>,
    wall_us: u64,
    real_us: u64,
    game_ms: u64,
    usual: f32,
    looks: u32,
    row: u32,
    slow: bool,
    began_us: u64,
}

impl Clock {
    pub const NEW: Clock = Clock {
        last: None,
        wall_us: 0,
        real_us: 0,
        game_ms: 0,
        usual: 0.0,
        looks: 0,
        row: 0,
        slow: false,
        began_us: 0,
    };

    /// The game's slow motion is on now.
    pub fn slow(&self) -> bool {
        self.slow
    }

    fn over(&mut self, now_us: u64) -> Option<News> {
        self.row = 0;
        if !core::mem::take(&mut self.slow) {
            return None;
        }
        Some(News::Over {
            ms: now_us.saturating_sub(self.began_us) / 1000,
        })
    }

    /// One run of the timer at `now_us` with the game's timer at `game_ms`. `counts`: the player
    /// is seated in a vehicle, alive, with no menu and no weapon wheel (else nothing is measured,
    /// and a slow motion that was on is over).
    pub fn step(&mut self, now_us: u64, game_ms: u32, counts: bool) -> Option<News> {
        let last = self.last.replace((now_us, game_ms));
        if !counts {
            self.last = None;
            (self.wall_us, self.real_us, self.game_ms) = (0, 0, 0);
            return self.over(now_us);
        }
        // Whatever the game's timer does meanwhile: never slow for longer than the limit.
        if self.slow && now_us.saturating_sub(self.began_us) > MOST_US {
            (self.wall_us, self.real_us, self.game_ms) = (0, 0, 0);
            self.looks = 0;
            self.usual = 0.0;
            return self.over(now_us);
        }
        let (at, ms) = last?;
        let real = now_us.saturating_sub(at);
        let game = game_ms.wrapping_sub(ms);
        if game > JUMP_MS {
            (self.wall_us, self.real_us, self.game_ms) = (0, 0, 0);
            return None;
        }
        self.wall_us += real;
        self.real_us += real.min(RUN_MOST_US);
        self.game_ms += u64::from(game);
        if self.wall_us < WINDOW_US {
            return None;
        }
        let (real_us, game) = (self.real_us, self.game_ms);
        (self.wall_us, self.real_us, self.game_ms) = (0, 0, 0);
        // The timer stood still: the game is paused. Nothing is known.
        if game == 0 || real_us == 0 {
            self.row = 0;
            return None;
        }
        let rate = game as f32 * 1000.0 / real_us as f32;
        if self.looks < LEARN {
            self.looks += 1;
            self.usual = self.usual.max(rate);
            return None;
        }
        if self.slow {
            if rate > self.usual * USUAL {
                self.row += 1;
                if self.row >= IN_A_ROW {
                    return self.over(now_us);
                }
            } else {
                self.row = 0;
            }
            return None;
        }
        if rate < self.usual * SLOW {
            self.row += 1;
            if self.row >= IN_A_ROW {
                self.row = 0;
                self.slow = true;
                self.began_us = now_us;
                return Some(News::Began {
                    rate,
                    usual: self.usual,
                });
            }
        } else {
            self.row = 0;
            self.usual += (rate - self.usual) * FOLLOW;
        }
        None
    }
}

/// The vehicle's velocity changing by this much (m/s) from one timer run to the next, no further
/// apart than `JOLT_GAP_US`, is a crash: the hardest braking is a tenth of it in that time.
const JOLT_MS: f32 = 3.0;
const JOLT_GAP_US: u64 = 150_000;
/// A slow clock seen no later than this (us) after the jolt is the crash's (it is seen half a
/// second or so after it begins).
const JOLT_FOR_US: u64 = 2_000_000;
/// Both sticks pressed no longer than this (us) before the slow clock was seen: the player's
/// own slow motion (1.5 s, and the time it takes to see the clock).
const STICKS_FOR_US: u64 = 2_500_000;

/// What a slow clock was judged to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// A crash: the vehicle's speed (m/s) before and after the jolt, and how long ago (ms).
    Crash { before: f32, after: f32, ms: u64 },
    /// The player's own slow motion, or nothing known to be a crash: both sticks were pressed
    /// this long ago (ms), if they were; the vehicle's speed now (m/s).
    Players { sticks_ms: Option<u64>, speed: f32 },
}

impl Kind {
    pub fn is_crash(&self) -> bool {
        matches!(self, Kind::Crash { .. })
    }
}

/// What the timer saw of the vehicle and the sticks lately.
#[derive(Clone, Copy, Debug)]
pub struct Evidence {
    last: Option<(u64, [f32; 3])>,
    jolt_us: u64,
    jolt: (f32, f32),
    sticks_us: u64,
}

impl Evidence {
    pub const NEW: Evidence = Evidence {
        last: None,
        jolt_us: 0,
        jolt: (0.0, 0.0),
        sticks_us: 0,
    };

    /// One run of the timer: the vehicle's velocity (m/s, world; `None`: not seated, or not
    /// read) and whether both sticks are pressed now.
    pub fn sample(&mut self, now_us: u64, velocity: Option<[f32; 3]>, sticks: bool) {
        if sticks {
            self.sticks_us = now_us.max(1);
        }
        let v = velocity.filter(|v| v.iter().all(|x| x.is_finite()));
        if let (Some((at, was)), Some(v)) = (self.last, v) {
            let len = |v: [f32; 3]| libm::sqrtf(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]);
            let by = len([v[0] - was[0], v[1] - was[1], v[2] - was[2]]);
            if now_us.saturating_sub(at) <= JOLT_GAP_US && by >= JOLT_MS {
                // (The speed before is that of the first jolt of a crash, not of its second.)
                if self.jolt_us == 0 || now_us.saturating_sub(self.jolt_us) > JOLT_FOR_US {
                    self.jolt.0 = len(was);
                }
                self.jolt.1 = len(v);
                self.jolt_us = now_us.max(1);
            }
        }
        self.last = v.map(|v| (now_us, v));
    }

    /// The clock was just seen slow: what it is. In doubt, the player's.
    pub fn judge(&self, now_us: u64) -> Kind {
        let ago = |at: u64| (at != 0).then(|| now_us.saturating_sub(at));
        let sticks = ago(self.sticks_us).filter(|us| *us <= STICKS_FOR_US);
        match ago(self.jolt_us).filter(|us| *us <= JOLT_FOR_US) {
            Some(us) if sticks.is_none() => Kind::Crash {
                before: self.jolt.0,
                after: self.jolt.1,
                ms: us / 1000,
            },
            _ => Kind::Players {
                sticks_ms: sticks.map(|us| us / 1000),
                speed: self.last.map_or(0.0, |(_, v)| {
                    libm::sqrtf(v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
                }),
            },
        }
    }
}

/// Normal speed is asked for this long (us) after the clock was last seen slow: a game that
/// asks for its slow motion again every frame is seen slow only once it has it.
const HOLD_US: u64 = 3_000_000;
/// This long (us) after first asking, the clock tells whether asking does anything.
const JUDGE_US: u64 = 1_000_000;

/// What [`Cancel`] has to say, once each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Say {
    /// It asks for normal speed from now.
    Asks,
    /// The clock runs as usual again, this long (ms) after first asking: asking works.
    Back { ms: u64 },
    /// Still slow [`JUDGE_US`] after first asking: this slow motion is not the script's. No
    /// more is asked for while it lasts.
    Still,
}

/// (`crash_cinematic = false`) Whether the game is asked for its normal speed now.
#[derive(Clone, Copy, Debug)]
pub struct Cancel {
    since: u64,
    last_slow: u64,
    judged: bool,
    useless: bool,
    /// The player pressed both sticks since: nothing more is asked until the clock runs as
    /// usual again (their own slow motion, begun in the crash's, is theirs).
    theirs: bool,
}

impl Cancel {
    pub const NEW: Cancel = Cancel {
        since: 0,
        last_slow: 0,
        judged: false,
        useless: false,
        theirs: false,
    };

    /// One run of the timer: the clock is `slow` ([`Clock::slow`]); `counts` as for the clock
    /// (seated, alive, no menu, no weapon wheel) and the setting asks for it. Whether to ask for
    /// normal speed on this run, and what to say. Nothing is asked when nothing was seen.
    /// `sticks`: both sticks are pressed now: from then on nothing is asked (not for the rest of
    /// the three seconds either), until the clock has run as usual again.
    pub fn step(
        &mut self,
        now_us: u64,
        slow: bool,
        counts: bool,
        sticks: bool,
    ) -> (bool, Option<Say>) {
        if !counts {
            *self = Cancel::NEW;
            return (false, None);
        }
        if sticks && (self.since != 0 || slow) {
            *self = Cancel {
                theirs: true,
                ..Cancel::NEW
            };
        }
        if self.theirs {
            self.theirs = slow;
            return (false, None);
        }
        let mut say = None;
        if slow {
            self.last_slow = now_us;
            if self.since == 0 {
                self.since = now_us.max(1);
                say = Some(Say::Asks);
            }
        } else if self.useless
            || (self.since != 0 && now_us.saturating_sub(self.last_slow) >= HOLD_US)
        {
            // Over (by itself, if asking did nothing): the next one is tried anew.
            *self = Cancel::NEW;
        }
        if self.since == 0 {
            return (false, say);
        }
        if !self.judged && say.is_none() {
            let ms = now_us.saturating_sub(self.since) / 1000;
            if !slow {
                self.judged = true;
                say = Some(Say::Back { ms });
            } else if ms * 1000 >= JUDGE_US {
                self.judged = true;
                self.useless = true;
                say = Some(Say::Still);
            }
        }
        (!self.useless, say)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    /// Runs the clock for `ms` of real time in frames of `frame_ms`, the game's timer going at
    /// `scale` of what it does here usually (0.77 of the real one, as in the logs). The news.
    fn run(c: &mut Clock, t: &mut (u64, f64), ms: u64, frame_ms: u64, scale: f64) -> Vec<News> {
        let mut news = Vec::new();
        for _ in 0..ms / frame_ms {
            t.0 += frame_ms * 1000;
            t.1 += frame_ms.min(33) as f64 * 0.77 * scale;
            news.extend(c.step(t.0, t.1 as u32, true));
        }
        news
    }

    #[test]
    fn the_words_of_the_file() {
        assert_eq!(parse("off"), Some(false));
        assert_eq!(parse("false"), Some(false));
        assert_eq!(parse(" \"Show\" "), Some(true));
        assert_eq!(parse("cinema"), None);
        for show in [false, true] {
            assert_eq!(parse(word(show)), Some(show));
        }
    }

    #[test]
    fn a_crash_is_seen_and_seen_to_end() {
        let (mut c, mut t) = (Clock::NEW, (1_000_000, 5000.0));
        // Driving: nothing, at 26 frames a second or at 60.
        assert!(run(&mut c, &mut t, 5000, 38, 1.0).is_empty());
        assert!(run(&mut c, &mut t, 3000, 16, 1.0).is_empty());
        assert!(!c.slow());
        // The crash: a quarter of the speed. Seen within a second.
        let news = run(&mut c, &mut t, 1000, 38, 0.25);
        assert!(
            matches!(news[..], [News::Began { rate, usual }] if rate < 0.3 && usual > 0.6),
            "{news:?}"
        );
        assert!(c.slow());
        // It lasts: nothing more is said.
        assert!(run(&mut c, &mut t, 3000, 38, 0.25).is_empty());
        // Over: said once, with how long it was.
        let news = run(&mut c, &mut t, 1000, 38, 1.0);
        assert!(
            matches!(news[..], [News::Over { ms }] if (3000..4500).contains(&ms)),
            "{news:?}"
        );
        assert!(!c.slow());
        // And the next one is seen as well.
        assert_eq!(run(&mut c, &mut t, 1000, 38, 0.3).len(), 1);
    }

    /// Drives for `ms` at 25 runs a second, the speed going from `from` to `to` m/s evenly (the
    /// game's clock at `scale`, which slows what the vehicle does in real time).
    fn drive(e: &mut Evidence, now: &mut u64, ms: u64, from: f32, to: f32, sticks: bool) {
        let n = ms / 40;
        for i in 1..=n {
            *now += 40_000;
            let v = from + (to - from) * i as f32 / n as f32;
            e.sample(*now, Some([0.0, v, 0.0]), sticks);
        }
    }

    #[test]
    fn a_crash_while_driving_is_a_crash() {
        let (mut e, mut now) = (Evidence::NEW, 1_000_000);
        drive(&mut e, &mut now, 5000, 30.0, 30.0, false);
        // Into a wall: 30 to 4 m/s in two runs, then the clock is seen slow 0.6 s later.
        drive(&mut e, &mut now, 80, 30.0, 4.0, false);
        drive(&mut e, &mut now, 600, 4.0, 2.0, false);
        let k = e.judge(now);
        assert!(
            matches!(k, Kind::Crash { before, after, ms }
                if (before - 30.0).abs() < 0.1 && after < 5.0 && (500..800).contains(&ms)),
            "{k:?}"
        );
        assert!(k.is_crash());
        // Hit from the side at a standstill: a change of velocity, not of speed along the road.
        let (mut e, mut now) = (Evidence::NEW, 1_000_000);
        drive(&mut e, &mut now, 1000, 0.0, 0.0, false);
        now += 40_000;
        e.sample(now, Some([6.0, 0.0, 1.0]), false);
        assert!(e.judge(now + 500_000).is_crash());
        // Long after a crash, a slow clock is not that crash's.
        assert!(!e.judge(now + 5_000_000).is_crash());
    }

    #[test]
    fn the_players_own_slow_motion_is_not_a_crash() {
        // Driving steadily, both sticks pressed, the clock seen slow 0.6 s later.
        let (mut e, mut now) = (Evidence::NEW, 1_000_000);
        drive(&mut e, &mut now, 5000, 30.0, 30.0, false);
        drive(&mut e, &mut now, 120, 30.0, 30.0, true);
        drive(&mut e, &mut now, 600, 30.0, 30.0, false);
        let k = e.judge(now);
        assert!(
            matches!(k, Kind::Players { sticks_ms: Some(ms), speed }
                if (550..700).contains(&ms) && (speed - 30.0).abs() < 0.1),
            "{k:?}"
        );
        // The same with the sticks not seen (a pad the mod is not told of): steady driving is
        // no crash. In doubt, the VR view stays.
        let (mut e, mut now) = (Evidence::NEW, 1_000_000);
        drive(&mut e, &mut now, 6000, 30.0, 30.0, false);
        assert_eq!(
            e.judge(now),
            Kind::Players {
                sticks_ms: None,
                speed: 30.0
            }
        );
        // Under the hardest braking (12 m/s2), sticks seen or not.
        for sticks in [false, true] {
            let (mut e, mut now) = (Evidence::NEW, 1_000_000);
            drive(&mut e, &mut now, 2000, 40.0, 40.0, false);
            drive(&mut e, &mut now, 200, 40.0, 37.6, sticks);
            drive(&mut e, &mut now, 2000, 37.6, 13.6, false);
            assert!(!e.judge(now).is_crash());
        }
        // A hitch in the timer while braking (0.4 s between two runs) is not a jolt.
        let (mut e, mut now) = (Evidence::NEW, 1_000_000);
        drive(&mut e, &mut now, 1000, 40.0, 40.0, false);
        now += 400_000;
        e.sample(now, Some([0.0, 35.0, 0.0]), false);
        assert!(!e.judge(now + 100_000).is_crash());
        // Not seated for a run (the velocity not read): nothing is compared across the gap.
        e.sample(now + 40_000, None, false);
        e.sample(now + 80_000, Some([0.0, 0.0, 0.0]), false);
        assert!(!e.judge(now + 100_000).is_crash());
    }

    #[test]
    fn a_crash_during_the_players_slow_motion_stays_the_players() {
        // The sticks, then a crash a second later, the clock seen slow in between or after:
        // judged the player's whenever it is asked within the sticks' time.
        let (mut e, mut now) = (Evidence::NEW, 1_000_000);
        drive(&mut e, &mut now, 3000, 30.0, 30.0, false);
        drive(&mut e, &mut now, 120, 30.0, 30.0, true);
        drive(&mut e, &mut now, 600, 30.0, 30.0, false);
        assert!(!e.judge(now).is_crash());
        drive(&mut e, &mut now, 400, 30.0, 30.0, false);
        drive(&mut e, &mut now, 80, 30.0, 3.0, false);
        let k = e.judge(now);
        assert!(
            matches!(
                k,
                Kind::Players {
                    sticks_ms: Some(_),
                    ..
                }
            ),
            "{k:?}"
        );
        // (And lib.rs judges once, when the clock goes slow, and keeps that until it is over.)
    }

    #[test]
    fn the_sticks_after_a_crash_end_the_asking() {
        let mut c = Cancel::NEW;
        let t0 = 5_000_000;
        assert_eq!(c.step(t0, true, true, false), (true, Some(Say::Asks)));
        // The clock is back after 0.4 s; normal speed is still asked for (the 3 s).
        assert_eq!(
            c.step(t0 + 400_000, false, true, false),
            (true, Some(Say::Back { ms: 400 }))
        );
        assert_eq!(c.step(t0 + 800_000, false, true, false).0, true);
        // Bullet time 1 s after the crash: nothing is asked from that run on, with the clock
        // slow again (theirs) and for as long as it is.
        assert_eq!(c.step(t0 + 1_000_000, false, true, true), (false, None));
        for i in 1..50 {
            assert_eq!(
                c.step(t0 + 1_000_000 + i * 40_000, true, true, i < 5),
                (false, None)
            );
        }
        // Over: the next crash is asked about as the first was.
        assert_eq!(c.step(t0 + 4_000_000, false, true, false), (false, None));
        assert_eq!(
            c.step(t0 + 9_000_000, true, true, false),
            (true, Some(Say::Asks))
        );
        // Pressed in the crash's own slow motion: the same, and no "asks" for the rest of it.
        assert_eq!(c.step(t0 + 9_100_000, true, true, true), (false, None));
        assert_eq!(c.step(t0 + 9_200_000, true, true, false), (false, None));
        // With nothing going on the sticks do nothing here.
        let mut c = Cancel::NEW;
        assert_eq!(c.step(1, false, true, true), (false, None));
        assert_eq!(c.step(2, true, true, false), (true, Some(Say::Asks)));
    }

    #[test]
    fn normal_speed_is_asked_for_only_while_it_may_do_something() {
        let mut c = Cancel::NEW;
        // Nothing seen: nothing asked, however long.
        for t in 0..100u64 {
            assert_eq!(
                c.step(1_000_000 + t * 40_000, false, true, false),
                (false, None)
            );
        }
        // The clock goes slow: asked from that run on, and said once.
        let t0 = 10_000_000;
        assert_eq!(c.step(t0, true, true, false), (true, Some(Say::Asks)));
        assert_eq!(c.step(t0 + 40_000, true, true, false), (true, None));
        // It works: the clock is as usual 0.6 s later. Said once; asked on for a while (the
        // game may ask for its slow motion every frame), then no more.
        assert_eq!(
            c.step(t0 + 600_000, false, true, false),
            (true, Some(Say::Back { ms: 600 }))
        );
        assert_eq!(c.step(t0 + 2_000_000, false, true, false), (true, None));
        assert_eq!(
            c.step(t0 + 40_000 + HOLD_US, false, true, false),
            (false, None)
        );
        assert_eq!(c.step(t0 + 9_000_000, false, true, false), (false, None));
        // It does not work: still slow a second after asking. Said once, and given up while
        // this one lasts.
        let t1 = 30_000_000;
        assert_eq!(c.step(t1, true, true, false), (true, Some(Say::Asks)));
        assert_eq!(c.step(t1 + 500_000, true, true, false), (true, None));
        assert_eq!(
            c.step(t1 + JUDGE_US, true, true, false),
            (false, Some(Say::Still))
        );
        assert_eq!(c.step(t1 + 3_000_000, true, true, false), (false, None));
        // Over by itself; the next crash is tried again.
        assert_eq!(c.step(t1 + 4_000_000, false, true, false), (false, None));
        assert_eq!(
            c.step(t1 + 9_000_000, true, true, false),
            (true, Some(Say::Asks))
        );
        // The weapon wheel, the menu, out of the vehicle: not asked from that run on, and
        // nothing is left over.
        assert_eq!(c.step(t1 + 9_040_000, true, false, false), (false, None));
        assert_eq!(c.step(t1 + 9_080_000, false, true, false), (false, None));
    }

    #[test]
    fn slow_frames_are_not_a_slow_clock() {
        let (mut c, mut t) = (Clock::NEW, (1_000_000, 0.0));
        run(&mut c, &mut t, 4000, 38, 1.0);
        // Ten frames a second, a hitch of half a second, ninety frames a second: the game's
        // clock goes on as it does.
        assert!(run(&mut c, &mut t, 3000, 100, 1.0).is_empty());
        assert!(run(&mut c, &mut t, 1000, 500, 1.0).is_empty());
        assert!(run(&mut c, &mut t, 3000, 11, 1.0).is_empty());
        // A little slower (0.7) is not the shot either.
        assert!(run(&mut c, &mut t, 3000, 38, 0.7).is_empty());
        assert!(!c.slow());
    }

    #[test]
    fn a_pause_a_menu_or_the_wheel_are_not_it() {
        let (mut c, mut t) = (Clock::NEW, (1_000_000, 0.0));
        run(&mut c, &mut t, 4000, 38, 1.0);
        // The game paused: its timer stands still.
        assert!(run(&mut c, &mut t, 3000, 38, 0.0).is_empty());
        assert!(!c.slow());
        // The weapon wheel (slow motion of its own): the run does not count.
        for _ in 0..100 {
            t.0 += 38_000;
            t.1 += 5.0;
            assert_eq!(c.step(t.0, t.1 as u32, false), None);
        }
        // Back: measured anew, and no slow look is left over from before.
        assert!(run(&mut c, &mut t, 2000, 38, 1.0).is_empty());
        // Out of the vehicle while the shot is on: over at once.
        assert_eq!(run(&mut c, &mut t, 1000, 38, 0.25).len(), 1);
        t.0 += 38_000;
        assert!(matches!(
            c.step(t.0, t.1 as u32, false),
            Some(News::Over { .. })
        ));
        assert!(!c.slow());
        // A load in between (the timer jumps): not a rate.
        t.0 += 38_000;
        c.step(t.0, t.1 as u32, true);
        t.0 += 38_000;
        t.1 += 60_000.0;
        assert_eq!(c.step(t.0, t.1 as u32, true), None);
    }

    #[test]
    fn a_clock_that_stays_slow_is_the_usual_one() {
        let (mut c, mut t) = (Clock::NEW, (1_000_000, 0.0));
        run(&mut c, &mut t, 4000, 38, 1.0);
        assert_eq!(run(&mut c, &mut t, 1000, 38, 0.3).len(), 1);
        // Twenty seconds of it: given up, once, at the limit; the rate is learnt anew.
        let news = run(&mut c, &mut t, 20_000, 38, 0.3);
        assert!(
            matches!(news[..], [News::Over { ms }] if (15_000..15_100).contains(&ms)),
            "{news:?}"
        );
        assert!(run(&mut c, &mut t, 5000, 38, 0.3).is_empty());
        assert!(!c.slow());
        // The same with the game's timer standing still or jumping all the while (the limit
        // does not wait for a rate).
        let (mut c, mut t) = (Clock::NEW, (1_000_000, 0.0));
        run(&mut c, &mut t, 4000, 38, 1.0);
        assert_eq!(run(&mut c, &mut t, 1000, 38, 0.3).len(), 1);
        let news = run(&mut c, &mut t, 16_000, 38, 0.0);
        assert!(matches!(news[..], [News::Over { .. }]), "{news:?}");
        assert!(!c.slow());
    }

    #[test]
    fn nothing_is_decided_before_the_usual_rate_is_known() {
        let (mut c, mut t) = (Clock::NEW, (1_000_000, 0.0));
        // VR turned on in the middle of a slow motion: it is the usual rate for now.
        assert!(run(&mut c, &mut t, 3000, 38, 0.25).is_empty());
        assert!(!c.slow());
    }
}
