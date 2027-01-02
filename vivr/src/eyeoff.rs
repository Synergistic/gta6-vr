//! Seated: how far the picture is from the seat's eye point, and through what.
//!
//! "For a brief moment I was way too far back" (run 48) could not be told from the log for a moment in
//! the middle of a ride: several things move the picture's place, each by its own rules. This only
//! watches them: each one's share at every call, and one line when together they had the picture more
//! than [`FAR_M`] from the eye point. The player's own head is told too but does not count, or every
//! lean to a window would be a line.

use alloc::format;
use alloc::string::String;

use viper_rt::math::Vec3;

const ZERO: Vec3 = Vec3::new(0.0, 0.0, 0.0);

/// Further than this (m) is worth a line, until it is nearer than the second again.
pub const FAR_M: f32 = 0.15;
const NEAR_M: f32 = 0.10;
/// Told no later than this (us) after it began, and the next one no sooner than that after it.
const MOST_US: u64 = 5_000_000;
const AGAIN_US: u64 = 10_000_000;
/// Calls further apart than this (us) are not one ride.
const GAP_US: u64 = 500_000;
/// Lines in one session.
const LINES: u32 = 60;

/// What moves the picture, in the character's axes (to the right, ahead, up; m).
#[derive(Clone, Copy, Debug)]
pub struct Shares {
    /// Going with the character's head bone: ducking, getting in or out.
    pub follow: Vec3,
    /// What a new attachment of the camera left, going away by degrees (`seat_way`).
    pub seat: Vec3,
    /// The steadier ride (`veh_ride`).
    pub ride: Vec3,
    /// The eyes' way to the place the steering wheel gives.
    pub wheel: Vec3,
    /// The view's own way through the door, and what is left of it afterwards.
    pub way: Vec3,
    /// The game's camera against where this mod attached it in the last calls: the lead or lag.
    pub camera: Vec3,
    /// The player's own head; and the character's head bone from the eye point. Neither counts.
    pub own: Vec3,
    pub bone: Vec3,
}

impl Shares {
    pub const NONE: Shares = Shares {
        follow: ZERO,
        seat: ZERO,
        ride: ZERO,
        wheel: ZERO,
        way: ZERO,
        camera: ZERO,
        own: ZERO,
        bone: ZERO,
    };

    fn off(&self) -> Vec3 {
        self.follow + self.seat + self.ride + self.wheel + self.way + self.camera
    }
}

