//! The smooth way round the character with the view from behind on foot (`third_stick = "smooth"`): the game's own
//! camera, by what camrec.rs recorded of it with VR off (run 53: 90 s, 40 pictures a second; standing 51 s, walking 7 s,
//! running and sprinting 32 s).
//!
//! What it does, and what became of it here. (Run 54, the player in the headset: really close, but centred, calmer, not
//! so low and less of a curve, please.)
//!
//! - **Its place** is on a ball round a point a little under the character's eyes, [`POINT`], which it always looks past.
//!   Standing, walking, running and sprinting that point is the same to 2 cm; only the ball's radius is another (2.35,
//!   2.61, 3.08 and 2.07 m), and it changes only while the character moves. Kept: the point, and less of the rest
//!   ([`FAR`]). Over and under the character the path is flatter, by `third_curve`. Not kept: that it looks over the right
//!   shoulder (0.40 m), and how low it goes, down to the ground and along it.
//! - **The stick** is fine for most of its way ([`POWER`]), is at its speed, 167 degrees a second, in a tenth of a second,
//!   and stops dead. Kept: how fine it is. It is slower at its end (`third_turn_rate`), and starts and stops softly. Not
//!   kept: how little it takes to go up or down (the player's wish, run 51).
//! - **By itself** it does nothing while the character stands. While they move it goes back to its height in some two
//!   seconds, and it comes round behind one that runs another way than it looks by 0.9 of the stick's angle a second, up
//!   to 47 degrees. Kept in kind, later and slower, with a limit (`third_come_most`). It is by the left stick's own angle,
//!   which is the same there; here the character goes where the head looks, and by their heading the world would turn on
//!   and on for who looks aside (0.9.151).
//! - **Its tilt** keeps the character in the middle: [`Tilt`], `third_tilt`, with a limit (`third_tilt_most`). At its
//!   height the game's looks down by [`LEVEL`]; here the world is level there, and the head does that.
//!
//! The pictures in between (the host's `move_between`) go on by the turn before, so the turn is even from
//! picture to picture: its speed goes to what the stick asks for over [`IN_S`] twice, with the time of a call from those
//! before it (rate.rs `Pace`).
//!
//! No game calls here: lib.rs gives the numbers (tested below, with some of the recording's).

use alloc::string::String;

use viper_rt::math::Vec3;

use crate::{
    rate::Pace,
    third::{self, Shape},
};

/// The speed of the game's camera at the stick's end (degrees a second; 164 to 172 seen), for `third_turn_rate = 0`.
pub const GAMES_OWN: f32 = 167.0;
/// (`third_turn_rate`) The speed at the stick's end (degrees a second; 0: the game's own) when nothing is said.
pub const TURN: f32 = 95.0;
/// Up and down at this part of it (the game's: 0.64).
const UP_PART: f32 = 0.5;
/// Of the game's speed, this power of the push (seen: 0.24 a hundredth, 0.45 a twelfth, 0.7 a quarter). A slower end has
/// a smaller one, so that a push of [`SAME`] is as fast as the game's: fine as ever there, and no flat end.
const POWER: [f32; 2] = [1.5, 3.4];
const SAME: f32 = 0.7;
/// The stick does nothing nearer the middle than this, and all from here on.
const DEAD: f32 = 0.15;
const FULL: f32 = 0.97;
/// A push so nearly along one way (the other way's part of it) has nothing of the other, and all from here on.
/// (Run 54: pushed up and down by 0.6 the thumb was 0.2 to the side, and the view went round by 11 degrees a second.)
const ALONG: [f32; 2] = [0.35, 0.60];
/// Up and down asks for more, so that a thumb that only means to go round does not lift the view (run 51): nothing
/// under this much of it, and the more the stick is to the side, this much more (times the side's square: the dead
/// zone is a lens lying along the sides, thin in the middle and thicker to its ends); and so much further all.
const UP_DEAD: f32 = 0.30;
const UP_BOW: f32 = 0.25;
const UP_ALL: f32 = 0.30;
/// The speed goes to what the stick asks for over this long (s), twice: softly, all of it in some 0.3 s; and to rest.
const IN_S: [f32; 2] = [0.08, 0.08];
const OUT_S: [f32; 2] = [0.03, 0.06];
/// A speed under this (radians a second) is rest.
const REST: f32 = 0.01;

/// The ball's middle, from the character's eyes up (m): 0.375 over their middle, where the eyes are 0.66 over it
/// (`foot_height`).
const POINT: f32 = -0.285;
/// The ball's radius (m): standing at first, walking, running and sprinting; ... (The game's changes by three times as
/// much. In a headset a metre nearer as a sprint begins is a push.)
const FAR: [f32; 4] = [2.5, 2.6, 2.8, 2.5];
/// ... at these speeds (m/s): under the first it stays as it was.
const GAITS: [f32; 3] = [0.5, 1.7, 5.0];
/// Sprinting from this speed on, and no more from this one down (running is 5.5, sprinting 7).
const SPRINT: [f32; 2] = [5.8, 5.0];
/// It changes over this long, twice (s).
const FAR_S: f32 = 0.6;
/// No further under the ball's middle than this (m), some 0.8 over the ground the character stands on: only a distance
/// set larger comes to that.
const GROUND: f32 = 0.60;
/// (`third_curve`) How much of the ball's curve the view goes up and down by: least, most, normal. 1: the game's ball, 0:
/// it stays at its height.
pub const CURVE: (f32, f32, f32) = (0.0, 1.0, 0.7);

/// How far over the ball's middle the view is (radians) when nothing took it elsewhere: 8 degrees, where the game's goes
/// back to. How far under it and over it, and how near to that it slows down. (The game's goes from -76 to 82. Here the
/// lowest is 0.8 to 0.9 m over the ground, a hip's height: lower it looked up from the road, run 54.)
const LEVEL: f32 = 0.14;
const LOW: f32 = -0.35;
const HIGH: f32 = 0.87;
const SOFT: f32 = 0.30;

