//! A picture of our own on the screen of the phone in the player's hand.
//!
//! The handset is an entity whose screen shows a render target; the game's interface draws the
//! phone into one. Here the handset gets another, ours, for as long as the app is open, and the
//! game's own back afterwards. Ours is drawn a few times before it is shown, and given back a
//! moment after it was last on the screen. The place where sprites go is put back after every one.
//!
//! The command that says what is on the handset's screen may go on saying the game's own while ours is
//! seen there (PumpDump and phone-kit go on then; run 52: 35 for the whole 4 s, with our menu seen and
//! used, and the app took that for a picture that had not come and closed). So that command never says
//! that ours is missing. Only once it has said ours does another answer tell that the game has taken
//! the screen. Until then the ways out are the player's B, the phone put away and its script gone.
//!
//! How to do that is **PumpDump**'s (Astolpho Sylvain, MIT: `src/platform/vise/handset.rs`),
//! written anew for VIper's commands. Notice in `THIRD_PARTY.md`.

use viper_rt::command::{self as raw, Args, Handle};

use crate::phoneui::native;

/// The size of the game's own (PumpDump, phone-kit), and DXGI's number for R8G8B8A8_UNORM.
const SIZE: [i32; 2] = [690, 1206];
const FORMAT: i32 = 28;
/// The handset may take this long to be in the hand.
const GRACE_US: u64 = 1_500_000;
/// Drawn this often before it is shown.
const WARM: u32 = 3;
/// Kept this long after it was last on the screen.
const SETTLE_US: u64 = 500_000;
/// From the opening until our picture is put on the screen, at most.
const SHOWN_WITHIN_US: u64 = 4_000_000;
/// For the log: drawn this often since it was put on the screen, ours should be seen.
const THERE: u32 = 3;

/// The game's commands about the handset and its screen.
pub trait Commands {
    /// The phone in the player's hand.
    fn phone(&self) -> Option<Handle>;
    fn exists(&self, e: Handle) -> bool;
    /// What is on the entity's screen.
    fn on_screen(&self, e: Handle) -> i32;
    fn show(&self, e: Handle, target: i32);
    fn allocate(&self) -> i32;
    fn give_back(&self, target: i32);
    /// Draws the picture over the whole of the target.
    fn draw(&self, target: i32, picture: Picture);
    fn frame(&self) -> u32;
}

/// A texture: its dictionary and its name's hash.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    pub key: u64,
    pub name: u32,
}

/// What the screen of the phone is to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Nothing,
    Show,
    /// The game's own again.
    Close,
}

/// Why our picture is no longer shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// The phone left the hand.
    Away,
    /// The game put something else on it.
    Taken,
    /// It could not be done.
    Failed(&'static str),
}

pub struct Screen {
    pub want: Want,
    /// What to draw (key 0: nothing yet).
    pub picture: Picture,
    pub end: Option<End>,
    /// The game has said that our picture is on the handset's screen; how often it was drawn.
    pub told: bool,
    pub drawn: u32,
    opened_us: u64,
    target: i32,
    entity: Handle,
    /// What was on the screen before (0: ours was not put there yet), how often ours was drawn until
    /// it was put there, and what the game said last is there.
    before: i32,
    put_at: u32,
    says: i32,
    asked_back: bool,
    frame: Option<u32>,
    settled_us: u64,
}

impl Screen {
    pub const NEW: Screen = Screen {
        want: Want::Nothing,
        picture: Picture { key: 0, name: 0 },
        end: None,
        told: false,
        drawn: 0,
        opened_us: 0,
        target: 0,
        entity: Handle::NONE,
        before: 0,
        put_at: 0,
        says: 0,
        asked_back: false,
        frame: None,
        settled_us: 0,
    };

    pub fn open(&mut self, now_us: u64) {
        *self = Screen {
            want: Want::Show,
            opened_us: now_us,
            ..Screen::NEW
        };
    }

    /// Nothing of ours is left in the game.
    pub fn idle(&self) -> bool {
        self.want == Want::Nothing
    }

    /// Our picture was put on the handset's screen and drawn there since (for the log).
    pub fn there(&self) -> bool {
        self.want == Want::Show && self.before != 0 && self.drawn >= self.put_at + THERE
    }

    /// For the log: the targets, and what the game says is on the screen.
    pub fn note(&self) -> alloc::string::String {
        alloc::format!(
            "target {} on the handset's screen in place of {}, {} pictures drawn; the game says {} is there{}",
            self.target,
            self.before,
            self.drawn,
            self.says,
            if self.told {
                ""
            } else {
                " (it may say its own while ours is seen)"
            }
        )
    }

