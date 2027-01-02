//! What the made-up player does: head, hands, sticks and buttons, set by short text commands.
//!
//! One command a line (`#` starts a remark). Angles are degrees: yaw to the left, pitch up, roll to the left.
//! Places are metres from where the head starts: right, up, back. Times are milliseconds.
//!
//! ```text
//! head YAW PITCH ROLL X Y Z [over MS]        where the head goes to, in an even movement
//! hand left|right YAW PITCH ROLL X Y Z [over MS]
//! swing YAW PERIOD_MS                        the head also turns to and fro by this much (0 0: no more)
//! tremor on|off                              the small movements of a head that is held still (on)
//! stick left|right X Y [for MS]              -1 to 1, right and up
//! press NAME [for MS]                        a button, 120 ms if not said
//! hold NAME [VALUE]   release NAME|all       until released; VALUE for triggers and grips (1)
//! shot NAME                                  writes the pictures handed over next to files
//! focus on|off                               as when the headset's own menu comes up
//! lead MS                                    how far ahead of a frame its picture is shown
//! mark TEXT                                  a line in the log
//! ```
//!
//! Buttons: a b x y menu view l3 r3 lb rb up down left right; lt rt lg rg (triggers and grips).

use std::collections::BTreeMap;

pub type Quat = [f32; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub q: Quat,
    pub p: [f32; 3],
}

impl Pose {
    pub const IDENTITY: Pose = Pose {
        q: [0.0, 0.0, 0.0, 1.0],
        p: [0.0; 3],
    };

    /// `other`, which is given in this pose's space, in the space this pose is given in.
    pub fn then(self, other: Pose) -> Pose {
        let p = rotate(self.q, other.p);
        Pose {
            q: qmul(self.q, other.q),
            p: [self.p[0] + p[0], self.p[1] + p[1], self.p[2] + p[2]],
        }
    }

    pub fn inverse(self) -> Pose {
        let q = conj(self.q);
        let p = rotate(q, self.p);
        Pose {
            q,
            p: [-p[0], -p[1], -p[2]],
        }
    }
}

pub fn conj(q: Quat) -> Quat {
    [-q[0], -q[1], -q[2], q[3]]
}

/// The turn `b`, then `a`.
pub fn qmul(a: Quat, b: Quat) -> Quat {
    let ([ax, ay, az, aw], [bx, by, bz, bw]) = (a, b);
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

pub fn rotate(q: Quat, v: [f32; 3]) -> [f32; 3] {
    let r = qmul(qmul(q, [v[0], v[1], v[2], 0.0]), conj(q));
    [r[0], r[1], r[2]]
}

/// A turn about an axis of any length: its length is the angle (radians).
pub fn turn(v: [f32; 3]) -> Quat {
    let angle = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if angle < 1e-9 {
        return Pose::IDENTITY.q;
    }
    let s = (angle * 0.5).sin() / angle;
    [v[0] * s, v[1] * s, v[2] * s, (angle * 0.5).cos()]
}

/// The same back: the shorter way round.
pub fn turned(q: Quat) -> [f32; 3] {
    let q = if q[3] < 0.0 { q.map(|v| -v) } else { q };
    let s = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
    if s < 1e-9 {
        return [0.0; 3];
    }
    let k = 2.0 * s.atan2(q[3]) / s;
    [q[0] * k, q[1] * k, q[2] * k]
}

/// Yaw, then pitch, then roll (degrees).
pub fn angles(yaw: f32, pitch: f32, roll: f32) -> Quat {
    let r = |v: f32| v.to_radians();
    qmul(
        qmul(turn([0.0, r(yaw), 0.0]), turn([r(pitch), 0.0, 0.0])),
        turn([0.0, 0.0, r(roll)]),
    )
}

/// Six values that go together from one place to another.
#[derive(Clone, Copy, Debug)]
struct Track {
    from: [f32; 6],
    to: [f32; 6],
    start: i64,
    length: i64,
}

impl Track {
    fn still(at: [f32; 6]) -> Track {
        Track {
            from: at,
            to: at,
            start: 0,
            length: 0,
        }
    }

    fn at(&self, t: i64) -> [f32; 6] {
        if t >= self.start + self.length {
            return self.to;
        }
        let k = ((t - self.start).max(0) as f64 / self.length.max(1) as f64) as f32;
        let k = k * k * (3.0 - 2.0 * k);
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * k)
    }

    fn go(&mut self, to: [f32; 6], now: i64, length: i64) {
        *self = Track {
            from: self.at(now),
            to,
            start: now,
            length,
        };
    }
}

