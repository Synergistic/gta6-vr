//! (`veh_calm_view`) One place for the eyes, fixed in the car, while the character does not sit in it as a
//! driver does.
//!
//! Run 66: a car whose security locks the player in and drives off. The character struggles there, and the game
//! moves its own place (the one that the camera is attached to, and that every seat is counted from) about
//! 34 cm up in the car and back again while its body stays: its pelvis reads 20 to 28 cm under that place, and
//! 5 cm over it once it sits. The eyes were 0.58 m over the place as ever: at the roof. Then the head, low
//! against the raised place, was taken for a new stance twice, the steering wheel was measured from there, and
//! each time the place went up or down the view went with it.
//!
//! So: a pelvis that low, with the engine running, is the sign ([`LOW_M`]; seated it read -0.12 to 0.12 in all
//! reports of the runs so far but four: twice this car, once a hotwire with the engine off, and one
//! report of run 45 not looked into). From then on the eyes are at one place in the car's own axes, the
//! camera is attached to the car, and nothing is learnt. The place: where the eyes were before in this ride; else
//! the model's known seat; else one reckoned from the car's box and the character's pelvis. It is never
//! nearer the roof than [`ROOF_M`].
//!
//! Over: the character sits upright again. At once if the eyes had been at rest in this seat before and the car
//! was not seen to drive by itself; else only after the player has driven for a while. That a pedal is pressed
//! proves nothing (this car rejects it): [`Driver`] looks at whether the car does what the stick says.

use alloc::format;
use alloc::string::String;

use viper_rt::math::Vec3;

use crate::{car, snap};

/// The pelvis this far (m) from the character's own place, up: lower is the sign, higher is seated.
pub const LOW_M: f32 = -0.16;
const SEATED_M: f32 = -0.10;
/// The sign without a place from before counts after this long (us): one bad read is none.
const LOW_US: u64 = 150_000;
/// After a hotwire the character rises from the wires, its pelvis as low: the engine has run this long (us).
const RISEN_US: u64 = 3_000_000;
/// Nobody hotwires a car as fast as this (us after getting in): one that moves by then ran already.
const SOON_US: u64 = 3_000_000;
const MOVES_MPS: f32 = 1.5;
/// On the way in the seat is wrong if it would have the eyes this near (m) the top of the car's box. (The seats
/// seen: 28 to 60 cm under it.)
const WRONG_M: f32 = 0.20;
/// The eyes never go nearer the top of the box than this (m).
pub const ROOF_M: f32 = 0.12;
/// Under the top of the box: a car's eyes (0.28 to 0.38 in the cars seen), and the lowest (a pickup truck).
const UNDER_M: f32 = 0.33;
const UNDER_MOST_M: f32 = 0.62;
/// The eyes over the pelvis, the character upright (m), and behind its own place.
const OVER_PELVIS_M: f32 = 0.56;
const BEHIND_M: f32 = 0.14;
/// How far the raised place is from the usual one (ahead and up, m).
const RAISED_M: [f32; 2] = [0.05, 0.34];

/// To the place: this time constant (s), and no faster (m/s).
const GO_TAU_S: f32 = 0.4;
const GO_MPS: f32 = 0.25;
/// Back to the seat: no faster than this (m/s), no sooner than this (s).
const BACK_MPS: f32 = 0.06;
const BACK_S: f32 = 1.0;

/// Upright for so long (us): where the eyes had been in this ride; else, with the player driving for
/// [`OWN_S`]; or nothing odd seen of the car in [`PLAIN_S`] of driving.
const UP_US: u64 = 1_500_000;
const UP_LONG_US: u64 = 6_000_000;
const OWN_S: f32 = 5.0;
const PLAIN_S: f32 = 15.0;
/// The eyes' usual place is noted so often (us): the one taken is at least as old.
const NOTE_US: u64 = 500_000;
/// The head, smoothed for the seat it is to be (s).
const HEAD_TAU_S: f32 = 1.0;
/// Calls further apart than this (us): the game stood still (its menu).
const GAP_US: u64 = 250_000;

