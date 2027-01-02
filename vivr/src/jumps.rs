//! A watch for jumps of the whole view on foot (reported 31 Dec 2026: "when running/walking,
//! theres sudden whole-scene flickers/jumps"). Always on, and cheap: at every hook call on foot
//! the parts the camera's place and turn are the sum of are kept ([`Sample`], no allocation), and
//! the move since the call before is held against what the character's speed and the headset's
//! own move explain. A picture that goes `JUMP_M` or `JUMP_RAD` beyond that, or that comes back
//! the next picture, is counted, and the first `MOST_LINES` of a minute are kept with every part
//! for the timer to write ([`tell`]), so that the log names the part that did it. The character
//! moved by the game to a vehicle's door is counted apart, with no line: more than half of the 48
//! lines of runs 42 to 45 were that, and run 45's twelve for the session were gone after 40 s.
//!
//! Nothing here changes the view.

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicU32, Ordering};

use viper_rt::math::Vec3;

use crate::grab::Cell;

/// One picture may go this much beyond what is explained (m, radians: 6 cm, 2 degrees).
const JUMP_M: f32 = 0.06;
const JUMP_RAD: f32 = 0.0349;
/// There and back: each way at least this much (m, radians: 3 cm, 1 degree).
const BACK_M: f32 = 0.03;
const BACK_RAD: f32 = 0.01745;
/// With the right stick pushed (or a turn of this mod's own) the view may turn this much more in
/// a call (radians: 12 degrees; the game's camera at its fastest).
const STICK_RAD: f32 = 0.21;
const STICK_REST: f32 = 0.2;
/// The eyes swing round the neck: this far (m) for each radian the head turns.
const NECK_M: f32 = 0.15;
/// Calls further apart than this (us) are not held against each other (a menu, a load).
const GAP_US: u64 = 200_000;
/// Lines kept for the log in a minute, and waiting for the timer at once.
const MOST_LINES: u32 = 6;
const MINUTE_US: u64 = 60_000_000;
const WAITING: usize = 4;

/// What was so at a call ([`Sample::flags`]).
pub const F_REATTACHED: u32 = 1 << 0;
pub const F_THIRD: u32 = 1 << 1;
pub const F_OFFSET_ON: u32 = 1 << 2;
pub const F_WHEEL: u32 = 1 << 3;
pub const F_ALIGNING: u32 = 1 << 4;
pub const F_OWN_TURN: u32 = 1 << 5;
pub const F_STANCE: u32 = 1 << 6;
pub const F_ROOM_WALK: u32 = 1 << 7;
pub const F_BODY_HELD: u32 = 1 << 8;
pub const F_HEADSET: u32 = 1 << 9;
pub const F_FOLLOWING: u32 = 1 << 10;
pub const F_SCOPE: u32 = 1 << 11;
pub const F_ENTERING: u32 = 1 << 12;
const FLAG_WORDS: [&str; 13] = [
    "camera attached anew",
    "from behind",
    "offset on the viewport",
    "weapon wheel",
    "game's camera turned under the view",
    "snap or own turn",
    "stance changed",
    "walks for a room step",
    "body held to the headset",
    "headset gives its place",
    "follows the head bone",
    "scope",
    "getting into a vehicle",
];

/// The parts of the view at one hook call, on foot.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub now_us: u64,
    /// The character: its place (world), speed (m/s, world) and heading (radians).
    pub ped: Vec3,
    pub vel: Vec3,
    pub heading: f32,
    /// Where the camera is attached, from the character's place (world axes), and the same in the
    /// character's own axes; the part of it that is the push ahead while running (m).
    pub attach_w: Vec3,
    pub attach: Vec3,
    pub run: f32,
    /// What is put on the viewport (world, m): all of it, and the parts known: the headset's (lean
    /// and the eyes round the neck), the head bone followed, the wall.
    pub offset: Vec3,
    pub headset: Vec3,
    pub follow: Vec3,
    pub wall: Vec3,
    /// The headset's own place in the room (m) and the scale it is put on the view with.
    pub raw: [f32; 3],
    pub scale: f32,
    /// The view's way (unit, world) and the headset's own (unit, its room).
    pub view: Vec3,
    pub head: Vec3,
    /// The heading the view hangs from, the game's camera's, what is kept between them, and the
    /// headset's centre (radians).
    pub anchor_yaw: f32,
    pub game_yaw: f32,
    pub kept: f32,
    pub centre: f32,
    /// The right stick, left to right.
    pub stick: f32,
    pub flags: u32,
}

