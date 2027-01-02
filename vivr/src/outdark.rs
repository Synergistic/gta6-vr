//! (`veh_out_dark`) Out of a vehicle that lies on its side or its roof, or thrown out of one: the picture goes
//! black, and comes back at the eyes of the character once it stands.
//!
//! In run 65 (2010 to 2017 s) a truck was tipped over and climbed out of: the view hung at the head of a
//! character that crawled, climbed and jumped down, by up to 21 cm in one picture. Nobody can be shown that
//! calmly, and a view from behind is no way out of it: the game's camera is inside the wreck or against the
//! ground there, and it would be two more cuts. So nothing of it is shown. Usual ways out (a car on its
//! wheels, by the door) have their own calm movement (doorway.rs) and never come here.
//!
//! The mod only says "dark" (viewport.rs, VRG1 offset 56); the host makes it, black in 0.2 s and back in 0.3,
//! and gives the light back by itself when the mod's calls stop or after 7 s (its blink.rs). It is never dark
//! for longer than [`SIDE_MOST_US`] here, and a trigger ends it: the player is in a fight.

use viper_rt::math::Vec3;

/// On its side: the vehicle's up (its z) is no higher than this (60 degrees over).
pub const TIPPED_Z: f32 = 0.5;
/// A vehicle that lies there and goes no faster than this (m/s) is got out of; at this speed or faster
/// the character is thrown out, or jumps.
const LIES_MPS: f32 = 3.0;
/// After the button the character has this long (us) to go this far (m) from where it sat.
const BEGINS_US: u64 = 1_500_000;
const GOES_M: f32 = 0.10;
/// Out on foot for no longer than this (us), a fall is still the vehicle's.
const FALLS_US: u64 = 1_000_000;
/// The longest it is dark (us): climbing out, and thrown out.
pub const SIDE_MOST_US: u64 = 4_500_000;
pub const THROWN_MOST_US: u64 = 3_000_000;
/// It leaps: climbed up by the first at least (m, in the world), then down from there by the second. The player (run
/// 66, a truck on its side, 5 s of black): "maybe it can un-black as you're leaping from the door to the ground?".
const CLIMBS_M: f32 = 0.30;
const LEAPS_M: f32 = 0.20;
/// Dark for this long (us) at least, or the light would come back before it was gone.
const LEAST_US: u64 = 350_000;
/// The character stands once it was up and slower than this (m/s) for this long (us).
const STANDS_MPS: f32 = 0.6;
const STANDS_US: u64 = 250_000;
/// Up and this fast (m/s) with the stick pushed, it walks.
const WALKS_MPS: f32 = 0.5;
/// Calls further apart than this (us) are not one going out.
const GAP_US: u64 = 500_000;

/// One call, as the hook sees it.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    /// The setting is on, the host can do it, and the view is the character's own eyes.
    pub set: bool,
    /// In a vehicle (the game's word), no aircraft; and where its up points (1: upright).
    pub inside: bool,
    pub up: f32,
    /// How fast the vehicle goes, or on foot the character (m/s).
    pub speed: f32,
    /// The button for getting out is down; the game has the character change its seat.
    pub pressed: bool,
    pub leaves: bool,
    /// The character's place in the vehicle's axes (m).
    pub root: Vec3,
    /// How high its place is in the world (m).
    pub height: f32,
    /// On foot: it has fallen; it is up (the head over it, its own up upright).
    pub fallen: bool,
    pub stands: bool,
    /// Swimming or under a parachute: the player needs to see.
    pub free: bool,
    /// The stick is pushed; a trigger is down (on foot, and pulled there: in the vehicle it is the gas).
    pub stick: bool,
    pub shoots: bool,
}