fn pose_of(v: [f32; 6]) -> Pose {
    Pose {
        q: angles(v[0], v[1], v[2]),
        p: [v[3], v[4], v[5]],
    }
}

/// A button, trigger, grip or half of a stick that is not at rest.
#[derive(Clone, Copy, Debug)]
struct Held {
    value: f32,
    /// For so long (ns), counted from when the game first reads it: no press is ever missed.
    length: Option<i64>,
    read: Option<i64>,
}

/// What is asked of the runtime itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Shot(String),
    Focus(bool),
}

const BUTTONS: [&str; 18] = [
    "a", "b", "x", "y", "menu", "view", "l3", "r3", "lb", "rb", "up", "down", "left", "right",
    "lt", "rt", "lg", "rg",
];
const MS: i64 = 1_000_000;
/// The speed of the head is taken over this long (ns).
const SPEED_OVER: i64 = 8 * MS;

pub struct Script {
    head: Track,
    hands: [Track; 2],
    /// Degrees, and the length of one to and fro (ns); since when.
    swing: (f32, i64, i64),
    tremor: bool,
    held: BTreeMap<String, Held>,
    pub asks: Vec<Ask>,
    /// How far ahead of a frame its picture is shown (ns).
    pub lead: i64,
}

impl Script {
    pub fn new() -> Script {
        Script {
            head: Track::still([0.0; 6]),
            hands: [
                Track::still([0.0, 0.0, 0.0, -0.20, -0.40, -0.30]),
                Track::still([0.0, 0.0, 0.0, 0.20, -0.40, -0.30]),
            ],
            swing: (0.0, 0, 0),
            tremor: true,
            held: BTreeMap::new(),
            asks: Vec::new(),
            // (A guess: two and a half frames at 90 a second, for a headset without a wire.)
            lead: 28 * MS,
        }
    }