impl Sample {
    pub const NEW: Sample = Sample {
        now_us: 0,
        ped: Vec3::new(0.0, 0.0, 0.0),
        vel: Vec3::new(0.0, 0.0, 0.0),
        heading: 0.0,
        attach_w: Vec3::new(0.0, 0.0, 0.0),
        attach: Vec3::new(0.0, 0.0, 0.0),
        run: 0.0,
        offset: Vec3::new(0.0, 0.0, 0.0),
        headset: Vec3::new(0.0, 0.0, 0.0),
        follow: Vec3::new(0.0, 0.0, 0.0),
        wall: Vec3::new(0.0, 0.0, 0.0),
        raw: [0.0; 3],
        scale: 1.0,
        view: Vec3::new(0.0, 1.0, 0.0),
        head: Vec3::new(0.0, 1.0, 0.0),
        anchor_yaw: 0.0,
        game_yaw: 0.0,
        kept: 0.0,
        centre: 0.0,
        stick: 0.0,
        flags: 0,
    };

    /// Where the picture is drawn from (world).
    fn eye(&self) -> Vec3 {
        self.ped + self.attach_w + self.offset
    }

    fn sane(&self) -> bool {
        self.now_us != 0
            && self.eye().is_finite()
            && self.vel.is_finite()
            && self.view.is_finite()
            && self.head.is_finite()
    }
}

fn angle(a: Vec3, b: Vec3) -> f32 {
    let (la, lb) = (a.length(), b.length());
    if la.is_nan() || lb.is_nan() || la <= 1e-4 || lb <= 1e-4 {
        return 0.0;
    }
    libm::acosf((a.dot(b) / (la * lb)).clamp(-1.0, 1.0))
}

fn wrap(a: f32) -> f32 {
    let two_pi = 2.0 * core::f32::consts::PI;
    let a = libm::fmodf(a, two_pi);
    if a > core::f32::consts::PI {
        a - two_pi
    } else if a < -core::f32::consts::PI {
        a + two_pi
    } else {
        a
    }
}

/// The move from one call to the next that nothing explains.
#[derive(Clone, Copy, Debug)]
pub struct Step {
    /// The eye's move less the character's own at its speed (world, m), and how much of its
    /// length the headset's own move explains (m).
    pub left: Vec3,
    pub headset_m: f32,
    /// The view's turn, the headset's own, and what of the difference nothing explains (radians).
    pub view_rad: f32,
    pub head_rad: f32,
    pub turn_left: f32,
    /// The turn of the heading the view hangs from (signed, radians).
    pub anchor: f32,
}

impl Step {
    /// How far the place went beyond what is explained (m; 0: all explained).
    pub fn beyond_m(&self) -> f32 {
        (self.left.length() - self.headset_m).max(0.0)
    }
}

/// What `b` did since `a`, or `None` when the two are not to be held against each other.
pub fn step(a: &Sample, b: &Sample) -> Option<Step> {
    let dt_us = b.now_us.saturating_sub(a.now_us);
    let apart = (a.flags ^ b.flags) & (F_THIRD | F_SCOPE | F_WHEEL) != 0;
    if !a.sane() || !b.sane() || dt_us == 0 || dt_us > GAP_US || apart {
        return None;
    }
    let dt = dt_us as f32 / 1_000_000.0;
    let walked = (a.vel + b.vel) * (0.5 * dt);
    let left = b.eye() - a.eye() - walked;
    let head_rad = angle(a.head, b.head);
    let raw = Vec3::new(
        b.raw[0] - a.raw[0],
        b.raw[1] - a.raw[1],
        b.raw[2] - a.raw[2],
    );
    let headset_m = raw.length() * b.scale.abs().max(1.0) + NECK_M * head_rad;
    let view_rad = angle(a.view, b.view);
    let turns = b.stick.abs() > STICK_REST
        || a.stick.abs() > STICK_REST
        || (a.flags | b.flags) & (F_OWN_TURN | F_ALIGNING) != 0;
    let may = head_rad + if turns { STICK_RAD } else { 0.0 };
    Some(Step {
        left,
        headset_m: if headset_m.is_finite() {
            headset_m
        } else {
            0.0
        },
        view_rad,
        head_rad,
        turn_left: (view_rad - may).max(0.0),
        anchor: wrap(b.anchor_yaw - a.anchor_yaw),
    })
}