/// The right stick has rested for this long (s) before the view does anything by itself.
const AFTER_S: f32 = 0.8;
/// While the character moves (none of it at the first speed, all at the second, m/s) the view goes back to its height by
/// so much of what is left each second, at that speed after so long (s). (The game's: 1.2 at once. In run 54 the player
/// took the view up again and again as it sank.)
const MOVES: [f32; 2] = [0.7, 1.5];
const BACK: f32 = 0.6;
const BACK_S: f32 = 0.6;
/// It comes round by this part of the left stick's angle each second, and no faster than this (radians a second: 47
/// degrees), running; ...
const COME: f32 = 0.6;
const GAMES_COME: f32 = 0.82;
/// ... and by this part of that at the walk (speeds as in [`GAITS`]).
const WALKING: f32 = 0.2;
/// The left stick is pushed this far at least. A thumb that means ahead is off by [`MEANT`] too (radians): that much
/// counts for nothing. Held across all of it counts, and less and less from there on until nothing is left nearly back
/// (past 60 degrees nothing was recorded).
const PUSHED: f32 = 0.3;
const MEANT: f32 = 0.12;
const ACROSS: [f32; 2] = [1.57, 2.6];
/// That turn begins over this long (s). The right stick ends both in [`END_S`].
const COME_S: f32 = 0.6;
const END_S: f32 = 0.1;
/// (`third_come_most`) The most the view does by itself (degrees a second; 0: nothing): least, most, normal.
pub const COME_MOST: (f32, f32, f32) = (0.0, 60.0, 20.0);

/// Recentred, the view goes back to its height, by what is left of the way in this long (s), until it is there
/// but for this much (radians).
const HOME_S: f32 = 0.5;
const HOME: f32 = 0.003;

/// (`third_tilt`) The part of the way over the character that the view tilts by: least, most, normal. 1 keeps looking at
/// them as the game's camera does.
pub const TILT: (f32, f32, f32) = (0.0, 1.0, 1.0);
/// (`third_tilt_most`) And no further than this (degrees).
pub const TILT_MOST: (f32, f32, f32) = (0.0, 40.0, 20.0);
/// From this part of the most on there is less and less of it.
const TILT_BENDS: f32 = 0.6;
/// It comes and goes over this long, twice (s): gone in some 0.6 s.
const TILT_S: f32 = 0.12;

const TELL_US: u64 = 10_000_000;

/// The power of the push for this speed at its end (radians a second).
fn power(rate: f32) -> f32 {
    let slower = (GAMES_OWN.to_radians() / rate.max(0.01)).max(1.0);
    let [least, games] = POWER;
    (games + libm::logf(slower) / libm::logf(SAME)).max(least)
}

/// (`third_updown`) The word of the settings files: whether the stick goes up and down as in the game. There ahead looks up
/// and takes the camera down behind the character, and back takes it up over them (camrec.rs, run 53: 82 degrees a second
/// up and 1.6 m a second down with the stick ahead, 80 down and 1.0 m up with it back). So it comes (the player's choice,
/// run 58); `"over"` is the other way round, ahead up over the character, as it was from run 50 on.
pub fn updown(word: &str) -> Option<bool> {
    let w = word.trim().trim_matches('"').trim();
    let is = |names: &[&str]| names.iter().any(|n| w.eq_ignore_ascii_case(n));
    if is(&["over", "encima"]) {
        Some(false)
    } else if is(&["game", "juego"]) {
        Some(true)
    } else {
        None
    }
}

/// How much of the speed the stick asks for (x to the right, y ahead; -1 to 1 each), by this `power` of the push.
fn asked([x, y]: [f32; 2], power: f32) -> [f32; 2] {
    let len = libm::hypotf(x, y);
    if !len.is_finite() || len <= DEAD {
        return [0.0; 2];
    }
    let much = libm::powf((len / FULL).min(1.0), power) / len;
    let along = x.abs() / y.abs().max(1e-6);
    let side = ((along - ALONG[0]) / (ALONG[1] - ALONG[0])).clamp(0.0, 1.0);
    let up = ((y.abs() - UP_DEAD - UP_BOW * x * x) / UP_ALL).clamp(0.0, 1.0);
    [x * much * side, y * much * up]
}

/// A speed on its way to `want`, two thirds of it in `tau` seconds: how far it went in `dt`.
fn go(speed: &mut f32, want: f32, tau: f32, dt: f32) -> f32 {
    let kept = libm::expf(-dt / tau);
    let over = *speed - want;
    *speed = want + over * kept;
    if want == 0.0 && speed.abs() < REST {
        *speed = 0.0;
    }
    want * dt + over * tau * (1.0 - kept)
}

/// The same with a soft start and a soft stop: `speed` is the one asked for on its way, and after it the one there is.
fn softly(speed: &mut [f32; 2], want: f32, dt: f32) -> f32 {
    let tau = if want.abs() > speed[0].abs() {
        IN_S
    } else {
        OUT_S
    };
    go(&mut speed[0], want, tau[0], dt);
    let to = speed[0];
    go(&mut speed[1], to, tau[1], dt)
}

/// How far `v` is on the way from the first to the second (0 to 1).
fn part([from, to]: [f32; 2], v: f32) -> f32 {
    ((v - from) / (to - from)).clamp(0.0, 1.0)
}

/// How fast the view comes round by itself (radians a second, left positive): the left stick pushed `[x, y]` (x to the
/// right, y ahead) and the character at `speed` (m/s).
fn come([x, y]: [f32; 2], speed: f32) -> f32 {
    if !(x.is_finite() && y.is_finite()) || libm::hypotf(x, y) < PUSHED {
        return 0.0;
    }
    let off = libm::atan2f(-x, y);
    let [_, walk, run] = GAITS;
    let goes = part([MOVES[0], walk], speed) * WALKING + part([walk, run], speed) * (1.0 - WALKING);
    let by = ((off.abs() - MEANT).max(0.0) * COME).min(GAMES_COME);
    libm::copysignf(by * goes * (1.0 - part(ACROSS, off.abs())), off)
}

