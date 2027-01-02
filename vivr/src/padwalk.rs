//! Gamepad mode on foot (`pad_look`): looking around while running does not bend the path.
//!
//! The game walks the character where the left stick points from the camera that is drawn, and
//! that camera turns with the head: a glance to a side while running bent the path. Here, while
//! the stick is held, its "ahead" is a heading taken when the stick left rest; the right stick
//! (anything that turns the heading the view hangs from) turns it, the head does not. The host
//! turns the stick the game sees by the angle given here ([`Travel::step`]); the view is not
//! touched.
//!
//! With the stick at rest the heading is forgotten, and the body turns to the view quickly
//! ([`DEAD_ZONE`], [`TURN`]; lib.rs `stand_turn`), so the next push goes where the player looks:
//! it does so from the first moment, whether the body has come round yet or not.
//!
//! No game calls here: lib.rs gives the numbers (tested below).

/// Standing still, the view this far (radians) to a side of the body turns the body to it.
pub const DEAD_ZONE: f32 = 18.0 * core::f32::consts::PI / 180.0;
/// ... at least this fast (radians a second).
pub const TURN: f32 = 360.0 * core::f32::consts::PI / 180.0;
/// The stick counts as pushed from here (0 to 1), and stops counting below [`STICK_OFF`].
const STICK_ON: f32 = 0.30;
const STICK_OFF: f32 = 0.15;
/// At rest this long (us), the heading is forgotten: a flick from one side to the other passes
/// the centre in less.
const REST_US: u64 = 250_000;

fn wrap(a: f32) -> f32 {
    let two = 2.0 * core::f32::consts::PI;
    let r = a - two * libm::floorf((a + core::f32::consts::PI) / two);
    if r.is_finite() {
        r
    } else {
        0.0
    }
}

/// What ended: for the log.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ran {
    /// How long the heading was kept (ms).
    pub ms: u32,
    /// The furthest the head looked from it (radians).
    pub most: f32,
}

/// The heading the stick walks from, while it is held.
#[derive(Clone, Copy, Debug)]
pub struct Travel {
    /// The head's own turn (the view's heading less the heading the view hangs from) when the
    /// heading was taken.
    held: Option<f32>,
    pushed: bool,
    rest_since: u64,
    since: u64,
    most: f32,
}

impl Travel {
    pub const NEW: Self = Self {
        held: None,
        pushed: false,
        rest_since: 0,
        since: 0,
        most: 0.0,
    };

    /// A heading is kept now.
    pub fn held(&self) -> bool {
        self.held.is_some()
    }

    /// Not now (not on foot, not this mode, a menu...): the stick is the view's, as without this.
    pub fn off(&mut self, now_us: u64) -> Option<Ran> {
        let ran = self.end(now_us);
        *self = Self::NEW;
        ran
    }

    fn end(&mut self, now_us: u64) -> Option<Ran> {
        self.held.take().map(|_| Ran {
            ms: (now_us.saturating_sub(self.since) / 1000).min(u64::from(u32::MAX)) as u32,
            most: self.most,
        })
    }

    /// One call. `push`: how far the left stick is pushed (0 to 1); `look`: the head's own turn
    /// now (radians, to the left positive); `free`: the stick is the view's for now (the player
    /// aims or shoots), and the heading is the view's when that ends. Gives how far to turn the
    /// stick the game sees (radians, to the left positive; 0: as it is), and what ended.
    pub fn step(&mut self, now_us: u64, push: f32, look: f32, free: bool) -> (f32, Option<Ran>) {
        if !push.is_finite() || !look.is_finite() {
            return (0.0, self.off(now_us));
        }
        let pushed = push >= if self.pushed { STICK_OFF } else { STICK_ON };
        self.pushed = pushed;
        let mut ran = None;
        if pushed {
            self.rest_since = 0;
            if self.held.is_none() {
                self.since = now_us;
                self.most = 0.0;
            }
            if self.held.is_none() || free {
                self.held = Some(look);
            }
        } else {
            if self.rest_since == 0 {
                self.rest_since = now_us.max(1);
            }
            if free || now_us.saturating_sub(self.rest_since) >= REST_US {
                ran = self.end(now_us);
            }
        }
        let d = self.held.map_or(0.0, |h| wrap(h - look));
        self.most = self.most.max(d.abs());
        (d, ran)
    }
}

