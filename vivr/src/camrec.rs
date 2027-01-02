//! The game's own camera, recorded for a while ("Record the camera" on the page "Tests"), to see what it does as
//! the player goes about: what the smooth way round the character (orbit.rs) is to be like.
//!
//! While it records VR is off. The picture is the game's own then, on the flat screen, both sticks are the
//! game's, and the left one goes by the camera that is recorded: with the VR camera on the game walks the character
//! by that one, and the mod pushes the game's camera after the view, so what it does by itself would not show. VR
//! comes on again by itself at the end.
//!
//! One row for each picture of the game goes to memory that is there from the start; all of it goes to one file
//! once it is over. Nothing of the headset or of the player's eyes is in it, and the places are from where the
//! recording began. What the file is read with is no part of the mod.

use alloc::{string::String, vec::Vec};
use core::{
    fmt::Write,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};

use viper::{controls, Flow, Game};
use viper_rt::{
    command::{self as raw, Args},
    engine,
    layout::game as cmd,
    math::Vec3,
};

use crate::{control_now, game_timer, gameplay_rotation, head, phone, vrmenu, vron};
use crate::{Locked, Shared, LIVE};

/// It ends by itself after this long (us), and begins this long after the menu and the phone are away.
const LASTS_US: u64 = 90_000_000;
const BEFORE_US: u64 = 3_000_000;
/// The menu or the phone stays open this long (us): given up.
const OPEN_MOST_US: u64 = 60_000_000;
const EVERY_MS: u64 = 100;
/// Room for this many pictures: more than 120 a second.
const ROOM: usize = 11_000;
/// The wall is looked for so far past the camera (m), from so far over the character's middle; `NONE_M`: none.
const PAST_M: f32 = 1.0;
const FROM_UP_M: f32 = 0.6;
const NONE_M: f32 = 9.0;
/// The head lower than this over the character's middle (m, its own axes): crouched (lib.rs, `Crouch`: 0.54 to
/// 0.66 standing, about 0 crouched).
const CROUCHED_M: f32 = 0.3;

const N: usize = 27;
type Row = [f32; N];

/// What is in a row: metres, degrees (left and up positive), seconds of the game's clock; the sticks and triggers as
/// the game reads them (-1 to 1: to the right, and back or, for the camera's, as it comes).
const COLUMNS: [&str; N] = [
    "t", "real_t", "x", "y", "z", "heading", "speed", "speed_up", "head_x", "head_y", "head_z",
    "cam_x", "cam_y", "cam_z", "pitch", "roll", "yaw", "fov", "move_x", "move_y", "look_x",
    "look_y", "aim", "sprint", "crouched", "vehicle", "wall",
];

/// What the button asks for, and what goes on: 0 nothing, 1 it is to begin, 2 it records.
static STATE: AtomicU32 = AtomicU32::new(0);
static END: AtomicBool = AtomicBool::new(false);
/// The hook keeps rows.
static KEEP: AtomicBool = AtomicBool::new(false);
/// How far past the camera something solid is (m, f32 bits), and whether the player is in a vehicle.
static WALL: AtomicU32 = AtomicU32::new(0);
static SEATED: AtomicBool = AtomicBool::new(false);
static TAPE: Locked<Tape> = Locked::new(Tape::NEW);

struct Tape {
    rows: Vec<Row>,
    /// The game's clock (ms) at the first row and at the last one, and the time of the first (us).
    first: u32,
    last: u32,
    first_us: u64,
    from: Vec3,
    follower: head::Follower,
}

impl Tape {
    const NEW: Self = Self {
        rows: Vec::new(),
        first: 0,
        last: 0,
        first_us: 0,
        from: Vec3::new(0.0, 0.0, 0.0),
        follower: head::Follower::new(),
    };