/// How far `p` is from the line through the places `path`, and which way: the camera was drawn at one of
/// the last calls' places or between two of them, which one is not known.
pub fn off_path(p: Vec3, path: &[Vec3]) -> Vec3 {
    let mut best: Option<Vec3> = None;
    for k in 0..path.len() {
        let a = path[k];
        let way = path.get(k + 1).map_or(ZERO, |b| *b - a);
        let l2 = way.dot(way);
        let t = if l2 > 1e-9 {
            ((p - a).dot(way) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = p - (a + way * t);
        if d.is_finite() && best.is_none_or(|b| d.length() < b.length()) {
            best = Some(d);
        }
    }
    best.unwrap_or(ZERO)
}

/// The last calls' places of the camera (world).
#[derive(Clone, Copy, Debug)]
pub struct Path {
    at: [Vec3; 4],
    many: usize,
}

impl Path {
    pub const NEW: Path = Path {
        at: [ZERO; 4],
        many: 0,
    };

    pub fn add(&mut self, at: Vec3) {
        self.at.rotate_left(1);
        self.at[3] = at;
        self.many = (self.many + 1).min(4);
    }

    /// How far off it one of `drawn` is, the nearest. (Nothing before it is known for all its calls: a
    /// car that drives has the camera drawn where it was some calls ago.)
    pub fn off(&self, drawn: [Vec3; 2]) -> Vec3 {
        if self.many < self.at.len() {
            return ZERO;
        }
        let [a, b] = drawn.map(|d| off_path(d, &self.at));
        if a.length() <= b.length() {
            a
        } else {
            b
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Watch {
    pub path: Path,
    last_us: u64,
    /// Since when it is far (us; 0: it is not), and the worst of it with the vehicle's speed then.
    since: u64,
    worst: (Shares, f32),
    told_us: u64,
    lines: u32,
}

impl Watch {
    pub const NEW: Watch = Watch {
        path: Path::NEW,
        last_us: 0,
        since: 0,
        worst: (Shares::NONE, 0.0),
        told_us: 0,
        lines: 0,
    };

    /// Out of the seat, or the view is meant to be somewhere else.
    pub fn rest(&mut self) {
        self.path = Path::NEW;
        self.since = 0;
        self.last_us = 0;
    }

    /// The camera is attached at `at` (world) on this call. After a gap in the calls (the game's menu) the
    /// places before it say nothing: the camera last drawn is the game's own then, 7 m off (run 50).
    pub fn place(&mut self, at: Vec3, now_us: u64) {
        if self.last_us != 0 && now_us.saturating_sub(self.last_us) > GAP_US {
            self.rest();
        }
        self.path.add(at);
    }

    /// One call seated, at `speed` (m/s). A line once it is over.
    pub fn step(&mut self, s: Shares, speed: f32, now_us: u64) -> Option<String> {
        if self.last_us != 0 && now_us.saturating_sub(self.last_us) > GAP_US {
            self.since = 0;
        }
        self.last_us = now_us.max(1);
        let far = s.off().length();
        if !far.is_finite() {
            return None;
        }
        if self.since == 0 {
            let soon = self.told_us != 0 && now_us.saturating_sub(self.told_us) < AGAIN_US;
            if far <= FAR_M || soon || self.lines >= LINES {
                return None;
            }
            self.since = now_us.max(1);
            self.worst = (s, speed);
            return None;
        }
        if far > self.worst.0.off().length() {
            self.worst = (s, speed);
        }
        let us = now_us.saturating_sub(self.since);
        if far > NEAR_M && us < MOST_US {
            return None;
        }
        self.since = 0;
        self.told_us = now_us.max(1);
        self.lines += 1;
        let (w, speed) = self.worst;
        let p = |v: Vec3| {
            format!(
                "({:.0}, {:.0}, {:.0})",
                v.x * 100.0,
                v.y * 100.0,
                v.z * 100.0
            )
        };
        Some(format!(
            "seated: the picture was up to {:.0} cm from the seat's eye point, for {:.1} s{}, at {:.1} m/s; cm to the right, ahead, up: {} in all = with the character's head (ducking) {} + the seat's new place {} + steady ride {} + the wheel's place {} + left of the way in {} + the game's camera off its place (lead) {}; not counted: the player's own head {}, the character's head bone from the eye point {}",
            w.off().length() * 100.0,
            us as f32 / 1e6,
            if far > NEAR_M { " and on" } else { "" },
            speed,
            p(w.off()),
            p(w.follow),
            p(w.seat),
            p(w.ride),
            p(w.wheel),
            p(w.way),
            p(w.camera),
            p(w.own),
            p(w.bone)
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: u64 = 33_000;

    fn back(m: f32) -> Shares {
        Shares {
            way: Vec3::new(0.0, -m, 0.0),
            ..Shares::NONE
        }
    }

    #[test]
    fn a_picture_far_from_the_seat_is_told_once_with_the_worst() {
        let (mut w, mut now) = (Watch::NEW, 1_000_000u64);
        let mut lines = Vec::new();
        for k in 0..60 {
            now += DT;
            lines.extend(w.step(back((0.37 - k as f32 * 0.01).max(0.0)), 9.0, now));
        }
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("up to 37 cm") && lines[0].contains("(0, -37, 0) + the game's"));
        // The next one not at once; and one that stays is told while it stays.
        for _ in 0..600 {
            now += DT;
            lines.extend(w.step(back(0.2), 9.0, now));
        }
        assert_eq!(lines.len(), 2);
        assert!(lines[1].contains(" and on"));
    }

    #[test]
    fn the_players_own_lean_is_no_line() {
        let (mut w, mut now) = (Watch::NEW, 1_000_000u64);
        for _ in 0..600 {
            now += DT;
            let s = Shares {
                own: Vec3::new(0.4, 0.3, 0.0),
                bone: Vec3::new(0.0, 0.5, -0.1),
                ..back(0.10)
            };
            assert!(w.step(s, 0.0, now).is_none());
        }
    }

    #[test]
    fn the_games_own_camera_as_its_menu_closes_is_no_line() {
        let (mut w, mut now) = (Watch::NEW, 1_000_000u64);
        let (at, menu) = (Vec3::new(1.0, 2.0, 1.0), Vec3::new(5.9, -2.6, -0.2));
        let mut call = |now: u64, drawn: Vec3| {
            w.place(at, now);
            let camera = w.path.off([drawn; 2]);
            let s = Shares {
                camera,
                ..Shares::NONE
            };
            w.step(s, 0.0, now)
        };
        for _ in 0..30 {
            now += DT;
            assert!(call(now, at).is_none());
        }
        now += 60_000_000;
        for drawn in [menu, at, at, at, at, at] {
            now += DT;
            assert!(call(now, drawn).is_none());
        }
        // In the middle of a ride such a picture is told.
        now += DT;
        assert!(call(now, menu).is_none());
        now += DT;
        assert!(call(now, at).is_some());
    }

    #[test]
    fn a_camera_drawn_a_call_late_is_at_its_place() {
        // 20 m/s and the brakes: wherever between the last calls' places it was drawn.
        let mut p = Path::NEW;
        for y in [0.0f32, 0.66, 1.30, 1.70, 1.80] {
            p.add(Vec3::new(0.0, y, 1.0));
            assert!(y > 1.5 || p.off([ZERO; 2]).length() == 0.0);
        }
        let moved = Vec3::new(0.3, 0.0, 0.0);
        for y in [0.66f32, 1.0, 1.5, 1.8] {
            let at = Vec3::new(0.0, y, 1.0);
            assert!(p.off([at, at - moved]).length() < 1e-3);
            assert!(p.off([at + moved, at]).length() < 1e-3);
        }
        let d = p.off([Vec3::new(0.0, 2.1, 1.0); 2]);
        assert!((d.y - 0.3).abs() < 1e-3, "{d:?}");
        assert!(Path::NEW.off([moved; 2]).length() == 0.0);
    }
}