/// Since the last line in the log.
#[derive(Clone, Copy, Debug)]
struct Seen {
    told_us: u64,
    turned_s: f32,
    most: f32,
    came: f32,
    low: f32,
    high: f32,
}

impl Seen {
    const fn from(told_us: u64) -> Self {
        Self {
            told_us,
            turned_s: 0.0,
            most: 0.0,
            came: 0.0,
            low: HIGH,
            high: LOW,
        }
    }
}

/// What the settings say of it: the speed at the stick's end, `rate`, and the most the view does by itself, `most` (radians
/// a second); how much of the ball's `curve` it goes by (0 to 1); and whether up and down are the `games` ([`updown`]).
#[derive(Clone, Copy, Debug)]
pub struct Way {
    pub rate: f32,
    pub most: f32,
    pub curve: f32,
    pub games: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Orbit {
    pace: Pace,
    /// The turn by the stick ([`softly`]) and the one by itself (radians a second, left positive), and so the way up.
    speed: [f32; 2],
    coming: f32,
    rising: [f32; 2],
    backing: f32,
    /// How long the stick has rested (s).
    rested_s: f32,
    curve: f32,
    /// How far over the ball's middle the view is, seen from there (radians).
    over: f32,
    /// On its way back to its height after recentring.
    homing: bool,
    /// The ball's radius as the game has it (m), eased twice; the last one counts.
    far: [f32; 2],
    sprints: bool,
    seen: Seen,
}

impl Orbit {
    pub const NEW: Self = Self {
        pace: Pace::NEW,
        speed: [0.0; 2],
        coming: 0.0,
        rising: [0.0; 2],
        backing: 0.0,
        rested_s: 0.0,
        curve: CURVE.2,
        over: LEVEL,
        homing: false,
        far: [FAR[0]; 2],
        sprints: false,
        seen: Seen::from(0),
    };

    /// The stick is the game's now: nothing goes on from here, but where the view is stays.
    pub fn stop(&mut self) {
        (self.speed, self.rising) = ([0.0; 2], [0.0; 2]);
        (self.coming, self.backing) = (0.0, 0.0);
    }

    /// The stick turns the view now.
    pub fn turning(&self) -> bool {
        self.speed != [0.0; 2]
    }

    /// Recentred: the view goes back to its height, and is level there.
    pub fn home(&mut self) {
        self.homing = self.over != LEVEL;
    }

    /// How far the view is over the height where it is level, or under it, seen from the ball's middle (radians).
    pub fn lifted(&self) -> f32 {
        let [up, back] = self.on_ball();
        libm::atan2f(up, back) - LEVEL
    }

    /// Where on its path the view is, from the ball's middle up and back, for a radius of 1: on the ball, or less far from
    /// its height by the curve.
    fn on_ball(&self) -> [f32; 2] {
        let at = |a: f32| [libm::sinf(a), libm::cosf(a)];
        let (level, ball) = (at(LEVEL), at(self.over));
        [0, 1].map(|k: usize| level[k] + (ball[k] - level[k]) * self.curve)
    }

    /// One call: both sticks (x to the right, y ahead), the settings' `way`, and the character's own speed (m/s). How far
    /// the view's heading turns (radians, left positive).
    pub fn step(&mut self, now_us: u64, [right, left]: [[f32; 2]; 2], way: Way, speed: f32) -> f32 {
        let dt = self.pace.call(now_us);
        let speed = if speed.is_finite() { speed } else { 0.0 };
        self.curve = way.curve;
        self.gait(speed, dt);
        let [x, y] = asked(right, power(way.rate));
        // (From here on `y` is up over the character.)
        let y = if way.games { -y } else { y };
        let held = x != 0.0 || y != 0.0;
        self.rested_s = if held {
            0.0
        } else {
            (self.rested_s + dt).min(10.0)
        };
        let by_stick = softly(&mut self.speed, -x * way.rate, dt);
        let want = if self.rested_s > AFTER_S {
            come(left, speed).clamp(-way.most, way.most)
        } else {
            0.0
        };
        let t = if held { END_S } else { COME_S };
        let by_itself = go(&mut self.coming, want, t, dt);
        self.rise(y, way, speed, dt);
        let over = self.over;
        let turning = self.turning();
        let s = &mut self.seen;
        if turning || held {
            s.turned_s += dt;
            s.most = s.most.max(self.speed[1].abs());
            (s.low, s.high) = (s.low.min(over), s.high.max(over));
        }
        s.came += by_itself.abs();
        by_stick + by_itself
    }

    /// The view goes up over the character by what the stick asks for (`y`), or back to its height.
    fn rise(&mut self, y: f32, way: Way, speed: f32, dt: f32) {
        self.homing &= y == 0.0;
        let back = LEVEL - self.over;
        let rate = way.rate * UP_PART;
        let room = if y > 0.0 {
            HIGH - self.over
        } else {
            self.over - LOW
        };
        let want = if self.homing {
            (back / HOME_S).clamp(-rate, rate)
        } else {
            y * rate * (room / SOFT).clamp(0.0, 1.0)
        };
        let mut up = softly(&mut self.rising, want, dt);
        let want = if self.rested_s > AFTER_S && !self.homing {
            (back * BACK * part(MOVES, speed)).clamp(-way.most, way.most)
        } else {
            0.0
        };
        let t = if y != 0.0 || self.homing {
            END_S
        } else {
            BACK_S
        };
        up += go(&mut self.backing, want, t, dt);
        if up != 0.0 {
            self.over = (self.over + up).clamp(LOW, HIGH);
        }
        if self.homing && back.abs() < HOME {
            (self.homing, self.rising, self.over) = (false, [0.0; 2], LEVEL);
        }
    }