    /// Does one line; an error says what is wrong with it and changes nothing.
    pub fn command(&mut self, line: &str, now: i64) -> Result<(), String> {
        let line = line.split('#').next().unwrap_or("").trim();
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some((&what, rest)) = words.split_first() else {
            return Ok(());
        };
        let number = |s: &str| -> Result<f32, String> {
            s.parse::<f32>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| format!("{s} is no number"))
        };
        // `... over 300`, `... for 300`: the time at the end.
        let timed = |rest: &[&str], word: &str| -> Result<(usize, Option<i64>), String> {
            match rest {
                [before @ .., w, ms] if *w == word => {
                    let ms = number(ms)?;
                    if !(0.0..=600_000.0).contains(&ms) {
                        return Err(format!("{ms} ms is not a time to use"));
                    }
                    Ok((before.len(), Some((f64::from(ms) * 1e6) as i64)))
                }
                _ => Ok((rest.len(), None)),
            }
        };
        let six = |v: &[&str]| -> Result<[f32; 6], String> {
            if v.len() != 6 {
                return Err("six numbers are needed: yaw pitch roll x y z".into());
            }
            let mut out = [0.0; 6];
            for (o, s) in out.iter_mut().zip(v) {
                *o = number(s)?;
            }
            Ok(out)
        };
        let button = |s: &str| -> Result<String, String> {
            BUTTONS
                .contains(&s)
                .then(|| s.to_string())
                .ok_or_else(|| format!("there is no button {s}"))
        };
        match (what, rest) {
            ("head", rest) => {
                let (n, over) = timed(rest, "over")?;
                self.head.go(six(&rest[..n])?, now, over.unwrap_or(0));
            }
            ("hand", [side @ ("left" | "right"), rest @ ..]) => {
                let (n, over) = timed(rest, "over")?;
                self.hands[usize::from(*side == "right")].go(
                    six(&rest[..n])?,
                    now,
                    over.unwrap_or(0),
                );
            }
            ("swing", [deg, ms]) => {
                let (deg, ms) = (number(deg)?, number(ms)?);
                if deg != 0.0 && ms < 200.0 {
                    return Err("a swing takes 200 ms or more".into());
                }
                self.swing = (deg, (f64::from(ms) * 1e6) as i64, now);
            }
            ("tremor", [on @ ("on" | "off")]) => self.tremor = *on == "on",
            ("stick", [side @ ("left" | "right"), rest @ ..]) => {
                let (n, length) = timed(rest, "for")?;
                let [x, y] = rest[..n] else {
                    return Err("two numbers are needed: right, up".into());
                };
                let (x, y) = (number(x)?.clamp(-1.0, 1.0), number(y)?.clamp(-1.0, 1.0));
                let side = &side[..1];
                for (axis, value) in [("x", x), ("y", y)] {
                    self.set(format!("{side}{axis}"), value, length);
                }
            }
            ("press", [name, rest @ ..]) => {
                let name = button(name)?;
                let (n, length) = timed(rest, "for")?;
                if n != 0 {
                    return Err("press NAME [for MS]".into());
                }
                self.set(name, 1.0, Some(length.unwrap_or(120 * MS)));
            }
            ("hold", [name]) => self.set(button(name)?, 1.0, None),
            ("hold", [name, value]) => {
                let value = number(value)?.clamp(0.0, 1.0);
                self.set(button(name)?, value, None);
            }
            ("release", ["all"]) => self.held.clear(),
            ("release", [name]) => {
                self.held.remove(&button(name)?);
            }
            ("shot", [name])
                if name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') =>
            {
                self.asks.push(Ask::Shot((*name).to_string()));
            }
            ("focus", [on @ ("on" | "off")]) => self.asks.push(Ask::Focus(*on == "on")),
            ("lead", [ms]) => {
                self.lead = (f64::from(number(ms)?.clamp(0.0, 200.0)) * 1e6) as i64;
            }
            ("mark", _) => {}
            _ => return Err("not understood".into()),
        }
        Ok(())
    }

    fn set(&mut self, name: String, value: f32, length: Option<i64>) {
        if value == 0.0 {
            self.held.remove(&name);
            return;
        }
        self.held.insert(
            name,
            Held {
                value,
                length,
                read: None,
            },
        );
    }

    /// The controllers as the game reads them now: all that is not at rest.
    pub fn read(&mut self, now: i64) -> BTreeMap<String, f32> {
        self.held.retain(|_, h| match (h.length, h.read) {
            (Some(length), Some(read)) => now - read < length,
            _ => true,
        });
        self.held
            .iter_mut()
            .map(|(name, h)| {
                h.read.get_or_insert(now);
                (name.clone(), h.value)
            })
            .collect()
    }

    /// Where the head truly is at `t`, which is not in the future.
    fn head_was(&self, t: i64) -> Pose {
        let mut v = self.head.at(t);
        let (deg, period, since) = self.swing;
        let wave = |t: i64, period: i64| {
            (t.rem_euclid(period) as f64 / period as f64 * std::f64::consts::TAU).sin() as f32
        };
        if deg != 0.0 && t > since {
            v[0] += deg * wave(t - since, period);
        }
        if self.tremor {
            v[0] += 0.05 * wave(t, 3_100 * MS);
            v[1] += 0.04 * wave(t, 2_300 * MS);
            v[3] += 0.001 * wave(t, 4_700 * MS);
            v[4] += 0.001 * wave(t, 3_700 * MS);
        }
        pose_of(v)
    }

    /// Where the head is at `t`; in the future as a headset foresees it: it goes on as it moves now.
    pub fn head(&self, t: i64, now: i64) -> Pose {
        if t <= now {
            return self.head_was(t);
        }
        let (a, b) = (self.head_was(now - SPEED_OVER), self.head_was(now));
        let k = ((t - now) as f64 / SPEED_OVER as f64) as f32;
        let w = turned(qmul(b.q, conj(a.q))).map(|v| v * k);
        Pose {
            q: unit(qmul(turn(w), b.q)),
            p: std::array::from_fn(|i| b.p[i] + (b.p[i] - a.p[i]) * k),
        }
    }

    pub fn hand(&self, hand: usize, t: i64) -> Pose {
        pose_of(self.hands[hand & 1].at(t))
    }
}

fn unit(q: Quat) -> Quat {
    let n = q.iter().map(|v| v * v).sum::<f32>().sqrt();
    q.map(|v| v / n)
}

/// The value of an input by its OpenXR name, e.g. `/user/hand/left/input/trigger/value`. Both controllers'
/// layouts are known: a name says what it is in either.
pub fn input(held: &BTreeMap<String, f32>, path: &str) -> f32 {
    let get = |name: &str| held.get(name).copied().unwrap_or(0.0);
    let Some(rest) = path.strip_prefix("/user/hand/") else {
        return 0.0;
    };
    let mut parts = rest.split('/');
    let (Some(hand), Some("input"), Some(what)) = (parts.next(), parts.next(), parts.next()) else {
        return 0.0;
    };
    let touch = parts.next() == Some("touch");
    let side = if hand == "left" { "l" } else { "r" };
    let value = match what {
        "trigger" => get(&format!("{side}t")),
        "squeeze" => get(&format!("{side}g")),
        "thumbstick" if touch => get(&format!("{side}x"))
            .abs()
            .max(get(&format!("{side}y")).abs())
            .max(get(&format!("{side}3"))),
        "thumbstick" => get(&format!("{side}3")),
        "bumper" => get(&format!("{side}b")),
        "dpad_up" | "dpad_down" | "dpad_left" | "dpad_right" => get(&what["dpad_".len()..]),
        "a" | "b" | "x" | "y" | "menu" | "view" => get(what),
        _ => 0.0,
    };
    if touch {
        f32::from(u8::from(value != 0.0))
    } else {
        value
    }
}

