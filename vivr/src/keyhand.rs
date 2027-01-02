//! (`key_by_hand`) A car's key copied at its door with the phone in the player's own hand. The game has that
//! played with the right stick: the spot is looked for by its direction. Here the phone's way from the
//! middle is that direction: the hand moves it round the lock.
//!
//! * From the moment that game is on and the phone is in the character's hand, the right arm is the
//!   controller's and not the animation's (lib.rs `entry_arms_now`), and the view stands before the door
//!   (tool.rs `What::Hand`).
//! * The door before the player is the stick's circle ([`Dial`]): its middle is a fixed place on the door, and what
//!   counts is where on the door the phone is seen from the player's eyes, wherever the hand came up and however
//!   far out it is held. (Run 65: the way from where the hand came to rest was "a little awkward".)
//! * Where no such place is known (the view is not held before the door) the middle is where the hand comes to rest
//!   ([`Hand::settle`]); a hand that went far off takes it along ([`LEASH_M`]).
//! * The plane is the door's: to the right for who stands before it, and up. So on both sides of a car the player's
//!   right is the stick's right, towards the rear at a left door and towards the front at a right one.
//! * The host gives the push to the game as the right stick's (VRG1 version 11, [`TAG`]), unless the real
//!   stick is pushed: that one wins.
//!
//! How the game reads the stick is not known for sure yet (the host's `minigame_log` is to tell): what
//! the hand's distance makes of the push is all in [`push_of`]. Whether the phone goes the stick's way in the
//! game's own animation is measured while the key is copied with the stick ([`Follow`]), a line for the log.

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, Ordering};

use viper_rt::math::Vec3;

/// VRG1 version 11: with this at offset 48 and the room step's flag clear, offset 44 is the right stick's push
/// (two i16: x to the right in the low half, y up in the high half).
pub const TAG: u32 = 0x5359_454B; // "KEYS"
/// The first version of the block whose host knows it.
pub const HOST: u32 = 11;

static ON: AtomicBool = AtomicBool::new(false);

pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// The stick's circle (m): out of its dead zone at the first and back in it at the second; pushed all the way from
/// `full` on.
#[derive(Clone, Copy, Debug)]
struct Size {
    dead: [f32; 2],
    full: f32,
}
/// Round where the hand came to rest, and on the door (a guess: for the whole arm, not tried yet).
const AT_REST: Size = Size {
    dead: [0.025, 0.018],
    full: 0.10,
};
const ON_DOOR: Size = Size {
    dead: [0.030, 0.022],
    full: 0.20,
};
/// The phone's middle is about this far over the controller's (m; a guess).
const PHONE_UP_M: f32 = 0.06;
/// A hand less far ahead of the eyes than this (m), or seen further than this from the circle's middle, is not
/// before the door: it pushes nothing (it hangs at the hip, or is on its way up).
const NEAR_M: f32 = 0.10;
const AWAY_M: f32 = 0.70;
/// What the hand's way is made longer or shorter by, at most, to be the one on the door.
const LONGER: [f32; 2] = [0.5, 2.0];
/// The push just out of the dead zone: more than the game's own dead zone (about a quarter).
const LEAST: f32 = 0.35;
/// The middle is no further behind the hand than this (m).
const LEASH_M: f32 = 0.30;
/// The hand's tremble goes in this time (s).
const CALM_S: f32 = 0.05;

/// The hand is before the door this far ahead of the head (m, towards the door).
const AHEAD_M: f32 = 0.22;
/// It rests: within this (m) for this long (us). Before the door and never at rest for the second: the middle
/// of where it was. Not before the door for the third: where it is.
const REST_M: f32 = 0.025;
const REST_US: u64 = 200_000;
const RESTLESS_US: u64 = 800_000;
const WHEREVER_US: u64 = 2_500_000;

/// The real right stick is pushed: it is the game's (the host does the same, pad.rs).
const REAL: f32 = 0.25;
/// The hand is not known for this long (us): the arm is the game's again.
const LOST_US: u64 = 500_000;
/// The game's sign of the key may miss a moment (us).
const GAP_US: u64 = 150_000;

/// Whether the phone may go over into the player's hand: both of the game's signs of a key (the phone held up, the
/// key's task; a slim jim had the second alone for 2.1 s in run 63), a phone in the hand and out, and no slim jim
/// in this try.
pub fn begins(signs: [bool; 2], jim: bool, phone: bool) -> bool {
    signs == [true; 2] && !jim && phone
}