/// One call.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub now_us: u64,
    /// The vehicle and the time of getting in.
    pub ride: (usize, u32),
    /// Seated in a car's first-person view, in no change of seats; and it may begin (not ducking, no wires, not
    /// getting out).
    pub may: bool,
    pub begins: bool,
    /// The view is on its way into the seat; the game's task of getting in runs.
    pub enters: bool,
    pub task: bool,
    pub engine: bool,
    /// The engine ran as the character got in, and how long ago that was (us).
    pub ran: bool,
    pub inside_us: u64,
    /// The player is the driver.
    pub drives: bool,
    /// The character's place in the car's axes (m), its pelvis and its head in its own.
    pub root: Vec3,
    pub pelvis: Option<Vec3>,
    pub head: Option<Vec3>,
    /// The pelvis in the car's axes.
    pub sits_at: Option<Vec3>,
    /// The eye point by the seat's own rules (on the way in: where that goes), and the one of the seat known for
    /// the model (the car's axes).
    pub eye: Option<Vec3>,
    pub known: Option<Vec3>,
    /// The gas, and the steering (right positive); the car's heading (rad, left positive) and speed (m/s).
    pub gas: f32,
    pub steer: f32,
    pub heading: f32,
    pub speed: f32,
}

/// What a call brought.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    None,
    Began,
    /// The character sits: the seat is where its head is (its own axes); `None`: where it was before.
    Sits(Option<Vec3>),
    Over,
}

/// Who drives: does the car what the stick says?
#[derive(Clone, Copy, Debug)]
pub struct Driver {
    last: Option<(f32, f32, u64)>,
    accel: f32,
    /// How long (s) the stick has been at rest, the car turned without it or against it, it did not speed up with
    /// the gas down, and the two agreed since the car was last seen to go by itself; and how long it was driven.
    rest: f32,
    odd: f32,
    refused: f32,
    own: f32,
    drove: f32,
    /// For the log: all of the ride.
    sum: [f32; 3],
    /// The car was seen to drive by itself in this ride.
    pub itself: bool,
}

/// From this speed on (m/s), and with the stick this far over or at rest.
const LOOK_MPS: f32 = 3.0;
const STICK: f32 = 0.25;
const STICK_REST: f32 = 0.10;
/// A turn with the stick, one without it (rad/s; a spin is neither), and the stick at rest for this long (s).
const TURN: f32 = 0.10;
const TURN_ODD: f32 = 0.25;
const SPIN: f32 = 1.5;
const REST_S: f32 = 0.6;
/// So much of it (s) is a car that goes by itself.
const ODD_S: f32 = 1.0;
const REFUSED_S: f32 = 2.0;
/// The gas is down, and the car is slow enough to speed up by more than this (m/s2).
const GAS: f32 = 0.5;
const SLOW_MPS: f32 = 12.0;
const GAINS: f32 = 0.3;

impl Driver {
    pub const NEW: Driver = Driver {
        last: None,
        accel: 0.0,
        rest: 0.0,
        odd: 0.0,
        refused: 0.0,
        own: 0.0,
        drove: 0.0,
        sum: [0.0; 3],
        itself: false,
    };

    fn step(&mut self, s: &Seen) {
        if !(s.heading.is_finite() && s.speed.is_finite() && s.steer.is_finite()) {
            self.last = None;
            return;
        }
        let was = self.last.replace((s.heading, s.speed, s.now_us));
        let Some((heading, speed, at)) =
            was.filter(|w| (1..GAP_US).contains(&s.now_us.saturating_sub(w.2)))
        else {
            return;
        };
        let dt = s.now_us.saturating_sub(at) as f32 / 1e6;
        let turn = snap::wrap(s.heading - heading) / dt;
        let k = 1.0 - libm::expf(-dt / 0.5);
        self.accel += ((s.speed - speed) / dt - self.accel) * k;
        self.rest = if s.steer.abs() < STICK_REST {
            self.rest + dt
        } else {
            0.0
        };
        if s.speed < LOOK_MPS {
            return;
        }
        self.drove += dt;
        let (by, spins) = (turn.abs(), turn.abs() > SPIN);
        // (The stick to the right turns the heading down.)
        let agrees = turn * s.steer < 0.0;
        if s.steer.abs() > STICK && agrees && by > TURN {
            self.own += dt;
            self.sum[0] += dt;
        } else if !spins
            && by > TURN_ODD
            && (self.rest > REST_S || (s.steer.abs() > STICK && !agrees))
        {
            self.odd += dt;
            self.sum[1] += dt;
        }
        if s.gas > GAS && s.speed < SLOW_MPS && self.accel < GAINS {
            self.refused += dt;
            self.sum[2] += dt;
        } else if s.gas > GAS {
            self.refused = 0.0;
        }
        if self.odd > ODD_S || self.refused > REFUSED_S {
            self.itself = true;
            (self.odd, self.refused, self.own) = (0.0, 0.0, 0.0);
        }
    }