    /// One hook call; a row for the first one in each picture.
    fn sample(&mut self) {
        let clock = game_timer();
        if (clock == self.last && !self.rows.is_empty()) || self.rows.len() >= self.rows.capacity()
        {
            return;
        }
        let ped = engine::local_ped();
        if !engine::plausible(ped) {
            return;
        }
        let now_us = viper_rt::sys::now_us();
        // SAFETY: inside the hook; the local player's ped right now.
        let (at, heading, moves, basis) = unsafe {
            (
                engine::position(ped),
                engine::heading(ped),
                engine::velocity(ped).unwrap_or(Vec3::new(f32::NAN, 0.0, 0.0)),
                engine::basis(ped),
            )
        };
        // SAFETY: as above. (Not trusted yet or not read: none.)
        let bone = match unsafe { self.follower.read(ped) }.0 {
            head::Read::Head(h) => basis[0] * h.x + basis[1] * h.y + basis[2] * h.z,
            _ => Vec3::new(f32::NAN, f32::NAN, f32::NAN),
        };
        // SAFETY: they take no arguments and return a Vec3 (two result slots) and an f32; inside the hook.
        let (cam, fov) = unsafe {
            (
                raw::call(&cmd::GET_GAMEPLAY_CAM_COORD, &Args::new(), 2).vec3(),
                raw::call(&cmd::GET_GAMEPLAY_CAM_FOV, &Args::new(), 1).f32(),
            )
        };
        if self.rows.is_empty() {
            (self.first, self.first_us, self.from) = (clock, now_us, at);
        }
        self.last = clock;
        let (way, off, rot) = (at - self.from, cam - at, gameplay_rotation());
        let yes = |on: bool| f32::from(u8::from(on));
        self.rows.push([
            clock.wrapping_sub(self.first) as f32 / 1000.0,
            now_us.saturating_sub(self.first_us) as f32 / 1_000_000.0,
            way.x,
            way.y,
            way.z,
            heading.to_degrees(),
            libm::hypotf(moves.x, moves.y),
            moves.z,
            bone.x,
            bone.y,
            bone.z,
            off.x,
            off.y,
            off.z,
            rot.pitch.to_degrees(),
            rot.roll.to_degrees(),
            rot.yaw.to_degrees(),
            fov,
            control_now(controls::MOVE_LR),
            control_now(controls::MOVE_UD),
            control_now(controls::LOOK_LR),
            control_now(controls::LOOK_UD),
            control_now(controls::AIM),
            control_now(controls::SPRINT),
            yes(bone.z < CROUCHED_M),
            yes(SEATED.load(Ordering::Relaxed)),
            f32::from_bits(WALL.load(Ordering::Relaxed)),
        ]);
    }
}

/// The hook, each call: one load while nothing is recorded.
pub fn tick() {
    if KEEP.load(Ordering::Acquire) {
        let _ = TAPE.try_with(viper_rt::sys::thread_id(), Tape::sample);
    }
}

/// Whether a recording is to begin or goes on (the menu's row).
pub fn on() -> bool {
    STATE.load(Ordering::Relaxed) != 0
}

/// The rows as the file has them.
fn text(rows: &[Row]) -> String {
    let mut out = String::with_capacity(rows.len() * N * 8 + 400);
    out.push_str("# vivr: the game's own camera, 1\n");
    out.push_str(&COLUMNS.join(","));
    for row in rows {
        for (i, v) in row.iter().enumerate() {
            out.push(if i == 0 { '\n' } else { ',' });
            let _ = write!(out, "{v:.4}");
        }
    }
    out.push('\n');
    out
}

/// What is between the camera and the character's middle, or just past the camera (home thread).
fn look_round(g: &Game<'_>) {
    let Ok(player) = g.player() else { return };
    SEATED.store(player.vehicle().ok().flatten().is_some(), Ordering::Relaxed);
    let Ok(at) = player.position() else { return };
    let from = at + Vec3::new(0.0, 0.0, FROM_UP_M);
    let way = g.gameplay_camera().position - from;
    let far = way.length();
    if !(far.is_finite() && far > 0.2 && far < 50.0) {
        return;
    }
    let to = from + way * ((far + PAST_M) / far);
    let hits = viper::query::Hits::MAP | viper::query::Hits::VEHICLES;
    let past = match g.raycast(from, to, hits, Some(&player.entity())) {
        Ok(Some(hit)) => (hit.position - from).length() - far,
        Ok(None) => NONE_M,
        Err(_) => return,
    };
    WALL.store(past.to_bits(), Ordering::Relaxed);
}

/// What the recording does now, and until when (us).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    /// The menu or the phone is open.
    Open(u64),
    Before(u64),
    Record(u64),
}

/// The next step, if it is time for one. `away`: no menu and no phone; `end`: the player ends it, or VR came on.
fn next(step: Step, now_us: u64, away: bool, end: bool) -> Option<Option<Step>> {
    match step {
        Step::Open(until) if end || now_us >= until => Some(None),
        Step::Open(_) => away.then_some(Some(Step::Before(now_us + BEFORE_US))),
        Step::Before(_) if end => Some(None),
        Step::Before(until) => (now_us >= until).then_some(Some(Step::Record(now_us + LASTS_US))),
        Step::Record(until) => (end || now_us >= until).then_some(None),
    }
}

