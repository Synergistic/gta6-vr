//! (0.5.125) `move_between`: the headset asks for 90 pictures a second and the game gives 27 to 39, so most
//! headset frames show the last picture once more. What is done in those frames is here.
//!
//! `"redraw"`: that picture's two eyes are drawn again, as they were. Nothing looks different: it is to
//! measure, in the game, what one more draw in each headset frame costs (the log's "stats: move_between"
//! and "stats: host_timing" lines), before anything that moves is drawn.
//!
//! The picture is kept with its pose: every draw is shown with the pose the game drew it with.

use windows::Win32::Graphics::Direct3D12::ID3D12Fence;

use super::{check, xr, Session};
use crate::capture::{Frame, SHARED};
use crate::config::{self, Config, MoveBetween};
use crate::{depth, log};

/// A kept picture whose depth is this many copies old is not drawn again. The depth's copies are not held
/// back for the headset as the pictures' are: `depth.rs` writes over each one after 6 more.
const DEPTH_OLDEST: u64 = 4;

/// The picture in the eyes' swapchains now.
struct Kept {
    frame: Frame,
    /// The present side's fence for its copy.
    fence: ID3D12Fence,
    /// What the eyes' swapchains were made for.
    eyes: (u32, u32, u32),
}

#[derive(Default)]
pub(super) struct Between {
    kept: Option<Kept>,
    counts: Counts,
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
    /// The picture just drawn is kept for the headset frames until the next one (`stereo`: it was drawn
    /// for two eyes from one frame).
    pub(super) fn keep_between(
        &mut self,
        cfg: &Config,
        stereo: bool,
        frame: &Frame,
        fence: ID3D12Fence,
    ) {
        let kept = cfg.move_between != MoveBetween::Off && stereo && frame.eye == 0;
        self.between.kept = kept.then(|| Kept {
            frame: frame.clone(),
            fence,
            eyes: self.eye_key,
        });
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
                let newest = depth::COPIES.load(std::sync::atomic::Ordering::Relaxed);
                step(
                    held,
                    k.frame.depth.as_ref().map(|d| (d.serial, newest)),
                    idle,
                )
            }
            _ => Step::Nothing,
        };
        let (Step::Draw, Some(eyes), Some(kept)) = (step, &self.eyes, &self.between.kept) else {
            let c = &mut self.between.counts;
            match step {
                Step::Busy => c.busy += 1,
                _ => c.none += 1,
            }
            return Ok(());
        };
        let how = self.stereo_of(cfg, &kept.frame);
        let handles = [eyes[0].handle, eyes[1].handle];
        let mut indices = [0usize; 2];
        for (index, handle) in indices.iter_mut().zip(handles) {
            *index = acquire(&self.rt.api, handle)?;
        }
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
            .draw_again(indices, &kept.frame, &how, &kept.fence, value);
        for handle in handles {
            check(
                "xrReleaseSwapchainImage",
                (self.rt.api.release_swapchain_image)(handle, std::ptr::null()),
            )?;
        }
        match drawn {
            Ok(()) => self.between.counts.drawn += 1,
            Err(e) => {
                log!("headset: move_between is turned off for this run: {e}");
                config::update(|c| c.move_between = MoveBetween::Off);
            }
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

impl Between {
    /// The line in the log's stats, and the counts begin anew. What `host_timing`'s line says of the
    /// headset frames without a new picture.
    pub(super) fn report(&mut self, how: MoveBetween, secs: f32) -> &'static str {
        let c = std::mem::take(&mut self.counts);
        let (n, parts, least) = crate::cardtime::EXTRAS.take();
        if how == MoveBetween::Off {
            return "draws nothing here";
        }
        log!("{}", line(how, c, secs, (n, parts.iter().sum(), least)));
        "is in the line before (move_between)"
    }
}

fn line(how: MoveBetween, c: Counts, secs: f32, (n, each, least): (u64, f64, f64)) -> String {
    format!(
        "stats: move_between {how:?}: {:.1} extra draws/s ({} in all), {} skipped because the card had not finished the draw before, {} with no picture to draw again; each took {each:.2} ms on the card (least {least:.2}; {n} measured): {:.1} ms of the card in each second",
        c.drawn as f32 / secs,
        c.drawn,
        c.busy,
        c.none,
        f64::from(c.drawn) * each / f64::from(secs)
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
        };
        let l = line(MoveBetween::Redraw, c, 10.0, (400, 0.4, 0.3));
        assert!(
            l.contains("Redraw: 50.0 extra draws/s (500 in all), 7 skipped"),
            "{l}"
        );
        assert!(
            l.contains("each took 0.40 ms on the card (least 0.30; 400 measured): 20.0 ms"),
            "{l}"
        );
    }
}