    /// The player has driven for a while.
    fn is_players(&self) -> bool {
        self.own >= OWN_S || (!self.itself && self.drove >= PLAIN_S)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Off,
    Held,
    /// To the seat: from, since (us), how long (s; 0: not known yet).
    Back(Vec3, u64, f32),
}

#[derive(Clone, Copy, Debug)]
pub struct Hold {
    ride: (usize, u32),
    way: Way,
    /// The place, where the picture is now, and how the place is known.
    place: Vec3,
    at: Vec3,
    from: u8,
    /// The top of a car's box (the car's key, m).
    top: Option<(usize, f32)>,
    /// The eyes' usual place in this ride as it was noted last, the one before, and when.
    noted: [Option<Vec3>; 2],
    noted_us: u64,
    low_us: u64,
    up_us: u64,
    engine_us: u64,
    last_us: u64,
    began_us: u64,
    head: Option<Vec3>,
    lowest: f32,
    pub driver: Driver,
}

const FROM: [&str; 4] = [
    "where they were in this ride",
    "the known seat of this model",
    "reckoned from the car's box",
    "reckoned from the character, the car's box not read",
];

impl Hold {
    pub const NEW: Hold = Hold {
        ride: (0, 0),
        way: Way::Off,
        place: Vec3::new(0.0, 0.0, 0.0),
        at: Vec3::new(0.0, 0.0, 0.0),
        from: 0,
        top: None,
        noted: [None; 2],
        noted_us: 0,
        low_us: 0,
        up_us: 0,
        engine_us: 0,
        last_us: 0,
        began_us: 0,
        head: None,
        lowest: 0.0,
        driver: Driver::NEW,
    };

    /// The box of the vehicle with this key was read: how high its top is.
    pub fn see_box(&mut self, key: usize, top: f32) {
        if top.is_finite() {
            self.top = Some((key, top));
        }
    }

    /// The eyes are at [`Hold::at`], and not by the seat's own rules.
    pub fn draws(&self) -> bool {
        self.way != Way::Off
    }

    /// Where the picture is now (the car's axes).
    pub fn at(&self) -> Option<Vec3> {
        self.draws().then_some(self.at)
    }

    /// Where the eyes are to be, for a view still on its way into the seat.
    pub fn goal(&self) -> Option<Vec3> {
        (self.way == Way::Held).then_some(self.place)
    }

    /// The view came in by itself and is here.
    pub fn put(&mut self, at: Vec3) {
        if at.is_finite() {
            self.at = at;
        }
    }

    fn anew(&mut self, ride: (usize, u32)) {
        *self = Hold {
            ride,
            top: self.top,
            ..Hold::NEW
        };
    }

    /// Where the eyes go: the place, and the word for it in [`FROM`].
    fn find(&self, s: &Seen, top: Option<f32>) -> (Vec3, u8) {
        let under = |p: &Vec3| p.is_finite() && top.is_none_or(|t| p.z <= t - ROOF_M);
        if let Some(p) = self.noted[0].filter(under) {
            return (p, 0);
        }
        if let Some(p) = s.known.filter(under) {
            return (p, 1);
        }
        (reckon(s.root, s.sits_at, top), 2 + u8::from(top.is_none()))
    }

