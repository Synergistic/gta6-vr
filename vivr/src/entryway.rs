//! Getting into a car in first person: through the door's opening, unseen once, and the cut from behind.
//!
//! Run 61, three faults at a car's door:
//! * "the camera went above the roof briefly": the view had stood over the phone that copied the key and
//!   went in with the character from there, half a metre over the seat's eyes, which is 30 cm over the
//!   roof. Now it comes down to the height of the seat's eyes beside the car, and goes in only then
//!   ([`Opening`]).
//! * "my hands appeared/disappeared/reappeared": the character was drawn as it sat, and not again as the
//!   view had some way to go. Now it stays hidden until the view is there, and is shown once ([`Unseen`]).
//! * From the view behind the character she was seen from within for two pictures: the cut waits until she
//!   is hidden ([`Cut`]).
//! * Run 62, "sometimes the door closes before the camera makes it into the cockpit": the view waited beside
//!   the car with the character, which the game then takes to the seat in under half a second. Now it goes in
//!   as the door opens, and the faster the less it is ahead of the character ([`Lead`]).
//!
//! Only arithmetic here; what it is fed with is lib.rs' (`Frame::opening_now`, `leave_now`, `third_decide`).

use viper_rt::math::Vec3;

/// The roof's underside is this far (m) under the top of the vehicle's box and a little over the eyes: where
/// the eyes are in a seat not known yet. (Run 61: the roof 17 cm over the eyes, measured in the seat.)
const UNDER_TOP_M: f32 = 0.22;
/// ... but never higher than this (m) over the character's own place as it stands beside the car: a rack on
/// the roof, a lorry.
const STANDS_M: f32 = 0.48;
/// The eyes of a seat not known are so far ahead of the vehicle's middle (m): the character stands at the door's
/// handle, about this far behind them, and they are within these; a door further back is told by the first. And
/// so far from its middle line. (Run 63: they were taken to be level with the character, and the view waited
/// behind the headrest, 39 and 59 cm from its place, until the character sat. Too far ahead is by the
/// wheel, where nothing is in the way.)
const SEAT_Y_M: f32 = 0.10;
const HANDLE_M: f32 = 0.40;
const SEAT_YS_M: [f32; 2] = [0.0, 0.30];
const SEAT_X_M: f32 = 0.40;
/// The view waits this far (m) within the side of the box (the mirrors and the door's own depth are in it) ...
const SKIN_M: f32 = 0.10;
const HOLD_M: [f32; 2] = [0.75, 1.30];
/// ... until it is no more than this (m) over the seat's eyes; over the next centimetres it is let in by degrees.
const OVER_M: f32 = 0.05;
const RAMP_M: f32 = 0.08;
/// This far (m) within the side it is in the car, and nothing of this holds it any more, unless it is this far
/// (m) over the seat's eyes: over the roof.
const IN_M: f32 = 0.20;
const ROOF_M: f32 = 0.30;
/// Further back than this (m) from the seat's eyes are its headrest and the pillar behind the door: the view goes
/// forward along the side first; over so much more by degrees.
const BACK_M: f32 = 0.0;
const BACK_RAMP_M: f32 = 0.20;
/// The place to go in by is so far (m) ahead of the seat's eyes. (Run 64: level with them, the door's rear frame
/// and the headrest beside the view, was "still got me in the back seat".)
const AHEAD_M: f32 = 0.15;
/// A character this far (m) behind the front seat is at another door.
const REAR_M: f32 = 1.0;
/// The ends of the car (m from the middle): on the way round them nothing is held.
const ENDS_M: f32 = 1.6;

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The opening of a car's door, in the car's axes (right, ahead, up; m).
#[derive(Clone, Copy, Debug)]
pub struct Opening {
    /// Where the eyes will be in the seat; known from an earlier ride in the model, or reckoned from the box.
    pub seat: Vec3,
    pub known: bool,
    /// Beside the car: so far from its middle line.
    pub beside: f32,
    /// The front door: the character does not stand at one behind it.
    front: bool,
}

impl Opening {
    /// `lo`, `hi`: the vehicle's box. `root`: the character's own place. `seat`: the eyes' place in the seat,
    /// if that is known.
    pub fn of(lo: Vec3, hi: Vec3, root: Vec3, seat: Option<Vec3>) -> Option<Opening> {
        let known = seat.filter(|s| s.is_finite());
        let seat = known.unwrap_or(Vec3::new(
            SEAT_X_M,
            (root.y + HANDLE_M).clamp(SEAT_YS_M[0], SEAT_YS_M[1]),
            (hi.z - UNDER_TOP_M).min(root.z + STANDS_M),
        ));
        let front = known.map_or(SEAT_Y_M, |s| s.y) - REAR_M;
        let half = hi.x.max(-lo.x) - SKIN_M;
        (seat.is_finite() && half.is_finite() && root.is_finite()).then_some(Opening {
            seat,
            known: known.is_some(),
            beside: half.clamp(HOLD_M[0], HOLD_M[1]),
            front: root.y > front,
        })
    }