    /// Once every picture of the game or more often, on the script's thread.
    pub fn tick(&mut self, c: &impl Commands, now_us: u64) {
        match self.want {
            Want::Nothing => {}
            Want::Show => {
                if let Err(end) = self.step(c, now_us) {
                    self.end = Some(end);
                    self.want = Want::Close;
                }
            }
            Want::Close => {
                if self.leave(c, now_us) {
                    self.want = Want::Nothing;
                    self.target = 0;
                }
            }
        }
    }

    fn step(&mut self, c: &impl Commands, now_us: u64) -> Result<(), End> {
        let open = now_us.saturating_sub(self.opened_us);
        let Some(e) = c.phone() else {
            // (Just taken out, it may not be in the hand yet.)
            return if self.target != 0 {
                Err(End::Away)
            } else if open < GRACE_US {
                Ok(())
            } else {
                Err(End::Failed("no phone in the hand"))
            };
        };
        if self.before == 0 && open > SHOWN_WITHIN_US {
            return Err(End::Failed(if self.picture.key == 0 {
                "no page was ready to be drawn"
            } else {
                "the handset had no screen of the game's to put ours in place of"
            }));
        }
        if self.picture.key == 0 {
            return Ok(());
        }
        if self.target == 0 {
            self.target = c.allocate();
            if self.target <= 0 {
                self.target = 0;
                return Err(End::Failed("no render target for it"));
            }
            self.entity = e;
        }
        if self.entity != e {
            return Err(End::Away);
        }
        let frame = c.frame();
        if self.frame == Some(frame) {
            return Ok(());
        }
        self.frame = Some(frame);
        if self.drawn >= WARM {
            let now = c.on_screen(e);
            self.says = now;
            if self.before == 0 {
                // (For the first 0.3 s in the hand nothing is there yet, -1: run 46. It is waited
                // for, as long as for our own picture.)
                if now > 0 && now != self.target {
                    (self.before, self.put_at) = (now, self.drawn);
                    c.show(e, self.target);
                }
            } else if now == self.target {
                self.told = true;
            } else if self.told {
                return Err(End::Taken);
            }
        }
        c.draw(self.target, self.picture);
        self.drawn = self.drawn.saturating_add(1);
        Ok(())
    }

    /// The game's own screen back, then our target; `true` once all is done.
    fn leave(&mut self, c: &impl Commands, now_us: u64) -> bool {
        if self.target == 0 {
            return true;
        }
        if self.before != 0 && c.exists(self.entity) {
            let now = c.on_screen(self.entity);
            // (Ours may be on its way there without being told yet: so once in any case. What
            // the game has put there instead stays, and so does nothing at all.)
            if now == self.target || ((now <= 0 || now == self.before) && !self.asked_back) {
                c.show(self.entity, self.before);
                self.asked_back = true;
                self.settled_us = 0;
                return false;
            }
        }
        if self.settled_us == 0 {
            self.settled_us = now_us.max(1);
        }
        if now_us.saturating_sub(self.settled_us) < SETTLE_US {
            return false;
        }
        c.give_back(self.target);
        true
    }
}

// --- The running game ------------------------------------------------------------------------------

/// The commands by their places in [`Handlers`].
const IDS: [u64; 14] = [
    native::PLAYER_PED,
    native::PHONE_MODEL,
    native::IN_HAND[0],
    native::IN_HAND[1],
    native::ENTITY_EXISTS,
    native::ENTITY_MODEL,
    native::GET_TARGET,
    native::SET_TARGET,
    native::ALLOCATE,
    native::DEALLOCATE,
    native::DEFAULT_TARGET,
    native::DRAW_TARGET,
    native::SPRITE,
    native::FRAME_COUNT,
];

/// Where the commands' handlers are.
#[derive(Clone, Copy)]
pub struct Handlers([usize; IDS.len()]);

impl Handlers {
    /// All of them, or how many the game does not have.
    pub fn find(g: &viper::Game<'_>) -> Result<Handlers, usize> {
        let at = IDS.map(|id| g.command_handler(id).unwrap_or(0));
        match at.iter().filter(|a| **a == 0).count() {
            0 => Ok(Handlers(at)),
            n => Err(n),
        }
    }

    fn call(&self, i: usize, a: &Args, results: u32) -> raw::Results {
        // SAFETY: only made from handlers the game gave for these commands, called as they are
        // described in phoneui.rs, on a script's thread or as the script.
        unsafe { raw::invoke(self.0[i], a, results) }
    }

    fn of(&self, i: usize, e: Handle, results: u32) -> raw::Results {
        let mut a = Args::new();
        a.handle(e);
        self.call(i, &a, results)
    }
}

impl Commands for Handlers {
    fn phone(&self) -> Option<Handle> {
        let me = self.call(0, &Args::new(), 2).handle();
        if me.is_none() {
            return None;
        }
        let model = self.of(1, me, 1).u32();
        if model == 0 {
            return None;
        }
        [2, 3]
            .into_iter()
            .map(|hand| self.of(hand, me, 2).handle())
            .find(|e| !e.is_none() && self.exists(*e) && self.of(5, *e, 1).u32() == model)
    }