/// For the log, every half minute on foot: how the character was walked, so that one mode can
/// be read against the other (the stick's way is the same in both; what may differ is how often
/// the body is held to the view, which it is with a weapon in the hands).
#[derive(Clone, Copy, Debug)]
pub struct Walked {
    since: u64,
    gamepad: bool,
    with_view: bool,
    calls: u32,
    armed: u32,
    step: u32,
    held: u32,
    moving: u32,
    off_sum: f32,
    off_most: f32,
}

/// What [`Walked`] has to say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WalkedLine {
    pub gamepad: bool,
    /// `body_with_view` was on.
    pub with_view: bool,
    pub calls: u32,
    pub armed: u32,
    pub step: u32,
    pub held: u32,
    pub moving: u32,
    /// The body from the view while moving with the body left to the game: mean and most (deg).
    pub off_mean: f32,
    pub off_most: f32,
}

const WALKED_US: u64 = 30_000_000;

impl Walked {
    pub const NEW: Self = Self {
        since: 0,
        gamepad: false,
        with_view: false,
        calls: 0,
        armed: 0,
        step: 0,
        held: 0,
        moving: 0,
        off_sum: 0.0,
        off_most: 0.0,
    };

    /// One call on foot, in which mode (Gamepad, `body_with_view`). `step`: the body steps to a side facing the view; `held`: it is held
    /// to the view otherwise (standing, or armed); `off`: the body's heading from the view
    /// (radians) if the character moves.
    pub fn note(
        &mut self,
        now_us: u64,
        (gamepad, with_view): (bool, bool),
        armed: bool,
        step: bool,
        held: bool,
        off: Option<f32>,
    ) -> Option<WalkedLine> {
        let line = (self.calls > 0
            && (gamepad != self.gamepad
                || with_view != self.with_view
                || now_us.saturating_sub(self.since) >= WALKED_US))
            .then(|| WalkedLine {
                gamepad: self.gamepad,
                with_view: self.with_view,
                calls: self.calls,
                armed: self.armed,
                step: self.step,
                held: self.held,
                moving: self.moving,
                off_mean: if self.moving > 0 {
                    (self.off_sum / self.moving as f32).to_degrees()
                } else {
                    0.0
                },
                off_most: self.off_most.to_degrees(),
            });
        if line.is_some() || self.calls == 0 {
            *self = Self {
                since: now_us,
                gamepad,
                with_view,
                ..Self::NEW
            };
        }
        self.calls += 1;
        self.armed += u32::from(armed);
        self.step += u32::from(step);
        self.held += u32::from(held && !step);
        if let Some(d) = off.filter(|d| d.is_finite() && !step && !held) {
            self.moving += 1;
            self.off_sum += wrap(d).abs();
            self.off_most = self.off_most.max(wrap(d).abs());
        }
        line
    }
}

/// The stick as the player holds it (`lr`: -1 left to 1 right; `ud`: -1 ahead to 1 back, as the
/// game reads them), from what the game reads after the host turned it by `d`.
pub fn unturned(lr: f32, ud: f32, d: f32) -> (f32, f32) {
    if !d.is_finite() || d == 0.0 {
        return (lr, ud);
    }
    // The host: (x, y ahead) to (x cos d - y sin d, x sin d + y cos d). Back by -d.
    let (s, c) = (libm::sinf(-d), libm::cosf(-d));
    let (x, y) = (lr, -ud);
    (x * c - y * s, -(x * s + y * c))
}