/// What a step is, for the log (0: nothing).
pub const KIND_JUMP: u8 = 1;
pub const KIND_BACK: u8 = 2;
pub const KIND_TURN: u8 = 3;
pub const KIND_TURN_BACK: u8 = 4;

/// Whether `now` (after `before`, the step of the call before it) is a jump.
pub fn kind(before: Option<&Step>, now: &Step) -> u8 {
    if now.beyond_m() > JUMP_M {
        return KIND_JUMP;
    }
    if now.turn_left > JUMP_RAD {
        return KIND_TURN;
    }
    if let Some(p) = before {
        let (a, b) = (p.beyond_m(), now.beyond_m());
        if a > BACK_M
            && b > BACK_M
            && p.left.dot(now.left) < -0.7 * p.left.length() * now.left.length()
        {
            return KIND_BACK;
        }
        if p.turn_left > 0.0
            && now.turn_left > 0.0
            && p.anchor.abs() > BACK_RAD
            && now.anchor.abs() > BACK_RAD
            && p.anchor * now.anchor < 0.0
        {
            return KIND_TURN_BACK;
        }
    }
    0
}

/// The character's own move between two calls beyond its speed (world, m).
fn own_move(a: &Sample, b: &Sample) -> Vec3 {
    let dt = b.now_us.saturating_sub(a.now_us) as f32 / 1_000_000.0;
    b.ped - a.ped - (a.vel + b.vel) * (0.5 * dt)
}

/// The game moves the character to a vehicle's door (4 to 16 cm a call, standing as it says).
fn to_the_door(a: &Sample, b: &Sample) -> bool {
    (a.flags | b.flags) & F_ENTERING != 0 && own_move(a, b).length() > BACK_M
}

/// The lines given to the log in the minute that runs.
#[derive(Clone, Copy)]
struct Minute {
    from_us: u64,
    lines: u32,
}

impl Minute {
    const NEW: Minute = Minute {
        from_us: 0,
        lines: 0,
    };

    /// One more line, if this minute has one left.
    fn take(&mut self, now_us: u64) -> bool {
        if self.from_us == 0 || now_us.saturating_sub(self.from_us) >= MINUTE_US {
            *self = Minute {
                from_us: now_us.max(1),
                lines: 0,
            };
        }
        let left = self.lines < MOST_LINES;
        self.lines += u32::from(left);
        left
    }
}