    fn exists(&self, e: Handle) -> bool {
        self.of(4, e, 1).bool()
    }

    fn on_screen(&self, e: Handle) -> i32 {
        let mut a = Args::new();
        a.handle(e).i32(0);
        self.call(6, &a, 1).i32()
    }

    fn show(&self, e: Handle, target: i32) {
        let mut a = Args::new();
        a.handle(e).i32(0).i32(target);
        self.call(7, &a, 0);
    }

    fn allocate(&self) -> i32 {
        let mut a = Args::new();
        a.i32(SIZE[0]).i32(SIZE[1]).i32(FORMAT).i32(0);
        self.call(8, &a, 1).i32()
    }

    fn give_back(&self, target: i32) {
        self.call(9, Args::new().i32(target), 0);
    }

    fn draw(&self, target: i32, p: Picture) {
        let usual = self.call(10, &Args::new(), 1).i32();
        self.call(11, Args::new().i32(target), 0);
        let mut a = Args::new();
        a.u64(p.key).u32(p.name);
        a.f32(0.5).f32(0.5).f32(1.0).f32(1.0).f32(0.0);
        a.i32(255).i32(255).i32(255).i32(255);
        a.f32(0.0).f32(0.0).f32(1.0).f32(1.0);
        self.call(12, &a, 0);
        self.call(11, Args::new().i32(usual), 0);
    }