    /// The eyes' place in the front seat on the side of `q`; none for a character at another door.
    pub fn place(&self, q: Vec3) -> Option<Vec3> {
        let x = self.seat.x.abs().max(0.25);
        let x = if q.x < 0.0 { -x } else { x };
        self.front.then_some(Vec3::new(x, self.seat.y, self.seat.z))
    }

    /// The eye at `q` is not in the car yet.
    pub fn outside(&self, q: Vec3) -> bool {
        q.x.abs() > self.beside - IN_M
    }

    /// [`Opening::way`] for a player whose head is `lean` from where the view counts it from ([`Glide::lean`], as
    /// it was when the way in began): the eyes themselves go through the door, and to the seat, where the head's
    /// place is counted anew. (Run 64: with the phone in the own hand nothing takes up a lean or a step to a
    /// side. At the left door a lean to the right is towards the rear, at the right one towards the front.)
    ///
    /// [`Glide::lean`]: crate::doorway::Glide::lean
    pub fn way_of(&self, q: Vec3, lean: Vec3, goal: Vec3, near: bool) -> Vec3 {
        let lean = if lean.is_finite() {
            lean
        } else {
            Vec3::new(0.0, 0.0, 0.0)
        };
        self.way(q + lean, goal, false, near) - lean
    }

    /// Where the view at `q` goes now on its way to `goal`. `sure`: that is the seat itself, and no place the
    /// character is carried through. `near`: the character gets in (and does not walk there yet).
    pub fn way(&self, q: Vec3, goal: Vec3, sure: bool, near: bool) -> Vec3 {
        if !(q.is_finite() && goal.is_finite()) || !near || q.y.abs() > ENDS_M {
            return goal;
        }
        // Down first, as soon as the character is at the door.
        let close = if sure {
            1.0
        } else {
            ease((self.beside + 0.60 - goal.x.abs()) / 0.30)
        };
        let low = if sure {
            goal.z
        } else {
            goal.z.min(self.seat.z)
        };
        let mut to = goal;
        to.z += (low - goal.z) * close;
        let over = q.z - low;
        let inside = !self.outside(q);
        let seat_y = if sure { goal.y } else { self.seat.y };
        if self.front {
            // Level with the seat or a little ahead of it, and in from there. (In the car and carried still:
            // not behind it either.)
            let line = if inside { seat_y } else { seat_y + AHEAD_M };
            to.y += (goal.y.max(line) - goal.y) * close;
        }
        if inside && over <= ROOF_M {
            return to;
        }
        let side = if q.x.abs() > 0.3 { q.x } else { goal.x };
        let side = if side < 0.0 { -1.0 } else { 1.0 };
        let mut k = ease((over - OVER_M) / RAMP_M);
        if self.front && !inside {
            // By the door, not through the pillar behind it or the headrest.
            k = k.max(ease((seat_y - BACK_M - q.y) / BACK_RAMP_M));
        }
        // (Between the side and the cabin, and not over the roof: it stays where it is, and is not sent out.)
        let hold = if over > ROOF_M {
            self.beside
        } else {
            self.beside.min(q.x.abs())
        };
        let x = goal.x * side;
        if x < hold {
            to.x = side * (x + (hold - x) * k);
        }
        to
    }
}

/// The character's own place is no nearer the eyes' than this (m), seen from above, when it sits.
const SITS_M: f32 = 0.20;
/// As far on as the character the view goes with this part of [`crate::doorway::BRISK`]; so much more for each
/// part of the way it is behind.
const EVEN: f32 = 0.9;
const BEHIND: f32 = 2.0;
/// Somebody else is at the wheel, and is pulled out through the same door first: the view goes in once the
/// character has gone this part of its way.
const TAKES: f32 = 0.25;

/// How far the character and the view are on their ways to the seat, from the door's opening on.
#[derive(Clone, Copy, Debug)]
pub struct Lead {
    from: Option<[f32; 2]>,
    /// What is left of the character's way (1 to 0).
    left: f32,
    goes: bool,
}

impl Lead {
    pub const NEW: Lead = Lead {
        from: None,
        left: 1.0,
        goes: false,
    };

    /// The view goes into the seat by itself, and with the character no more.
    pub fn goes(&self) -> bool {
        self.goes
    }

    /// One call: how much the view is to hurry (0 to 1). `open`: the door opens, or the character is in;
    /// `free`: nobody is pulled out first. `root` the character's own place, `q` the view, `seat` where the
    /// eyes will be (all in the car's axes).
    pub fn step(&mut self, open: bool, free: bool, root: Vec3, q: Vec3, seat: Vec3) -> f32 {
        let d = root - seat;
        let now = [libm::hypotf(d.x, d.y) - SITS_M, (q - seat).length()];
        if !open || !now[0].is_finite() || !now[1].is_finite() {
            *self = Lead::NEW;
            return 0.0;
        }
        let from = *self.from.get_or_insert(now.map(|v| v.max(0.3)));
        self.left = (now[0] / from[0]).clamp(0.0, 1.0);
        // (Once on its way it does not turn back for a character that leans out again.)
        self.goes |= free || self.left <= 1.0 - TAKES;
        if !self.goes {
            return 0.0;
        }
        (EVEN + BEHIND * (now[1] / from[1] - self.left)).clamp(0.0, 1.0)
    }
}