    /// One call. `top`: of this car's key.
    pub fn step(&mut self, s: &Seen, key: usize) -> News {
        if self.ride != s.ride {
            let was = self.draws();
            self.anew(s.ride);
            if was {
                // (From one car into another with no moment on foot: what was held there is over.)
                self.last_us = s.now_us.max(1);
                return News::Over;
            }
        }
        let gap = s.now_us.saturating_sub(self.last_us);
        let dt = if self.last_us == 0 || gap > GAP_US {
            // (The game stood still: no time of anything here.)
            (self.low_us, self.up_us) = (0, 0);
            0.0
        } else {
            gap as f32 / 1e6
        };
        self.last_us = s.now_us.max(1);
        if !s.engine {
            self.engine_us = 0;
        } else if self.engine_us == 0 {
            self.engine_us = s.now_us.max(1);
        }
        if !s.may {
            let was = self.draws();
            self.way = Way::Off;
            (self.noted, self.low_us, self.up_us) = ([None; 2], 0, 0);
            return if was { News::Over } else { News::None };
        }
        self.driver.step(s);
        let pelvis = s.pelvis.filter(|p| p.is_finite()).map(|p| p.z);
        let low = pelvis.is_some_and(|z| z < LOW_M);
        let seated = pelvis.is_some_and(|z| z > SEATED_M);
        let first = |since: &mut u64, is: bool| {
            if !is {
                *since = 0;
            } else if *since == 0 {
                *since = s.now_us.max(1);
            }
            if *since == 0 {
                0
            } else {
                s.now_us.saturating_sub(*since)
            }
        };
        let (low_for, up_for) = (first(&mut self.low_us, low), first(&mut self.up_us, seated));
        let top = self.top.filter(|t| t.0 == key).map(|t| t.1);
        if let (true, Some(z)) = (self.draws(), pelvis) {
            self.lowest = self.lowest.min(z);
        }
        match self.way {
            Way::Off => {
                if !low {
                    self.note(s, seated);
                    return News::None;
                }
                let runs = s.engine
                    && (s.ran
                        || s.now_us.saturating_sub(self.engine_us) >= RISEN_US
                        || (s.inside_us < SOON_US && s.speed > MOVES_MPS));
                if !runs || !s.begins || !s.root.is_finite() {
                    return News::None;
                }
                // (On the way in the character may still climb: only if the eyes would be at the roof.)
                let wrong = s.eye.zip(top).is_some_and(|(e, t)| e.z > t - WRONG_M);
                let rested = self.noted[0].is_some();
                let sure = if s.enters || s.task {
                    wrong && s.root.x.abs() < 0.60
                } else {
                    rested || low_for >= LOW_US
                };
                if !sure {
                    return News::None;
                }
                (self.place, self.from) = self.find(s, top);
                // (From where the eyes were a moment ago: they went up with the character's place since.)
                self.at = if self.from == 0 {
                    self.place
                } else {
                    s.eye.filter(|e| e.is_finite()).unwrap_or(self.place)
                };
                self.way = Way::Held;
                self.began_us = s.now_us.max(1);
                self.head = None;
                self.lowest = pelvis.unwrap_or(0.0);
                News::Began
            }
            Way::Held => {
                let left = self.place - self.at;
                let step = left * (1.0 - libm::expf(-dt / GO_TAU_S));
                let far = step.length();
                self.at = self.at
                    + if far > GO_MPS * dt {
                        step * (GO_MPS * dt / far.max(1e-6))
                    } else {
                        step
                    };
                // (Its head is only looked at while it sits.)
                self.head = match (self.head, s.head.filter(|h| h.is_finite() && seated)) {
                    (Some(a), Some(h)) => Some(a + (h - a) * (1.0 - libm::expf(-dt / HEAD_TAU_S))),
                    (None, h) => h,
                    (a, None) => a.filter(|_| seated),
                };
                if s.enters || s.task || !s.engine {
                    return News::None;
                }
                let same = self.from == 0 && !self.driver.itself && up_for >= UP_US;
                let sane = |h: &Vec3| car::seat_sane(*h) && h.x.abs() <= car::SEAT_ASIDE_M;
                let head = self.head.filter(sane);
                let long = up_for >= UP_LONG_US
                    && head.is_some()
                    && (!s.drives || self.driver.is_players());
                if !same && !long {
                    return News::None;
                }
                self.way = Way::Back(self.at, s.now_us, 0.0);
                News::Sits(if same { None } else { head })
            }
            Way::Back(from, since, long) => {
                if low {
                    self.way = Way::Held;
                    return News::None;
                }
                let Some(to) = s.eye.filter(|e| e.is_finite()) else {
                    return News::None;
                };
                let long = if long > 0.0 {
                    long
                } else {
                    // (Its fastest, in the middle, is 1.875 times the mean.)
                    (1.875 * (to - from).length() / BACK_MPS).max(BACK_S)
                };
                let t = (s.now_us.saturating_sub(since) as f32 / 1e6 / long).min(1.0);
                // Without a jerk at either end.
                let k = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
                self.at = from + (to - from) * k;
                if t < 1.0 {
                    self.way = Way::Back(from, since, long);
                    return News::None;
                }
                self.way = Way::Off;
                (self.noted, self.noted_us) = ([None; 2], s.now_us);
                News::Over
            }
        }
    }

