//! A short dim as the view goes somewhere else at once: the game's picture with the new view comes up from
//! nearly dark (vivr's `third_stick`: a step round the character, a look back from behind a vehicle).
//!
//! The mod says that it puts the view elsewhere ([`crate::shm::GAME_FADE`], for a third of a second), but the
//! first picture drawn from there comes some frames later. It is known by its camera, which jumped: the dim begins
//! with that very picture, so nothing is waited for and nothing of the old view is darkened.
//!
//! And the dark for as long as the mod asks for it ([`Blink::cover`], its `veh_out_dark`: climbing out of a
//! vehicle on its side, thrown out of one): black in [`CLOSE`], back in [`LIGHT`]. It is never longer than
//! [`MOST`], and over when the mod's calls stop.

use std::time::{Duration, Instant};

use crate::cam::{same_shot, Cam};

/// How much of the first picture's light is taken (what is left looks a quarter as bright), and how long until
/// all of it is back.
const DARK: f32 = 0.95;
const OPEN: Duration = Duration::from_millis(160);

/// How long all of the light takes to go, and to come back, for [`Blink::cover`].
const CLOSE: Duration = Duration::from_millis(200);
const LIGHT: Duration = Duration::from_millis(300);
/// Longer than this it is not dark, whatever the mod says (it ends it after 5 s itself); nor once its calls
/// have not gone on for the second.
const MOST: Duration = Duration::from_secs(7);
const STALE: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Blink {
    last: Option<Cam>,
    from: Option<Instant>,
    cover: Cover,
}

/// The dark the mod asks for: how much of the light is gone (0 to 1), when that was worked out, since when it
/// is asked for, and the mod's calls as last seen to go on.
#[derive(Clone, Copy, Debug, Default)]
struct Cover {
    gone: f32,
    at: Option<Instant>,
    since: Option<Instant>,
    calls: Option<(u32, Instant)>,
}

impl Blink {
    /// A new picture of the game, drawn with `cam`; `asked`: the mod put the view elsewhere just now. How much
    /// of its light is taken.
    pub(crate) fn picture(&mut self, cam: Option<Cam>, asked: bool, now: Instant) -> f32 {
        if let Some(c) = cam {
            if asked && self.last.is_some_and(|l| !same_shot(&l, &c)) {
                self.from = Some(now);
            }
            self.last = Some(c);
        }
        self.dim(now)
    }

    /// Before every picture, also one drawn again: the mod wants it dark (`asked`), and the count of its calls.
    /// How long it was dark, once it is asked for no more.
    pub(crate) fn cover(&mut self, (asked, calls): (bool, u32), now: Instant) -> Option<Duration> {
        let c = &mut self.cover;
        if c.calls.is_none_or(|(n, _)| n != calls) {
            c.calls = Some((calls, now));
        }
        let lives = c
            .calls
            .is_some_and(|(_, at)| now.saturating_duration_since(at) < STALE);
        let over = match (asked, c.since) {
            (true, None) => {
                c.since = Some(now);
                None
            }
            (false, Some(since)) => {
                c.since = None;
                Some(now.saturating_duration_since(since))
            }
            _ => None,
        };
        let dark = lives
            && c.since
                .is_some_and(|s| now.saturating_duration_since(s) < MOST);
        // (A first picture after a while without any goes on from the last one.)
        let dt = c.at.map_or(Duration::ZERO, |at| {
            now.saturating_duration_since(at)
                .min(Duration::from_millis(100))
        });
        c.at = Some(now);
        let by = |all: Duration| dt.as_secs_f32() / all.as_secs_f32();
        c.gone = if dark {
            (c.gone + by(CLOSE)).min(1.0)
        } else {
            (c.gone - by(LIGHT)).max(0.0)
        };
        over
    }

    /// The same for a picture drawn again.
    pub(crate) fn dim(&mut self, now: Instant) -> f32 {
        // (Begins and ends gently.)
        let g = self.cover.gone;
        self.opening(now).max(g * g * (3.0 - 2.0 * g))
    }