/// The way to the right for who faces `door` (rad, the heading towards it), and up.
fn across(v: Vec3, door: f32) -> [f32; 2] {
    [v.x * libm::cosf(door) + v.y * libm::sinf(door), v.z]
}

/// How far `v` goes towards the door.
fn ahead(v: Vec3, door: f32) -> f32 {
    v.y * libm::cosf(door) - v.x * libm::sinf(door)
}

/// The stick's push (x right, y up, 1 at most) for the hand this far from the middle (m, right and up). `was`:
/// it was pushed in the call before. The one place that says what strength is.
fn push_of(off: [f32; 2], was: bool, size: Size) -> [f32; 2] {
    let far = libm::hypotf(off[0], off[1]);
    let dead = size.dead[usize::from(was)];
    if !far.is_finite() || far < dead {
        return [0.0; 2];
    }
    let part = ((far - dead) / (size.full - dead)).clamp(0.0, 1.0);
    let push = LEAST + (1.0 - LEAST) * part;
    off.map(|v| v / far * push)
}

fn packed(push: [f32; 2]) -> [i16; 2] {
    push.map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16)
}

/// The push as offset 44 has it.
pub fn word([x, y]: [i16; 2]) -> u32 {
    u32::from(x as u16) | u32::from(y as u16) << 16
}

fn less(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn far(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = less(a, b);
    libm::sqrtf(d[0] * d[0] + d[1] * d[1] + d[2] * d[2])
}

/// The door as the stick's circle (world; tool.rs `Hold::dial`).
#[derive(Clone, Copy, Debug)]
pub struct Dial {
    /// The player's eyes, with the head's own way; the circle's middle, on the door; the heading towards it.
    pub eye: Vec3,
    pub middle: Vec3,
    pub door: f32,
}

impl Dial {
    /// Where on the door the phone is seen, the hand `way` from the eyes: from the middle (m, right and up).
    fn seen(&self, way: Vec3) -> Option<[f32; 2]> {
        let way = way + Vec3::new(0.0, 0.0, PHONE_UP_M);
        let to = self.middle - self.eye;
        let near = ahead(way, self.door);
        if near.is_nan() || near < NEAR_M {
            return None;
        }
        let k = (ahead(to, self.door) / near).clamp(LONGER[0], LONGER[1]);
        let (p, m) = (across(way, self.door), across(to, self.door));
        let off = [p[0] * k - m[0], p[1] * k - m[1]];
        (libm::hypotf(off[0], off[1]) <= AWAY_M).then_some(off)
    }
}

/// What one call sees. The places are the room's, as the headset has them.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    /// The key is being copied, the phone in the character's hand, and all else lets the hand do it.
    pub may: bool,
    pub hand: Option<[f32; 3]>,
    pub head: [f32; 3],
    /// The heading towards the door (rad, the world's).
    pub door: f32,
    /// The circle on the door, once the view goes to stand before it.
    pub dial: Option<Dial>,
    /// How far the real right stick is pushed.
    pub stick: f32,
}

/// From the game's key being there to its end, from hook call to hook call.
#[derive(Clone, Copy, Debug)]
pub struct Hand {
    /// Since when (us; 0: not now), when it last might, and when the hand was last known.
    since_us: u64,
    may_us: u64,
    hand_us: u64,
    last_us: u64,
    door: f32,
    /// The circle on the door, as last told; while there is none, the middle is found by the hand:
    /// where it came to rest, or its middle; until then since when it is before the door, all its places there, and
    /// since when it rests at which.
    dial: Option<Dial>,
    middle: Option<[f32; 3]>,
    before_us: u64,
    sum: ([f32; 3], f32),
    rest: ([f32; 3], u64),
    /// The way from the middle (m, right and up), calmed, and whether it was a push.
    off: [f32; 2],
    pushed: bool,
    /// For the log: the middle found after (us), the furthest, for how long pushed and at the real stick (us).
    found_us: u64,
    most: f32,
    for_us: [u64; 2],
}

impl Hand {
    pub const NEW: Hand = Hand {
        since_us: 0,
        may_us: 0,
        hand_us: 0,
        last_us: 0,
        door: 0.0,
        dial: None,
        middle: None,
        before_us: 0,
        sum: ([0.0; 3], 0.0),
        rest: ([0.0; 3], 0),
        off: [0.0; 2],
        pushed: false,
        found_us: 0,
        most: 0.0,
        for_us: [0; 2],
    };

