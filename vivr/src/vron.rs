//! "VR on", pressed once. (Run 48: six presses while the game was in a cutscene and then in a
//! script's camera, each refused.) Refused for something that passes, the press is a wish: said
//! once, looked at [`EVERY_MS`], and VR goes on by itself when the game has been free for
//! [`CALM_US`]. Another press takes the wish back; it is given up after [`GIVE_UP_US`].
//!
//! A camera left frozen on the screen never goes away by itself. So a press right after taking back
//! a wish that waited for a camera switches script cameras off, as the second Numpad0 always did
//! (lib.rs `toggle`), and the message says so.

use core::sync::atomic::{AtomicU32, Ordering};

use viper::{Flow, Game, Result};

use crate::{game_timer, phone, toggle, viewport, Shared, FORCE_WINDOW_MS};

const EVERY_MS: u64 = 250;
/// The game must have been free this long, without a break: two cutscenes one after the other, or
/// the black picture between a scene and the game, do not turn VR on for a moment.
const CALM_US: u64 = 2_000_000;
const GIVE_UP_US: u64 = 180_000_000;

/// The wish that is waiting (0: none), and the number of the last one: a timer left from a wish
/// taken back must not serve the next.
static WISH: AtomicU32 = AtomicU32::new(0);
static LAST: AtomicU32 = AtomicU32::new(0);

/// VR is to come on as soon as it may (the menu's row).
pub fn waiting() -> bool {
    WISH.load(Ordering::Relaxed) != 0
}

/// What counts for turning VR on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Look {
    on: bool,
    /// The last turning off has not ended.
    ending: bool,
    /// The player is in the world and alive.
    alive: bool,
    cutscene: bool,
    /// A script's camera has the screen (a mission's shot, a shop).
    camera: bool,
    /// The game's menu or map is open, or its clock stands still (a loading screen too).
    paused: bool,
    phone: bool,
    /// The game's clock (ms).
    clock: u32,
}

impl Look {
    fn now(g: &Game<'_>, shared: &Shared) -> Self {
        let (on, ending) = {
            let st = shared.borrow();
            (st.enabled, st.pending_off)
        };
        Self {
            on,
            ending,
            alive: g
                .player()
                .is_ok_and(|p| !p.death_state().is_ok_and(|d| d.is_dead())),
            cutscene: g.cutscene_active(),
            camera: g.cameras_rendering(),
            paused: viewport::paused(),
            phone: phone::out(viper_rt::sys::now_us()),
            clock: game_timer(),
        }
    }