    fn opening(&mut self, now: Instant) -> f32 {
        let Some(from) = self.from else { return 0.0 };
        let gone = now.saturating_duration_since(from);
        if gone >= OPEN {
            self.from = None;
            return 0.0;
        }
        DARK * (1.0 - gone.as_secs_f32() / OPEN.as_secs_f32())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera at `x` (m) looking `deg` to the left of north.
    fn cam(x: f32, deg: f32) -> Cam {
        let (s, c) = deg.to_radians().sin_cos();
        Cam {
            m: [
                c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, 0.0, 1.7, 1.0,
            ],
            eye: 0,
            fov_deg: 90.0,
            near: 0.05,
            far: 1000.0,
            pose_seq: 0,
            aspect: 1.0,
            shift: [0.0; 2],
        }
    }

    #[test]
    fn the_first_picture_of_the_new_view_is_dark_and_it_opens() {
        let (mut b, t) = (Blink::default(), Instant::now());
        let ms = |n: u64| t + Duration::from_millis(n);
        assert_eq!(b.picture(Some(cam(0.0, 0.0)), true, ms(0)), 0.0);
        // Asked for, and the old view still comes: as bright as it was.
        assert_eq!(b.picture(Some(cam(0.1, 2.0)), true, ms(31)), 0.0);
        assert_eq!(b.picture(Some(cam(1.9, 47.0)), true, ms(62)), DARK);
        let next = b.picture(Some(cam(2.0, 47.0)), true, ms(93));
        assert!(next > 0.5 && next < DARK, "{next}");
        assert!(b.dim(ms(120)) < next);
        assert_eq!(b.picture(Some(cam(2.0, 47.0)), false, ms(230)), 0.0);
        assert_eq!(b.dim(ms(231)), 0.0);
    }

    /// `n` pictures 11 ms apart: how much light the last has taken from it, and the longest step between two.
    fn show(
        b: &mut Blink,
        t: &mut Instant,
        n: u32,
        asked: bool,
        calls: impl Fn(u32) -> u32,
    ) -> (f32, f32) {
        let (mut was, mut most) = (b.dim(*t), 0.0f32);
        for k in 0..n {
            *t += Duration::from_millis(11);
            b.cover((asked, calls(k)), *t);
            let now = b.dim(*t);
            most = most.max((now - was).abs());
            was = now;
        }
        (was, most)
    }

    #[test]
    fn it_gets_dark_stays_so_and_the_light_comes_back() {
        let (mut b, mut t) = (Blink::default(), Instant::now());
        assert_eq!(show(&mut b, &mut t, 20, false, |k| k).0, 0.0);
        let (half, step) = show(&mut b, &mut t, 9, true, |k| 100 + k);
        assert!((0.3..0.7).contains(&half) && step < 0.1, "{half} {step}");
        assert_eq!(show(&mut b, &mut t, 11, true, |k| 200 + k).0, 1.0);
        assert_eq!(show(&mut b, &mut t, 200, true, |k| 300 + k).0, 1.0);
        let (half, step) = show(&mut b, &mut t, 14, false, |k| 600 + k);
        assert!((0.3..0.7).contains(&half) && step < 0.1, "{half} {step}");
        assert_eq!(show(&mut b, &mut t, 15, false, |k| 700 + k).0, 0.0);
    }

    #[test]
    fn the_dark_ends_by_itself() {
        // The mod's calls stop (a menu, a scene, a crash): light within a second.
        let (mut b, mut t) = (Blink::default(), Instant::now());
        assert_eq!(show(&mut b, &mut t, 60, true, |k| k).0, 1.0);
        assert_eq!(show(&mut b, &mut t, 60, true, |_| 59).0, 0.0);
        // It is asked for for ever: 7 s; and not again until it was let go.
        let (mut b, mut t) = (Blink::default(), Instant::now());
        assert_eq!(show(&mut b, &mut t, 620, true, |k| k).0, 1.0);
        assert_eq!(show(&mut b, &mut t, 60, true, |k| 1000 + k).0, 0.0);
        assert_eq!(show(&mut b, &mut t, 900, true, |k| 2000 + k), (0.0, 0.0));
        t += Duration::from_millis(11);
        assert!(b.cover((false, 1), t).is_some_and(|d| d.as_secs() >= 10));
        assert_eq!(show(&mut b, &mut t, 30, true, |k| 4000 + k).0, 1.0);
    }

    #[test]
    fn a_cut_nobody_asked_for_is_the_games() {
        let (mut b, t) = (Blink::default(), Instant::now());
        b.picture(Some(cam(0.0, 0.0)), false, t);
        assert_eq!(b.picture(Some(cam(50.0, 90.0)), false, t), 0.0);
        // A picture without a camera says nothing.
        assert_eq!(b.picture(None, true, t), 0.0);
        assert_eq!(b.picture(Some(cam(50.0, 91.0)), true, t), 0.0);
    }
}
