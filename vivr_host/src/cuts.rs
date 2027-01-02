//! Short cuts of the VR picture (0.5.11, thread "Quitar el fotograma que corta la VR").
//!
//! Every now and then the player sees the VR picture go for a moment and come back. This module
//! keeps what is needed to say, in the log, when each kind of cut happened (with the PC's clock,
//! so it can be matched with what the player saw) and how long it lasted: the headset taking the
//! focus away for a moment, the runtime not asking for a picture, a headset frame with nothing to
//! show, the headset's position not known for a moment, the headset loop or the game stalling, a
//! picture drawn far from where the head was, and a picture that came without its depth.
//!
//! The lines start with `hitch HH:MM:SS.mmm:`.

use std::time::{Duration, Instant};

/// A short focus loss (the runtime's own overlay for a moment) keeps giving the head's position
/// to the mod; only a longer one (the headset taken off, the runtime's menu) withholds it.
pub(crate) const FOCUS_GRACE: Duration = Duration::from_millis(1500);
/// A head position the runtime stops giving for a moment is held at its last place this long.
pub(crate) const PLACE_HOLD: Duration = Duration::from_millis(500);
/// A headset loop round longer than this is a stall worth a line.
pub(crate) const WAIT_GAP: Duration = Duration::from_millis(60);
/// No new game picture for this long is a freeze worth a line.
pub(crate) const PICTURE_GAP: Duration = Duration::from_millis(250);
/// A picture shown this far from the head (degrees, metres) is worth a line.
pub(crate) const POSE_FAR_DEG: f32 = 40.0;
pub(crate) const POSE_FAR_M: f32 = 0.30;
/// The game's field of view changing by more than this between two pictures (degrees).
pub(crate) const FOV_JUMP_DEG: f32 = 5.0;
/// (0.5.119) Within this of the field of view asked for (degrees) a picture is of the view that was asked.
pub(crate) const SAME_FOV_DEG: f32 = 0.5;

/// Whether a picture is of another camera of the game: its field of view is far from the `last` one's (0:
/// none yet), and (0.5.119) is not the one `asked` for now (it is then our view that changed).
pub(crate) fn foreign_fov(fov: f32, last: f32, asked: f32) -> bool {
    last > 0.0 && (fov - last).abs() > FOV_JUMP_DEG && (fov - asked).abs() > SAME_FOV_DEG
}
/// For how long pictures of another camera (another field of view) are left out before they
/// are taken as a real change of the VR camera's field of view.
pub(crate) const FOREIGN_HOLD: Duration = Duration::from_millis(700);
/// Pictures without depth in a row that are left out (the last stereo picture stays) before
/// the picture goes flat for want of depth.
pub(crate) const FLAT_SKIP: u32 = 3;
/// No run writes more cut lines than this.
const MAX_LINES: u32 = 3000;

/// A run of headset frames in which something was so.
#[derive(Default)]
pub(crate) struct Run {
    since: Option<Instant>,
    frames: u32,
}