    /// The ball's radius for the character's `speed`.
    fn gait(&mut self, speed: f32, dt: f32) {
        let [still, walk, run] = GAITS;
        self.sprints = speed > SPRINT[usize::from(self.sprints)];
        let want = if speed < still {
            // (As the game's: it stays where the last step left it.)
            self.far[1]
        } else if self.sprints {
            FAR[3]
        } else {
            FAR[1] + (FAR[2] - FAR[1]) * part([walk, run], speed)
        };
        let goes = 1.0 - libm::expf(-dt / FAR_S);
        self.far[0] += (want - self.far[0]) * goes;
        self.far[1] += (self.far[0] - self.far[1]) * goes;
        if self.far.iter().all(|f| (f - want).abs() < 1e-3) {
            self.far = [want; 2];
        }
    }

    /// The view's height over the character's eyes and its way behind them (m). The settings move it from where it is as
    /// they come: the distance by as many times, the height by as much.
    pub fn level(&self, shape: Shape) -> (f32, f32) {
        let far = (self.far[1] * shape.distance / third::DISTANCE.2).min(third::DISTANCE.1);
        let [up, back] = self.on_ball();
        let far = if -up * far > GROUND {
            GROUND / -up
        } else {
            far
        };
        let point = POINT + shape.height - third::HEIGHT.2;
        (point + far * up, far * back)
    }

    /// The view's place from the character's eyes (world axes, m) for its `heading`, with no wall in the way.
    pub fn place(&self, heading: f32, shape: Shape) -> Vec3 {
        let (high, far) = self.level(shape);
        // (The side as it always came, 0.30, is nobody's choice: the menu wrote it with the others, and it is read with
        // every start. With this stick the character is in the middle then.)
        let side = if (shape.side - third::SIDE.2).abs() < 1e-3 {
            0.0
        } else {
            shape.side
        };
        crate::clearway::turned(Vec3::new(side, -far, high), heading)
    }

    /// A line for the log once the stick rests, now and then.
    pub fn told(&mut self, now_us: u64, rate: f32) -> Option<String> {
        let s = self.seen;
        if s.turned_s <= 0.0
            || self.turning()
            || self.rested_s == 0.0
            || now_us.saturating_sub(s.told_us) < TELL_US
        {
            return None;
        }
        self.seen = Seen::from(now_us);
        Some(alloc::format!(
            "vr third stick: smooth: {:.1} s with the stick, at most {:.0} deg a second round the character ({:.0} at its end), {:.0} to {:.0} deg over them ({:.0} is level); came round behind by itself {:.0} deg; {:.2} m off now",
            s.turned_s,
            s.most.to_degrees(),
            rate.to_degrees(),
            s.low.to_degrees(),
            s.high.to_degrees(),
            LEVEL.to_degrees(),
            s.came.to_degrees(),
            self.far[1]
        ))
    }
}

/// (`third_tilt`) The view tilts a little towards the character as the stick takes it over or under them, by the stick's
/// way alone: it is of the heading the view hangs from, under the head's own turn. Where it does not belong it
/// goes, and it comes again, over a moment.
#[derive(Clone, Copy, Debug)]
pub struct Tilt {
    last_us: u64,
    /// The part of the way it tilts by, eased twice: no edge at either end.
    part: [f32; 2],
}

impl Tilt {
    pub const NEW: Self = Self {
        last_us: 0,
        part: [0.0; 2],
    };

    /// One call: the `part` it is to be (`None`: it does not belong here), the `most` (radians) and how far the stick
    /// has `lifted` the view. The tilt (radians, up positive).
    pub fn step(&mut self, now_us: u64, part: Option<f32>, most: f32, lifted: f32) -> f32 {
        let dt = (now_us.saturating_sub(self.last_us) as f32 / 1_000_000.0).min(0.1);
        self.last_us = now_us;
        let want = part.filter(|p| p.is_finite()).unwrap_or(0.0);
        let goes = 1.0 - libm::expf(-dt / TILT_S);
        self.part[0] += (want - self.part[0]) * goes;
        self.part[1] += (self.part[0] - self.part[1]) * goes;
        if self.part.iter().all(|p| (p - want).abs() < 1e-3) {
            self.part = [want; 2];
        }
        let by = -lifted * self.part[1];
        if by.is_finite() {
            bent(by, most)
        } else {
            0.0
        }
    }
}

/// `by`, never further than `most`: as it is up to [`TILT_BENDS`] of that, and from there on slower and slower.
fn bent(by: f32, most: f32) -> f32 {
    let (len, free) = (by.abs(), most * TILT_BENDS);
    if most.is_nan() || most <= 0.0 {
        0.0
    } else if len <= free {
        by
    } else {
        let left = most - free;
        let to = free + left * (1.0 - libm::expf(-(len - free) / left));
        libm::copysignf(to.min(most), by)
    }
}

/// How far out the walls let the view be. A wall it comes to takes it in as it comes; one that is suddenly in the way by
/// more than [`SUDDEN_M`] does so only when it still is after [`LASTS_US`]: a post the view goes past is no wall.
#[derive(Clone, Copy, Debug)]
pub struct Reach {
    len: Option<f32>,
    /// It was as far off as it was to be (m): with no wall it goes along with that.
    full: f32,
    short_us: u64,
}

const SUDDEN_M: f32 = 0.4;
const LASTS_US: u64 = 120_000;

impl Reach {
    pub const NEW: Self = Self {
        len: None,
        full: f32::INFINITY,
        short_us: 0,
    };

