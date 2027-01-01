//! (0.5.125) `move_between`: the headset asks for 90 pictures a second and the game gives 27 to 39, so most
//! headset frames show the last picture once more. What is done in those frames is here.
//!
//! `"redraw"`: that picture's two eyes are drawn again, as they were. Nothing looks different: it is to
//! measure, in the game, what one more draw in each headset frame costs (the log's "stats: move_between"
//! and "stats: host_timing" lines).
//!
//! `true` and `"all"`: they are drawn from that picture as it would look by then (`ahead.rs`). Whenever that cannot be
//! told, nothing is drawn and the last picture stays.
//!
//! Every draw is shown with its own pose: the turn of the head the game drew the picture with, and the place
//! it was made for.

use std::sync::atomic::Ordering;
use std::time::Duration;

use windows::Win32::Graphics::Direct3D12::ID3D12Fence;

use super::{check, xr, Session};
use crate::ahead::{Ahead, Clock, Pair, Seen};
use crate::capture::{Frame, SHARED};
use crate::config::{self, Config, MoveBetween};
use crate::math::Pose;
use crate::{cam, depth, log, pad, shm};

/// A kept picture whose depth is this many copies old is not drawn again. The depth's copies are not held
/// back for the headset as the pictures' are: `depth.rs` writes over each one after 6 more.
const DEPTH_OLDEST: u64 = 4;
/// After a picture that could not be moved, the next ones are by this much more each, up to all of it.
const EASE: f32 = 0.25;
/// Moments nearer than this (headset frames) are one.
const SAME: f32 = 0.15;
/// The interface was on its panel this lately: it is not in the picture, where it would move with the world.
const UI_LATELY: Duration = Duration::from_secs(5);

/// The picture in the eyes' swapchains now.
struct Kept {
    frame: Frame,
    /// The present side's fence for its copy.
    fence: ID3D12Fence,
    /// What the eyes' swapchains were made for.
    eyes: (u32, u32, u32),
    /// It and the one before, when it can be moved on.
    pair: Option<Pair>,
    /// How much later than the picture the eyes show it now (parts of a picture; below 0: before it).
    after: f32,
}

#[derive(Default)]
pub(super) struct Between {
    kept: Option<Kept>,
    counts: Counts,
    clock: Clock,
    ahead: Ahead,
    /// The depth's number of the last picture shown as the game drew it.
    shown: Option<u64>,
    /// How much of the movement is shown (0 to 1).
    ease: f32,
    /// Why a picture was last not moved, for the log.
    why: &'static str,
}

/// Headset frames without a new picture since the last report.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(super) struct Counts {
    /// The picture was drawn once more.
    drawn: u32,
    /// Not drawn: the card had not finished the draw before.
    busy: u32,
    /// Not drawn: no picture for two eyes, or not one that can be drawn again.
    none: u32,
    /// (`true`) Not drawn: it is shown as late as it goes already.
    same: u32,
    /// (`true`) Not drawn: what comes next cannot be told.
    still: u32,
    /// (`true`) New pictures moved at once to the moment their headset frame shows.
    new: u32,
}

/// What a headset frame without a new picture does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Draw,
    Busy,
    Nothing,
}

/// `held`: the picture's texture is still kept for us; `depth`: its depth's serial number and the newest;
/// `idle`: the card has finished our draws.
fn step(held: bool, depth: Option<(u64, u64)>, idle: bool) -> Step {
    match depth {
        Some((own, newest)) if held && newest.wrapping_sub(own) <= DEPTH_OLDEST => {
            if idle {
                Step::Draw
            } else {
                Step::Busy
            }
        }
        _ => Step::Nothing,
    }
}