    /// The right arm is the controller's now, and the phone with it.
    pub fn on(&self) -> bool {
        self.since_us != 0 && self.last_us.saturating_sub(self.hand_us) < LOST_US
    }

    /// The middle, once the hand came to rest before the door, or would not.
    fn settle(&mut self, hand: [f32; 3], ahead: f32, now_us: u64) -> Option<[f32; 3]> {
        let ago = |t: u64| now_us.saturating_sub(t);
        if self.rest.1 == 0 || far(hand, self.rest.0) > REST_M {
            self.rest = (hand, now_us.max(1));
        }
        if ahead.is_nan() || ahead < AHEAD_M {
            (self.before_us, self.sum) = (0, ([0.0; 3], 0.0));
            return (ago(self.since_us) > WHEREVER_US).then_some(hand);
        }
        if self.before_us == 0 {
            self.before_us = now_us.max(1);
            self.rest = (hand, now_us.max(1));
        }
        for (s, v) in self.sum.0.iter_mut().zip(hand) {
            *s += v;
        }
        self.sum.1 += 1.0;
        if ago(self.rest.1) >= REST_US {
            Some(hand)
        } else {
            (ago(self.before_us) >= RESTLESS_US).then(|| self.sum.0.map(|v| v / self.sum.1))
        }
    }

    /// The way from the middle the hand found itself (m, right and up), once there is one.
    fn by_rest(
        &mut self,
        hand: [f32; 3],
        head: [f32; 3],
        world: impl Fn([f32; 3]) -> Vec3,
        now_us: u64,
    ) -> Option<[f32; 2]> {
        if self.middle.is_none() {
            let ahead = ahead(world(less(hand, head)), self.door);
            self.middle = self.settle(hand, ahead, now_us);
            self.found_us = now_us.saturating_sub(self.since_us);
        }
        let middle = self.middle?;
        let way = less(hand, middle);
        let to = across(world(way), self.door);
        let d = libm::hypotf(to[0], to[1]);
        if d > LEASH_M {
            // (Along the whole way, to the door and back too: it is the room's.)
            let k = 1.0 - LEASH_M / d;
            self.middle = Some([0, 1, 2].map(|i| middle[i] + way[i] * k));
        }
        Some(to)
    }

    /// For the marks (guide.rs): where on the circle's rim the phone pushes (world). (The circle itself is not shown:
    /// run 66, "a huge yellow ring in my face".)
    pub fn dot(&self) -> Option<Vec3> {
        let d = self.dial.filter(|_| self.on())?;
        let far = libm::hypotf(self.off[0], self.off[1]);
        (self.pushed && far > 0.0).then(|| {
            let [r, u] = self.off.map(|v| v / far * ON_DOOR.full);
            d.middle + Vec3::new(r * libm::cosf(d.door), r * libm::sinf(d.door), u)
        })
    }

    /// One hook call. `world`: a way in the room as one in the world, as the view is turned. The right stick's push
    /// for the game while the hand has the phone (`None`: nothing is asked for), and a line for the log as it is over.
    pub fn step(
        &mut self,
        s: &Seen,
        world: impl Fn([f32; 3]) -> Vec3,
        now_us: u64,
    ) -> (Option<[i16; 2]>, Option<String>) {
        let hand = s.hand.filter(|h| h.iter().all(|v| v.is_finite()));
        if self.since_us == 0 {
            if !(s.may && hand.is_some() && s.door.is_finite()) {
                return (None, None);
            }
            *self = Hand {
                since_us: now_us.max(1),
                last_us: now_us,
                door: s.door,
                ..Hand::NEW
            };
        }
        let dt_us = now_us.saturating_sub(self.last_us);
        self.last_us = now_us;
        if s.may {
            self.may_us = now_us;
        } else if now_us.saturating_sub(self.may_us) > GAP_US {
            let line = self.told(now_us);
            *self = Hand::NEW;
            return (None, Some(line));
        }
        let Some(hand) = hand else {
            self.pushed = false;
            return (None, None);
        };
        self.hand_us = now_us;
        self.dial = s.dial.or(self.dial);
        let (to, size) = match self.dial {
            Some(d) => (d.seen(world(less(hand, s.head))), ON_DOOR),
            None => (self.by_rest(hand, s.head, world, now_us), AT_REST),
        };
        let Some(to) = to else {
            self.pushed = false;
            return (self.held(s.stick, [0.0; 2], dt_us), None);
        };
        self.most = self.most.max(libm::hypotf(to[0], to[1]));
        let k = 1.0 - libm::expf(-(dt_us as f32 * 1e-6) / CALM_S);
        for (o, to) in self.off.iter_mut().zip(to) {
            *o += (to - *o) * k;
            if !o.is_finite() {
                *o = 0.0;
            }
        }
        let push = push_of(self.off, self.pushed, size);
        self.pushed = push != [0.0; 2];
        (self.held(s.stick, push, dt_us), None)
    }