    /// One call: how far off the view is to be and how far the way is free (m).
    pub fn step(&mut self, now_us: u64, full: f32, free: f32, dt: f32) -> f32 {
        let may = if free.is_finite() {
            free.clamp(0.0, full)
        } else {
            full
        };
        let len = match self.len {
            Some(was) if may < was - SUDDEN_M => {
                if self.short_us == 0 {
                    self.short_us = now_us.max(1);
                }
                if now_us.saturating_sub(self.short_us) < LASTS_US {
                    self.len = Some(was.min(full));
                    return was.min(full);
                }
                may
            }
            Some(was) if was >= self.full && may >= full => full,
            Some(was) => crate::clearway::out_slowly(was, may, dt),
            None => may,
        };
        self.short_us = 0;
        self.len = Some(len);
        self.full = full;
        len
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPE: Shape = Shape {
        distance: third::DISTANCE.2,
        height: third::HEIGHT.2,
        side: third::SIDE.2,
    };
    /// As it comes, but 110 degrees a second with the stick ([`TURN`] is less now) and 20 by itself, but that the stick ahead is up over the character
    /// in most of these (`third_updown = "over"`).
    const CALM: Way = Way {
        rate: 1.919_862_2,
        most: 0.349_065_85,
        curve: CURVE.2,
        games: false,
    };
    /// As near to the game as the settings go.
    const GAME: Way = Way {
        rate: 2.914_7,
        most: 1.047_2,
        curve: 1.0,
        games: false,
    };
    const NO: [f32; 2] = [0.0; 2];
    const AHEAD: [f32; 2] = [0.0, 1.0];

    struct Play {
        o: Orbit,
        now: u64,
        way: Way,
        every: fn(usize) -> u64,
    }

    impl Play {
        fn new(way: Way) -> Self {
            let mut p = Play {
                o: Orbit::NEW,
                now: 1_000_000,
                way,
                every: |_| 25_000,
            };
            p.go(60, NO, NO, 0.0);
            p
        }

        /// `n` calls with the sticks held so: the turn of each.
        fn go(&mut self, n: usize, right: [f32; 2], left: [f32; 2], speed: f32) -> Vec<f32> {
            (0..n)
                .map(|i| {
                    self.now += (self.every)(i);
                    self.o.step(self.now, [right, left], self.way, speed)
                })
                .collect()
        }

        /// The turn's speed now (degrees a second).
        fn turn(&self) -> f32 {
            (self.o.speed[1] + self.o.coming).to_degrees()
        }
    }

    /// How much higher the view is (m) and how much further over them (radians) after the stick was pushed ahead by `push`.
    fn pushed(push: f32, way: Way) -> [f32; 2] {
        let mut p = Play::new(way);
        let (high, _) = p.o.level(SHAPE);
        p.go(60, [0.0, push], NO, 0.0);
        [p.o.level(SHAPE).0 - high, p.o.lifted()]
    }

    #[test]
    fn a_light_push_is_as_fast_as_the_recorded_camera() {
        // (run 53: how far the stick was pushed, held for a while, and degrees a second)
        for (push, side) in [(0.70, 45.5), (0.68, 42.0), (1.0, 167.0)] {
            let mut p = Play::new(GAME);
            p.go(60, [-push, 0.0], NO, 0.0);
            assert!(
                (p.turn() - side).abs() < 0.25 * side,
                "{push}: {}",
                p.turn()
            );
        }
        // So it is with a slower end; and there is no flat end: more is faster to the last.
        for deg in [80.0f32, TURN, 110.0] {
            let way = Way {
                rate: deg.to_radians(),
                ..CALM
            };
            let at = |push: f32| {
                let mut p = Play::new(way);
                p.go(60, [-push, 0.0], NO, 0.0);
                p.turn()
            };
            assert!((at(0.68) - 48.0).abs() < 8.0, "{deg}: {}", at(0.68));
            assert!(at(0.9) > at(0.8) + 5.0 && at(0.97) > at(0.9) + 5.0);
            assert!((at(1.0) - deg).abs() < 0.5);
        }
        assert!(power(0.0).is_finite() && power(10.0) == POWER[1]);
    }

    #[test]
    fn it_starts_and_stops_softly() {
        let mut p = Play::new(CALM);
        let d = p.go(24, [1.0, 0.0], NO, 0.0);
        let full = -CALM.rate * 0.025;
        // Something of it in the very first picture, a little, and nearly all after 0.35 s.
        assert!(d[0] / full > 0.01 && d[0] / full < 0.15, "{d:?}");
        assert!(d.windows(2).all(|w| w[1] <= w[0] + 1e-6), "{d:?}");
        assert!(
            d[13] / full > 0.9 && (d[23] / full - 1.0).abs() < 0.02,
            "{d:?}"
        );
        // No picture's step differs by more than a quarter of the whole from the one before.
        assert!(d.windows(2).all(|w| (w[1] - w[0]) / full < 0.25));
        // Let go of, it runs on by some 10 degrees, most of that in a fifth of a second, and rests.
        let d = p.go(40, NO, NO, 0.0);
        let on: f32 = d.iter().sum();
        assert!(
            (6.0..14.0).contains(&-on.to_degrees()),
            "{}",
            on.to_degrees()
        );
        assert!(
            d[0] / full < 1.0 && d[0] / full > 0.6 && d[9] / full < 0.1,
            "{d:?}"
        );
        assert!(!p.o.turning() && d[39] == 0.0);
    }

    #[test]
    fn the_steps_are_even_where_the_pictures_are_not() {
        let mut p = Play::new(CALM);
        p.every = |i| [28_000, 35_000, 31_000, 26_000, 37_000][i % 5];
        p.go(60, NO, NO, 0.0);
        let d = p.go(60, [-1.0, 0.0], NO, 0.0);
        for w in d[20..].windows(2) {
            assert!(w[0] > 0.0 && (w[1] / w[0] - 1.0).abs() < 0.04, "{w:?}");
        }
        // And so are the places: on one circle round the eyes, at one height.
        let (mut heading, mut last) = (0.3f32, None::<(f32, f32)>);
        for d in &d[20..] {
            heading += d;
            let p = p.o.place(heading, SHAPE);
            let flat = libm::hypotf(p.x, p.y);
            if let Some((f, z)) = last {
                assert!((flat - f).abs() < 1e-4 && p.z == z);
            }
            last = Some((flat, p.z));
        }
    }

    #[test]
    fn with_all_of_the_curve_its_path_is_the_recorded_camera_s() {
        // (run 53: the game's pitch, the ball's radius there, and the camera behind and over the character's middle, m)
        for (pitch, far, back, up) in [
            (-41.7f32, 2.35, 1.74, 1.96),
            (-36.9, 2.35, 1.88, 1.78),
            (-25.0, 2.35, 2.14, 1.36),
            (-20.2, 2.35, 2.21, 1.17),
            (-10.9, 2.35, 2.30, 0.81),
            (-3.1, 2.35, 2.34, 0.52),
            (7.7, 2.35, 2.32, 0.10),
            (-7.9, 2.61, 2.59, 0.74),
            (-8.4, 3.08, 3.04, 0.83),
            (-17.1, 3.08, 3.03, 1.29),
            (-12.5, 2.07, 2.03, 0.81),
        ] {
            let mut p = Play::new(GAME);
            (p.o.over, p.o.far) = (-pitch.to_radians(), [far; 2]);
            let v = p.o.place(0.0, SHAPE);
            let (b, u) = (-v.y, v.z + 0.66);
            assert!(
                (b - back).abs() < 0.12 && (u - up).abs() < 0.06,
                "{pitch}: {b} {u}, seen {back} {up}"
            );
            // It looks at the same point from there.
            assert!((p.o.lifted() + pitch.to_radians() + LEVEL).abs() < 1e-4);
        }
    }

    #[test]
    fn with_less_of_the_curve_it_goes_less_far_over_and_keeps_its_distance() {
        let at = |curve: f32, over: f32| {
            let mut p = Play::new(Way { curve, ..CALM });
            p.o.over = over;
            (p.o.level(SHAPE), p.o.lifted())
        };
        let (level, none) = at(0.7, LEVEL);
        assert!(none.abs() < 1e-5);
        let ((high, far), lifted) = at(0.7, HIGH);
        let ((ball_high, ball_far), ball) = at(1.0, HIGH);
        // Less high, further behind, and the view tilts less: still to the same point.
        assert!(high < ball_high - 0.3 && far > ball_far + 0.2 && lifted < ball - 0.15);
        assert!((libm::atan2f(high - POINT, far) - LEVEL - lifted).abs() < 1e-5);
        assert!(libm::hypotf(high - POINT, far) > 0.9 * FAR[0]);
        // None of it: it stays where it is and level.
        let ((high, far), lifted) = at(0.0, HIGH);
        assert!((high - level.0).abs() < 1e-5 && (far - level.1).abs() < 1e-5);
        assert!(lifted.abs() < 1e-5);
    }

    #[test]
    fn the_character_is_in_the_middle_but_for_a_side_that_was_chosen() {
        let x = |side: f32| Play::new(CALM).o.place(0.0, Shape { side, ..SHAPE }).x;
        // What the menu saved before is the old normal value, and counts as none.
        assert_eq!([x(0.3), x(0.0)], [0.0; 2]);
        for side in [-0.3, 0.1, 0.25, 0.4] {
            assert_eq!(x(side), side);
        }
        // The distance and the height move it.
        let p = Play::new(CALM);
        let moved = Shape {
            distance: 2.0 * SHAPE.distance,
            height: SHAPE.height + 0.2,
            ..SHAPE
        };
        let (a, b) = (p.o.place(0.0, SHAPE), p.o.place(0.0, moved));
        assert!((b.y / a.y - 2.0).abs() < 1e-4);
        assert!((b.z - a.z - 0.2 - FAR[0] * libm::sinf(LEVEL)).abs() < 1e-4);
    }

    #[test]
    fn it_never_goes_lower_than_a_hip() {
        // The character's eyes are 1.67 m over the ground.
        for (curve, speed) in [(0.7, 0.0), (0.7, 5.5), (1.0, 5.5)] {
            let mut p = Play::new(Way { curve, ..CALM });
            p.go(200, NO, AHEAD, speed);
            p.go(200, [0.0, -1.0], NO, speed);
            assert!((p.o.over - LOW).abs() < 0.03);
            let (high, far) = p.o.level(SHAPE);
            assert!(1.67 + high > 0.78, "{curve} {speed}: {high}");
            // And with the curve as it comes it is not taken nearer there.
            assert!(far > 0.9 * p.o.far[1] || curve == 1.0);
        }
        // Nor with the distance at its most.
        let mut p = Play::new(CALM);
        p.o.over = LOW;
        let (high, far) = p.o.level(Shape {
            distance: third::DISTANCE.1,
            ..SHAPE
        });
        assert!(1.67 + high > 0.78 && far > 2.5);
    }

    #[test]
    fn its_distance_changes_little_and_slowly() {
        let mut p = Play::new(CALM);
        // Standing it stays, whatever the last was.
        p.go(40, NO, NO, 0.2);
        assert_eq!(p.o.far[1], FAR[0]);
        let mut last = p.o.far[1];
        for (speed, far) in [(1.7, FAR[1]), (5.5, FAR[2]), (7.0, FAR[3]), (5.2, FAR[3])] {
            for _ in 0..240 {
                p.go(1, NO, AHEAD, speed);
                // (Under 0.3 m a second, at 40 pictures of it.)
                assert!((p.o.far[1] - last).abs() < 0.0075);
                last = p.o.far[1];
            }
            assert!((last - far).abs() < 0.01, "{speed}: {last}");
        }
        p.go(200, NO, NO, 0.0);
        assert!((p.o.far[1] - FAR[3]).abs() < 0.01);
    }

    #[test]
    fn moving_it_goes_back_to_its_height_slowly_and_standing_it_stays() {
        // Standing, 8 s: not at all.
        for over in [0.6, -0.2] {
            let mut p = Play::new(CALM);
            p.o.over = over;
            p.go(320, NO, NO, 0.0);
            assert_eq!((p.o.over, p.o.coming), (over, 0.0));
        }
        for speed in [1.7, 5.5] {
            let mut p = Play::new(CALM);
            p.go(30, AHEAD, AHEAD, speed);
            // The stick let go of: it stays there for a moment, but for its own soft stop.
            p.go(12, NO, AHEAD, speed);
            let up = p.o.over;
            assert!(up > LEVEL + 0.3, "{up}");
            p.go(18, NO, AHEAD, speed);
            assert!((p.o.over - up).abs() < 0.01);
            // Then back, half of it in some two seconds, never by more than the setting, and with no jolt.
            let (mut last, mut was) = (p.o.over, 0.0);
            for i in 0..320 {
                p.go(1, NO, AHEAD, speed);
                let by = (last - p.o.over) / 0.025;
                assert!((-5e-3..=CALM.most + 1e-3).contains(&by), "{i}: {by}");
                assert!((by - was).abs() < 0.03, "{i}: {was} {by}");
                (last, was) = (p.o.over, by);
                if i == 60 {
                    assert!(last > LEVEL + 0.45 * (up - LEVEL));
                }
            }
            assert!((last - LEVEL).abs() < 0.03, "{last}");
        }
        // And nothing by itself where that is not wanted.
        let mut p = Play::new(Way { most: 0.0, ..CALM });
        p.o.over = 0.5;
        let d = p.go(200, NO, [0.5, 0.8], 5.5);
        assert!(d.iter().all(|d| *d == 0.0) && p.o.over == 0.5);
    }

    #[test]
    fn it_comes_round_behind_who_runs_slower_than_the_recorded_one() {
        // (run 53: the left stick held so for a second and more, the speed, and degrees a second)
        for (left, speed, seen) in [
            ([0.29, 0.95], 5.5, -13.0f32),
            ([0.35, 0.94], 5.1, -19.0),
            ([-0.38, 0.93], 5.5, 18.5),
            ([0.40, 0.92], 7.0, -22.0),
            ([0.87, 0.48], 5.1, -44.0),
        ] {
            let mut p = Play::new(CALM);
            p.go(160, NO, left, speed);
            let part = p.turn() / seen;
            assert!((0.25..0.75).contains(&part), "{left:?}: {}", p.turn());
            assert!(p.turn().abs() < 20.01);
        }
        // Ahead, back, hardly pushed or standing: not at all; walking little.
        for (left, speed) in [
            ([0.0, 1.0], 5.0),
            ([0.1, 1.0], 5.0),
            ([0.3, -1.0], 5.0),
            ([-0.35, 0.94], 0.2),
            ([-0.15, 0.2], 5.0),
        ] {
            let d = Play::new(CALM).go(60, NO, left, speed);
            assert!(d.iter().all(|d| *d == 0.0), "{left:?} {speed}");
        }
        let mut p = Play::new(CALM);
        p.go(160, NO, [-0.5, 0.87], 1.7);
        assert!((1.0..5.0).contains(&p.turn()), "{}", p.turn());
    }

    #[test]
    fn the_right_stick_ends_what_it_does_by_itself() {
        let bend = [-0.5, 0.87];
        let mut p = Play::new(CALM);
        p.o.over = 0.5;
        p.go(60, NO, bend, 5.0);
        assert!(p.o.coming > 0.15 && p.o.backing < -0.1);
        p.go(24, [0.0, 0.7], bend, 5.0);
        assert!(p.o.coming == 0.0 && p.o.backing == 0.0 && p.o.rising[1] > 0.0);
        // Let go of, it begins again after a moment and with no jolt: a twentieth of a degree more from picture to picture.
        let d = p.go(80, NO, bend, 5.0);
        assert!(d[..30].iter().all(|d| *d == 0.0) && d[79] > 0.0);
        assert!(d.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] < 0.0009));
        p.o.stop();
        assert!(!p.o.turning());
        let now = p.now + 25_000;
        assert!(p.o.step(now, [[f32::NAN, 1.0], NO], CALM, f32::NAN) == 0.0);
        assert!(p.o.place(0.0, SHAPE).is_finite());
    }