/// Where the character goes (a heading, radians) with the view at `view`, the stick the player
/// holds at (`lr`, `ud`) and turned by `d` for the game: for the tests, as the game walks it.
#[cfg(test)]
fn goes(view: f32, lr: f32, ud: f32, d: f32) -> f32 {
    // What the host gives the game.
    let (s, c) = (libm::sinf(d), libm::cosf(d));
    let (x, y) = (lr, -ud);
    let (gx, gy) = (x * c - y * s, x * s + y * c);
    // The game: the stick from the camera drawn. Ahead is the view; to the right is less.
    wrap(view + libm::atan2f(-gx, gy))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEG: f32 = core::f32::consts::PI / 180.0;
    const STEP: u64 = 35_000;

    fn near(a: f32, b: f32, by: f32) -> bool {
        wrap(a - b).abs() < by
    }

    #[test]
    fn a_glance_while_running_keeps_the_path() {
        let mut t = Travel::NEW;
        let mut now = 1_000_000;
        // The view hangs from a heading of 40 degrees all along; the head looks ahead at first.
        let base = 40.0 * DEG;
        let (d, _) = t.step(now, 1.0, 0.0, false);
        assert_eq!(d, 0.0);
        assert!(near(goes(base, 0.0, -1.0, d), base, 1e-4));
        // The head goes 70 degrees to the left and back, then 50 to the right.
        for look in [10.0, 40.0, 70.0, 30.0, 0.0, -50.0, -50.0, 0.0] {
            now += STEP;
            let look = look * DEG;
            let (d, ran) = t.step(now, 1.0, look, false);
            assert!(ran.is_none());
            assert!(near(goes(base + look, 0.0, -1.0, d), base, 1e-4), "{look}");
        }
        // And the stick to the right walks to the right of the path, not of the view.
        now += STEP;
        let (d, _) = t.step(now, 1.0, 60.0 * DEG, false);
        assert!(near(
            goes(base + 60.0 * DEG, 1.0, 0.0, d),
            base - 90.0 * DEG,
            1e-4
        ));
    }

    #[test]
    fn the_right_stick_while_running_bends_the_path() {
        let mut t = Travel::NEW;
        let mut now = 1_000_000;
        let mut base = 0.0f32;
        let look = 25.0 * DEG;
        // The heading is taken with the head 25 degrees to the left: that is the path.
        let (d, _) = t.step(now, 0.8, look, false);
        assert!(near(goes(base + look, 0.0, -1.0, d), 25.0 * DEG, 1e-4));
        // The right stick turns the heading the view hangs from, 3 degrees a call to the right:
        // the head's own turn stays, and the path turns with the view.
        for _ in 0..20 {
            now += STEP;
            base -= 3.0 * DEG;
            let (d, _) = t.step(now, 0.8, look, false);
            assert_eq!(d, 0.0);
            assert!(near(goes(base + look, 0.0, -1.0, d), base + look, 1e-4));
        }
        assert!(near(base, -60.0 * DEG, 1e-4));
    }

    #[test]
    fn standing_a_look_to_a_side_and_then_ahead_goes_that_way() {
        let mut t = Travel::NEW;
        let mut now = 1_000_000;
        // Ran north and stopped.
        t.step(now, 1.0, 0.0, false);
        now += STEP;
        t.step(now, 0.0, 0.0, false);
        // Half a second at rest, the head 90 degrees to the left by the end.
        let mut ended = None;
        for i in 0..15 {
            now += STEP;
            let (d, ran) = t.step(now, 0.0, i as f32 * 6.0 * DEG, false);
            ended = ended.or(ran);
            // (Nothing to turn while at rest for long.)
            assert!(i < 8 || d == 0.0);
        }
        assert!(ended.is_some_and(|r| r.ms > 250 && r.ms < 400));
        assert!(!t.held());
        // The push ahead goes where the view looks at that moment, whatever the body does.
        now += STEP;
        let look = 90.0 * DEG;
        let (d, _) = t.step(now, 1.0, look, false);
        assert_eq!(d, 0.0);
        assert!(near(goes(look, 0.0, -1.0, d), 90.0 * DEG, 1e-4));
        // And stays there as the head comes back.
        now += STEP;
        let (d, _) = t.step(now, 1.0, 20.0 * DEG, false);
        assert!(near(goes(20.0 * DEG, 0.0, -1.0, d), 90.0 * DEG, 1e-4));
    }

    #[test]
    fn a_quick_flick_through_the_centre_keeps_the_heading() {
        let mut t = Travel::NEW;
        let mut now = 1_000_000;
        t.step(now, 1.0, 0.0, false);
        // Stick to the left with the head 45 degrees to the right, then through the centre
        // (three calls at rest, some 100 ms) to the right.
        let look = -45.0 * DEG;
        now += STEP;
        let (d, _) = t.step(now, 1.0, look, false);
        assert!(near(goes(look, -1.0, 0.0, d), 90.0 * DEG, 1e-4));
        for _ in 0..3 {
            now += STEP;
            let (_, ran) = t.step(now, 0.05, look, false);
            assert!(ran.is_none() && t.held());
        }
        now += STEP;
        let (d, _) = t.step(now, 1.0, look, false);
        assert!(near(goes(look, 1.0, 0.0, d), -90.0 * DEG, 1e-4));
        // Let go for longer than that: forgotten, and the next push is from the view.
        for _ in 0..9 {
            now += STEP;
            t.step(now, 0.0, look, false);
        }
        assert!(!t.held());
        now += STEP;
        let (d, _) = t.step(now, 1.0, look, false);
        assert_eq!(d, 0.0);
    }

    #[test]
    fn a_stick_near_the_edge_of_rest_does_not_switch() {
        let mut t = Travel::NEW;
        // Not yet pushed at 0.2; once pushed, 0.2 is still pushed.
        assert!(!{
            t.step(1, 0.2, 0.0, false);
            t.held()
        });
        t.step(2, 0.35, 0.0, false);
        assert!(t.held());
        let (d, ran) = t.step(1_000_000, 0.2, 0.5, false);
        assert!(ran.is_none() && (d + 0.5).abs() < 1e-5);
    }

    #[test]
    fn aiming_or_shooting_the_stick_is_the_views_and_the_path_starts_again_from_it() {
        let mut t = Travel::NEW;
        let mut now = 1_000_000;
        t.step(now, 1.0, 0.0, false);
        now += STEP;
        let (d, _) = t.step(now, 1.0, 30.0 * DEG, false);
        assert!((d + 30.0 * DEG).abs() < 1e-5);
        // The aim: nothing is turned, as it was before this.
        for look in [30.0, 50.0, 80.0] {
            now += STEP;
            let (d, _) = t.step(now, 1.0, look * DEG, true);
            assert_eq!(d, 0.0);
        }
        // Let go of the aim, still running: the path is where the view looked then.
        now += STEP;
        let (d, _) = t.step(now, 1.0, 60.0 * DEG, false);
        assert!(near(goes(60.0 * DEG, 0.0, -1.0, d), 80.0 * DEG, 1e-4));
        // At rest under the aim nothing is kept.
        now += STEP;
        let (d, ran) = t.step(now, 0.0, 60.0 * DEG, true);
        assert!(d == 0.0 && ran.is_some() && !t.held());
    }

    #[test]
    fn what_the_game_reads_is_turned_back_to_what_the_player_holds() {
        for d in [0.0f32, 0.4, -1.3, 2.9] {
            for (lr, ud) in [(0.0f32, -1.0f32), (0.7, 0.2), (-0.3, 0.9)] {
                // The host's turn of the stick.
                let (s, c) = (libm::sinf(d), libm::cosf(d));
                let (x, y) = (lr, -ud);
                let (gx, gy) = (x * c - y * s, x * s + y * c);
                let (a, b) = unturned(gx, -gy, d);
                assert!(
                    (a - lr).abs() < 1e-5 && (b - ud).abs() < 1e-5,
                    "{d} {lr} {ud}"
                );
            }
        }
        // Numbers that are none turn nothing, and end what was kept.
        let mut t = Travel::NEW;
        t.step(1, 1.0, 0.0, false);
        let (d, ran) = t.step(2, f32::NAN, 0.0, false);
        assert!(d == 0.0 && ran.is_some() && !t.held());
        assert_eq!(unturned(0.3, 0.4, f32::NAN), (0.3, 0.4));
    }

    #[test]
    fn the_walk_is_summed_up_by_mode() {
        let mut w = Walked::NEW;
        let mut now = 1_000_000;
        // Motion, armed: the body held to the view. Then Gamepad, empty hands: the game's walk.
        for _ in 0..100 {
            now += STEP;
            assert!(w
                .note(now, (false, false), true, false, true, Some(0.5))
                .is_none());
        }
        let line = w.note(
            now + STEP,
            (true, false),
            false,
            false,
            false,
            Some(40.0 * DEG),
        );
        assert_eq!(
            line.map(|l| (l.gamepad, l.calls, l.armed, l.held, l.moving)),
            Some((false, 100, 100, 100, 0))
        );
        now += STEP;
        for _ in 0..9 {
            now += STEP;
            w.note(now, (true, false), false, false, false, Some(-20.0 * DEG));
        }
        let line = w
            .note(now + WALKED_US, (true, false), false, true, false, None)
            .unwrap();
        assert!(line.gamepad && line.calls == 10 && line.armed == 0 && line.moving == 10);
        assert!((line.off_mean - 22.0).abs() < 0.01 && (line.off_most - 40.0).abs() < 0.01);
        // The setting switched in mid-walk: a line for what was before, at once.
        let line = w.note(
            now + WALKED_US + STEP,
            (true, true),
            false,
            false,
            true,
            None,
        );
        assert!(line.is_some_and(|l| !l.with_view && l.calls == 1 && l.step == 1));
    }

    #[test]
    fn the_angle_is_the_short_way_round() {
        let mut t = Travel::NEW;
        t.step(1, 1.0, 170.0 * DEG, false);
        let (d, _) = t.step(2, 1.0, -170.0 * DEG, false);
        assert!((d + 20.0 * DEG).abs() < 1e-4, "{d}");
    }
}