impl Run {
    /// One headset frame; when a run ends, how many frames and how long it lasted.
    pub(crate) fn step(&mut self, on: bool, now: Instant) -> Option<(u32, Duration)> {
        match (on, self.since) {
            (true, None) => {
                self.since = Some(now);
                self.frames = 1;
                None
            }
            (true, Some(_)) => {
                self.frames += 1;
                None
            }
            (false, Some(t)) => {
                self.since = None;
                Some((self.frames, now.duration_since(t)))
            }
            (false, None) => None,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn active(&self) -> bool {
        self.since.is_some()
    }
}

#[derive(Default)]
pub(crate) struct Cuts {
    /// When the session last stopped being focused (none while focused).
    pub unfocused_at: Option<Instant>,
    /// Frames the runtime said not to render, while the session runs.
    pub no_render: Run,
    /// Frames that were to show a picture and showed nothing.
    pub empty: Run,
    /// Frames without the headset's position.
    pub no_place: Run,
    /// The head's last known place, and when.
    pub last_place: Option<([f32; 3], Instant)>,
    /// When the last headset frame's wait came back.
    pub last_wait: Option<Instant>,
    /// (0.5.115) How long the last headset frame spent on the game's picture.
    pub picture_took: Duration,
    /// When the last new game picture was taken, and its field of view.
    pub last_picture: Option<Instant>,
    pub last_fov: f32,
    /// Pictures without depth in a row, and how many were left out.
    pub no_depth_run: u32,
    pub no_depth_skipped: u32,
    /// Pictures of another camera being left out: since when, how many, their field of view;
    /// and how many were left out in all.
    pub foreign_since: Option<Instant>,
    pub foreign_n: u32,
    pub foreign_fov: f32,
    pub foreign_hidden: u32,
    /// Counted for the stats line: cuts of each kind since the start.
    pub total: u32,
    lines: u32,
}

impl Cuts {
    /// Whether one more cut line may be written (and counts it).
    pub(crate) fn line(&mut self) -> bool {
        self.total += 1;
        self.lines += 1;
        self.lines <= MAX_LINES
    }

    /// The head's position for this frame: the runtime's, or for a moment after it stops giving
    /// one the last known place (`held` then).
    pub(crate) fn place(
        &mut self,
        given: Option<[f32; 3]>,
        now: Instant,
    ) -> (Option<[f32; 3]>, bool) {
        match given {
            Some(p) => {
                self.last_place = Some((p, now));
                (Some(p), false)
            }
            None => match self.last_place {
                Some((p, at)) if now.duration_since(at) < PLACE_HOLD => (Some(p), true),
                _ => (None, false),
            },
        }
    }

    /// Whether the head's position is withheld from the mod for want of focus: only once the
    /// focus has been away for longer than a short overlay.
    pub(crate) fn focus_withheld(&self, focused: bool, now: Instant) -> bool {
        !focused
            && self
                .unfocused_at
                .is_none_or(|t| now.duration_since(t) >= FOCUS_GRACE)
    }
}

/// Angle between two unit quaternions (degrees).
pub(crate) fn angle_deg(a: [f32; 4], b: [f32; 4]) -> f32 {
    let dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3])
        .abs()
        .min(1.0);
    2.0 * dot.acos().to_degrees()
}

pub(crate) fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[macro_export]
macro_rules! cut {
    ($cuts:expr, $($arg:tt)*) => {
        if $cuts.line() {
            $crate::logger::write(format_args!("hitch {}: {}", $crate::logger::clock(), format_args!($($arg)*)))
        }
    };
}

/// (0.5.116) Which picture the headset thread shows next (`ready_pictures`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Pick {
    /// The newest one.
    Newest,
    /// The one the newest replaced: the card has finished it, and not the newest.
    Before,
    /// A new one is there, but the card has finished neither.
    NotYet,
    /// Nothing newer than the one shown.
    Nothing,
}

/// The picture to show after the one with the serial `last`, of the `newest` and the one `before`
/// it (each: its serial, and the value the present side's fence has once its copy is done).
/// `ready`: only one whose copy the card has finished (`done`: where that fence is); `force`: the
/// newest all the same. Without `ready`: the newest, as it always was.
pub(crate) fn pick(
    newest: Option<(u64, u64)>,
    before: Option<(u64, u64)>,
    last: u64,
    ready: bool,
    done: u64,
    force: bool,
) -> Pick {
    let Some((serial, fence)) = newest.filter(|n| n.0 != last) else {
        return Pick::Nothing;
    };
    if !ready || force || fence <= done {
        return Pick::Newest;
    }
    match before {
        // (Never back to a picture from before the one shown.)
        Some((s, f)) if s > last && s < serial && f <= done => Pick::Before,
        _ => Pick::NotYet,
    }
}

