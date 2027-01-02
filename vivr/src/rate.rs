//! How fast the right stick turns the view on foot (`turn_rate`, degrees a second; 0 = the game's own).
//!
//! The game's own turn is made for a flat screen: with the stick at the end it was seen at 160 to 280
//! degrees a second (runs 43 and 46), where 45 to 120 is what most people bear in a headset. Here the
//! view turns by the stick alone, with this mod's own speed: [`Turn`] says by how much at each call,
//! and `steady_view` keeps every turn of the game's camera off the view meanwhile. So neither the
//! game's ramp, nor its look sensitivity, nor what its camera goes on turning after the stick is let
//! go of can be seen. That camera is turned after the view, unseen, by the stick's push the host gives
//! the game (`turn_rx`, as for a snap turn): the two stay as far apart as they were.
//!
//! The steps are even from picture to picture: the pictures in between (the host's `move_between`) go on
//! by the step before, and one that differs shows as a jerk. For that the speed changes over
//! [`RAMP_S`], and the time of a call is taken from the calls before it ([`Pace`]).
//!
//! No game calls here: lib.rs gives the numbers (tested below).

use alloc::string::String;

/// As it comes, and the most (degrees a second).
pub const DEFAULT: f32 = 60.0;
pub const MOST: f32 = 360.0;

/// The stick does nothing nearer the middle than this, and all from here on (0 to 1): a thumb seldom
/// gets to the very end.
pub const DEAD: f32 = 0.15;
const FULL: f32 = 0.92;
/// Pulled back with no more than this to a side for each unit, it looks back (lookback.rs).
const BACK: f32 = 0.45;
const ASKEW: f32 = 0.5;
/// From rest to the full speed, and from there to rest (s).
const RAMP_S: f32 = 0.1;
/// The game's camera has come round to the view (radians), or is left where it is after this long
/// (us): what is left stays between the two, which `steady_view` has anyway.
const THERE: f32 = 0.03;
const COME_MOST_US: u64 = 1_500_000;
/// What it turns in this long (us) after that is still of the last push.
const COAST_US: u64 = 300_000;
/// The controllers were in use until this long ago (us): with the Steam menu open in run 46 their stick
/// was not known for 50 s, and the view was turned all the same.
const KNOWN_US: u64 = 60_000_000;
/// Further behind than this (radians) it does not follow at all (a low sensitivity in the game).
const BEHIND_MOST: f32 = 1.5;
/// A line for the log no more often than this (us).
const TELL_US: u64 = 10_000_000;

/// How far the stick (x to the right, y ahead) asks for a turn, -1 (left) to 1.
fn asked([x, y]: [f32; 2]) -> f32 {
    if !(x.is_finite() && y.is_finite()) || y <= -BACK && x.abs() <= ASKEW * -y {
        return 0.0;
    }
    let t = ((x.abs() - DEAD) / (FULL - DEAD)).clamp(0.0, 1.0);
    // (Finer near the middle.)
    t * (0.5 + 0.5 * t) * x.signum()
}

/// The time of one call, even where the calls themselves come unevenly (25 to 42 ms in run 46): that
/// of those before, but for a picture that really took longer, or a second call in the same one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pace {
    last_us: u64,
    s: f32,
}

impl Pace {
    pub(crate) const NEW: Self = Self { last_us: 0, s: 0.0 };
    const FOLLOW: f32 = 0.1;
    const EVEN: [f32; 2] = [0.6, 1.5];
    const MOST_S: f32 = 0.1;

    pub(crate) fn call(&mut self, now_us: u64) -> f32 {
        let dt = now_us.saturating_sub(self.last_us) as f32 / 1_000_000.0;
        let first = self.last_us == 0;
        self.last_us = now_us;
        if first || dt > 1.0 {
            return 0.0;
        }
        if self.s > 0.0 && dt > Self::EVEN[0] * self.s && dt < Self::EVEN[1] * self.s {
            self.s += Self::FOLLOW * (dt - self.s);
            return self.s;
        }
        // (A new pace is taken slowly too: a few calls later it is within the bounds.)
        self.s = if self.s > 0.0 {
            self.s + Self::FOLLOW * (dt.min(Self::MOST_S) - self.s)
        } else {
            dt.min(Self::MOST_S)
        };
        dt.min(Self::MOST_S)
    }
}

/// Since the last line in the log.
#[derive(Clone, Copy, Debug)]
struct Seen {
    told_us: u64,
    turns: u32,
    view_s: f32,
    view: f32,
    camera: f32,
    behind: f32,
    came_us: u64,
    limited: u32,
}