/// The character is shown once the view is this near its place (m) and the hands are on the wheel; the hands
/// are waited for no longer than this (us) after it sat, and the view no longer than this.
const THERE_M: f32 = 0.08;
const HANDS_US: u64 = 600_000;
const VIEW_US: u64 = 1_200_000;

/// Hidden for getting in, once: from the first sign until the view is at its place.
#[derive(Clone, Copy, Debug)]
pub struct Unseen {
    on: bool,
    sat: u64,
}

impl Unseen {
    pub const NEW: Unseen = Unseen { on: false, sat: 0 };

    /// One call: whether the character is not to be drawn. `busy`: it gets in, and is hidden for that;
    /// `inside` a vehicle; `left`: how far the view is from its place (m); `hands`: they are on the wheel, or
    /// nothing puts them there.
    pub fn step(&mut self, busy: bool, inside: bool, left: f32, hands: bool, now_us: u64) -> bool {
        if busy {
            *self = Unseen { on: true, sat: 0 };
            return true;
        }
        if !self.on {
            return false;
        }
        if self.sat == 0 {
            self.sat = now_us.max(1);
        }
        let since = now_us.saturating_sub(self.sat);
        let there = left.is_nan() || left < THERE_M;
        self.on = inside && since < VIEW_US && !(there && (hands || since >= HANDS_US));
        self.on
    }
}

/// In for this long (us), the character is shown whatever it does yet.
const IN_US: u64 = 1_000_000;
/// The engine's word (the timer's) is of this vehicle after so long (us).
const ENGINE_US: u64 = 300_000;

/// In the seat and not sitting yet: with the engine running (somebody was at the wheel) the character leans
/// over to push a passenger out, and its arms are to be seen at it. (Run 62, in at 523.189 s and upright 5.8 s
/// later: "hands were just really slow to show up after car jacking someone".) With the engine off it may bend
/// to the wires, and is hidden until it sits, as ever.
#[derive(Clone, Copy, Debug)]
pub struct Leans {
    since: u64,
    /// The engine was off in this getting in: it is for the character to start.
    off: bool,
    shown: bool,
}

impl Leans {
    pub const NEW: Leans = Leans {
        since: 0,
        off: false,
        shown: false,
    };

    /// The character is shown though it does not sit yet.
    pub fn shown(&self) -> bool {
        self.shown
    }

    /// One call. `busy`: it still gets in; `may`: only its arms are drawn (a trunk bent over would be before
    /// the eyes), and whether the engine runs; `task`: the game still takes it in; `left`: how far the view is
    /// from its place (m). Shown once: not hidden again in this getting in.
    pub fn step(
        &mut self,
        busy: bool,
        inside: bool,
        may: (bool, bool),
        task: bool,
        left: f32,
        now_us: u64,
    ) -> bool {
        if !inside || (!busy && !self.shown) {
            *self = Leans::NEW;
            return false;
        }
        if self.since == 0 {
            self.since = now_us.max(1);
        }
        let since = now_us.saturating_sub(self.since);
        let (arms, engine) = may;
        self.off |= !engine && since >= ENGINE_US;
        let long = since >= IN_US;
        self.shown |= busy && arms && engine && !self.off && (long || (!task && left < THERE_M));
        self.shown
    }
}

/// The cut from behind the character to its eyes waits no longer than this (us) for it to be hidden.
const WAIT_US: u64 = 150_000;

/// The view from behind is over at a vehicle's door.
#[derive(Clone, Copy, Debug)]
pub struct Cut {
    since: u64,
}

impl Cut {
    pub const NEW: Cut = Cut { since: 0 };