/// The part that moved most between two calls (world, m), for the log's last word.
fn parts(a: &Sample, b: &Sample) -> [(&'static str, Vec3); 6] {
    let rest = |s: &Sample| s.offset - s.headset - s.follow - s.wall;
    [
        ("the character's own place", own_move(a, b)),
        ("where the camera is attached", b.attach_w - a.attach_w),
        ("the headset's part", b.headset - a.headset),
        ("the head bone followed", b.follow - a.follow),
        ("the wall", b.wall - a.wall),
        ("the rest of the offset", rest(b) - rest(a)),
    ]
}

/// One jump, kept for the timer.
#[derive(Clone, Copy)]
struct Kept {
    kind: u8,
    step: Step,
    a: Sample,
    b: Sample,
}

struct Watch {
    last: Option<Sample>,
    before: Option<Step>,
    waiting: [Option<Kept>; WAITING],
    minute: Minute,
}

static WATCH: Cell<Watch> = Cell::new(Watch {
    last: None,
    before: None,
    waiting: [None; WAITING],
    minute: Minute::NEW,
});
/// Since the session began: jumps of each kind, those of the character moved to a vehicle's door
/// (in none of them), those with no line, and the lines given to the log.
static SEEN: [AtomicU32; 5] = [const { AtomicU32::new(0) }; 5];
static CARRIED: AtomicU32 = AtomicU32::new(0);
static UNTOLD: AtomicU32 = AtomicU32::new(0);
static LINES: AtomicU32 = AtomicU32::new(0);
static CALLS: AtomicU32 = AtomicU32::new(0);

/// One hook call on foot (`None`: not on foot, or nothing to hold against the next call).
pub fn see(s: Option<Sample>) {
    WATCH.with(|w| {
        let Some(s) = s else {
            w.last = None;
            w.before = None;
            return;
        };
        CALLS.fetch_add(1, Ordering::Relaxed);
        let now = w.last.as_ref().and_then(|a| step(a, &s));
        if let (Some(a), Some(st)) = (w.last, now) {
            let k = kind(w.before.as_ref(), &st);
            if k != 0 && to_the_door(&a, &s) {
                CARRIED.fetch_add(1, Ordering::Relaxed);
            } else if k != 0 {
                SEEN[usize::from(k)].fetch_add(1, Ordering::Relaxed);
                let free = w.waiting.iter_mut().find(|k| k.is_none());
                match free.filter(|_| w.minute.take(s.now_us)) {
                    Some(free) => {
                        *free = Some(Kept {
                            kind: k,
                            step: st,
                            a,
                            b: s,
                        });
                        LINES.fetch_add(1, Ordering::Relaxed);
                    }
                    None => {
                        UNTOLD.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        }
        w.before = now;
        w.last = Some(s);
    });
}

fn cm(v: Vec3) -> String {
    format!(
        "({:.1}, {:.1}, {:.1})",
        v.x * 100.0,
        v.y * 100.0,
        v.z * 100.0
    )
}

fn flags(f: u32) -> String {
    let mut out = String::new();
    for (i, word) in FLAG_WORDS.iter().enumerate() {
        if f & (1 << i) != 0 {
            if !out.is_empty() {
                out += ", ";
            }
            out += word;
        }
    }
    if out.is_empty() {
        out += "none";
    }
    out
}

fn line(k: &Kept, n: u32) -> String {
    let (a, b, st) = (&k.a, &k.b, &k.step);
    let what = match k.kind {
        KIND_JUMP => "the view's place jumped",
        KIND_BACK => "the view's place went and came back",
        KIND_TURN => "the view turned",
        _ => "the view's heading went and came back",
    };
    let all = parts(a, b);
    let most = all
        .iter()
        .max_by(|x, y| x.1.length().total_cmp(&y.1.length()))
        .map_or("-", |p| p.0);
    let deg = |r: f32| r.to_degrees();
    let mut out = format!(
        "vr jump {n}: {what} in one picture ({} ms, on foot at {:.1} m/s): place {:.1} cm beyond the character's and the headset's own move (left over {} cm world, the headset explains {:.1} cm); turn {:.1} deg, the headset's own {:.1}, left over {:.1}",
        b.now_us.saturating_sub(a.now_us) / 1000,
        b.vel.length(),
        st.beyond_m() * 100.0,
        cm(st.left),
        st.headset_m * 100.0,
        deg(st.view_rad),
        deg(st.head_rad),
        deg(st.turn_left),
    );
    out += " | parts moved (cm, world):";
    for (name, v) in &all {
        out += &format!(" {name} {};", cm(*v));
    }
    out += &format!(
        " | attached at {} -> {} cm in the character's axes, run push {:.1} -> {:.1} cm, the character's heading {:.1} -> {:.1} deg",
        cm(a.attach),
        cm(b.attach),
        a.run * 100.0,
        b.run * 100.0,
        deg(a.heading),
        deg(b.heading),
    );
    out += &format!(
        " | heading the view hangs from {:.1} -> {:.1} deg (the game's camera {:.1} -> {:.1}, kept {:.1} -> {:.1}, centre {:.1} -> {:.1}), right stick {:.2} -> {:.2}",
        deg(a.anchor_yaw),
        deg(b.anchor_yaw),
        deg(a.game_yaw),
        deg(b.game_yaw),
        deg(a.kept),
        deg(b.kept),
        deg(a.centre),
        deg(b.centre),
        a.stick,
        b.stick,
    );
    out += &format!(
        " | before: {} | now: {} | most: {most}",
        flags(a.flags),
        flags(b.flags)
    );
    out
}

/// From the timer: the jumps kept since the last time, each as a line (at most `MOST_LINES` a
/// minute). How many there were of each kind is in [`note`].
pub fn tell() {
    let mut kept = [None; WAITING];
    WATCH.with(|w| kept = core::mem::replace(&mut w.waiting, [None; WAITING]));
    let n = LINES.load(Ordering::Relaxed);
    let waiting = kept.iter().flatten().count() as u32;
    for (i, k) in kept.iter().flatten().enumerate() {
        viper::log!("{}", line(k, n + 1 + i as u32 - waiting));
    }
}

/// For the log: the counts of the session (nothing before the first call on foot).
pub fn note() -> String {
    if CALLS.load(Ordering::Relaxed) == 0 {
        return String::new();
    }
    let n = |k: u8| SEEN[usize::from(k)].load(Ordering::Relaxed);
    format!(
        " | view jumps on foot: {} of the place (over 6 cm), {} there and back, {} turns (over 2 deg), {} headings there and back ({} of them without a line, {MOST_LINES} a minute), {} moved by the game to a vehicle's door, in {} calls",
        n(KIND_JUMP),
        n(KIND_BACK),
        n(KIND_TURN),
        n(KIND_TURN_BACK),
        UNTOLD.load(Ordering::Relaxed),
        CARRIED.load(Ordering::Relaxed),
        CALLS.load(Ordering::Relaxed)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Running north at 4 m/s, a call every 30 ms.
    fn run(i: u32) -> Sample {
        let t = i as f32 * 0.03;
        Sample {
            now_us: 1_000_000 + u64::from(i) * 30_000,
            ped: Vec3::new(0.0, 4.0 * t, 0.0),
            vel: Vec3::new(0.0, 4.0, 0.0),
            attach_w: Vec3::new(0.0, 0.14, 0.62),
            attach: Vec3::new(0.0, 0.14, 0.62),
            flags: F_OFFSET_ON | F_HEADSET,
            ..Sample::NEW
        }
    }

    fn kinds(samples: &[Sample]) -> alloc::vec::Vec<u8> {
        let mut before = None;
        let mut out = alloc::vec::Vec::new();
        for w in samples.windows(2) {
            let st = step(&w[0], &w[1]);
            out.push(st.as_ref().map_or(0, |s| kind(before.as_ref(), s)));
            before = st;
        }
        out
    }

    #[test]
    fn running_and_looking_about_is_no_jump() {
        // The character runs, the gait moves the character a little, the head moves and turns.
        let mut all = alloc::vec::Vec::new();
        for i in 0..40 {
            let mut s = run(i);
            let t = i as f32 * 0.03;
            s.ped.z = 0.02 * libm::sinf(t * 12.0);
            s.raw = [0.3 * t, 0.0, 0.1 * t];
            s.headset = Vec3::new(0.3 * t, 0.1 * t, 0.0);
            s.offset = s.headset;
            let yaw = 2.0 * t;
            s.head = Vec3::new(-libm::sinf(yaw), libm::cosf(yaw), 0.0);
            s.view = s.head;
            all.push(s);
        }
        assert!(kinds(&all).iter().all(|k| *k == 0), "{:?}", kinds(&all));
        // The right stick turns the view 5 deg a call: its own doing.
        let mut a = run(0);
        let mut b = run(1);
        (a.stick, b.stick) = (0.9, 0.9);
        b.view = Vec3::new(-libm::sinf(0.087), libm::cosf(0.087), 0.0);
        assert_eq!(kinds(&[a, b]), [0]);
    }

    #[test]
    fn a_camera_attached_anew_ten_centimetres_ahead_is_a_jump() {
        let mut all: alloc::vec::Vec<Sample> = (0..6).map(run).collect();
        for s in &mut all[3..] {
            s.attach_w.y += 0.10;
            s.attach.y += 0.10;
        }
        all[3].flags |= F_REATTACHED;
        assert_eq!(kinds(&all), [0, 0, KIND_JUMP, 0, 0]);
        let st = step(&all[2], &all[3]).unwrap();
        assert!((st.beyond_m() - 0.10).abs() < 0.005, "{}", st.beyond_m());
        let k = Kept {
            kind: KIND_JUMP,
            step: st,
            a: all[2],
            b: all[3],
        };
        let text = line(&k, 1);
        assert!(text.starts_with("vr jump 1: the view's place jumped in one picture (30 ms"));
        assert!(
            text.ends_with("most: where the camera is attached"),
            "{text}"
        );
        assert!(text.contains(
            "now: camera attached anew, offset on the viewport, headset gives its place"
        ));
    }

    #[test]
    fn there_and_back_is_told_from_one_way() {
        // 4 cm to a side for one picture (a wall, a pose a frame late): under 6 cm, but back.
        let mut all: alloc::vec::Vec<Sample> = (0..6).map(run).collect();
        all[3].wall = Vec3::new(0.04, 0.0, 0.0);
        all[3].offset = all[3].wall;
        assert_eq!(kinds(&all), [0, 0, 0, KIND_BACK, 0]);
        // The same as the head's own move: nothing.
        let mut all: alloc::vec::Vec<Sample> = (0..6).map(run).collect();
        all[3].headset = Vec3::new(0.04, 0.0, 0.0);
        all[3].offset = all[3].headset;
        all[3].raw = [0.04, 0.0, 0.0];
        assert!(kinds(&all).iter().all(|k| *k == 0));
    }

    #[test]
    fn a_turn_the_head_did_not_make_is_a_jump() {
        let mut all: alloc::vec::Vec<Sample> = (0..5).map(run).collect();
        let turned = Vec3::new(-libm::sinf(0.1), libm::cosf(0.1), 0.0);
        for s in &mut all[2..] {
            s.view = turned;
            s.anchor_yaw = 0.1;
        }
        assert_eq!(kinds(&all), [0, KIND_TURN, 0, 0]);
        // 1.5 deg there and back (the body's heading set for one call).
        let mut all: alloc::vec::Vec<Sample> = (0..5).map(run).collect();
        all[2].view = Vec3::new(-libm::sinf(0.026), libm::cosf(0.026), 0.0);
        all[2].anchor_yaw = 0.026;
        assert_eq!(kinds(&all), [0, 0, KIND_TURN_BACK, 0]);
    }

    /// Run 44: on the way to a door the game moved the character 6 to 7 cm a call, standing.
    #[test]
    fn the_character_moved_to_a_door_is_no_line() {
        let stand = |i: u32, flags: u32| Sample {
            vel: Vec3::new(0.0, 0.0, 0.0),
            ped: Vec3::new(0.016, -0.074, -0.018) * i as f32,
            flags: F_OFFSET_ON | flags,
            ..run(i)
        };
        let (a, b) = (stand(3, F_ENTERING), stand(4, F_ENTERING));
        assert_eq!(kinds(&[a, b]), [KIND_JUMP]);
        assert!(to_the_door(&a, &b));
        // The same with no vehicle asked for is told.
        assert!(!to_the_door(&stand(3, 0), &stand(4, 0)));
        // So is a jump of the camera itself on the way there.
        let (a, mut b) = (run(1), run(2));
        b.flags |= F_ENTERING;
        b.attach_w.y += 0.10;
        assert_eq!(kinds(&[a, b]), [KIND_JUMP]);
        assert!(!to_the_door(&a, &b));
    }

    #[test]
    fn each_minute_has_its_lines() {
        let (mut m, from) = (Minute::NEW, 5_000_000);
        let mut told = |now: u64| m.take(now);
        assert!((0..MOST_LINES).all(|i| told(from + u64::from(i) * 30_000)));
        assert!(!told(from + 1_000_000) && !told(from + MINUTE_US - 1));
        assert!(told(from + MINUTE_US));
        assert!(told(from + 20 * MINUTE_US));
    }

    #[test]
    fn calls_far_apart_or_of_another_view_are_not_compared() {
        let (a, mut b) = (run(0), run(1));
        b.now_us += 400_000;
        b.ped.y += 30.0;
        assert!(step(&a, &b).is_none());
        let mut c = run(1);
        c.flags |= F_THIRD;
        c.attach_w.y -= 2.5;
        assert!(step(&a, &c).is_none());
        assert!(step(&Sample::NEW, &run(1)).is_none());
        let mut d = run(1);
        d.ped.x = f32::NAN;
        assert!(step(&a, &d).is_none());
    }
}