impl Session<'_> {
    /// A new picture is about to be drawn: it is kept for the headset frames until the next one (`stereo`: it
    /// is drawn for two eyes). With `true`, it is moved already to the moment this headset frame shows:
    /// what to draw in its place, and the pose to show that with.
    pub(super) unsafe fn start_between(
        &mut self,
        cfg: &Config,
        stereo: bool,
        frame: &Frame,
        fence: &ID3D12Fence,
    ) -> Option<(Frame, Pose)> {
        let on = cfg.move_between.moves();
        if !on {
            self.between.ease = 0.0;
            if self.between.ahead.at_work() && self.renderer.idle() {
                self.between.ahead.rest();
            }
        }
        if cfg.move_between == MoveBetween::Off || !stereo || frame.eye != 0 {
            self.between.kept = None;
            self.between.ease = 0.0;
            return None;
        }
        let mut kept = Kept {
            frame: frame.clone(),
            fence: fence.clone(),
            eyes: self.eye_key,
            pair: None,
            after: 0.0,
        };
        if on {
            let now = self.last_head_seq;
            if frame.pose_seq != 0 {
                self.between.clock.picture(frame.stamp, frame.pose_seq, now);
            }
            match self.pair_of(frame) {
                Ok(pair) => {
                    let part = self.between.clock.at(now).0;
                    if self.between.clock.frames(part).abs() >= SAME {
                        kept.after = part;
                    }
                    kept.pair = Some(pair);
                    self.between.ease = (self.between.ease + EASE).min(1.0);
                }
                Err(why) => {
                    self.between.why = why;
                    self.between.ease = 0.0;
                }
            }
        }
        let after = kept.after;
        let own = kept.frame.depth.as_ref().map(|d| d.serial);
        self.between.kept = Some(kept);
        if after == 0.0 {
            self.between.shown = own;
            return None;
        }
        // (`ahead.rs` has one of each texture: the card must be done with the last ones.)
        let moved = if self.renderer.idle() && self.why_still(cfg).is_none() {
            self.move_on(cfg, after)
        } else {
            None
        };
        if moved.is_some() {
            self.between.counts.new += 1;
        } else {
            self.between.shown = own;
            if let Some(k) = &mut self.between.kept {
                k.after = 0.0;
            }
        }
        moved
    }

    /// Where the head was `frames` headset frames after the head pose with this number.
    fn head_after(&self, seq: u32, frames: f32) -> Option<[f32; 3]> {
        let whole = frames.floor();
        let at = |n: i32| self.pose_of(seq.wrapping_add_signed(2 * (whole as i32 + n)));
        let a = at(0)?.p;
        // (The newest there is, when that is the one.)
        let b = at(1).map_or(a, |p| p.p);
        Some(std::array::from_fn(|i| {
            a[i] + (frames - whole) * (b[i] - a[i])
        }))
    }

    /// The picture and the one the game drew before it. That one need not have been shown: its camera is in
    /// the mod's ring.
    fn pair_of(&self, frame: &Frame) -> Result<Pair, &'static str> {
        let seen = |c: cam::Cam, seq: u32| {
            Some(Seen {
                head: self.pose_of(seq)?,
                cam: c,
                seq,
            })
        };
        let now = frame
            .cam
            .filter(|c| frame.head_driven && c.eye == 0 && c.pose_seq == frame.pose_seq)
            .and_then(|c| seen(c, c.pose_seq))
            .ok_or("the picture's camera or head pose is not known")?;
        let before = cam::lookup(frame.stamp.wrapping_sub(1))
            .filter(|c| c.eye == 0)
            .and_then(|c| seen(c, c.pose_seq))
            .ok_or("the camera or head pose of the picture before is not known")?;
        let depth = frame.depth.as_ref().ok_or("no depth")?;
        if depth
            .frame
            .is_some_and(|f| f.count != 0 && f.count != frame.stamp)
        {
            return Err("the depth is of another picture");
        }
        if depth.motion.is_none() {
            return Err("no motion (DLSS was given none)");
        }
        Pair::of(before, now)
    }

    /// What is on the screen that must not be moved with the world.
    fn why_still(&self, cfg: &Config) -> Option<&'static str> {
        let on_panel = cfg.ui_panel
            && (self
                .between
                .kept
                .as_ref()
                .is_some_and(|k| k.frame.ui.is_some())
                || self.ui_drawn_at.is_some_and(|t| t.elapsed() < UI_LATELY));
        [
            (shm::game_paused(), "the game's menu"),
            (shm::scene(), "a cutscene"),
            (pad::weapon_wheel(), "the weapon wheel"),
            (self.ui_markers || self.mapper.map_held(), "the markers"),
            (!on_panel, "the game's interface may be in the picture"),
        ]
        .into_iter()
        .find_map(|(so, why)| so.then_some(why))
    }

    /// Gives the card the work for the kept picture, `after` of a picture later than it is. The draw that
    /// reads it must follow: with it the card's fence comes.
    unsafe fn move_on(&mut self, cfg: &Config, after: f32) -> Option<(Frame, Pose)> {
        let ease = self.between.ease;
        let kept = self.between.kept.as_ref()?;
        let pair = kept.pair.as_ref()?;
        let was = pair.head();
        let moment = self.between.clock.at(self.last_head_seq).1;
        let is = self.head_after(kept.frame.pose_seq, moment)?;
        let head = std::array::from_fn(|i| was[i] + ease * (is[i] - was[i]));
        let later = pair.later(ease * after, head);
        let Some(mut later) = later else {
            self.between.why = "the head's place jumped";
            return None;
        };
        later.held = cfg.move_between != MoveBetween::All;
        let queue = self.renderer.queue();
        let shown = self.between.shown;
        if !self.between.ahead.ready(&self.device, queue) {
            self.between.why = "the shaders are not there";
            return None;
        }
        match self
            .between
            .ahead
            .draw(queue, &kept.fence, &kept.frame, pair, &later, shown)
        {
            Ok(frame) => Some((frame, later.pose)),
            Err(why) => {
                self.between.why = why;
                None
            }
        }
    }

    /// A headset frame in which no new picture was drawn, with `move_between`.
    pub(super) unsafe fn draw_between(&mut self, cfg: &Config) -> Result<(), String> {
        let idle = self.renderer.idle() && self.renderer.ready();
        let step = match &self.between.kept {
            Some(k)
                if k.eyes == self.eye_key
                    && !cfg.stereo_alternate
                    && self.shown.is_some_and(|s| s.stereo) =>
            {
                let shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
                let held = shared.epoch == self.epoch && shared.held == Some(k.frame.slot);
                let newest = depth::COPIES.load(Ordering::Relaxed);
                step(
                    held,
                    k.frame.depth.as_ref().map(|d| (d.serial, newest)),
                    idle,
                )
            }
            _ => Step::Nothing,
        };
        // How much later than the picture it is now, with `true`.
        let mut after = 0.0;
        if cfg.move_between.moves() && step != Step::Nothing {
            let Some(kept) = self.between.kept.as_ref().filter(|k| k.pair.is_some()) else {
                self.between.counts.still += 1;
                return Ok(());
            };
            let clock = &self.between.clock;
            after = clock.at(self.last_head_seq).0;
            if clock.frames(after - kept.after) < SAME {
                self.between.counts.same += 1;
                return Ok(());
            }
            if let Some(why) = self.why_still(cfg) {
                self.between.why = why;
                self.between.counts.still += 1;
                return Ok(());
            }
            if !self
                .between
                .ahead
                .ready(&self.device, self.renderer.queue())
            {
                self.between.why = "the shaders are not there";
                self.between.counts.still += 1;
                return Ok(());
            }
        }
        let (Step::Draw, Some(eyes)) = (step, &self.eyes) else {
            let c = &mut self.between.counts;
            match step {
                Step::Busy => c.busy += 1,
                _ => c.none += 1,
            }
            return Ok(());
        };
        let handles = [eyes[0].handle, eyes[1].handle];
        let mut indices = [0usize; 2];
        for (index, handle) in indices.iter_mut().zip(handles) {
            *index = acquire(&self.rt.api, handle)?;
        }
        let moved = if after != 0.0 {
            self.move_on(cfg, after)
        } else {
            None
        };
        let Some(kept) = &self.between.kept else {
            return Err("move_between: the kept picture went away".into());
        };
        let how = self.stereo_of(cfg, &kept.frame);
        // (The images must be drawn into now: if it could not be moved after all, the picture as it was.)
        let frame = moved.as_ref().map_or(&kept.frame, |(m, _)| m);
        // From here to the draw nothing can fail, and the draw signals the read fence in every case
        // (as in `take_picture`).
        let value = {
            let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
            shared.next_read += 1;
            let value = shared.next_read;
            shared.busy_until[kept.frame.slot] = value;
            value
        };
        let drawn = self
            .renderer
            .draw_again(indices, frame, &how, &kept.fence, value);
        for handle in handles {
            check(
                "xrReleaseSwapchainImage",
                (self.rt.api.release_swapchain_image)(handle, std::ptr::null()),
            )?;
        }
        if let Err(e) = drawn {
            log!("headset: move_between is turned off for this run: {e}");
            config::update(|c| c.move_between = MoveBetween::Off);
            return Ok(());
        }
        self.between.counts.drawn += 1;
        if moved.is_none() {
            self.between.shown = kept.frame.depth.as_ref().map(|d| d.serial);
        }
        let pose = match &moved {
            Some((_, at)) => Some(*at),
            None => self.pose_of(kept.frame.pose_seq),
        };
        if let Some(s) = self.shown.as_mut() {
            s.pose = pose;
        }
        if let Some(k) = self.between.kept.as_mut() {
            k.after = after;
        }
        Ok(())
    }
}