    #[test]
    fn up_and_down_it_stops_softly_at_its_ends() {
        let mut p = Play::new(GAME);
        for (push, end) in [(1.0, HIGH), (-1.0, LOW)] {
            // (The thumb a little to the side, as in run 54.)
            let d = p.go(300, [0.2, 0.6 * push], NO, 0.0);
            assert!(d.iter().all(|d| *d == 0.0), "nothing to the side");
            p.go(200, [0.2, push], NO, 0.0);
            assert!((p.o.over - end).abs() < 0.03, "{}", p.o.over);
        }
    }

    #[test]
    fn as_in_the_game_the_stick_ahead_looks_up_from_lower_down() {
        // (`third_updown = "game"`, as it comes.)
        let way = Way {
            games: true,
            ..CALM
        };
        let (ahead, back) = (pushed(1.0, way), pushed(-1.0, way));
        assert!(ahead[0] < -0.3 && ahead[1] < -0.1, "{ahead:?}");
        // Back: higher, and the view looks down at them.
        assert!(back[0] > 0.3 && back[1] > 0.2, "{back:?}");
        // To the sides nothing is turned round.
        let side = |way: Way| Play::new(way).go(20, [1.0, 0.0], NO, 0.0);
        assert_eq!(side(way), side(CALM));
    }