    /// The real stick, pushed, is the game's: nothing is asked for.
    fn held(&mut self, stick: f32, push: [f32; 2], dt_us: u64) -> Option<[i16; 2]> {
        if stick >= REAL {
            self.for_us[1] += dt_us;
            return None;
        }
        self.for_us[0] += if push == [0.0; 2] { 0 } else { dt_us };
        Some(packed(push))
    }

    fn told(&self, now_us: u64) -> String {
        let secs = |us: u64| us as f32 * 1e-6;
        format!(
            "vr key: key_by_hand: over after {:.1} s: {}; the phone went {:.0} cm from it at most and pushed the stick for {:.1} s, the real stick was used for {:.1} s",
            secs(now_us.saturating_sub(self.since_us)),
            if let Some(d) = self.dial {
                let to = d.middle - d.eye;
                format!(
                    "the door was the circle, its middle {:.0} cm before the eyes and {:.0} cm under them",
                    ahead(to, d.door) * 100.0,
                    -to.z * 100.0
                )
            } else if self.middle.is_some() {
                format!("the middle was found after {:.1} s", secs(self.found_us))
            } else {
                String::from("no middle was found")
            },
            self.most * 100.0,
            secs(self.for_us[0]),
            secs(self.for_us[1]),
        )
    }
}

/// Which way the phone goes in the game's own animation as the stick is pushed: the sums of a straight line
/// through all calls, for the stick's two ways (x, y) and the phone's place (right, up).
#[derive(Clone, Copy, Debug)]
pub struct Follow {
    n: f32,
    stick: [f32; 2],
    place: [f32; 2],
    /// xx, xy, yy; and for each of the phone's two: with x, with y.
    sticks: [f32; 3],
    both: [[f32; 2]; 2],
    from: Option<Vec3>,
}

impl Follow {
    pub const NEW: Follow = Follow {
        n: 0.0,
        stick: [0.0; 2],
        place: [0.0; 2],
        sticks: [0.0; 3],
        both: [[0.0; 2]; 2],
        from: None,
    };

    /// One call of the key copied with the stick: where the phone is (world), the heading towards the door.
    pub fn see(&mut self, stick: [f32; 2], phone: Vec3, door: f32) {
        let from = *self.from.get_or_insert(phone);
        let p = across(phone - from, door);
        if !(stick.iter().chain(&p).all(|v| v.is_finite())) {
            return;
        }
        self.n += 1.0;
        let [x, y] = stick;
        for (s, v) in self.sticks.iter_mut().zip([x * x, x * y, y * y]) {
            *s += v;
        }
        for i in 0..2 {
            self.stick[i] += stick[i];
            self.place[i] += p[i];
            self.both[i][0] += p[i] * x;
            self.both[i][1] += p[i] * y;
        }
    }

    /// For the stick all the way to the right and all the way up: how far the phone goes (m, right and up).
    fn slopes(&self) -> Option<[[f32; 2]; 2]> {
        let n = self.n;
        let [mx, my] = self.stick.map(|v| v / n);
        let (xx, xy, yy) = (
            self.sticks[0] / n - mx * mx,
            self.sticks[1] / n - mx * my,
            self.sticks[2] / n - my * my,
        );
        let det = xx * yy - xy * xy;
        // (A stick that only went one way says nothing of the other.)
        if n < 20.0 || det.is_nan() || det < 1e-3 {
            return None;
        }
        let of = [0, 1].map(|i| {
            let m = self.place[i] / n;
            let (cx, cy) = (self.both[i][0] / n - m * mx, self.both[i][1] / n - m * my);
            [(cx * yy - cy * xy) / det, (cy * xx - cx * xy) / det]
        });
        Some([[of[0][0], of[1][0]], [of[0][1], of[1][1]]])
    }