/// The menu's row pressed: it begins, or ends before its time.
pub fn pressed(g: &Game<'_>, shared: &Shared) {
    if on() {
        END.store(true, Ordering::Relaxed);
        return;
    }
    let ready = TAPE.with(|t| {
        *t = Tape::NEW;
        t.rows.reserve_exact(ROOM);
    });
    if ready.is_none() {
        let _ = g.notify("VR: busy, press again");
        return;
    }
    END.store(false, Ordering::Relaxed);
    WALL.store(NONE_M.to_bits(), Ordering::Relaxed);
    STATE.store(1, Ordering::Relaxed);
    viper::log!("vr camera tape: asked for: it begins once the menu and the phone are away");
    let _ = g.notify(
        "Close the menu or the phone. Then VR goes off and the camera is recorded for 90 s",
    );
    let s = shared.clone();
    let mut step = Step::Open(viper_rt::sys::now_us() + OPEN_MOST_US);
    let mut was_on = false;
    let _ = g.every(EVERY_MS, move |g| {
        let now_us = viper_rt::sys::now_us();
        if matches!(step, Step::Record(_)) {
            look_round(g);
        }
        let away = !vrmenu::on_screen() && !phone::out(now_us);
        let vr = !matches!(step, Step::Open(_)) && LIVE.load(Ordering::Acquire);
        let end = END.load(Ordering::Relaxed) || vr;
        let Some(to) = next(step, now_us, away, end) else {
            return Ok(Flow::Continue);
        };
        match to {
            Some(Step::Before(_)) => {
                was_on = s.borrow().enabled;
                if was_on {
                    if let Err(e) = crate::toggle(g, &s) {
                        viper::log!("vr camera tape: VR off: {e}");
                    }
                }
                let _ = g.notify("The recording begins in 3 s");
            }
            Some(_) => {
                STATE.store(2, Ordering::Relaxed);
                KEEP.store(true, Ordering::Release);
                viper::log!("vr camera tape: it records (the game's own camera, VR off)");
                let _ = g.notify("Recording: 90 s");
            }
            None => {
                KEEP.store(false, Ordering::Release);
                finish(g, matches!(step, Step::Record(_)));
                STATE.store(0, Ordering::Relaxed);
                if was_on && !s.borrow().enabled && !vron::waiting() {
                    if let Err(e) = vron::pressed(g, &s) {
                        viper::log!("vr camera tape: VR on again: {e}");
                    }
                }
                return Ok(Flow::Stop);
            }
        }
        if let Some(to) = to {
            step = to;
        }
        Ok(Flow::Continue)
    });
}

/// It is over: the file, if anything was `recorded`.
fn finish(g: &Game<'_>, recorded: bool) {
    let rows = TAPE
        .with(|t| core::mem::take(&mut t.rows))
        .unwrap_or_default();
    if !recorded || rows.is_empty() {
        viper::log!("vr camera tape: nothing was recorded");
        let _ = g.notify("Nothing was recorded");
        return;
    }
    let name = alloc::format!("vivr-camera-{}.csv", vrmenu::clock().replace(':', ""));
    let told = vrmenu::put_beside_host(&name, &text(&rows));
    let long = rows.last().map_or(0.0, |r| r[1]);
    viper::log!(
        "vr camera tape: {} pictures in {long:.0} s, {name} {}",
        rows.len(),
        if told.is_some() {
            "written beside vivr_host.toml"
        } else {
            "NOT written"
        }
    );
    let _ = g.notify(if told.is_some() {
        "The recording is saved"
    } else {
        "The recording could NOT be saved"
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_begins_once_the_menu_is_away_and_ends_by_itself() {
        let open = Step::Open(OPEN_MOST_US);
        assert_eq!(next(open, 5, false, false), None);
        assert_eq!(next(open, OPEN_MOST_US, false, false), Some(None));
        let before = next(open, 10, true, false).unwrap().unwrap();
        assert_eq!(before, Step::Before(10 + BEFORE_US));
        assert_eq!(next(before, 20, true, false), None);
        assert_eq!(next(before, 20, true, true), Some(None));
        let at = 10 + BEFORE_US;
        let records = next(before, at, true, false).unwrap().unwrap();
        assert_eq!(records, Step::Record(at + LASTS_US));
        // (The phone or a menu in the middle of it does not end it.)
        assert_eq!(next(records, at + LASTS_US - 1, false, false), None);
        assert_eq!(next(records, at + LASTS_US, true, false), Some(None));
        assert_eq!(next(records, at + 5, true, true), Some(None));
    }

    #[test]
    fn the_file_has_a_name_for_each_number() {
        for (i, c) in COLUMNS.iter().enumerate() {
            assert!(!COLUMNS[..i].contains(c), "{c} twice");
            // (Nothing of the headset or of the eyes.)
            assert!(!c.contains("gaze") && !c.contains("eye") && !c.contains("headset"));
        }
        let mut row: Row = core::array::from_fn(|i| i as f32);
        row[8] = f32::NAN;
        let all = text(&[row, row]);
        let lines: Vec<&str> = all.lines().collect();
        assert_eq!(lines.len(), 4);
        assert!(lines[0].starts_with('#'));
        assert_eq!(lines[1].split(',').count(), N);
        assert_eq!(lines[3].split(',').count(), N);
        assert!(lines[2].starts_with("0.0000,1.0000,") && lines[2].contains("NaN"));
        assert!(ROOM as u64 >= LASTS_US / 1_000_000 * 120);
    }
}