    #[test]
    fn the_other_way_round_the_stick_ahead_goes_up_over_the_character() {
        // (`third_updown = "over"`.)
        let (ahead, back) = (pushed(1.0, CALM), pushed(-1.0, CALM));
        assert!(ahead[0] > 0.3 && ahead[1] > 0.2, "{ahead:?}");
        assert!(back[0] < -0.3 && back[1] < -0.1, "{back:?}");
    }

    #[test]
    fn up_and_down_reads_as_written() {
        assert_eq!(updown(" \"over\" "), Some(false));
        assert_eq!(updown("Game"), Some(true));
        assert_eq!(["encima", "juego"].map(updown), [Some(false), Some(true)]);
        assert_eq!(updown("up"), None);
        // With nothing said it is the game's.
        assert!(crate::Config::DEFAULT.third_updown_game);
    }

    #[test]
    fn going_round_does_not_lift_the_view() {
        let at = |deg: f32, push: f32| {
            let (s, c) = (libm::sinf(deg.to_radians()), libm::cosf(deg.to_radians()));
            asked([push * c, push * s], power(CALM.rate))
        };
        // To the side, up to some 28 degrees off it, at any push: only round.
        for deg in [-28.0, -15.0, 0.0, 10.0, 20.0, 28.0] {
            for push in [0.3, 0.6, 0.8, 1.0] {
                let [x, y] = at(deg, push);
                assert!(x > 0.0 && y == 0.0, "{deg} {push}: {y}");
            }
        }
        // A light push up or down does nothing, a meant one does, and all the way is all of it.
        assert_eq!(at(90.0, 0.28)[1], 0.0);
        assert!((0.1..0.5).contains(&at(90.0, 0.6)[1]));
        assert!(at(90.0, 1.0)[1] > 0.999 && at(-90.0, 1.0)[1] < -0.999);
        // Across it does both, and grows without a step.
        let [x, y] = at(45.0, 1.0);
        assert!(x > 0.5 && (0.2..0.8).contains(&y), "{x} {y}");
        let mut last = 0.0;
        for deg in 0..=90 {
            let up = at(deg as f32, 1.0)[1];
            assert!(up >= last && up - last < 0.07, "{deg}: {last} {up}");
            last = up;
        }
    }