    /// It is over: the line for the log, if there is something to tell.
    pub fn take(&mut self) -> Option<String> {
        let was = core::mem::replace(self, Follow::NEW);
        let [r, u] = was.slopes()?.map(|s| s.map(|v| v * 100.0));
        Some(format!(
            "vr key: copied with the stick, in the game's own animation ({} calls): the stick to the right takes the phone {:.1} cm to the right and {:.1} cm up before the door, the stick up {:.1} cm to the right and {:.1} cm up",
            was.n, r[0], r[1], u[0], u[1]
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slim_jim_is_never_a_key() {
        assert!(begins([true; 2], false, true));
        // Run 63, 471 s: one sign, the phone not held up. And whatever else a slim jim's try may show.
        assert!(!begins([false, true], false, true) && !begins([true, false], false, true));
        assert!(!begins([true; 2], true, true) && !begins([true; 2], false, false));
    }
    use core::f32::consts::{FRAC_PI_2, PI};

    const DT: u64 = 25_000;

    /// The world is the room with z up, turned by `yaw` (to the left).
    fn room(yaw: f32) -> impl Fn([f32; 3]) -> Vec3 + Copy {
        move |v| {
            let (x, y) = (v[0], -v[2]);
            let (s, c) = (libm::sinf(yaw), libm::cosf(yaw));
            Vec3::new(x * c - y * s, x * s + y * c, v[1])
        }
    }

    const HEAD: [f32; 3] = [0.3, 1.7, 0.4];
    /// Before the head, towards -z, which is the way the view faces.
    const HAND: [f32; 3] = [0.35, 1.2, 0.05];

    fn seen(hand: [f32; 3], door: f32) -> Seen {
        Seen {
            may: true,
            hand: Some(hand),
            head: HEAD,
            door,
            dial: None,
            stick: 0.0,
        }
    }

    /// The circle on a car's door, the player's head as far from its place as `lean` says.
    fn dial(door: f32, lean: Vec3) -> Dial {
        let to = Vec3::new(-libm::sinf(door), libm::cosf(door), 0.0);
        let eye = Vec3::new(10.0, 20.0, 5.9);
        Dial {
            eye: eye + lean,
            middle: eye + to * 0.40 - Vec3::new(0.0, 0.0, 0.18),
            door,
        }
    }

    /// The hand whose phone is seen over the place `on` of the door, so far ahead of the eyes.
    fn over(d: &Dial, on: Vec3, deep: f32) -> [f32; 3] {
        let to = on - d.eye;
        let way = to * (deep / ahead(to, d.door)) - Vec3::new(0.0, 0.0, PHONE_UP_M);
        let [r, u] = across(way, d.door);
        [HEAD[0] + r, HEAD[1] + u, HEAD[2] - ahead(way, d.door)]
    }

    /// The push after the hand was held there.
    fn pushed(h: &mut Hand, d: Dial, hand: [f32; 3], now: &mut u64) -> [f32; 2] {
        let mut push = [0; 2];
        for _ in 0..20 {
            *now += DT;
            let s = Seen {
                dial: Some(d),
                ..seen(hand, d.door)
            };
            push = h.step(&s, room(d.door), *now).0.unwrap();
        }
        push.map(|v| f32::from(v) / 32767.0)
    }

    #[test]
    fn the_door_is_the_circle_at_both_sides_however_far_out_the_phone_and_wherever_the_head() {
        // The car faces along +y. Its front is to the player's left at the left door, to the right at the right one.
        for (door, front) in [(-FRAC_PI_2, -1.0), (FRAC_PI_2, 1.0)] {
            let mut h = Hand::NEW;
            let mut now = 1_000_000;
            for lean in [Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.06, -0.08, 0.10)] {
                let d = dial(door, lean);
                for deep in [0.28, 0.36, 0.45] {
                    // (Along the car, up; the stick.)
                    for (y, z, want) in [
                        (0.2, 0.0, [front, 0.0]),
                        (-0.2, 0.0, [-front, 0.0]),
                        (0.0, 0.2, [0.0, 1.0]),
                        (0.0, -0.2, [0.0, -1.0]),
                        (0.0, 0.0, [0.0, 0.0]),
                    ] {
                        let on = d.middle + Vec3::new(0.0, y, z);
                        let push = pushed(&mut h, d, over(&d, on, deep), &mut now);
                        assert!(
                            (0..2).all(|i| (push[i] - want[i]).abs() < 0.02),
                            "{door} {lean:?} {deep} {y} {z}: {push:?}"
                        );
                        // The mark on the rim is where the phone is seen.
                        let dot = h.dot();
                        assert_eq!(dot.is_some(), want != [0.0; 2]);
                        assert!(dot.is_none_or(|r| (r - on).length() < 0.01));
                    }
                }
            }
            // Half way out it is pushed half way, or about.
            let d = dial(door, Vec3::new(0.0, 0.0, 0.0));
            let on = d.middle + Vec3::new(0.0, 0.1, 0.0);
            let [x, _] = pushed(&mut h, d, over(&d, on, 0.36), &mut now);
            assert!(x * front > 0.5 && x * front < 0.8, "{x}");
        }
    }

    #[test]
    fn a_hand_at_rest_beside_the_circles_middle_does_not_move_it_and_one_at_the_hip_pushes_nothing()
    {
        let d = dial(-FRAC_PI_2, Vec3::new(0.0, 0.0, 0.0));
        let mut h = Hand::NEW;
        let mut now = 1_000_000;
        // The hip: under the eyes, hardly before them. Then up, and still for half a second at the circle's rim.
        let hip = [HEAD[0] + 0.2, HEAD[1] - 0.75, HEAD[2] - 0.15];
        assert_eq!(pushed(&mut h, d, hip, &mut now), [0.0; 2]);
        let behind = [HEAD[0], HEAD[1] - 0.2, HEAD[2] + 0.1];
        assert_eq!(pushed(&mut h, d, behind, &mut now), [0.0; 2]);
        let at = over(&d, d.middle + Vec3::new(0.0, 0.0, 0.2), 0.35);
        for _ in 0..3 {
            assert!(pushed(&mut h, d, at, &mut now)[1] > 0.98);
        }
        // A call without the place: the last one holds.
        now += DT;
        let push = h.step(&seen(at, d.door), room(d.door), now).0.unwrap();
        assert!(push[1] > 32_000 && h.middle.is_none());
        // And one that comes late, the hand's own middle found before it: the door's counts.
        let mut h = ready(d.door, &mut now);
        assert!(h.dot().is_none() && pushed(&mut h, d, at, &mut now)[1] > 0.98);
        // (The dot is on the rim, straight up from the middle as the push is.)
        let up = d.middle + Vec3::new(0.0, 0.0, ON_DOOR.full);
        assert!(h.dot().is_some_and(|p| (p - up).length() < 0.05));
        now += GAP_US + DT;
        let not = Seen {
            may: false,
            ..seen(at, d.door)
        };
        let line = h.step(&not, room(d.door), now).1.unwrap();
        assert!(
            line.contains("40 cm before the eyes and 18 cm under"),
            "{line}"
        );
    }

    /// The hand still at [`HAND`] until the middle is there.
    fn ready(door: f32, now: &mut u64) -> Hand {
        let mut h = Hand::NEW;
        for _ in 0..16 {
            *now += DT;
            assert_eq!(h.step(&seen(HAND, door), room(door), *now).0, Some([0; 2]));
        }
        assert_eq!(h.middle, Some(HAND));
        h
    }

    /// The push after the hand was held this far to the right and up (m, the room's).
    fn held(h: &mut Hand, right: f32, up: f32, door: f32, now: &mut u64) -> [f32; 2] {
        let at = [HAND[0] + right, HAND[1] + up, HAND[2] + 0.04];
        let mut push = [0; 2];
        for _ in 0..20 {
            *now += DT;
            push = h.step(&seen(at, door), room(door), *now).0.unwrap();
        }
        push.map(|v| f32::from(v) / 32767.0)
    }

    #[test]
    fn the_players_right_is_the_sticks_right_at_both_doors() {
        // The car faces along +y: its left door is to the east of who stands there, its right one to the west.
        let (left, right) = (-FRAC_PI_2, FRAC_PI_2);
        // To the right at the left door is the car's rear, at the right door its front.
        let (rear, front) = (Vec3::new(0.0, -1.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
        for (door, to) in [(left, rear), (right, front)] {
            let [x, y] = across(to * 0.1 + Vec3::new(0.0, 0.0, 0.05), door);
            assert!((x - 0.1).abs() < 1e-6 && (y - 0.05).abs() < 1e-6);
            let into = if door == left { 1.0 } else { -1.0 };
            assert!((ahead(Vec3::new(into, 0.0, 0.0), door) - 1.0).abs() < 1e-6);
        }
        for door in [left, right, 0.4, PI] {
            let mut now = 1_000_000;
            let mut h = ready(door, &mut now);
            for (r, u) in [
                (0.1, 0.0),
                (0.0, 0.1),
                (-0.1, 0.0),
                (0.0, -0.1),
                (0.08, 0.08),
            ] {
                let [x, y] = held(&mut h, r, u, door, &mut now);
                let far = libm::hypotf(r, u);
                assert!(
                    (x - r / far).abs() < 0.02 && (y - u / far).abs() < 0.02,
                    "{door}: {r} {u}: {x} {y}"
                );
            }
        }
    }

    #[test]
    fn a_view_still_turning_or_turned_aside_changes_nothing_of_the_doors_plane() {
        // The view is 30 degrees to the left of the door: so is the room, and the hand goes along the door.
        let (door, view) = (-FRAC_PI_2, -FRAC_PI_2 + 0.52);
        let mut now = 1_000_000;
        let mut h = Hand::NEW;
        for _ in 0..16 {
            now += DT;
            h.step(&seen(HAND, door), room(view), now);
        }
        let (s, c) = (libm::sinf(0.52), libm::cosf(0.52));
        let at = [HAND[0] + 0.1 * c, HAND[1], HAND[2] + 0.1 * s];
        let mut push = None;
        for _ in 0..20 {
            now += DT;
            push = h.step(&seen(at, door), room(view), now).0;
        }
        let [x, y] = push.unwrap();
        assert!(x > 32_000 && y.abs() < 300, "{x} {y}");
    }

    #[test]
    fn near_the_middle_nothing_is_pushed_and_from_ten_centimetres_all_of_it() {
        assert_eq!(push_of([0.02, 0.01], false, AT_REST), [0.0; 2]);
        assert_ne!(push_of([0.02, 0.01], true, AT_REST), [0.0; 2]);
        assert_eq!(push_of([0.01, 0.01], true, AT_REST), [0.0; 2]);
        assert_eq!(push_of([f32::NAN, 0.0], false, AT_REST), [0.0; 2]);
        let [x, _] = push_of([0.026, 0.0], false, AT_REST);
        assert!(x > LEAST && x < LEAST + 0.02);
        let mut was = 0.0;
        for cm in 3..30 {
            let [x, y] = push_of([cm as f32 * 0.01, 0.0], true, AT_REST);
            assert!(x >= was && x <= 1.0 && y == 0.0 && (x > 0.999) == (cm >= 10));
            was = x;
        }
        let mut now = 1_000_000;
        let mut h = ready(0.0, &mut now);
        assert_eq!(held(&mut h, 0.015, 0.01, 0.0, &mut now), [0.0; 2]);
    }

    #[test]
    fn the_real_stick_wins_while_it_is_pushed() {
        let mut now = 1_000_000;
        let mut h = ready(0.0, &mut now);
        held(&mut h, 0.1, 0.0, 0.0, &mut now);
        let at = [HAND[0] + 0.1, HAND[1], HAND[2]];
        let with = |stick| Seen {
            stick,
            ..seen(at, 0.0)
        };
        now += DT;
        assert!(h.step(&with(0.1), room(0.0), now).0.unwrap()[0] > 32_000);
        now += DT;
        assert_eq!(h.step(&with(0.6), room(0.0), now).0, None);
        // The arm stays the hand's, and the hand goes on once the stick is let go.
        now += DT;
        assert!(h.on() && h.step(&with(0.0), room(0.0), now).0.unwrap()[0] > 32_000);
    }

    #[test]
    fn a_hand_that_comes_up_to_the_door_has_its_middle_there() {
        // At the hip first, then up in half a second, then still.
        let hip = [0.5, 0.95, 0.35];
        let mut h = Hand::NEW;
        let mut now = 1_000_000;
        for k in 0..60 {
            now += DT;
            let t = ((k as f32 - 10.0) / 20.0).clamp(0.0, 1.0);
            let at = [0, 1, 2].map(|i| hip[i] + (HAND[i] - hip[i]) * t);
            assert_eq!(
                h.step(&seen(at, 0.0), room(0.0), now).0,
                Some([0; 2]),
                "{k}"
            );
        }
        assert!(far(h.middle.unwrap(), HAND) < REST_M, "{h:?}");
        // One that circles from the start: the middle of the circle, or near it.
        let mut h = Hand::NEW;
        for k in 0..40 {
            now += DT;
            let a = k as f32 * 2.0 * PI / 32.0;
            let at = [
                HAND[0] + 0.1 * libm::cosf(a),
                HAND[1] + 0.1 * libm::sinf(a),
                HAND[2],
            ];
            h.step(&seen(at, 0.0), room(0.0), now);
        }
        assert!(far(h.middle.unwrap(), HAND) < 0.03, "{h:?}");
        // One that never comes up: where it is.
        let mut h = Hand::NEW;
        for _ in 0..110 {
            now += DT;
            h.step(&seen(hip, 0.0), room(0.0), now);
        }
        assert_eq!(h.middle, Some(hip));
    }

    #[test]
    fn a_hand_far_off_takes_the_middle_along_and_comes_back_by_a_little() {
        let mut now = 1_000_000;
        let mut h = ready(0.0, &mut now);
        assert_eq!(held(&mut h, 0.6, 0.0, 0.0, &mut now)[0], 1.0);
        let [x, _] = held(&mut h, 0.2, 0.0, 0.0, &mut now);
        assert!(x < -0.9, "{x}");
    }

    #[test]
    fn it_begins_and_ends_with_the_games_key_and_a_lost_hand_gives_the_arm_back() {
        let mut h = Hand::NEW;
        let mut now = 1_000_000;
        // No hand known, or not the time: the game's way.
        let none = Seen {
            hand: None,
            ..seen(HAND, 0.0)
        };
        let not = Seen {
            may: false,
            ..seen(HAND, 0.0)
        };
        for s in [none, not] {
            assert_eq!(h.step(&s, room(0.0), now), (None, None));
            assert!(!h.on());
        }
        let mut h = ready(0.0, &mut now);
        for _ in 0..21 {
            now += DT;
            assert_eq!(h.step(&none, room(0.0), now).0, None);
        }
        assert!(!h.on());
        now += DT;
        assert!(h.step(&seen(HAND, 0.0), room(0.0), now).0.is_some() && h.on());
        // A moment without the sign is none; longer, and it is over, told once.
        now += DT;
        assert!(h.step(&not, room(0.0), now).1.is_none() && h.on());
        now += GAP_US + DT;
        let (push, line) = h.step(&not, room(0.0), now);
        assert!(push.is_none() && line.unwrap().contains("over after") && !h.on());
        assert_eq!(h.step(&not, room(0.0), now + DT), (None, None));
    }

    #[test]
    fn the_word_has_right_below_and_up_above() {
        assert_eq!(word([1, 2]), 0x0002_0001);
        assert_eq!(word([-1, 0]), 0x0000_FFFF);
        assert_eq!(word([0, -32767]), 0x8001_0000);
        assert_eq!(&TAG.to_le_bytes(), b"KEYS");
    }

    #[test]
    fn the_phones_own_way_is_told_from_the_stick() {
        let door = -FRAC_PI_2;
        let mut f = Follow::NEW;
        for k in 0..60 {
            let a = k as f32 * 0.2;
            let (x, y) = (libm::cosf(a), libm::sinf(a));
            // 5 cm to the right (the car's rear, -y) and 4 cm up; mirrored would be +y.
            let at = Vec3::new(10.0, 20.0 - 0.05 * x, 5.0 + 0.04 * y);
            f.see([x, y], at, door);
        }
        let [r, u] = f.slopes().unwrap();
        assert!((r[0] - 0.05).abs() < 2e-3 && r[1].abs() < 2e-3, "{r:?}");
        assert!((u[1] - 0.04).abs() < 2e-3 && u[0].abs() < 2e-3, "{u:?}");
        assert!(f.take().is_some() && f.take().is_none());
        for _ in 0..60 {
            f.see([1.0, 0.0], Vec3::new(0.0, 0.0, 0.0), door);
        }
        assert!(f.take().is_none());
    }
}