pub fn stick(held: &BTreeMap<String, f32>, path: &str) -> [f32; 2] {
    let side = if path.starts_with("/user/hand/left/") {
        "l"
    } else {
        "r"
    };
    ["x", "y"].map(|axis| held.get(&format!("{side}{axis}")).copied().unwrap_or(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn still() -> Script {
        let mut s = Script::new();
        s.command("tremor off", 0).unwrap();
        s
    }

    fn yaw_of(p: Pose) -> f32 {
        turned(p.q)[1].to_degrees()
    }

    #[test]
    fn the_head_goes_evenly_and_arrives() {
        let mut s = still();
        s.command("head 90 0 0 0.1 0 0 over 1000", 0).unwrap();
        assert!(yaw_of(s.head(0, 0)).abs() < 0.01);
        assert!((yaw_of(s.head(500 * MS, 500 * MS)) - 45.0).abs() < 0.1);
        let end = s.head(2000 * MS, 2000 * MS);
        assert!((yaw_of(end) - 90.0).abs() < 0.01 && (end.p[0] - 0.1).abs() < 1e-5);
        // To the left is towards -x.
        assert!(rotate(end.q, [0.0, 0.0, -1.0])[0] < -0.99);
    }

    #[test]
    fn the_future_goes_on_as_the_head_moves_now() {
        let mut s = still();
        s.command("head 90 0 0 0 0 0 over 1000", 0).unwrap();
        // In the middle it is 135 degrees a second: 20 ms make 2.7.
        let now = 500 * MS;
        let d = yaw_of(s.head(now + 20 * MS, now)) - yaw_of(s.head(now, now));
        assert!((d - 2.7).abs() < 0.1, "{d}");
        // It does not know that the movement ends.
        let now = 990 * MS;
        assert!(s.head(now + 50 * MS, now).q[3] > 0.0);
    }

    #[test]
    fn a_press_lasts_from_the_first_read() {
        let mut s = still();
        s.command("press a for 100", 0).unwrap();
        assert_eq!(s.read(5000 * MS).get("a"), Some(&1.0));
        assert_eq!(s.read(5099 * MS).get("a"), Some(&1.0));
        assert!(s.read(5100 * MS).is_empty());
    }

    #[test]
    fn sticks_triggers_and_names() {
        let mut s = still();
        s.command("stick left 0 1 for 50", 0).unwrap();
        s.command("hold rt 0.5", 0).unwrap();
        s.command("hold up # the direction pad", 0).unwrap();
        let held = s.read(0);
        assert_eq!(stick(&held, "/user/hand/left/input/thumbstick"), [0.0, 1.0]);
        assert_eq!(
            stick(&held, "/user/hand/right/input/thumbstick"),
            [0.0, 0.0]
        );
        assert_eq!(input(&held, "/user/hand/right/input/trigger/value"), 0.5);
        assert_eq!(input(&held, "/user/hand/right/input/trigger/touch"), 1.0);
        assert_eq!(input(&held, "/user/hand/left/input/thumbstick/touch"), 1.0);
        assert_eq!(input(&held, "/user/hand/left/input/thumbstick/click"), 0.0);
        assert_eq!(input(&held, "/user/hand/left/input/dpad_up/click"), 1.0);
        s.command("release all", 0).unwrap();
        assert!(s.read(0).is_empty());
    }

    #[test]
    fn nonsense_is_refused() {
        let mut s = still();
        for bad in [
            "head 1 2 3",
            "head a b c d e f",
            "press q",
            "stick left 1",
            "shot ../x",
            "fly",
            "swing 10 5",
            "head NaN 0 0 0 0 0",
        ] {
            assert!(s.command(bad, 0).is_err(), "{bad}");
        }
        assert!(s.command("", 0).is_ok() && s.command("# a remark", 0).is_ok());
        s.command("shot start-1", 0).unwrap();
        s.command("focus off", 0).unwrap();
        assert_eq!(s.asks, [Ask::Shot("start-1".into()), Ask::Focus(false)]);
    }

    #[test]
    fn poses_undo_themselves() {
        let a = Pose {
            q: angles(40.0, -20.0, 10.0),
            p: [1.0, 2.0, 3.0],
        };
        let id = a.inverse().then(a);
        assert!(id.p.iter().all(|v| v.abs() < 1e-5) && id.q[3].abs() > 0.99999);
    }
}