/// The next image of a swapchain, ready to be drawn into.
unsafe fn acquire(api: &super::Api, handle: xr::Swapchain) -> Result<usize, String> {
    let mut index = 0u32;
    check(
        "xrAcquireSwapchainImage",
        (api.acquire_swapchain_image)(handle, std::ptr::null(), &mut index),
    )?;
    let wait = xr::SwapchainImageWaitInfo {
        ty: xr::StructureType::SWAPCHAIN_IMAGE_WAIT_INFO,
        next: std::ptr::null(),
        timeout: xr::Duration::from_nanos(2_000_000_000),
    };
    match check(
        "xrWaitSwapchainImage",
        (api.wait_swapchain_image)(handle, &wait),
    )? {
        xr::Result::TIMEOUT_EXPIRED => {
            Err("xrWaitSwapchainImage: the runtime did not hand over an image in 2 s".into())
        }
        _ => Ok(index as usize),
    }
}

/// What a kind of work took: how many were measured, each one's parts (ms), the least of one (ms).
type Took = (u64, [f64; crate::cardtime::PARTS], f64);

impl Between {
    /// The line in the log's stats, and the counts begin anew. What `host_timing`'s line says of the
    /// headset frames without a new picture.
    pub(super) fn report(&mut self, how: MoveBetween, secs: f32) -> &'static str {
        let c = std::mem::take(&mut self.counts);
        let (draws, moves) = (
            crate::cardtime::EXTRAS.take(),
            crate::cardtime::MOVES.take(),
        );
        if how == MoveBetween::Off {
            return "draws nothing here";
        }
        log!("{}", line(how, c, secs, draws));
        if how.moves() {
            log!(
                "{}",
                moved_line(c, secs, moves, self.clock.pace(), self.why)
            );
        }
        "is in the line before (move_between)"
    }
}