    fn frame(&self) -> u32 {
        self.call(13, &Args::new(), 1).u32()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;
    use core::cell::{Cell, RefCell};

    const PHONE: Handle = Handle([7, 1]);
    const GAMES: i32 = 5;
    const OURS: i32 = 9;

    struct Game {
        phone: Cell<Option<Handle>>,
        there: Cell<bool>,
        screen: Cell<i32>,
        /// What a put on the screen does: as asked, or nothing.
        obeys: Cell<bool>,
        free: Cell<i32>,
        given: RefCell<Vec<i32>>,
        draws: Cell<u32>,
        frame: Cell<u32>,
    }

    impl Commands for Game {
        fn phone(&self) -> Option<Handle> {
            self.phone.get()
        }
        fn exists(&self, _: Handle) -> bool {
            self.there.get()
        }
        fn on_screen(&self, _: Handle) -> i32 {
            self.screen.get()
        }
        fn show(&self, _: Handle, target: i32) {
            if self.obeys.get() {
                self.screen.set(target);
            }
        }
        fn allocate(&self) -> i32 {
            self.free.get()
        }
        fn give_back(&self, target: i32) {
            // Never while it is on the screen.
            assert!(!self.there.get() || self.screen.get() != target);
            self.given.borrow_mut().push(target);
        }
        fn draw(&self, target: i32, p: Picture) {
            assert_eq!((target, p.key), (OURS, 77));
            self.draws.set(self.draws.get() + 1);
        }
        fn frame(&self) -> u32 {
            self.frame.get()
        }
    }

    fn game() -> Game {
        Game {
            phone: Cell::new(Some(PHONE)),
            there: Cell::new(true),
            screen: Cell::new(GAMES),
            obeys: Cell::new(true),
            free: Cell::new(OURS),
            given: RefCell::default(),
            draws: Cell::new(0),
            frame: Cell::new(0),
        }
    }

    const PICTURE: Picture = Picture { key: 77, name: 8 };

    /// Runs `s` for `ms`, 20 ms a picture, looked at twice in each.
    fn run(s: &mut Screen, g: &Game, now: &mut u64, ms: u64) {
        for _ in 0..ms / 20 {
            g.frame.set(g.frame.get() + 1);
            s.tick(g, *now);
            s.tick(g, *now + 5_000);
            *now += 20_000;
        }
    }

    #[test]
    fn it_opens_shows_and_gives_all_back() {
        let (g, mut s, mut now) = (game(), Screen::NEW, 1_000_000);
        assert!(s.idle());
        s.open(now);
        run(&mut s, &g, &mut now, 200);
        // Nothing to draw yet: nothing of the game's is touched.
        assert_eq!((g.screen.get(), g.draws.get()), (GAMES, 0));
        s.picture = PICTURE;
        run(&mut s, &g, &mut now, 60);
        assert_eq!((g.screen.get(), g.draws.get()), (GAMES, 3));
        run(&mut s, &g, &mut now, 400);
        assert_eq!(g.screen.get(), OURS);
        assert!(s.told && s.there() && s.end.is_none());
        // Once in each picture of the game.
        assert_eq!(g.draws.get(), 23);
        s.want = Want::Close;
        run(&mut s, &g, &mut now, 100);
        assert_eq!(g.screen.get(), GAMES);
        assert!(g.given.borrow().is_empty() && !s.idle());
        run(&mut s, &g, &mut now, 700);
        assert_eq!(*g.given.borrow(), [OURS]);
        assert!(s.idle());
        run(&mut s, &g, &mut now, 700);
        assert_eq!(g.given.borrow().len(), 1);
    }

    fn open(g: &Game) -> (Screen, u64) {
        let (mut s, mut now) = (Screen::NEW, 1_000_000);
        s.open(now);
        s.picture = PICTURE;
        run(&mut s, g, &mut now, 400);
        (s, now)
    }

    #[test]
    fn the_game_s_own_screen_is_waited_for() {
        let g = game();
        g.screen.set(-1);
        let (mut s, mut now) = open(&g);
        assert!(s.end.is_none() && !s.there() && g.screen.get() == -1);
        g.screen.set(GAMES);
        run(&mut s, &g, &mut now, 100);
        assert!(s.there() && g.screen.get() == OURS);
        s.want = Want::Close;
        run(&mut s, &g, &mut now, 1000);
        assert!(s.idle() && g.screen.get() == GAMES);
    }

    #[test]
    fn a_screen_that_the_game_takes_away_is_not_fought_for() {
        let g = game();
        let (mut s, mut now) = open(&g);
        // Put away: the screen takes nothing any more, and the handset is there for a while.
        g.screen.set(-1);
        g.obeys.set(false);
        run(&mut s, &g, &mut now, 1000);
        assert_eq!(s.end, Some(End::Taken));
        assert!(s.idle());
        assert_eq!(*g.given.borrow(), [OURS]);
    }

    #[test]
    fn a_phone_that_never_comes_or_goes_away_ends_it() {
        let g = game();
        g.phone.set(None);
        let (mut s, mut now) = open(&g);
        assert_eq!(s.end, None);
        run(&mut s, &g, &mut now, 2000);
        assert!(matches!(s.end, Some(End::Failed(_))) && s.idle());
        assert!(g.given.borrow().is_empty());

        let g = game();
        let (mut s, mut now) = open(&g);
        assert!(s.told);
        g.phone.set(None);
        g.there.set(false);
        run(&mut s, &g, &mut now, 1000);
        assert_eq!(s.end, Some(End::Away));
        assert_eq!(*g.given.borrow(), [OURS]);
    }

    #[test]
    fn what_the_game_puts_there_instead_stays() {
        let g = game();
        let (mut s, mut now) = open(&g);
        g.screen.set(12);
        run(&mut s, &g, &mut now, 1000);
        assert_eq!(s.end, Some(End::Taken));
        assert_eq!(g.screen.get(), 12);
        assert_eq!(*g.given.borrow(), [OURS]);
    }

    #[test]
    fn a_game_that_does_not_do_it_is_left_as_it_was() {
        // No target.
        let g = game();
        g.free.set(0);
        let (s, _) = open(&g);
        assert!(matches!(s.end, Some(End::Failed(_))) && s.idle());
        // Nothing on the screen that could be put back.
        let g = game();
        g.screen.set(0);
        let (mut s, mut now) = open(&g);
        run(&mut s, &g, &mut now, 1000);
        assert_eq!(s.end, None);
        run(&mut s, &g, &mut now, 5000);
        assert!(matches!(s.end, Some(End::Failed(_))) && s.idle());
        assert_eq!((g.screen.get(), &g.given.borrow()[..]), (0, &[OURS][..]));
    }

    /// Run 52: the game says that its own is there, as long as ours is seen.
    #[test]
    fn a_game_that_goes_on_naming_its_own_screen_is_believed_only_so_far() {
        let g = game();
        g.obeys.set(false);
        let (mut s, mut now) = (Screen::NEW, 1_000_000);
        s.open(now);
        s.picture = PICTURE;
        run(&mut s, &g, &mut now, 80);
        assert!(!s.there(), "put there just now");
        run(&mut s, &g, &mut now, 60);
        assert!(s.there() && !s.told);
        run(&mut s, &g, &mut now, 60_000);
        assert!(s.there() && s.end.is_none());
        assert!(s
            .note()
            .contains("target 9 on the handset's screen in place of 5"));
        // The player leaves: the game's own is asked for once, and ours given back.
        s.want = Want::Close;
        assert!(!s.there());
        run(&mut s, &g, &mut now, 1000);
        assert!(s.idle() && g.screen.get() == GAMES);
        assert_eq!(*g.given.borrow(), [OURS]);
        // Put away meanwhile: that ends it too, and nothing of ours stays.
        let (mut s, mut now) = open(&g);
        assert!(s.there());
        g.phone.set(None);
        g.there.set(false);
        run(&mut s, &g, &mut now, 1000);
        assert_eq!(s.end, Some(End::Away));
        assert!(s.idle() && g.given.borrow().len() == 2);
    }
}