impl Seen {
    pub const NONE: Seen = Seen {
        set: false,
        inside: false,
        up: 1.0,
        speed: 0.0,
        pressed: false,
        leaves: false,
        root: Vec3::new(0.0, 0.0, 0.0),
        height: f32::NAN,
        fallen: false,
        stands: false,
        free: false,
        stick: false,
        shoots: false,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Out of a vehicle that lies on its side or its roof.
    Side,
    /// Out of one that drives.
    Fast,
    /// On the ground, a moment after getting out.
    Falls,
}

impl Why {
    pub fn word(self) -> &'static str {
        match self {
            Why::Side => "out of a vehicle on its side or its roof",
            Why::Fast => "out of a vehicle that drives",
            Why::Falls => "the character fell getting out",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Leaps,
    Stands,
    Walks,
    Stayed,
    Shoots,
    Free,
    Long,
    Other,
}

impl End {
    pub fn word(self) -> &'static str {
        match self {
            End::Leaps => "the character leaps down",
            End::Stands => "the character stands",
            End::Walks => "the player walks off",
            End::Stayed => "the character stays in the vehicle",
            End::Shoots => "a trigger was pulled",
            End::Free => "water or a parachute",
            End::Long => "it took too long: the light comes back anyway",
            End::Other => "another view, a menu or another vehicle",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Dark {
    /// Dark since (us; 0: it is not), and for what.
    since: u64,
    why: Why,
    /// The last press of the button in a vehicle (us), and where the character was then.
    press: u64,
    from: Vec3,
    gone: bool,
    was_pressed: bool,
    /// The last call: when, in a vehicle or not, how its up pointed and how fast it went.
    last: u64,
    was_inside: bool,
    was_up: f32,
    was_speed: f32,
    /// On foot, the triggers were seen let go: one that is down now was pulled there.
    let_go: bool,
    /// While dark: the lowest place before the highest one, and the highest (m in the world).
    low: f32,
    high: f32,
    /// Out since (us; 0: not just now), and up and slow since.
    out: u64,
    still: u64,
    /// The light came back at the leap, or after the longest time, while the game still had the character in the
    /// vehicle: it does not go again for this one getting out.
    lit: bool,
    /// Ended, and in the same vehicle still: only a new press begins it again.
    spent: bool,
    done: Option<(End, u64)>,
}

impl Dark {
    pub const NEW: Dark = Dark {
        since: 0,
        why: Why::Side,
        press: 0,
        from: Vec3::new(0.0, 0.0, 0.0),
        gone: false,
        was_pressed: false,
        last: 0,
        was_inside: false,
        was_up: 1.0,
        was_speed: 0.0,
        let_go: false,
        low: f32::NAN,
        high: f32::NAN,
        out: 0,
        still: 0,
        lit: false,
        spent: false,
        done: None,
    };

    pub fn on(&self) -> bool {
        self.since != 0
    }

    /// The light is back while the character is still on its way out: its head is no place for the eyes.
    pub fn lit(&self) -> bool {
        self.lit
    }

    pub fn why(&self) -> Why {
        self.why
    }

    /// One that ended, once: how, and how long it was dark (us).
    pub fn take(&mut self) -> Option<(End, u64)> {
        self.done.take()
    }

    fn begin(&mut self, why: Why, now_us: u64) {
        (self.since, self.why, self.still) = (now_us.max(1), why, 0);
        (self.low, self.high) = (f32::NAN, f32::NAN);
    }

    fn end(&mut self, end: End, now_us: u64) {
        self.done = Some((end, now_us.saturating_sub(self.since)));
        self.lit = self.was_inside && matches!(end, End::Leaps | End::Long);
        (self.since, self.press, self.out, self.spent) = (0, 0, 0, true);
    }

    /// How far it climbed while it was dark, and how far it has come down from there (m).
    pub fn climb(&self, height: f32) -> (f32, f32) {
        (self.high - self.low, self.high - height)
    }

    /// One more height: whether the character is on its way down from where it climbed to.
    fn leaps(&mut self, height: f32) -> bool {
        if !height.is_finite() {
            return false;
        }
        if self.high.is_nan() || height > self.high {
            self.high = height;
        }
        // (Only what was lowest before the climb: the ground it lands on is lower still.)
        if self.low.is_nan() || height < self.low && self.high - self.low < CLIMBS_M {
            (self.low, self.high) = (height, height);
        }
        let (up, down) = self.climb(height);
        up >= CLIMBS_M && down >= LEAPS_M
    }

    pub fn step(&mut self, s: Seen, now_us: u64) {
        let gap = self.last != 0 && now_us.saturating_sub(self.last) > GAP_US;
        if !s.set || gap {
            if self.on() {
                self.end(End::Other, now_us);
            }
            let done = self.done.take();
            *self = Dark {
                // (Down since before, it is no press of this ride.)
                was_pressed: true,
                last: if s.set { now_us.max(1) } else { 0 },
                was_inside: s.inside && s.set,
                was_up: s.up,
                was_speed: s.speed,
                done,
                ..Dark::NEW
            };
            return;
        }
        self.last = now_us.max(1);
        let since = |t: u64| now_us.saturating_sub(t);
        let edge = s.pressed && !self.was_pressed;
        self.was_pressed = s.pressed;
        let left = self.was_inside && !s.inside;
        let (up, speed) = (self.was_up, self.was_speed);
        if s.inside {
            // (Not a number is no vehicle on its side, and none that stands still.)
            (self.was_up, self.was_speed) = (s.up, s.speed);
            if !self.was_inside {
                // Got in: the press was for that.
                (self.press, self.spent, self.out, self.lit) = (0, false, 0, false);
                self.was_pressed = true;
                if self.on() {
                    self.end(End::Other, now_us);
                }
            }
        }
        self.was_inside = s.inside;
        self.let_go = !s.inside && (self.let_go || !s.shoots);
        let shoots = s.shoots && self.let_go;
        if edge && s.inside {
            (self.press, self.from, self.gone, self.spent) = (now_us.max(1), s.root, false, false);
            self.lit = false;
        }
        if left {
            self.out = now_us.max(1);
            self.spent = false;
        }
        if !self.on() {
            if self.lit {
                self.lit = s.inside || since(self.out) < FALLS_US;
                return;
            }
            if s.free || shoots {
                return;
            }
            let side = s.inside && s.up <= TIPPED_Z && s.speed < LIES_MPS && !self.spent;
            if side && (edge || s.leaves) {
                self.begin(Why::Side, now_us);
                if !edge {
                    (self.press, self.from) = (now_us.max(1), s.root);
                }
                self.gone = s.leaves;
            } else if left && up <= TIPPED_Z {
                self.begin(Why::Side, now_us);
            } else if left && speed >= LIES_MPS {
                self.begin(Why::Fast, now_us);
            } else if self.out != 0 && !self.spent && s.fallen && since(self.out) < FALLS_US {
                self.begin(Why::Falls, now_us);
            }
            return;
        }
        let dark = since(self.since);
        let most = if self.why == Why::Side {
            SIDE_MOST_US
        } else {
            THROWN_MOST_US
        };
        if s.free {
            return self.end(End::Free, now_us);
        }
        if shoots {
            return self.end(End::Shoots, now_us);
        }
        if dark >= most {
            return self.end(End::Long, now_us);
        }
        // (Looked at whatever it is, for the log; a leap is only one from a climb.)
        let leaps = self.leaps(s.height);
        if self.why == Why::Side && leaps && dark >= LEAST_US {
            return self.end(End::Leaps, now_us);
        }
        if s.inside {
            self.gone |= s.leaves || (s.root - self.from).length() > GOES_M;
            if !self.gone && since(self.press) >= BEGINS_US {
                self.end(End::Stayed, now_us);
            }
            return;
        }
        if !s.stands {
            self.still = 0;
            return;
        }
        if dark < LEAST_US {
            return;
        }
        if s.stick && s.speed > WALKS_MPS {
            return self.end(End::Walks, now_us);
        }
        if s.speed.is_nan() || s.speed >= STANDS_MPS {
            self.still = 0;
        } else if self.still == 0 {
            self.still = now_us.max(1);
        } else if since(self.still) >= STANDS_US {
            self.end(End::Stands, now_us);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: u64 = 33_000;

    /// `ms` of calls, `seen` at each ms: for how long of it the picture was dark (ms).
    fn run(d: &mut Dark, now: &mut u64, ms: u64, seen: impl Fn(u64) -> Seen) -> u64 {
        let mut dark = 0;
        for k in 0..ms * 1000 / DT {
            *now += DT;
            d.step(seen(k * DT / 1000), *now);
            dark += u64::from(d.on()) * DT / 1000;
        }
        dark
    }

    /// In a vehicle with its up at `up`; on foot, upright and still.
    fn sits(up: f32) -> Seen {
        Seen {
            set: true,
            inside: true,
            up,
            ..Seen::NONE
        }
    }
    const FOOT: Seen = Seen {
        set: true,
        stands: true,
        ..Seen::NONE
    };

    #[test]
    fn a_truck_on_its_side_is_climbed_out_of_in_the_dark() {
        let (mut d, mut now) = (Dark::NEW, 1_000_000);
        // Rolled over, and nothing asked: the player looks about.
        assert_eq!(run(&mut d, &mut now, 2000, |_| sits(0.1)), 0);
        // The button; out after 2.2 s, and up 0.9 s later.
        let climbs = |ms: u64| {
            if ms < 2200 {
                Seen {
                    pressed: ms < 150,
                    root: Vec3::new(0.0, 0.0, (ms as f32 - 400.0).max(0.0) * 0.0005),
                    ..sits(0.1)
                }
            } else {
                Seen {
                    stands: ms > 3100,
                    speed: if ms < 3100 { 1.5 } else { 0.1 },
                    ..FOOT
                }
            }
        };
        let dark = run(&mut d, &mut now, 8000, climbs);
        assert!((3250..3550).contains(&dark), "{dark}");
        assert_eq!(d.why(), Why::Side);
        assert_eq!(d.take().unwrap().0, End::Stands);
        assert!(d.take().is_none());
    }

    #[test]
    fn the_light_comes_back_at_the_leap_from_the_door() {
        let (mut d, mut now) = (Dark::NEW, 1_000_000);
        run(&mut d, &mut now, 500, |_| sits(0.1));
        // It sinks a little in its seat, climbs 1.4 m in 3 s, sits on the door, and leaps at 4 s.
        let climbs = |ms: u64| {
            let t = ms as f32 / 1000.0;
            let height = if t < 1.0 {
                20.0 - 0.2 * t
            } else if t < 3.0 {
                19.8 + 0.7 * (t - 1.0)
            } else if t < 4.0 {
                21.2
            } else {
                (21.2 - 4.9 * (t - 4.0) * (t - 4.0)).max(19.0)
            };
            let seen = Seen {
                pressed: ms < 150,
                root: Vec3::new(0.0, 0.0, height - 20.0),
                height,
                ..sits(0.1)
            };
            if ms < 4600 {
                seen
            } else {
                Seen { height, ..FOOT }
            }
        };
        let dark = run(&mut d, &mut now, 8000, climbs);
        assert!((4150..4350).contains(&dark), "{dark}");
        assert_eq!(d.take().unwrap().0, End::Leaps);
    }

    #[test]
    fn a_climb_that_takes_too_long_is_dark_once() {
        let (mut d, mut now) = (Dark::NEW, 1_000_000);
        run(&mut d, &mut now, 500, |_| sits(0.1));
        // Never up by much, out after 9 s, and it falls there.
        let slow = |ms: u64| {
            if ms < 9000 {
                Seen {
                    pressed: ms < 150,
                    leaves: true,
                    ..sits(0.1)
                }
            } else {
                Seen {
                    fallen: ms < 9600,
                    stands: ms >= 9600,
                    ..FOOT
                }
            }
        };
        let dark = run(&mut d, &mut now, 8900, slow);
        assert!((4400..4600).contains(&dark), "{dark}");
        assert!(d.lit() && d.take().unwrap().0 == End::Long);
        let late = run(&mut d, &mut now, 3000, |ms| slow(ms + 8900));
        assert_eq!(late, 0);
        assert!(!d.lit());
        // The next one is dark again.
        run(&mut d, &mut now, 500, |_| sits(0.1));
        assert!(run(&mut d, &mut now, 1000, slow) > 900);
    }

    #[test]
    fn a_crawl_out_of_a_window_is_no_leap() {
        let (mut d, mut now) = (Dark::NEW, 1_000_000);
        run(&mut d, &mut now, 500, |_| sits(-1.0));
        // On its roof: a little up and down, never a climb.
        let crawls = |ms: u64| Seen {
            pressed: ms < 150,
            root: Vec3::new(ms as f32 * 0.0005, 0.0, 0.0),
            height: 20.0 + 0.1 * libm::sinf(ms as f32 * 0.004) - ms as f32 * 0.0002,
            ..sits(-1.0)
        };
        let dark = run(&mut d, &mut now, 3000, crawls);
        assert!(dark > 2900 && d.on(), "{dark}");
    }

    #[test]
    fn a_button_that_does_nothing_gives_the_light_back() {
        let (mut d, mut now) = (Dark::NEW, 1_000_000);
        run(&mut d, &mut now, 500, |_| sits(0.1));
        let held = |_| Seen {
            pressed: true,
            ..sits(0.1)
        };
        let dark = run(&mut d, &mut now, 6000, held);
        assert!((1400..1600).contains(&dark), "{dark}");
        assert_eq!(d.take().unwrap().0, End::Stayed);
    }

    #[test]
    fn it_is_never_dark_for_long() {
        // Somebody who never gets up, after a climb and after a jump at speed; and the light stays then.
        for (up, speed, most) in [(0.1, 0.0, SIDE_MOST_US), (1.0, 12.0, THROWN_MOST_US)] {
            let (mut d, mut now) = (Dark::NEW, 1_000_000);
            run(&mut d, &mut now, 500, |_| Seen { speed, ..sits(up) });
            let lies = |_| Seen {
                fallen: true,
                stands: false,
                speed: 1.0,
                ..FOOT
            };
            let dark = run(&mut d, &mut now, 20_000, lies);
            assert!(
                dark <= most / 1000 + 33 && dark + 99 > most / 1000,
                "{dark}"
            );
            assert_eq!(d.take().unwrap().0, End::Long);
        }
        // A fight, water, another view, or no calls: at once.
        for n in 0..4 {
            let (mut d, mut now) = (Dark::NEW, 1_000_000);
            let drives = |_| Seen {
                speed: 12.0,
                ..sits(1.0)
            };
            run(&mut d, &mut now, 500, drives);
            let falls = Seen {
                fallen: true,
                stands: false,
                ..FOOT
            };
            // (The gas still held as the character is thrown out is no shot.)
            let gas = |ms: u64| Seen {
                shoots: ms < 200,
                ..falls
            };
            run(&mut d, &mut now, 500, gas);
            assert!(d.on());
            assert_eq!(d.why(), Why::Fast);
            let (shoots, free, set) = (n == 0, n == 1, n != 2);
            now += if n == 3 { 2_000_000 } else { 0 };
            let s = Seen {
                shoots,
                free,
                set,
                ..falls
            };
            assert_eq!(run(&mut d, &mut now, 3000, |_| s), 0, "{n}");
        }
    }

    #[test]
    fn a_usual_way_out_is_not_dark() {
        let (mut d, mut now) = (Dark::NEW, 1_000_000);
        let out = |ms: u64| {
            if ms < 1500 {
                Seen {
                    pressed: (300..450).contains(&ms),
                    leaves: ms > 1400,
                    speed: 0.4,
                    ..sits(0.97)
                }
            } else {
                Seen {
                    speed: 1.0,
                    stick: true,
                    ..FOOT
                }
            }
        };
        assert_eq!(run(&mut d, &mut now, 6000, out), 0);
        // Nor out of an aircraft, which is no business of this, nor a fall on foot later, or the first calls of all.
        let falls = |_| Seen {
            fallen: true,
            stands: false,
            ..FOOT
        };
        assert_eq!(run(&mut d, &mut now, 2000, falls), 0);
        assert_eq!(run(&mut Dark::NEW, &mut now, 2000, falls), 0);
        let (mut d, mut now) = (Dark::NEW, 1_000_000);
        let flies = |_| Seen {
            set: false,
            speed: 40.0,
            ..sits(0.2)
        };
        run(&mut d, &mut now, 500, flies);
        assert_eq!(run(&mut d, &mut now, 2000, falls), 0);
        // But one that fell as it came out is.
        let (mut d, mut now) = (Dark::NEW, 1_000_000);
        run(&mut d, &mut now, 500, |_| sits(1.0));
        let up_soon = |ms: u64| Seen {
            fallen: (300..1200).contains(&ms),
            stands: ms >= 1200,
            ..FOOT
        };
        let dark = run(&mut d, &mut now, 5000, up_soon);
        assert!((1000..1300).contains(&dark), "{dark}");
        assert_eq!(d.why(), Why::Falls);
        // The player who runs off as soon as the character is up has the light then.
        let (mut d, mut now) = (Dark::NEW, 1_000_000);
        run(&mut d, &mut now, 500, |_| sits(-0.9));
        let runs = |ms: u64| Seen {
            stands: ms > 800,
            stick: true,
            speed: 2.0,
            ..FOOT
        };
        let dark = run(&mut d, &mut now, 5000, runs);
        assert!((750..900).contains(&dark), "{dark}");
        assert_eq!(d.take().unwrap().0, End::Walks);
    }
}