fn line(how: MoveBetween, c: Counts, secs: f32, (n, parts, least): Took) -> String {
    let each: f64 = parts.iter().sum();
    format!(
        "stats: move_between {how:?}: {:.1} extra draws/s ({} in all), {} skipped because the card had not finished the draw before, {} with no picture to draw again; each took {each:.2} ms on the card (least {least:.2}; {n} measured): {:.1} ms of the card in each second",
        c.drawn as f32 / secs,
        c.drawn,
        c.busy,
        c.none,
        f64::from(c.drawn) * each / f64::from(secs)
    )
}

fn moved_line(
    c: Counts,
    secs: f32,
    (n, parts, least): Took,
    (period, lag): (f32, f32),
    why: &str,
) -> String {
    let each: f64 = parts.iter().sum();
    format!(
        "stats: move_between: {} new pictures were moved to their moment at once, {} headset frames as late as they go already, {} held still{}; a picture every {period:.2} headset frames, what is shown is {lag:.1} old; moving one took {each:.2} ms on the card ({:.2} how each point moves, {:.2} what lands, {:.2} the gaps, {:.2} the colours; least {least:.2}; {n} measured): {:.1} ms of the card in each second",
        c.new,
        c.same,
        c.still,
        if why.is_empty() {
            String::new()
        } else {
            format!(" (last: {why})")
        },
        parts[0],
        parts[1],
        parts[2],
        parts[3],
        f64::from(c.drawn + c.new) * each / f64::from(secs)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_drawn_again_only_while_it_and_its_depth_are_whole() {
        assert_eq!(step(true, Some((10, 12)), true), Step::Draw);
        assert_eq!(step(true, Some((10, 14)), true), Step::Draw);
        // Its depth is written over soon, or is of before a restart of the counts.
        assert_eq!(step(true, Some((10, 15)), true), Step::Nothing);
        assert_eq!(step(true, Some((10, 2)), true), Step::Nothing);
        // No depth, or its texture given back (a new swap chain).
        assert_eq!(step(true, None, true), Step::Nothing);
        assert_eq!(step(false, Some((10, 10)), true), Step::Nothing);
        // The draw before is still waiting on the card: none is added to it.
        assert_eq!(step(true, Some((10, 12)), false), Step::Busy);
    }

    #[test]
    fn the_line_says_what_the_extra_draws_cost() {
        let c = Counts {
            drawn: 500,
            busy: 7,
            none: 3,
            new: 100,
            ..Default::default()
        };
        let l = line(
            MoveBetween::Redraw,
            c,
            10.0,
            (400, [0.1, 0.0, 0.3, 0.0], 0.3),
        );
        assert!(
            l.contains("Redraw: 50.0 extra draws/s (500 in all), 7 skipped"),
            "{l}"
        );
        assert!(
            l.contains("each took 0.40 ms on the card (least 0.30; 400 measured): 20.0 ms"),
            "{l}"
        );
        let l = moved_line(
            c,
            10.0,
            (9, [0.1, 0.1, 0.3, 0.0], 0.4),
            (2.25, 4.6),
            "a cutscene",
        );
        assert!(l.contains("100 new pictures were moved"), "{l}");
        assert!(
            l.contains("(last: a cutscene)")
                && l.contains("every 2.25 headset frames, what is shown is 4.6 old"),
            "{l}"
        );
        // (The moved new pictures count too.)
        assert!(
            l.contains("took 0.50 ms") && l.contains(": 30.0 ms of the card"),
            "{l}"
        );
    }
}