impl Seen {
    const fn from(told_us: u64) -> Self {
        Self {
            told_us,
            turns: 0,
            view_s: 0.0,
            view: 0.0,
            camera: 0.0,
            behind: 0.0,
            came_us: 0,
            limited: 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Turn {
    pace: Pace,
    dt: f32,
    on: bool,
    /// The view's speed now (radians a second, left positive).
    speed: f32,
    /// How far the view has turned more than the game's camera (radians, left positive), what was left
    /// of the turns before with it, so that it does not add up.
    ahead: f32,
    /// Which way the camera still had to go when the stick was let go of, and when that was.
    rest: (f32, u64),
    /// When the last turn was over, the camera's with it.
    done_us: u64,
    /// When the controllers' stick was last known.
    known_us: u64,
    push: Option<i16>,
    limiting: bool,
    seen: Seen,
}

impl Turn {
    pub const NEW: Self = Self {
        pace: Pace::NEW,
        dt: 0.0,
        on: false,
        speed: 0.0,
        ahead: 0.0,
        rest: (0.0, 0),
        done_us: 0,
        known_us: 0,
        push: None,
        limiting: false,
        seen: Seen::from(0),
    };

    /// The right stick's push the game is given (XInput); `None`: the player's own.
    pub fn push(&self) -> Option<i16> {
        self.push
    }

    /// Once a call, before the others; `controllers`: their stick is known now.
    pub fn call(&mut self, now_us: u64, controllers: bool) {
        if controllers {
            self.known_us = now_us;
        }
        self.dt = self.pace.call(now_us);
    }

    /// The stick is not the view's now, or the game's own turn is wanted.
    pub fn off(&mut self) {
        self.on = false;
        self.speed = 0.0;
        self.ahead = 0.0;
        self.push = None;
    }

    /// One call: the right stick, the full speed `rate` (radians a second) and what the game's camera
    /// turned by since the call before. How far the view turns now (radians, left positive); `None`: the
    /// stick rests and that camera is where it is to be.
    pub fn step(&mut self, now_us: u64, stick: [f32; 2], rate: f32, camera: f32) -> Option<f32> {
        let want = -asked(stick) * rate;
        let camera = if camera.is_finite() { camera } else { 0.0 };
        if !self.on {
            if want == 0.0 {
                // (It goes on turning a little after the last push.)
                if now_us.saturating_sub(self.done_us) < COAST_US {
                    self.ahead -= camera;
                }
                return None;
            }
            self.on = true;
            self.speed = 0.0;
            self.seen.turns += 1;
        }
        let (dt, was) = (self.dt, self.speed);
        let most = rate / RAMP_S * dt;
        self.speed += (want - was).clamp(-most, most);
        let d = (was + self.speed) * 0.5 * dt;
        self.ahead += d - camera;
        if self.ahead.abs() > BEHIND_MOST {
            self.ahead = BEHIND_MOST.copysign(self.ahead);
        }
        let s = &mut self.seen;
        if dt > 0.0 {
            s.view_s += if self.speed != 0.0 { dt } else { 0.0 };
            s.view = s.view.max(self.speed.abs());
            s.camera = s.camera.max(camera.abs() / dt);
        }
        s.behind = s.behind.max(self.ahead.abs());
        let turning = self.speed != 0.0 || want != 0.0;
        if turning {
            self.rest = (self.ahead, now_us);
        }
        let way = if turning { self.speed } else { self.rest.0 };
        // (Never back against the turn: a camera that got ahead is waited for, or left there.)
        let to_go = self.ahead * way > 0.0;
        self.push = Some(if to_go {
            crate::car::align_push(self.ahead)
        } else {
            0
        });
        let since = now_us.saturating_sub(self.rest.1);
        if !turning && (!to_go || self.ahead.abs() < THERE || since > COME_MOST_US) {
            self.on = false;
            self.push = None;
            self.done_us = now_us;
            if since > COME_MOST_US {
                self.ahead = 0.0;
            }
            self.seen.came_us = since;
        }
        Some(d)
    }

    /// A turn of the game's camera by `d` since the call before that no stick known here asked for (a
    /// mouse, a pad this mod does not see): what of it the view goes with. All of it, if the controllers
    /// have not been in use for [`KNOWN_US`]: who plays with that input alone aims by that camera, and the
    /// view must not stay behind it.
    pub fn limit(&mut self, now_us: u64, d: f32, rate: f32) -> f32 {
        let most = rate * self.dt;
        let known = self.known_us != 0 && now_us.saturating_sub(self.known_us) < KNOWN_US;
        self.limiting = known && self.dt > 0.0 && d.is_finite() && d.abs() > most;
        if !self.limiting {
            return d;
        }
        self.seen.limited += 1;
        self.seen.camera = self.seen.camera.max(d.abs() / self.dt.max(0.001));
        most.copysign(d)
    }

    /// What there is to tell, once nothing turns.
    pub fn told(&mut self, now_us: u64, rate: f32) -> Option<String> {
        let s = self.seen;
        if self.on
            || core::mem::take(&mut self.limiting)
            || s.turns + s.limited == 0
            || s.told_us != 0 && now_us.saturating_sub(s.told_us) < TELL_US
        {
            return None;
        }
        self.seen = Seen::from(now_us.max(1));
        Some(alloc::format!(
            "vr turn: {} turns with the stick, {:.1} s: the view at most {:.0} deg a second (turn_rate {:.0}), the game's camera at most {:.0}, up to {:.0} deg from it, come round {} ms after the last; {} pictures of a turn from another input held to that speed",
            s.turns,
            s.view_s,
            s.view.to_degrees(),
            rate.to_degrees(),
            s.camera.to_degrees(),
            s.behind.to_degrees(),
            s.came_us / 1000,
            s.limited
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The game's camera: full push `full` (degrees a second), reached over `ramp` seconds, and what it
    /// is given is seen `late` calls later.
    struct Game {
        full: f32,
        ramp: f32,
        speed: f32,
        given: Vec<i16>,
        late: usize,
    }

    impl Game {
        fn new(full: f32, ramp: f32, late: usize) -> Game {
            Game {
                full,
                ramp,
                speed: 0.0,
                given: vec![0; late],
                late,
            }
        }

        fn call(&mut self, rx: i16, dt: f32) -> f32 {
            self.given.push(rx);
            let rx = f32::from(self.given[self.given.len() - 1 - self.late]) / 32767.0;
            // (Its own dead zone and curve.)
            let to = if rx.abs() < 0.24 { 0.0 } else { -rx * rx.abs() };
            let want = to * self.full.to_radians();
            let most = self.full.to_radians() / self.ramp * dt;
            self.speed += (want - self.speed).clamp(-most, most);
            self.speed * dt
        }
    }

    struct Ran {
        /// What the view turned by at each call (degrees), and how far the camera was from it.
        view: Vec<f32>,
        apart: Vec<f32>,
        pushed: Vec<Option<i16>>,
    }

    /// The stick `sticks` at 32 pictures a second, whose calls come unevenly.
    fn run(game: &mut Game, rate: f32, sticks: &[f32]) -> Ran {
        let mut t = Turn::NEW;
        let (mut now, mut push, mut apart) = (1_000_000u64, None, 0.0);
        let mut r = Ran {
            view: vec![],
            apart: vec![],
            pushed: vec![],
        };
        for n in 0..20 {
            t.call(now, true);
            now += if n % 2 == 0 { 27_000 } else { 35_500 };
        }
        for (n, x) in sticks.iter().enumerate() {
            t.call(now, true);
            now += [27_000, 35_500, 31_000, 29_500, 33_000][n % 5];
            let own = (x * 32767.0) as i16;
            let camera = game.call(push.unwrap_or(own), 0.03125);
            let d = t.step(now, [*x, 0.0], rate.to_radians(), camera);
            push = t.push();
            // (`steady_view`, lib.rs: nothing of the camera's own on the view.)
            r.view.push(d.unwrap_or(0.0).to_degrees());
            apart += d.unwrap_or(0.0) - camera;
            r.apart.push(apart.to_degrees());
            r.pushed.push(push);
        }
        r
    }

    fn held(calls: usize, x: f32) -> Vec<f32> {
        let mut s = vec![x; calls];
        s.extend(vec![0.0; 64]);
        s
    }

    #[test]
    fn the_speed_is_the_one_asked_for_whatever_the_game_does() {
        for rate in [60.0, 100.0, 150.0] {
            for (full, ramp, late) in [(170.0, 0.1, 1), (280.0, 0.3, 2), (420.0, 0.05, 2)] {
                let r = run(&mut Game::new(full, ramp, late), rate, &held(64, 1.0));
                let even = rate * 0.03125;
                // Full within 0.1 s, and then the same step at each picture.
                for d in &r.view[5..64] {
                    assert!((-d - even).abs() < 0.04 * even, "{rate} {full}: {d}");
                }
                // Let go: at rest within 0.1 s, and it never goes back.
                let after: f32 = r.view[64..].iter().sum();
                assert!(-after > 0.0 && -after < rate * 0.07, "{rate}: {after}");
                assert!(r.view[64..].iter().all(|d| *d <= 0.0));
                assert!(r.view[69..].iter().all(|d| *d == 0.0));
                // The camera came round, and the stick is the player's again.
                let left = r.apart.last().unwrap().abs();
                assert!(left < 15.0, "{rate} {full} {ramp} {late}: {left} deg");
                assert_eq!(*r.pushed.last().unwrap(), None);
                assert!(r.apart.iter().all(|a| a.abs() < 45.0));
            }
        }
    }

    #[test]
    fn a_game_slower_than_the_view_is_left_behind_and_let_go() {
        let r = run(&mut Game::new(40.0, 0.1, 2), 150.0, &held(64, 1.0));
        assert!((-r.view[30] - 150.0 * 0.03125).abs() < 0.2);
        assert_eq!(*r.pushed.last().unwrap(), None);
    }

    #[test]
    fn what_is_left_of_a_turn_does_not_add_up() {
        let mut sticks = vec![];
        for _ in 0..20 {
            sticks.extend(vec![-1.0; 16]);
            sticks.extend(vec![0.0; 32]);
        }
        let r = run(&mut Game::new(280.0, 0.2, 2), 100.0, &sticks);
        assert!(r.apart.last().unwrap().abs() < 20.0, "{:?}", r.apart.last());
        assert!(r.view.iter().all(|d| *d >= 0.0));
    }

    #[test]
    fn the_stick_says_how_fast() {
        assert_eq!(asked([0.14, 0.0]), 0.0);
        assert_eq!(asked([-1.0, 0.2]), -1.0);
        assert_eq!(asked([0.93, 0.0]), 1.0);
        let steps = [0.2, 0.4, 0.6, 0.8, 0.92].map(|x| asked([x, 0.0]));
        assert!(steps.windows(2).all(|w| w[0] < w[1]), "{steps:?}");
        assert!(asked([0.535, 0.0]) < 0.45);
        // Pulled back is no turn; to a side and a little back is one.
        assert_eq!(asked([0.3, -0.9]), 0.0);
        assert!(asked([0.8, -0.5]) > 0.5);
        assert_eq!(asked([f32::NAN, 0.0]), 0.0);
        // At rest the stick is not taken from the player (nor from a real pad beside the controllers).
        let mut t = Turn::NEW;
        t.call(1_000_000, true);
        assert_eq!(t.step(1_000_000, [0.1, 0.0], 1.7, 0.01), None);
        assert_eq!(t.push(), None);
    }

    #[test]
    fn a_turn_from_elsewhere_is_held_to_the_same_speed() {
        // Run 46, 2043 s: 6.6 to 9.5 degrees in pictures of 32 to 34 ms, with no stick known here.
        let (rate, mut t) = (100f32.to_radians(), Turn::NEW);
        let mut now = 20_000_000;
        for _ in 0..30 {
            t.call(now, false);
            now += 32_000;
        }
        // (Never in this run: a player with a pad or a mouse alone.)
        assert_eq!(t.limit(now, 0.15, rate), 0.15);
        t.known_us = now - 7_000_000;
        for d in [6.6f32, 7.3, 8.4, 9.2, 9.5] {
            t.call(now, false);
            now += 33_000;
            let got = t.limit(now, d.to_radians(), rate).to_degrees();
            assert!((3.1..3.4).contains(&got), "{got}");
            assert_eq!(t.told(now, rate), None);
        }
        // A slower one goes through as it is, and then the log is told.
        t.call(now, false);
        assert_eq!(t.limit(now, -0.02, rate), -0.02);
        let line = t.told(now, rate).unwrap();
        assert!(line.contains("5 pictures of a turn from another"), "{line}");
        assert!(t.told(now, rate).is_none());
    }

    #[test]
    fn a_long_picture_counts_whole_and_a_second_call_hardly() {
        let mut p = Pace::NEW;
        let mut now = 1_000_000;
        for _ in 0..40 {
            p.call(now);
            now += 31_000;
        }
        now += 49_000;
        assert!((p.call(now) - 0.080).abs() < 1e-4);
        assert!(p.call(now + 200) < 0.001);
        assert!((p.call(now + 31_200) - 0.031).abs() < 0.006);
        // After a menu: nothing at once.
        assert_eq!(p.call(now + 5_000_000), 0.0);
    }
}