    /// One call: whether the view stays behind for it. `leaves`: behind, and the view is to be the character's own; `hides`: the character is to be
    /// hidden for that; `hidden`: it is.
    pub fn step(&mut self, leaves: bool, hides: bool, hidden: bool, now_us: u64) -> bool {
        if !leaves {
            *self = Cut::NEW;
            return false;
        }
        if self.since == 0 {
            self.since = now_us.max(1);
        }
        hides && !hidden && now_us.saturating_sub(self.since) < WAIT_US
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doorway::{towards, Axes, Glide, Kind};
    use alloc::vec::Vec;

    const ZERO: Vec3 = Vec3::new(0.0, 0.0, 0.0);
    const CALL_S: f32 = 0.034;
    const CALL: u64 = 34_000;

    /// One getting in by the driver's door, in the car's axes.
    #[derive(Clone, Copy, Debug)]
    struct Car {
        /// Half the width of its box, and its top; the roof's underside; the eyes' place in the seat.
        half: f32,
        top: f32,
        roof: f32,
        seat: Vec3,
        /// The character's own place beside the car, and the view as it sets off.
        root: Vec3,
        view: Vec3,
        known: bool,
        /// The character is carried in between these (s after the view set off), and the game has it inside
        /// from then on.
        climbs: (f32, f32),
        inside: f32,
        /// The view sets off at the button, by the character's walk ([`towards`]).
        soon: bool,
    }

    /// The car of run 61, its key copied: the eyes 0.40 m before the phone and 0.35 m over it; the seat's
    /// 48 cm under them, and the roof 17 cm over those.
    const KEY: Car = Car {
        half: 1.0,
        top: 0.62,
        roof: 0.58,
        seat: Vec3::new(-0.40, -0.20, 0.41),
        root: Vec3::new(-1.40, -0.51, 0.55),
        view: Vec3::new(-1.43, -0.75, 0.89),
        known: false,
        climbs: (1.2, 2.9),
        inside: 1.98,
        soon: false,
    };

    /// The view at every call, and when (s) it was at the seat.
    fn gets_in(c: Car) -> (Vec<Vec3>, f32) {
        let car = Axes {
            id: 7,
            ..Axes::WORLD
        };
        let eyes = Vec3::new(0.0, -0.06, 0.50);
        let (lo, hi) = (
            Vec3::new(-c.half, -2.3, -0.4),
            Vec3::new(c.half, 2.3, c.top),
        );
        let o = Opening::of(lo, hi, c.root, Some(c.seat).filter(|_| c.known)).unwrap();
        let sits = c.seat - eyes;
        let (mut g, mut now) = (Glide::NEW, 1_000_000u64);
        g.begin(Kind::In, c.view, ZERO, c.root, Axes::WORLD, now);
        let (mut seen, mut there) = (Vec::new(), f32::MAX);
        for k in 1..260 {
            let t = k as f32 * CALL_S;
            now += CALL;
            let part = ((t - c.climbs.0) / (c.climbs.1 - c.climbs.0)).clamp(0.0, 1.0);
            let root = c.root + (sits - c.root) * part;
            let ax = if t < c.inside { Axes::WORLD } else { car };
            let climbs = t < c.climbs.1 + 0.3;
            g.frame(ax);
            let q = g.eye(&ax).0;
            let goal = if t < c.inside {
                let eye = g.eye_in(root);
                eye + if c.soon {
                    towards(eye, g.since(now), true)
                } else {
                    ZERO
                }
            } else if climbs {
                // (`entry_tick`: what the seat is taken to be meanwhile.)
                crate::car::seat_ahead(root, Some(sits).filter(|_| c.known)) + eyes
            } else {
                c.seat
            };
            let sure = t >= c.inside && (c.known || !climbs);
            g.step(o.way(q, goal, sure, true), 0.0, root, now);
            seen.push(g.view());
            if (g.view() - c.seat).length() > 0.05 {
                there = f32::MAX;
            } else if there == f32::MAX {
                there = t;
            }
        }
        (seen, there)
    }

    #[test]
    fn the_way_in_is_by_the_door_and_never_over_the_roof() {
        let unlocked = Car {
            view: Vec3::new(-1.17, -0.47, 1.08),
            soon: true,
            ..KEY
        };
        // A van: its seat is as high as the eyes of one who stands beside it.
        let tall = Car {
            half: 1.1,
            top: 1.70,
            roof: 1.55,
            seat: Vec3::new(-0.45, 0.30, 1.15),
            root: Vec3::new(-1.50, 0.10, 0.40),
            view: Vec3::new(-1.35, 0.05, 0.93),
            ..KEY
        };
        let slim = Car {
            view: Vec3::new(-1.30, -0.45, 0.92),
            ..KEY
        };
        let low = Car {
            half: 0.97,
            top: 0.45,
            roof: 0.40,
            seat: Vec3::new(-0.38, -0.15, 0.27),
            ..unlocked
        };
        for (name, c) in [
            ("key", KEY),
            ("slim jim", slim),
            ("unlocked", unlocked),
            ("van", tall),
            ("low", low),
        ] {
            for known in [false, true] {
                for inside in [0.9, 1.98] {
                    let c = Car { known, inside, ..c };
                    let (seen, there) = gets_in(c);
                    let mut was = c.view;
                    let mut vel = ZERO;
                    for (k, p) in seen.iter().enumerate() {
                        // Under the roof wherever it is over the car. (Its edge is within the side.)
                        if p.x.abs() < c.half - 0.15 {
                            assert!(
                                p.z < c.roof - 0.02,
                                "{name} {known} {inside} {k}: {p:?}, the roof at {}",
                                c.roof
                            );
                        }
                        // And no step: 1 m/s, or the character's own pace on top.
                        let v = (*p - was) * (1.0 / CALL_S);
                        assert!(v.length() < 1.5, "{name} {known} {inside} {k}: {v:?}");
                        assert!((v - vel).length() < 0.16, "{name} {known} {inside} {k}");
                        (was, vel) = (*p, v);
                    }
                    assert!(there < 5.0, "{name} {known} {inside}: {there}");
                }
            }
        }
    }

    #[test]
    fn without_the_opening_the_key_cars_way_was_over_the_roof() {
        // (What the log says: half a metre over the seat's eyes as the game had the character inside.)
        let high = KEY.view.z - KEY.seat.z;
        assert!((high - 0.48).abs() < 0.01 && KEY.view.z > KEY.roof + 0.30);
        let o = Opening::of(
            Vec3::new(-1.0, -2.3, -0.4),
            Vec3::new(1.0, 2.3, KEY.top),
            KEY.root,
            None,
        )
        .unwrap();
        // The seat's height reckoned from the box alone is right here to a few centimetres.
        assert!((o.seat.z - KEY.seat.z).abs() < 0.03 && !o.known);
        // Over the car already, it is sent out and not through the roof.
        let to = o.way(Vec3::new(-0.3, 0.0, 0.89), KEY.seat, true, true);
        assert!(to.x < -0.85, "{to:?}");
        // On its way there on foot, or with a number that is none: as it was.
        let far = Vec3::new(-3.0, 0.4, 1.1);
        assert_eq!(o.way(far, far, false, false), far);
        assert_eq!(
            o.way(Vec3::new(f32::NAN, 0.0, 0.0), far, true, true).x,
            far.x
        );
    }

    /// Hidden or not at each call of 34 ms after the character sat, as the view comes in from `left`.
    fn shown(mut left: f32, hands_ms: u64, sits_ms: u64) -> Vec<bool> {
        let (mut u, mut now) = (Unseen::NEW, 1_000_000u64);
        let mut seen = Vec::new();
        for k in 0..120u64 {
            now += CALL;
            let ms = k * CALL / 1000;
            let sat = ms >= sits_ms;
            let hands = ms >= sits_ms + hands_ms;
            if sat {
                left *= 0.92;
            }
            seen.push(u.step(!sat, true, left, hands, now));
        }
        seen
    }

    /// A getting in as the logs have them, in the car's axes: the box's half width and top, the eyes' place in the
    /// seat, the character standing at the door and the view as the door opens at 0 s. The character is taken to
    /// the seat in `burst` s, and is in at `inside`.
    #[derive(Clone, Copy, Debug)]
    struct Door {
        half: f32,
        top: f32,
        seat: Vec3,
        stands: Vec3,
        view: Vec3,
        /// The player's own head from where the view counts it from.
        lean: Vec3,
        known: bool,
        free: bool,
        inside: f32,
        burst: f32,
    }

    /// Run 62: a low car, the view before the phone.
    const LOW: Door = Door {
        half: 1.09,
        top: 1.0,
        seat: Vec3::new(-0.38, 0.0, 0.67),
        stands: Vec3::new(-1.39, -0.55, 0.38),
        view: Vec3::new(-1.475, -0.87, 0.73),
        lean: ZERO,
        known: false,
        free: true,
        inside: 1.185,
        burst: 0.42,
    };

    /// When the view was at its place (s from the character being in), and how far behind the seat's eyes it was
    /// at most on its way through the side of the car (m; less than 0: ahead of them).
    fn with_the_character(name: &str, d: Door) -> (f32, f32) {
        let (seat, stands, inside) = (d.seat, d.stands, d.inside);
        let sits = seat - Vec3::new(0.0, -0.12, 0.58);
        let (lo, hi) = (
            Vec3::new(-d.half, -2.4, -0.5),
            Vec3::new(d.half, 2.4, d.top),
        );
        let o = Opening::of(lo, hi, stands, Some(seat).filter(|_| d.known)).unwrap();
        let car = Axes {
            id: 7,
            ..Axes::WORLD
        };
        let (mut g, mut lead, mut now) = (Glide::NEW, Lead::NEW, 1_000_000u64);
        let from = d.view + d.lean;
        g.begin(Kind::In, from, d.lean, stands, Axes::WORLD, now);
        let (mut was, mut vel, mut there) = (from, ZERO, f32::MAX);
        let (mut through, mut moves, mut behind) = (None, 0, f32::MIN);
        let mut lean = None;
        for k in 1..220 {
            let t = k as f32 * CALL_S;
            now += CALL;
            let part = ((t - inside + d.burst) / d.burst).clamp(0.0, 1.0);
            let root = stands + (sits - stands) * part;
            let in_it = t >= inside;
            let ax = if in_it { car } else { Axes::WORLD };
            g.frame(ax);
            // (In the seat the head's place is counted from where it is as the character is in.)
            let own = if in_it { ZERO } else { d.lean };
            g.head(Some([0.0; 3]), |_| ZERO, Some(own));
            let q = g.eye(&ax).0;
            // (As lib.rs: `by_the_door` on foot, `glide_view` inside.)
            let place = if in_it { seat } else { o.place(q).unwrap() };
            let own = lean.filter(|_| !in_it).unwrap_or(ZERO);
            let hurry = lead.step(true, d.free || in_it, root, q + own, place);
            let goal = if in_it || lead.goes() {
                place
            } else {
                g.eye_in(root)
            };
            g.hurry(hurry);
            let to = if in_it {
                o.way(q, goal, true, true)
            } else if lead.goes() {
                o.way_of(q, *lean.get_or_insert(g.lean(&ax)), goal, true)
            } else {
                o.way(q, goal, false, true)
            };
            g.step(to, 0.0, root, now);
            let p = g.view();
            let v = (p - was) * (1.0 / CALL_S);
            assert!(v.length() < 1.5, "{name} {k}: {v:?}");
            assert!((v - vel).length() < 0.19, "{name} {k}: {v:?} {vel:?}");
            if p.x.abs() < o.beside - 0.05 {
                // Under the roof, and by the door.
                assert!(p.z < hi.z - 0.15, "{name} {k}: {p:?}");
                if p.x.abs() > 0.60 {
                    behind = behind.max(seat.y - p.y);
                }
                through = through.or(Some(t));
            }
            moves += u32::from(v.length() > 0.10 && vel.length() <= 0.10);
            (was, vel) = (p, v);
            if (p - seat).length() > 0.08 {
                there = f32::MAX;
            } else if there == f32::MAX {
                there = t;
            }
        }
        assert!(
            !d.free || through.is_some_and(|t| t < inside),
            "{name}: {through:?}"
        );
        assert!(moves <= 2, "{name}: {moves}");
        (there - inside, behind)
    }

    #[test]
    fn the_view_is_in_the_seat_with_the_character() {
        // 166.496 s the door, 167.681 in; 196.377 and 197.548. The view was there 1.2 and 1.4 s after.
        let (late, _) = with_the_character("first", LOW);
        assert!(late < 0.45, "{late}");
        let second = Door {
            view: Vec3::new(-1.32, -0.66, 0.62),
            known: true,
            inside: 1.171,
            ..LOW
        };
        let (late, _) = with_the_character("second", second);
        assert!(late < 0.25, "{late}");
        // Unlocked (it is beside the car by then), a quick one, a slow one.
        let beside = Door {
            view: Vec3::new(-1.05, -0.40, 0.80),
            known: true,
            burst: 0.40,
            ..LOW
        };
        for (inside, most) in [(1.17, 0.25), (0.8, 0.40), (2.3, 0.0)] {
            let (late, _) = with_the_character("unlocked", Door { inside, ..beside });
            assert!(late < most, "{inside}: {late}");
        }
        // Somebody at the wheel (run 60: in 4.1 s after the door): not before the character goes in.
        let taken = Door {
            free: false,
            inside: 4.1,
            ..beside
        };
        let (late, _) = with_the_character("taken", taken);
        assert!((-0.1..0.6).contains(&late), "{late}");
    }

    #[test]
    fn the_view_goes_in_level_with_the_seat_and_never_behind_its_headrest() {
        // Run 63, two keys copied, models not ridden yet: the door at 608.385 s, in at 610.353; 628.897 and
        // 630.921. (Where their seats are is worked out from the 39 and 59 cm that were left.)
        let astron = Door {
            half: 1.03,
            top: 1.28,
            seat: Vec3::new(-0.37, 0.02, 1.10),
            stands: Vec3::new(-1.35, -0.40, 0.55),
            view: Vec3::new(-1.42, -0.73, 0.93),
            inside: 1.97,
            ..LOW
        };
        let landstalker = Door {
            half: 1.21,
            top: 1.18,
            seat: Vec3::new(-0.40, 0.40, 0.64),
            stands: Vec3::new(-1.51, -0.09, 0.10),
            view: Vec3::new(-1.55, -0.29, 0.36),
            inside: 2.02,
            ..LOW
        };
        let slim = Door {
            half: 1.04,
            top: 0.99,
            seat: Vec3::new(-0.38, 0.0, 0.75),
            stands: Vec3::new(-1.12, 0.02, 0.39),
            view: Vec3::new(-1.15, -0.05, 1.06),
            ..LOW
        };
        let plain = Door {
            view: Vec3::new(-1.05, -0.40, 0.80),
            ..LOW
        };
        // Run 64, a key copied by hand: the door opens while the eyes still crouch, or half way up.
        let crouched = Door {
            half: 1.02,
            top: 0.98,
            seat: Vec3::new(-0.40, -0.08, 0.65),
            stands: Vec3::new(-1.36, -0.47, 0.41),
            view: Vec3::new(-1.42, 0.0, 0.36),
            ..LOW
        };
        let rising = Door {
            view: Vec3::new(-1.42, 0.0, 0.80),
            ..crouched
        };
        // A seat further back than it is taken to be: from ahead of it, then.
        let back = Door {
            seat: Vec3::new(-0.38, -0.29, 0.67),
            ..LOW
        };
        for (name, d, most) in [
            ("astron", astron, 0.10),
            ("landstalker", landstalker, 0.30),
            ("slim jim", slim, 0.50),
            ("plain", plain, 0.30),
            ("low", LOW, 0.40),
            ("back", back, 0.65),
            ("crouched", crouched, 0.55),
            ("rising", rising, 0.55),
        ] {
            for known in [false, true] {
                let left = with_the_character(name, Door { known, ..d });
                // The headrest is behind the head, the eyes some 20 cm before it.
                let limit = if known { 0.05 } else { 0.14 };
                assert!(left.1 < limit, "{name} {known}: {} m behind", left.1);
                assert!(left.0 < most, "{name} {known}: {} s late", left.0);
                // By a door on the right it is the same way.
                let m = |v: Vec3| Vec3::new(-v.x, v.y, v.z);
                let right = Door {
                    known,
                    seat: m(d.seat),
                    stands: m(d.stands),
                    view: m(d.view),
                    ..d
                };
                let right = with_the_character(name, right);
                assert!((right.0 - left.0).abs() < 0.04, "{name} {known}");
                assert!((right.1 - left.1).abs() < 0.01, "{name} {known}");
            }
        }
    }

    #[test]
    fn a_player_who_leans_goes_in_by_the_same_way_at_both_doors() {
        // Run 64, 1737.104 s: the left door, the phone in the own hand, the character in after 1.15 s, its seat a
        // little further back than it was taken to be.
        let left = Door {
            half: 1.05,
            top: 0.98,
            seat: Vec3::new(-0.40, -0.08, 0.65),
            stands: Vec3::new(-1.36, -0.47, 0.41),
            view: Vec3::new(-1.42, 0.0, 1.07),
            inside: 1.152,
            ..LOW
        };
        for z in [1.07, 0.87] {
            for y in [-0.15, 0.0, 0.15] {
                for x in [-1.0f32, 1.0] {
                    let side = |v: Vec3| Vec3::new(-v.x * x, v.y, v.z);
                    let d = Door {
                        seat: side(left.seat),
                        stands: side(left.stands),
                        view: side(Vec3::new(-1.42, 0.0, z)),
                        lean: Vec3::new(0.05, y, -0.04),
                        ..left
                    };
                    let (late, behind) = with_the_character("leans", d);
                    assert!(behind < -0.08, "{x} {y} {z}: {behind} m behind");
                    assert!(late < 0.40, "{x} {y} {z}: {late}");
                }
            }
        }
    }

    #[test]
    fn behind_the_seat_it_goes_forward_along_the_side_first() {
        let (lo, hi) = (Vec3::new(-1.09, -2.4, -0.5), Vec3::new(1.09, 2.4, 1.0));
        for known in [Some(LOW.seat), None] {
            let o = Opening::of(lo, hi, LOW.stands, known).unwrap();
            let seat = o.place(LOW.view).unwrap();
            let low = |y: f32| Vec3::new(-1.2, y, seat.z);
            // Behind it: forward, and to the side of the car at most.
            let to = o.way(low(seat.y - 0.40), seat, false, true);
            assert!(to.x <= -o.beside + 1e-3 && to.y > seat.y, "{to:?}");
            // Level with it: in.
            let to = o.way(low(seat.y), seat, false, true);
            assert!((to.x - seat.x).abs() < 1e-3, "{to:?}");
            // In the car with the character carried yet: not back to behind the seat with it.
            let carried = Vec3::new(-0.4, seat.y - 0.5, seat.z);
            let to = o.way(Vec3::new(-0.5, seat.y, seat.z), carried, false, true);
            assert!((to.y - seat.y).abs() < 1e-3, "{to:?}");
        }
    }

    #[test]
    fn the_view_goes_by_the_characters_own_progress() {
        let (seat, stands) = (Vec3::new(-0.4, 0.0, 0.6), Vec3::new(-1.4, 0.0, 0.4));
        let (half, view) = (Vec3::new(-0.8, 0.0, 0.4), Vec3::new(-1.4, 0.0, 0.6));
        let mut l = Lead::NEW;
        // Nothing before the door opens.
        assert_eq!(l.step(false, true, stands, view, seat), 0.0);
        assert!(!l.goes());
        let even = l.step(true, true, stands, view, seat);
        assert!((even - EVEN).abs() < 1e-3 && l.goes());
        // Ahead of the character it is calmer; behind, it hurries.
        assert!(l.step(true, true, stands, half, seat) < even);
        assert_eq!(l.step(true, true, half, view, seat), 1.0);
        // Somebody at the wheel: the character leans in and out again, and goes in then.
        let mut l = Lead::NEW;
        assert_eq!(l.step(true, false, stands, view, seat), 0.0);
        assert_eq!(
            l.step(true, false, Vec3::new(-1.3, 0.0, 0.4), view, seat),
            0.0
        );
        assert!(!l.goes());
        assert!(l.step(true, false, half, view, seat) > even && l.goes());
        // A number that is none.
        assert_eq!(
            l.step(true, true, Vec3::new(f32::NAN, 0.0, 0.0), view, seat),
            0.0
        );
        // At a door behind there is no place in the front seat.
        let (lo, hi) = (Vec3::new(-1.0, -2.3, -0.4), Vec3::new(1.0, 2.3, 0.7));
        let rear = Opening::of(lo, hi, Vec3::new(-1.4, -1.2, 0.4), None).unwrap();
        assert!(rear.place(view).is_none());
    }

    #[test]
    fn hidden_once_and_shown_once() {
        // Run 61: 185.392 s (21 cm to go, the hands on the wheel 466 ms later) and 320.154 s (6 cm, no hands).
        for (left, hands) in [(0.21, 466), (0.06, 99_999), (0.9, 99_999), (0.0, 0)] {
            let s = shown(left, hands, 1000);
            let changes = s.windows(2).filter(|w| w[0] != w[1]).count();
            assert!(s[0] && !s[s.len() - 1], "{left}");
            assert_eq!(changes, 1, "{left}: {s:?}");
            let over = s.iter().position(|h| !h).unwrap() as u64 * CALL / 1000;
            assert!((1000..=2250).contains(&over), "{left}: {over}");
        }
        // Out of the vehicle again it is not this that hides it, and nothing begins by itself.
        let mut u = Unseen::NEW;
        assert!(!u.step(false, true, 0.9, false, 1));
        assert!(u.step(true, true, 0.9, false, 2) && !u.step(false, false, 0.9, false, 3));
        assert!(!u.step(false, true, 0.9, false, 4));
    }

    #[test]
    fn leaning_over_to_push_somebody_out_the_arms_are_shown() {
        // Run 62: in at 523.189 s, the game's task over after 0.6 s, the head upright after 5.8 s; then the
        // hands on the wheel 0.9 s later. `view`: when the view is at its place (ms after in).
        let run = |view: u64, arms: bool, engine_ms: u64| {
            let (mut l, mut u, mut now) = (Leans::NEW, Unseen::NEW, 523_189_000u64);
            let mut hidden = Vec::new();
            for k in 0..250 {
                let ms = k * CALL / 1000;
                let busy = ms < 5_800;
                let left = if ms < view { 0.4 } else { 0.0 };
                let shown = l.step(busy, true, (arms, ms >= engine_ms), ms < 600, left, now);
                // (As lib.rs: `entry_arms_now`, and then `leave_now`.)
                let hands = shown || ms >= 6_700;
                let left = if shown { 0.0 } else { left };
                hidden.push(u.step(busy && !shown, true, left, hands, now));
                now += CALL;
            }
            assert_eq!(hidden.windows(2).filter(|w| w[0] != w[1]).count(), 1);
            hidden.iter().position(|h| !h).unwrap() as u64 * CALL / 1000
        };
        // The view in the seat with the character, or a second later, or not for long.
        assert!((600..680).contains(&run(200, true, 50)));
        assert!((1000..1080).contains(&run(1000, true, 50)));
        assert!((1000..1080).contains(&run(4000, true, 50)));
        // At the wires, or with more than the arms drawn: once it sits, as before.
        assert!(run(200, false, 50) >= 5_800 && run(200, true, 4_000) >= 5_800);
        // On foot nothing is shown early, and the next getting in begins anew.
        let mut l = Leans::NEW;
        assert!(!l.step(true, false, (true, true), false, 0.0, 1));
        assert!(l.step(true, true, (true, true), false, 0.0, 2) && l.shown());
        assert!(!l.step(false, false, (true, true), false, 0.0, 3) && !l.shown());
    }

    #[test]
    fn from_behind_the_character_is_hidden_before_the_first_picture_from_its_eyes() {
        // Run 61, 181.658 s: inside from the first of these calls; the timer hides a call later.
        let (mut c, mut now) = (Cut::NEW, 181_658_000u64);
        let (mut hidden, mut behind) = (false, true);
        let mut first = None;
        for k in 0..6 {
            let waits = c.step(behind, true, hidden, now);
            if behind && !waits {
                behind = false;
                first = Some((k, hidden));
            }
            now += 36_000;
            hidden = true;
        }
        assert_eq!(first, Some((1, true)));
        // Never hidden (an alpha that cannot be set): the view does not stay behind for that.
        let (mut c, mut n) = (Cut::NEW, 0);
        while c.step(true, true, false, 1_000_000 + n * 36_000) {
            n += 1;
        }
        assert!((3..=5).contains(&n), "{n}");
        assert!(!c.step(true, false, false, 9));
        assert!(!c.step(false, true, false, 10));
    }
}