    #[test]
    fn recentred_it_goes_back_to_its_height() {
        let mut p = Play::new(CALM);
        p.go(40, AHEAD, NO, 0.0);
        p.go(30, NO, NO, 0.0);
        let mut last = p.o.over;
        assert!(last > LEVEL + 0.3);
        p.o.home();
        for _ in 0..200 {
            p.go(1, NO, NO, 0.0);
            // Never lower than it belongs by more than a degree, and no step of more than 2.
            assert!(p.o.over > LEVEL - 0.017 && (p.o.over - last).abs() < 0.035);
            last = p.o.over;
        }
        assert!(last == LEVEL && !p.o.homing);
        // The stick takes it from there, at any time.
        p.go(30, AHEAD, NO, 0.0);
        p.o.home();
        p.go(30, AHEAD, NO, 0.0);
        assert!(p.o.over > LEVEL + 0.3 && !p.o.homing);
    }

    #[test]
    fn the_view_tilts_a_little_to_the_character_and_never_far() {
        let most = 15f32.to_radians();
        let (mut t, mut now) = (Tilt::NEW, 1_000_000);
        let mut step = |part: Option<f32>, lifted: f32| {
            now += 31_000;
            t.step(now, part, most, lifted)
        };
        // At the height of the settings it is level.
        (0..60).for_each(|_| assert_eq!(step(Some(0.4), 0.0), 0.0));
        // Over the character it looks down, under them up, by that part.
        assert!((step(Some(0.4), 0.3) + 0.12).abs() < 1e-5);
        assert!((step(Some(0.4), -0.3) - 0.12).abs() < 1e-5);
        // In aiming, or in a car, it goes: no step of more than 2 degrees, and all of it.
        let mut last = step(Some(0.4), 0.47);
        for _ in 0..60 {
            let is = step(None, 0.47);
            assert!(is >= last && is - last < 0.035, "{last} {is}");
            last = is;
        }
        assert_eq!(last, 0.0);
        assert!(step(Some(0.4), 0.47) > -0.02);
        // However much is asked for, no further than the most, and always a little more for more.
        let mut last = 0.0;
        for i in 1..100 {
            let is = bent(0.02 * i as f32, most);
            assert!(is >= last && is <= most, "{is}");
            last = is;
        }
        assert_eq!((bent(0.3, 0.0), bent(-0.1, most)), (0.0, -0.1));
        assert_eq!(Tilt::NEW.step(5, Some(f32::NAN), most, f32::NAN), 0.0);
    }

    #[test]
    fn a_post_is_no_wall() {
        let (mut r, mut now) = (Reach::NEW, 1_000_000);
        let mut step = |free: f32| {
            now += 31_000;
            r.step(now, 2.5, free, 0.031)
        };
        assert_eq!(step(9.0), 2.5);
        // Past a post: two pictures.
        assert_eq!([step(1.0), step(1.1), step(2.5)], [2.5; 3]);
        // A wall it comes to along the circle: with it at once.
        assert_eq!([step(2.3), step(2.1), step(1.9)], [2.3, 2.1, 1.9]);
        // Round a corner: in after a moment, and out again slowly.
        let d: Vec<f32> = (0..6).map(|_| step(0.8)).collect();
        assert_eq!((d[0], d[5]), (1.9, 0.8));
        let out = step(2.5);
        assert!(out > 0.8 && out < 1.0, "{out}");
        assert!(step(f32::NAN) > out);
        // With no wall it goes out with the view's own way at once, as far as that is.
        let mut r = Reach::NEW;
        for (i, full) in [2.5, 2.52, 2.55, 2.5].into_iter().enumerate() {
            assert_eq!(r.step(1 + 31_000 * i as u64, full, 9.0, 0.031), full);
        }
    }

    #[test]
    fn it_tells_once_the_stick_rests() {
        let mut p = Play::new(CALM);
        p.now += 20_000_000;
        p.go(40, [1.0, 0.0], NO, 0.0);
        assert!(p.o.told(p.now, CALM.rate).is_none());
        p.go(60, NO, NO, 0.0);
        let line = p.o.told(p.now, CALM.rate).unwrap();
        assert!(line.contains("at most 110 deg a second"), "{line}");
        assert!(p.o.told(p.now + 30_000_000, CALM.rate).is_none());
    }
}