    /// The eyes' place while the character sits as it should.
    fn note(&mut self, s: &Seen, seated: bool) {
        if !seated || s.enters || s.task || !s.engine {
            self.noted = [None; 2];
            self.noted_us = s.now_us;
        } else if s.now_us.saturating_sub(self.noted_us) >= NOTE_US {
            self.noted = [self.noted[1], s.eye.filter(|e| e.is_finite())];
            self.noted_us = s.now_us;
        }
    }

    /// For the log, as it begins.
    pub fn began(&self, s: &Seen) -> String {
        let z = s.pelvis.map_or(f32::NAN, |p| p.z);
        format!(
            "seated: the character does not sit as a driver does (its pelvis {:.0} cm from its own place, up; its place in the car at ({:.2}, {:.2}, {:.2})): the eyes are at one place fixed in the car from now on, ({:.2}, {:.2}, {:.2}), {}, {:.0} cm from where they are; nothing is learnt meanwhile",
            z * 100.0,
            s.root.x,
            s.root.y,
            s.root.z,
            self.place.x,
            self.place.y,
            self.place.z,
            FROM[usize::from(self.from).min(FROM.len() - 1)],
            (self.place - self.at).length() * 100.0
        )
    }

    /// For the log, as it is over.
    pub fn told(&self, now_us: u64) -> String {
        let [own, odd, refused] = self.driver.sum;
        format!(
            "after {:.1} s with the eyes fixed in the car (the pelvis down to {:.0} cm); in this ride the car turned with the stick for {own:.1} s, without it or against it for {odd:.1} s, and did not speed up with the gas down for {refused:.1} s: {}",
            now_us.saturating_sub(self.began_us) as f32 / 1e6,
            self.lowest * 100.0,
            if self.driver.itself {
                "it was seen to drive by itself"
            } else {
                "not seen to drive by itself"
            }
        )
    }
}

/// A seat's eyes for a car not known, the character's own place raised (all the car's axes, m): beside the middle
/// where the character is, as high as its pelvis and the top of the box both allow.
fn reckon(root: Vec3, pelvis: Option<Vec3>, top: Option<f32>) -> Vec3 {
    let side = root.x.abs();
    let x = if side < 0.15 {
        root.x
    } else {
        side.clamp(0.30, 0.60) * if root.x < 0.0 { -1.0 } else { 1.0 }
    };
    let body = pelvis
        .filter(|p| p.is_finite())
        .map(|p| p.z + OVER_PELVIS_M);
    let z = match (body, top) {
        (b, Some(t)) => b
            .map_or(t - UNDER_M, |b| b.min(t - UNDER_M))
            .clamp(t - UNDER_MOST_M, t - ROOF_M),
        (Some(b), None) => b,
        (None, None) => root.z - RAISED_M[1] + car::SEAT_USUAL.z,
    };
    Vec3::new(x, root.y - RAISED_M[0] - BEHIND_M, z)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run 66: the top of the car's box; the character's place in the car as it sits (measured at 579 s, seats.txt),
    /// and raised, 34 cm over that (from the line at 318 s; m).
    const KEY: usize = 7;
    const TOP: f32 = 1.10;
    const USUAL: Vec3 = Vec3::new(-0.391, 0.171, 0.163);
    const RAISED: Vec3 = Vec3::new(-0.38, 0.22, 0.50);
    const STEP_US: u64 = 35_000;

    /// It sits (the report at 418 s).
    fn sits() -> Seen {
        Seen {
            now_us: 0,
            ride: (1, 1),
            may: true,
            begins: true,
            enters: false,
            task: false,
            engine: true,
            ran: true,
            inside_us: 20_000_000,
            drives: true,
            root: USUAL,
            pelvis: Some(Vec3::new(0.01, -0.13, 0.05)),
            head: Some(Vec3::new(0.013, -0.145, 0.612)),
            sits_at: Some(USUAL + Vec3::new(0.01, -0.13, 0.05)),
            eye: Some(USUAL + Vec3::new(0.013, -0.145, 0.612)),
            known: None,
            gas: 0.0,
            steer: 0.0,
            heading: 0.0,
            speed: 10.0,
        }
    }

    /// It struggles (the report at 467 s): the eye point `up` over its raised place.
    fn struggles(up: f32) -> Seen {
        let pelvis = Vec3::new(0.02, -0.17, -0.28);
        Seen {
            root: RAISED,
            pelvis: Some(pelvis),
            head: Some(Vec3::new(0.01, -0.20, 0.27)),
            sits_at: Some(RAISED + pelvis),
            eye: Some(RAISED + Vec3::new(0.0, -0.12, up)),
            ..sits()
        }
    }

    /// Calls for `s` seconds as `seen` has them after so many; the news that were any, and the longest step.
    fn run(h: &mut Hold, now: &mut u64, s: f32, seen: impl Fn(f32) -> Seen) -> (Vec<News>, f32) {
        let (mut news, mut most) = (Vec::new(), 0.0f32);
        for i in 0..(s * 1e6) as u64 / STEP_US {
            let was = h.at();
            let t = (i * STEP_US) as f32 / 1e6;
            let got = h.step(
                &Seen {
                    now_us: *now,
                    ..seen(t)
                },
                KEY,
            );
            *now += STEP_US;
            if got != News::None {
                news.push(got);
            }
            if let (Some(a), Some(b)) = (was, h.at()) {
                most = most.max((a - b).length());
            }
        }
        (news, most)
    }

    fn hold() -> Hold {
        let mut h = Hold::NEW;
        h.see_box(KEY, TOP);
        h
    }

    /// Driven by the player: the stick and the car agree.
    fn driven(t: f32) -> Seen {
        Seen {
            steer: 0.5,
            heading: snap::wrap(-0.4 * t),
            gas: 0.3,
            ..sits()
        }
    }

    /// The car drives by itself: 57 degrees a second with the stick at 0 (the log at 415 s).
    fn by_itself(t: f32) -> Seen {
        Seen {
            heading: snap::wrap(-1.0 * t),
            gas: 1.0,
            ..sits()
        }
    }

    #[test]
    fn the_eyes_are_not_at_the_roof_of_a_car_that_drives_off() {
        // 318.7 s: on the way in the eyes went to 1.08, the top of the box at 1.10.
        let (mut h, mut now) = (hold(), 1_000_000);
        let at_once = |_| Seen {
            enters: true,
            inside_us: 900_000,
            ran: false,
            speed: 2.1,
            ..struggles(0.58)
        };
        let (news, _) = run(&mut h, &mut now, 0.1, at_once);
        assert_eq!(news, [News::Began]);
        let p = h.goal().unwrap();
        // Where its head came to rest at 414 s: 0.77 up.
        let seat = USUAL + Vec3::new(0.013, -0.145, 0.612);
        assert!((p - seat).length() < 0.03, "{p:?} {seat:?}");
        // The character's place goes up and down, its head is 87 cm away, the stance "changes": one place.
        let wild = |t: f32| {
            let mut s = if (t as u32) % 7 < 4 {
                struggles(if t > 70.0 { 0.23 } else { 0.58 })
            } else {
                by_itself(t)
            };
            s.head = s
                .head
                .map(|h| h + Vec3::new(0.6, 0.29, -0.3) * libm::sinf(t));
            s
        };
        let (news, most) = run(&mut h, &mut now, 150.0, wild);
        assert!(news.is_empty(), "{news:?}");
        assert!(most <= GO_MPS * 0.036, "{most}");
        assert!((h.at().unwrap() - p).length() < 0.001);
        assert!(h.driver.itself);
    }

    #[test]
    fn a_pressed_pedal_is_no_driver() {
        let (mut h, mut now) = (hold(), 1_000_000);
        run(&mut h, &mut now, 1.0, |_| struggles(0.58));
        // Upright for 40 s with the gas down, in a car that turns by itself: still held.
        let (news, _) = run(&mut h, &mut now, 40.0, by_itself);
        assert!(news.is_empty() && h.driver.itself, "{news:?}");
        // Nor straight on, the gas down and nothing of it.
        let straight = |_| Seen { gas: 1.0, ..sits() };
        assert!(run(&mut h, &mut now, 40.0, straight).0.is_empty());
        // Then the car is the player's: once, calmly, to where the head is.
        let (news, most) = run(&mut h, &mut now, 20.0, driven);
        assert_eq!(news.len(), 2, "{news:?}");
        let News::Sits(Some(head)) = news[0] else {
            panic!("{news:?}")
        };
        assert!((head - Vec3::new(0.013, -0.145, 0.612)).length() < 0.01);
        assert_eq!(news[1], News::Over);
        assert!(most < BACK_MPS * 0.036 && !h.draws(), "{most}");
    }

    #[test]
    fn a_usual_ride_is_left_alone() {
        // The lowest pelvis and the highest of all seated reports, and a car turned by the player or not.
        for z in [-0.12, -0.09, 0.12] {
            let (mut h, mut now) = (hold(), 1_000_000);
            let s = |t: f32| Seen {
                pelvis: Some(Vec3::new(0.0, -0.1, z)),
                ..if t < 10.0 { by_itself(t) } else { driven(t) }
            };
            assert!(run(&mut h, &mut now, 30.0, s).0.is_empty() && !h.draws());
        }
        // Bent to the wires (run 64: -0.34), the engine off; then it starts, and the character rises.
        let (mut h, mut now) = (hold(), 1_000_000);
        let wires = |t: f32| Seen {
            engine: t > 5.0,
            ran: false,
            inside_us: (t * 1e6) as u64,
            speed: if t > 5.5 { 4.0 } else { 0.0 },
            pelvis: Some(Vec3::new(0.0, -0.1, if t < 7.0 { -0.34 } else { 0.05 })),
            ..sits()
        };
        assert!(run(&mut h, &mut now, 12.0, wires).0.is_empty());
        // Climbing in, the seat under the roof.
        let (mut h, mut now) = (hold(), 1_000_000);
        let climbs = |_| Seen {
            enters: true,
            task: true,
            eye: Some(Vec3::new(-0.38, 0.0, 0.80)),
            ..struggles(0.58)
        };
        assert!(run(&mut h, &mut now, 2.0, climbs).0.is_empty());
    }

    #[test]
    fn thrown_for_a_moment_the_eyes_stay_where_they_were() {
        let (mut h, mut now) = (hold(), 1_000_000);
        run(&mut h, &mut now, 20.0, driven);
        let (news, most) = run(&mut h, &mut now, 1.0, |_| struggles(0.612));
        assert_eq!(news, [News::Began]);
        let eye = sits().eye.unwrap();
        assert!(most < 0.001 && (h.at().unwrap() - eye).length() < 0.001);
        // And back without a movement, soon after it sits again.
        let (news, most) = run(&mut h, &mut now, 4.0, |_| sits());
        assert_eq!(news, [News::Sits(None), News::Over]);
        assert!(most < 0.001, "{most}");
    }

    #[test]
    fn the_games_menu_and_bad_numbers_change_nothing() {
        let (mut h, mut now) = (hold(), 1_000_000);
        run(&mut h, &mut now, 3.0, |_| struggles(0.58));
        let p = h.at().unwrap();
        // 328 to 388 s: the menu.
        now += 60_000_000;
        let (news, _) = run(&mut h, &mut now, 1.0, |_| struggles(0.58));
        assert!(news.is_empty() && (h.at().unwrap() - p).length() < 0.01);
        let bad = |_| Seen {
            pelvis: Some(Vec3::new(f32::NAN, 0.0, f32::NAN)),
            head: None,
            eye: None,
            steer: f32::NAN,
            heading: f32::NAN,
            speed: f32::NAN,
            ..struggles(0.58)
        };
        assert!(run(&mut h, &mut now, 2.0, bad).0.is_empty());
        assert!(h.at().unwrap().is_finite());
        // Out of the car it is over; and no box read, the place is still that of a seat.
        let out = |_| Seen {
            may: false,
            ..sits()
        };
        assert_eq!(run(&mut h, &mut now, 0.1, out).0, [News::Over]);
        let p = reckon(RAISED, Some(RAISED + Vec3::new(0.02, -0.17, -0.28)), None);
        assert!((p.z - 0.78).abs() < 0.01, "{p:?}");
        // And never nearer the roof than it may be.
        let high = reckon(RAISED, Some(Vec3::new(0.0, 0.0, 3.0)), Some(TOP));
        assert!(high.z <= TOP - ROOF_M);
    }
}