/// Alternate-eye stereo: whether the other eye's own picture can be shown beside this one, by the shapes
/// of their views (each: `Frame::aspect`, `Frame::shift`). `each_own`: each eye is shown with the
/// view its picture was drawn with; otherwise both are shown with one shape.
pub(crate) fn beside(a: (f32, [f32; 2]), b: (f32, [f32; 2]), each_own: bool) -> bool {
    each_own || (a.0 - b.0).abs() < 0.001 && (a.1[1] - b.1[1]).abs() < 0.001
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_eyes_have_one_shape_or_each_its_own() {
        let (square, wide) = ((1.301, [0.0, -0.25]), (1.991, [0.0, -0.25]));
        assert!(beside(square, square, false) && !beside(square, wide, false));
        // (As the view grows in a turn of the head: the other eye's is still as it was.)
        assert!(beside(square, wide, true));
        // With the top and without it (`view_top`).
        assert!(!beside(square, (1.301, [0.0, 0.0]), false));
    }

    #[test]
    fn our_own_view_that_changed_is_no_other_camera() {
        // The game's own camera (50) is, a small change is not, nor the first picture.
        assert!(foreign_fov(50.0, 100.8, 100.8) && foreign_fov(50.0, 94.8, 94.8));
        assert!(!foreign_fov(97.0, 100.8, 100.8) && !foreign_fov(50.0, 0.0, 100.8));
        // `view_top` from 1 to 0.6 and back.
        assert!(!foreign_fov(88.0, 100.8, 88.0) && !foreign_fov(100.8, 88.0, 100.8));
    }

    #[test]
    fn a_run_reports_its_length_when_it_ends() {
        let t0 = Instant::now();
        let mut r = Run::default();
        assert_eq!(r.step(false, t0), None);
        assert_eq!(r.step(true, t0), None);
        assert_eq!(r.step(true, t0 + Duration::from_millis(11)), None);
        assert!(r.active());
        let end = r.step(false, t0 + Duration::from_millis(22)).unwrap();
        assert_eq!(end.0, 2);
        assert_eq!(end.1, Duration::from_millis(22));
        assert!(!r.active());
    }

    #[test]
    fn a_lost_position_is_held_for_a_moment_only() {
        let t0 = Instant::now();
        let mut c = Cuts::default();
        assert_eq!(
            c.place(Some([1.0, 2.0, 3.0]), t0),
            (Some([1.0, 2.0, 3.0]), false)
        );
        assert_eq!(
            c.place(None, t0 + Duration::from_millis(100)),
            (Some([1.0, 2.0, 3.0]), true)
        );
        assert_eq!(
            c.place(None, t0 + PLACE_HOLD + Duration::from_millis(1)),
            (None, false)
        );
    }

    #[test]
    fn a_short_focus_loss_keeps_the_position() {
        let t0 = Instant::now();
        let mut c = Cuts::default();
        assert!(!c.focus_withheld(true, t0));
        c.unfocused_at = Some(t0);
        assert!(!c.focus_withheld(false, t0 + Duration::from_millis(600)));
        assert!(c.focus_withheld(false, t0 + FOCUS_GRACE));
        // Never focused yet (start of the session): withheld.
        assert!(Cuts::default().focus_withheld(false, t0));
    }

    #[test]
    fn angles_between_quaternions() {
        let id = [0.0, 0.0, 0.0, 1.0];
        assert!(angle_deg(id, id) < 0.01);
        let h = std::f32::consts::FRAC_PI_4; // 90 degrees about y
        let q = [0.0, h.sin(), 0.0, h.cos()];
        assert!((angle_deg(id, q) - 90.0).abs() < 0.1);
        assert!((distance([0.0; 3], [3.0, 4.0, 0.0]) - 5.0).abs() < 1e-6);
    }

    #[test]
    fn the_picture_shown_next() {
        // (serial, fence value); the card has finished the copies up to `done`.
        let (a, b) = (Some((10, 100)), Some((11, 101)));
        // As it always was: the newest, finished or not; nothing when it is the one shown.
        assert_eq!(pick(b, a, 10, false, 0, false), Pick::Newest);
        assert_eq!(pick(b, a, 11, false, 0, false), Pick::Nothing);
        assert_eq!(pick(None, None, 0, true, 0, false), Pick::Nothing);
        // Ready pictures: the newest once the card has finished it.
        assert_eq!(pick(b, a, 10, true, 101, false), Pick::Newest);
        assert_eq!(pick(b, a, 10, true, 100, false), Pick::NotYet);
        // The one before it, when that one is finished and was not shown yet.
        assert_eq!(pick(b, a, 9, true, 100, false), Pick::Before);
        assert_eq!(pick(b, a, 9, true, 99, false), Pick::NotYet);
        // Never back: with the newest shown, the one before it is not new.
        assert_eq!(pick(b, a, 11, true, 200, false), Pick::Nothing);
        // No picture for too long: the newest, unfinished as it is.
        assert_eq!(pick(b, a, 10, true, 0, true), Pick::Newest);
        // A lost device completes every fence at once.
        assert_eq!(pick(b, None, 10, true, u64::MAX, false), Pick::Newest);
    }
}