    /// Why a press cannot turn VR on now, if that passes.
    fn refusal(&self) -> Option<&'static str> {
        if self.cutscene {
            Some("a cutscene")
        } else if !self.alive {
            Some("the player is dead or not in the world yet")
        } else if self.camera {
            Some("another script camera is active")
        } else if self.ending {
            Some("VR is still turning off")
        } else {
            None
        }
    }

    /// Nothing that VR would come on over by surprise. (A press is not kept from the last two: the
    /// player who presses sees them.)
    fn free(&self) -> bool {
        self.refusal().is_none() && !self.paused && !self.phone
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Press {
    /// On or off at once, as `toggle` does.
    Now,
    Wait(&'static str),
    TakeBack,
}

/// What a press means. `force`: a wish that waited for a camera was taken back a moment ago.
fn press(look: &Look, waiting: bool, force: bool) -> Press {
    if look.on {
        return Press::Now;
    }
    if waiting {
        return Press::TakeBack;
    }
    match look.refusal() {
        Some(_) if force && look.camera && !look.cutscene && look.alive && !look.ending => {
            Press::Now
        }
        Some(why) => Press::Wait(why),
        None => Press::Now,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Next {
    Wait,
    TurnOn,
    /// VR is on already.
    Done,
    GiveUp,
}

/// A wish, from its press on.
struct Wish {
    since: u64,
    calm_since: Option<u64>,
    clock: u32,
}

impl Wish {
    fn new(now_us: u64, clock: u32) -> Self {
        Self {
            since: now_us,
            calm_since: None,
            clock,
        }
    }

    fn step(&mut self, look: &Look, now_us: u64) -> Next {
        if look.on {
            return Next::Done;
        }
        if now_us.saturating_sub(self.since) >= GIVE_UP_US {
            return Next::GiveUp;
        }
        // (Loading: the clock stands still before anything names it.)
        let moves = look.clock != self.clock;
        self.clock = look.clock;
        if !(look.free() && moves) {
            self.calm_since = None;
            return Next::Wait;
        }
        let calm = *self.calm_since.get_or_insert(now_us);
        if now_us.saturating_sub(calm) < CALM_US {
            return Next::Wait;
        }
        // (If it is refused all the same, the next try is as long after.)
        self.calm_since = None;
        Next::TurnOn
    }
}

/// "VR on" pressed: the key, or the menu's row.
pub fn pressed(g: &Game<'_>, shared: &Shared) -> Result<()> {
    let look = Look::now(g, shared);
    let now_ms = g.now_ms();
    let force = shared
        .borrow()
        .refused_at
        .is_some_and(|t| now_ms.saturating_sub(t) <= FORCE_WINDOW_MS);
    match press(&look, waiting(), force) {
        Press::Now => {
            WISH.store(0, Ordering::Relaxed);
            toggle(g, shared)
        }
        Press::TakeBack => {
            WISH.store(0, Ordering::Relaxed);
            viper::log!("vr: no longer waiting to come on (pressed again)");
            let camera = look.camera && !look.cutscene;
            shared.borrow_mut().refused_at = camera.then_some(now_ms);
            g.notify(if camera {
                "VR: no longer waiting. If the picture is stuck in another camera, press once more to force VR on"
            } else {
                "VR: no longer waiting"
            })
        }
        Press::Wait(why) => {
            shared.borrow_mut().refused_at = None;
            start(g, shared, look.clock);
            viper::log!("vr: not now ({why}): it comes on as soon as the game allows it");
            g.notify("VR will come on as soon as the game allows it. Press again to cancel")
        }
    }
}

fn start(g: &Game<'_>, shared: &Shared, clock: u32) {
    // (Never 0, which is none.)
    let id = LAST.fetch_add(1, Ordering::Relaxed).wrapping_add(1).max(1);
    WISH.store(id, Ordering::Relaxed);
    let s = shared.clone();
    let mut wish = Wish::new(viper_rt::sys::now_us(), clock);
    let _ = g.every(EVERY_MS, move |g| {
        if WISH.load(Ordering::Relaxed) != id {
            return Ok(Flow::Stop);
        }
        let now_us = viper_rt::sys::now_us();
        let waited = now_us.saturating_sub(wish.since) / 1_000_000;
        match wish.step(&Look::now(g, &s), now_us) {
            Next::Wait => return Ok(Flow::Continue),
            Next::TurnOn => match toggle(g, &s) {
                Ok(()) => viper::log!("vr: came on by itself, {waited} s after the press"),
                Err(e) => {
                    viper::log!("vr: not on yet, {waited} s after the press: {e}");
                    return Ok(Flow::Continue);
                }
            },
            Next::Done => {}
            Next::GiveUp => {
                viper::log!("vr: gave up waiting to come on after {waited} s: press again");
                let _ = g.notify("VR: gave up waiting. Press again to turn it on");
            }
        }
        WISH.store(0, Ordering::Relaxed);
        Ok(Flow::Stop)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: u64 = EVERY_MS * 1000;

    fn free() -> Look {
        Look {
            alive: true,
            ..Look::default()
        }
    }

    /// The same but for one thing.
    fn but(change: fn(&mut Look)) -> Look {
        let mut look = free();
        change(&mut look);
        look
    }

    /// The wish looked at every time in `from..to` (ms), the game's clock going on; when it first
    /// said something else than "wait", and what.
    fn run(w: &mut Wish, look: Look, from: u64, to: u64) -> Option<(u64, Next)> {
        (from..to).step_by(EVERY_MS as usize).find_map(|ms| {
            let look = Look {
                clock: ms as u32,
                ..look
            };
            let next = w.step(&look, ms * 1000);
            (next != Next::Wait).then_some((ms, next))
        })
    }

    #[test]
    fn a_press_is_kept_when_what_refuses_it_passes() {
        let p = |look: Look| press(&look, false, false);
        assert_eq!(p(free()), Press::Now);
        for look in [
            but(|l| l.cutscene = true),
            but(|l| l.camera = true),
            but(|l| l.ending = true),
            but(|l| l.alive = false),
        ] {
            assert!(matches!(p(look), Press::Wait(_)), "{look:?}");
            // Pressed again: taken back, whatever the game does by then.
            assert_eq!(press(&look, true, false), Press::TakeBack);
        }
        assert_eq!(press(&free(), true, false), Press::TakeBack);
        // On already: off, at once.
        let on = but(|l| (l.on, l.cutscene) = (true, true));
        assert_eq!(press(&on, false, false), Press::Now);
        assert_eq!(press(&on, true, false), Press::Now);
    }

    #[test]
    fn only_a_camera_is_forced_and_only_after_the_wish_was_taken_back() {
        let camera = but(|l| l.camera = true);
        assert_eq!(press(&camera, false, true), Press::Now);
        assert_eq!(press(&camera, true, true), Press::TakeBack);
        let scene = but(|l| (l.camera, l.cutscene) = (true, true));
        assert!(matches!(press(&scene, false, true), Press::Wait(_)));
    }

    #[test]
    fn it_comes_on_once_the_game_is_free_and_not_between_two_cutscenes() {
        let scene = but(|l| l.cutscene = true);
        let mut w = Wish::new(0, 0);
        assert_eq!(run(&mut w, scene, 250, 10_000), None);
        // Free for a moment between two.
        assert_eq!(run(&mut w, free(), 10_000, 11_750), None);
        assert_eq!(run(&mut w, scene, 11_750, 20_000), None);
        assert_eq!(
            run(&mut w, free(), 20_000, 30_000),
            Some((20_000 + CALM_US / 1000, Next::TurnOn))
        );
        // Refused all the same: not at every look.
        assert_eq!(
            run(&mut w, free(), 22_250, 30_000),
            Some((22_250 + CALM_US / 1000, Next::TurnOn))
        );
    }

    #[test]
    fn not_over_a_menu_the_phone_a_dead_player_or_a_loading_screen() {
        for look in [
            but(|l| l.paused = true),
            but(|l| l.phone = true),
            but(|l| l.camera = true),
            but(|l| l.ending = true),
            but(|l| l.alive = false),
        ] {
            let mut w = Wish::new(0, 0);
            assert_eq!(run(&mut w, look, 250, 60_000), None, "{look:?}");
            assert!(run(&mut w, free(), 60_000, 70_000).is_some());
        }
        // The clock stands still.
        let mut w = Wish::new(0, 7);
        let still = but(|l| l.clock = 7);
        for i in 1..100 {
            assert_eq!(w.step(&still, i * STEP), Next::Wait);
        }
    }

    #[test]
    fn it_ends_when_vr_is_on_and_after_three_minutes() {
        let mut w = Wish::new(0, 0);
        let on = but(|l| l.on = true);
        assert_eq!(run(&mut w, on, 250, 1_000), Some((250, Next::Done)));
        let scene = but(|l| l.cutscene = true);
        let mut w = Wish::new(0, 0);
        assert_eq!(
            run(&mut w, scene, 250, 400_000),
            Some((180_000, Next::GiveUp))
        );
    }
}
