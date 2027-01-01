//! (0.5.125) `move_between = true`: the game's last picture as it would look a part of a picture later, for the
//! headset frames the game gives nothing new for (`xr_between.rs`).
//!
//! Made from that one picture, its depth, and the game's motion to the one before; never from two pictures
//! blended, so nothing is seen twice:
//!
//! * What stands still (its motion is what the two cameras say) goes where the later camera sees it. That
//!   camera is this picture's, moved on as the body or the car moved it, and with the place the head has
//!   really been at since. The turn of the head is left alone: the headset does that, to the picture's own pose.
//! * What moves by itself goes on as it went.
//! * What is near and moves by itself (arms, gun, the car round the player) stays as it is, but with `"all"`
//!   ([`Later::held`]). In recordings of driving the cabin nods by up to 10 depth points a picture against the
//!   street: moved on it is nearer to the next picture, but small faults show along its edges.
//! * Where a near thing went from, what is beside the gap shows.
//!
//! [`Pair`] is two pictures in a row and what may be done with them, [`Clock`] which moment a headset
//! frame shows. The work on the card is in `ahead.hlsl`, four passes into textures of our own; the eyes' pictures are
//! then drawn from those as from the game's. Any doubt: nothing is moved, and the last picture stays.

use std::mem::ManuallyDrop;
use std::sync::mpsc::{Receiver, TryRecvError};

use windows::core::{s, Interface, PCSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::cam::{self, same_shot, Cam};
use crate::capture::{transition, view_aspect, Frame};
use crate::depth::{motion_view_format, Depth};
use crate::math::{rotate, Pose};
use crate::{log, render};

type V3 = [f32; 3];
type M3 = [V3; 3];

/// A body (or car) that turned more than this from one picture to the next did not turn so: a snap turn.
const TURN_MOST_DEG: f32 = 8.0;
/// A turn of the body smaller than this (degrees, from none of it to all of it) is the numbers' own noise.
const TURN_LEAST_DEG: [f32; 2] = [0.05, 0.15];
/// The head does not go further than this (m) between a picture and the next.
const HEAD_MOST_M: f32 = 0.3;
/// With `true`, things nearer than this (m) that move by themselves stay as they are.
const HELD_M: f32 = 1.0;
/// Pictures: what stands still is moved on by no more than this (the cameras tell it well), and what moves by
/// itself by no more than that (it may turn or brake).
const AHEAD_MOST: f32 = 2.0;
const OWN_AHEAD_MOST: f32 = 1.5;
/// And back by no more than one: until there its motion says where all was.
const BACK_MOST: f32 = 1.0;
/// Headset frames between two pictures of the game: more is no steady game.
const FRAMES_MOST: u32 = 12;

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn less(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] - b[i])
}

/// `m` (rows) times `v`.
fn times(m: &M3, v: V3) -> V3 {
    m.map(|r| dot(r, v))
}

/// A picture of the game: the camera it was drawn with and the head pose that camera was made from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Seen {
    pub cam: Cam,
    pub head: Pose,
    /// The head pose's number: two more for each headset frame.
    pub seq: u32,
}

impl Seen {
    /// The camera's axes in the world: right, up, back.
    fn axes(&self) -> M3 {
        let m = &self.cam.m;
        [
            [m[0], m[1], m[2]],
            [m[8], m[9], m[10]],
            [-m[4], -m[5], -m[6]],
        ]
    }

    #[cfg(test)]
    fn place(&self) -> V3 {
        [self.cam.m[12], self.cam.m[13], self.cam.m[14]]
    }

    /// The head's axes in the room.
    fn head_axes(&self) -> M3 {
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|e| rotate(self.head.q, e))
    }

    /// How the room stands in the world (rows): what the body or the car turns.
    fn body(&self) -> M3 {
        let (c, h) = (self.axes(), self.head_axes());
        std::array::from_fn(|r| std::array::from_fn(|k| (0..3).map(|i| c[i][r] * h[i][k]).sum()))
    }
}

/// A camera seen from another (rows right, up, back, with the way between them in the last column).
type Rows = [[f32; 4]; 3];

/// What is at a place seen from the axes `from` is, seen from `to`, at the rows times that place; `way`: from
/// `to`'s place to `from`'s.
fn seen_from(from: &M3, to: &M3, way: V3) -> Rows {
    std::array::from_fn(|i| {
        let r = |j: usize| dot(from[j], to[i]);
        [r(0), r(1), r(2), dot(way, to[i])]
    })
}

/// A turn by `angle` (radians) round `axis` (of length 1), as rows.
fn turn(axis: V3, angle: f32) -> M3 {
    let (s, c) = angle.sin_cos();
    let [x, y, z] = axis;
    let t = 1.0 - c;
    [
        [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
        [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
        [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
    ]
}

/// Two pictures in a row of the same view.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pair {
    now: Seen,
    before: Rows,
    turned: Rows,
    /// From one to the next: the body's turn (round, and by how much) and its way in the world.
    axis: V3,
    angle: f32,
    way: V3,
}

/// The later picture's camera, and the pose it is shown with.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Later {
    rows: Rows,
    part: f32,
    pub pose: Pose,
    /// What is near and moves by itself stays as it is.
    pub held: bool,
}

impl Pair {
    /// `Err`: why nothing can be told of what comes after them.
    pub(crate) fn of(then: Seen, now: Seen) -> Result<Pair, &'static str> {
        let (a, b) = (&then.cam, &now.cam);
        if !(a.sane() && b.sane()) {
            return Err("no camera of the picture or of the one before");
        }
        if (a.fov_deg - b.fov_deg).abs() > 0.1
            || !(a.aspect > 0.1 && b.aspect > 0.1)
            || (0..2).any(|k| (a.shift[k] - b.shift[k]).abs() > 0.001)
            || (a.near - b.near).abs() > 1e-4
        {
            return Err("the view changed its shape");
        }
        if !same_shot(a, b) {
            return Err("the camera jumped");
        }
        let frames = now.seq.wrapping_sub(then.seq) / 2;
        if !(1..=FRAMES_MOST).contains(&frames) {
            return Err("not two pictures in a row");
        }
        let (body_then, body) = (then.body(), now.body());
        // From one body to the other: `body` times `body_then` turned back.
        let d: M3 = std::array::from_fn(|r| std::array::from_fn(|k| dot(body[r], body_then[k])));
        let w = [d[2][1] - d[1][2], d[0][2] - d[2][0], d[1][0] - d[0][1]];
        let sine = dot(w, w).sqrt() * 0.5;
        let angle = sine.atan2((d[0][0] + d[1][1] + d[2][2] - 1.0) * 0.5);
        if !angle.is_finite() || angle.to_degrees() > TURN_MOST_DEG {
            return Err("the body turned at once");
        }
        let [none, all] = TURN_LEAST_DEG;
        let counts = ((angle.to_degrees() - none) / (all - none)).clamp(0.0, 1.0);
        let axis = if sine > 1e-7 {
            w.map(|v| v * 0.5 / sine)
        } else {
            [0.0, 0.0, 1.0]
        };
        let step = cam::way(&a.m, &b.m);
        let head = times(&body, less(now.head.p, then.head.p));
        // The view grows wider while the head turns fast (`turnwide.rs`): a place in the one before is then a
        // part of another width.
        let wider = |mut rows: Rows| {
            rows[0] = rows[0].map(|v| v * b.aspect / a.aspect);
            rows
        };
        Ok(Pair {
            now,
            before: wider(seen_from(&now.axes(), &then.axes(), step)),
            turned: wider(seen_from(&now.head_axes(), &then.head_axes(), [0.0; 3])),
            axis,
            angle: angle * counts,
            way: less(step, head),
        })
    }

    /// The camera `part` of a picture later, the head then being at `head`.
    pub(crate) fn later(&self, part: f32, head: V3) -> Option<Later> {
        let went = less(head, self.now.head.p);
        if dot(went, went) > HEAD_MOST_M * HEAD_MOST_M
            || !(head.iter().all(|v| v.is_finite()) && part.is_finite())
        {
            return None;
        }
        let turn = turn(self.axis, self.angle * part);
        let axes = self.now.axes();
        let to = axes.map(|a| times(&turn, a));
        let by_head = times(&turn, times(&self.now.body(), went));
        // (From the later camera's place back to this one's.)
        let way: V3 = std::array::from_fn(|i| -(self.way[i] * part + by_head[i]));
        Some(Later {
            rows: seen_from(&axes, &to, way),
            part,
            held: true,
            pose: Pose {
                q: self.now.head.q,
                p: head,
            },
        })
    }

    pub(crate) fn head(&self) -> V3 {
        self.now.head.p
    }
}

/// Which moment of the game a headset frame shows, so that all goes on by the same step in each.
///
/// The game's pictures come unevenly (at 40 a second 2, 2 and 3 headset frames apart), and so do the numbers of
/// their head poses; but what moves in them goes on by nearly the same step from each to the next (a taxi in a
/// recording at 33 a second: 0.212, 0.214, 0.215, 0.217 m, with 3, 3, 3 and 2 headset frames between). So the
/// pictures are laid on an even line of time, which follows their numbers slowly, and a headset frame shows the
/// moment that is always the same while before its own (`lag`): a little before the picture it has, or after it.
/// Any other step is seen twice by an eye that follows the thing.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Clock {
    /// The newest picture, and the number of its head pose.
    stamp: u32,
    seq: u32,
    /// Pictures since the line began (0: there is none).
    count: u32,
    /// Where the picture is on the line: headset frames after its head pose.
    off: f32,
    /// Headset frames from one picture to the next, and from the one before to this one.
    period: f32,
    step: f32,
    lag: f32,
    /// How old the last pictures were when they came, from their places on the line.
    ages: [f32; Clock::KEPT],
}

impl Clock {
    const KEPT: usize = 32;
    /// How much of a picture's distance from where it was to be moves the line, and its period.
    const FOLLOW: [f32; 2] = [0.15, 0.01];
    /// The same for the first pictures (the period: until it is about known).
    const AT_FIRST: (u32, f32) = (20, 0.05);
    /// Nearer than this (headset frames) it is the uneven count; what is over is a picture that took longer.
    const UNEVEN: f32 = 1.0;
    /// The lag changes by no more than this a picture, which nobody sees.
    const LAG_STEP: f32 = 0.03;
    /// Older pictures, or more of them left out, are a stop: the line begins anew.
    const AGE_MOST: u32 = 63;
    const LEFT_OUT_MOST: u32 = 8;

    /// The picture `stamp` of the game, drawn with the head pose `seq`, is first shown in the headset frame of the
    /// head pose `now`.
    pub(crate) fn picture(&mut self, stamp: u32, seq: u32, now: u32) {
        let age = now.wrapping_sub(seq) / 2;
        let (on, frames) = (
            stamp.wrapping_sub(self.stamp),
            seq.wrapping_sub(self.seq) / 2,
        );
        if age > Self::AGE_MOST {
            self.count = 0;
            return;
        }
        if self.count > 0 && on == 0 {
            return; // (Told twice: the line has it.)
        }
        let goes_on = (1..=Self::LEFT_OUT_MOST).contains(&on) && frames <= Self::AGE_MOST;
        if self.count == 0 || !goes_on {
            let period = if self.count == 0 { 3.0 } else { self.period };
            *self = Clock {
                period,
                step: period,
                ..Default::default()
            };
        } else {
            let to_be = self.off + self.period * on as f32 - frames as f32;
            let near = (-to_be).clamp(-Self::UNEVEN, Self::UNEVEN);
            let moved = Self::FOLLOW[0] * near + (-to_be - near);
            let (first, fast) = Self::AT_FIRST;
            let follow = if self.count < first {
                fast
            } else {
                Self::FOLLOW[1]
            };
            self.off = to_be + moved;
            self.period = (self.period + follow * near).clamp(0.9, 12.0);
            self.step = (self.period + moved).max(0.5 * self.period);
        }
        (self.stamp, self.seq) = (stamp, seq);
        self.ages[self.count as usize % Self::KEPT] = age as f32 - self.off;
        self.count = self.count.wrapping_add(1).max(1);
        let n = (self.count as usize).min(Self::KEPT);
        let mut ages = self.ages;
        ages[..n].sort_unstable_by(f32::total_cmp);
        let middle = ages[n / 2];
        self.lag = if self.count <= 16 {
            middle
        } else {
            self.lag + (middle - self.lag).clamp(-Self::LAG_STEP, Self::LAG_STEP)
        };
    }

    /// What the headset frame of the head pose `now` shows: how much later than the newest picture (parts of a
    /// picture; below 0: before it), and the same moment in headset frames after that picture's head pose.
    pub(crate) fn at(&self, now: u32) -> (f32, f32) {
        let age = now.wrapping_sub(self.seq) / 2;
        if self.count == 0 || age > 2 * Self::AGE_MOST {
            return (0.0, 0.0);
        }
        let later = (age as f32 - self.off - self.lag) / self.step;
        let part = later.clamp(-BACK_MOST, AHEAD_MOST);
        (part, part * self.step + self.off)
    }

    /// Headset frames between two pictures on the line, and how old what is shown is.
    pub(crate) fn pace(&self) -> (f32, f32) {
        (self.period, self.lag)
    }

    /// `part` of a picture, in headset frames.
    pub(crate) fn frames(&self, part: f32) -> f32 {
        part * self.step
    }
}

// --- On the card ---------------------------------------------------------------------------------------

const SHADER: &str = include_str!("ahead.hlsl");

/// The shader's constants, in its order.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Constants {
    before: Rows,
    turned: Rows,
    later: Rows,
    extent: [f32; 2],
    lens: [f32; 2],
    used: [f32; 2],
    size: [f32; 2],
    jitter: [f32; 2],
    motion_scale: [f32; 2],
    near: f32,
    part: f32,
    leads: f32,
    held: f32,
}
const CONSTANTS: u32 = (size_of::<Constants>() / 4) as u32;

/// Textures read (t0 to t5).
const READ: usize = 6;
/// Ours: the moves, what lands, the places, the later picture's depth, its motion, its colours (those of the picture's
/// format).
const OURS: [DXGI_FORMAT; 5] = [
    DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_FORMAT_R16G16_FLOAT,
    DXGI_FORMAT_R32_FLOAT,
    DXGI_FORMAT_R16G16_FLOAT,
];
const SHOWN: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
const DRAWN: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_RENDER_TARGET;

/// In the number of a moved picture's depth, which no copy of the game's has. The rest of it is the number of
/// the copy its motion leads to.
pub(crate) const MOVED: u64 = 1 << 63;
/// Its motion leads over no more pictures than this.
const LEADS_MOST: u64 = 3;

/// For a moved picture's depth (`Depth::serial`): the number of the one its motion leads to.
pub(crate) fn moved_from(serial: u64) -> Option<u64> {
    (serial & MOVED != 0).then_some(serial & !MOVED)
}

/// What our textures are made for: the depth's size, the picture's and its format.
type MadeFor = ((u32, u32), (u32, u32), DXGI_FORMAT);

struct Gpu {
    device: ID3D12Device,
    root: ID3D12RootSignature,
    code: [Vec<u8>; 5],
    moves: ID3D12PipelineState,
    lands: ID3D12PipelineState,
    places: ID3D12PipelineState,
    /// (For the pictures' format.)
    colors: Option<ID3D12PipelineState>,
    views: ID3D12DescriptorHeap,
    view_size: usize,
    targets: ID3D12DescriptorHeap,
    target_size: usize,
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    ours: Vec<ID3D12Resource>,
    made_for: Option<MadeFor>,
    /// What the last list reads, kept until the next one.
    reads: [Option<ID3D12Resource>; 3],
    ticks: u64,
}

/// The later picture's makers. Used from the headset thread alone.
#[derive(Default)]
pub(crate) struct Ahead {
    gpu: Option<Gpu>,
    coming: Option<Receiver<Result<Gpu, String>>>,
    dead: bool,
    timer: crate::cardtime::Lazy,
}

impl Ahead {
    /// Whether the passes are there. They are made on a thread of their own, asked for the first time.
    pub(crate) fn ready(&mut self, device: &ID3D12Device, queue: &ID3D12CommandQueue) -> bool {
        if self.dead || self.gpu.is_some() {
            return !self.dead;
        }
        let made = match &self.coming {
            None => {
                let (send, coming) = std::sync::mpsc::channel();
                let (device, queue) = (device.clone(), queue.clone());
                let spawned = std::thread::Builder::new()
                    .name("vivr_host move_between".into())
                    .spawn(move || {
                        crate::guarded("move_between", || {
                            let start = std::time::Instant::now();
                            // SAFETY: plain calls on a live device and queue, which any thread may use.
                            let made = unsafe { Gpu::new(device, &queue) };
                            log!("move_between: shaders made in {:.1?}", start.elapsed());
                            let _ = send.send(made);
                        });
                    });
                self.coming = Some(coming);
                match spawned {
                    Ok(_) => return false,
                    Err(e) => Err(format!("no thread for the shaders: {e}")),
                }
            }
            Some(coming) => match coming.try_recv() {
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => Err("the shaders were not made".into()),
                Ok(made) => made,
            },
        };
        self.coming = None;
        match made {
            Ok(gpu) => {
                log!("move_between: ready");
                self.gpu = Some(gpu);
            }
            Err(why) => self.give_up(&why),
        }
        !self.dead
    }

    /// (Tests: the passes at once.)
    #[cfg(test)]
    unsafe fn now(device: &ID3D12Device, queue: &ID3D12CommandQueue) -> Ahead {
        Ahead {
            gpu: Some(Gpu::new(device.clone(), queue).expect("the passes")),
            ..Default::default()
        }
    }

    fn give_up(&mut self, why: &str) {
        self.dead = true;
        self.gpu = None;
        log!("move_between: off for this run, the last picture stays: {why}");
    }

    /// It has textures.
    pub(crate) fn at_work(&self) -> bool {
        self.gpu.as_ref().is_some_and(|g| g.made_for.is_some())
    }

    /// Lets go of the textures. Only when the card has finished everything given to it here.
    pub(crate) fn rest(&mut self) {
        if let Some(g) = &mut self.gpu {
            g.ours.clear();
            g.made_for = None;
            g.reads = [const { None }; 3];
        }
    }

    /// Gives `queue` the work for `frame` as `later` sees it, and returns it as a picture to draw the eyes
    /// from. Only when the card has finished everything given to it here before; `copied`: the fence the
    /// picture's copy is done by; `shown`: the depth's number of the last picture shown as it was, this one or
    /// one before: the new picture's motion leads to that. `Err`: nothing was given to the card.
    pub(crate) unsafe fn draw(
        &mut self,
        queue: &ID3D12CommandQueue,
        copied: &ID3D12Fence,
        frame: &Frame,
        pair: &Pair,
        later: &Later,
        shown: Option<u64>,
    ) -> Result<Frame, &'static str> {
        let Some(depth) = &frame.depth else {
            return Err("it has no depth");
        };
        let Some(motion) = &depth.motion else {
            return Err("it has no motion (DLSS was given none)");
        };
        let (dd, md) = (depth.tex.GetDesc(), motion.GetDesc());
        let Some(motion_format) = motion_view_format(md.Format) else {
            return Err("its motion has a format not read here");
        };
        let used = depth.used;
        if used.0 < 16
            || used.1 < 16
            || u64::from(used.0) > dd.Width.min(md.Width)
            || used.1 > dd.Height.min(md.Height)
        {
            return Err("its depth or its motion does not cover the picture");
        }
        let Some(gpu) = self.gpu.as_mut() else {
            return Err("the shaders are not there yet");
        };
        let leads = shown.map(|s| depth.serial.wrapping_sub(s));
        let known = leads.is_some_and(|n| n <= LEADS_MOST);
        let leads = leads.filter(|_| known).unwrap_or(0);
        let cam = &pair.now.cam;
        let half = (cam.fov_deg.to_radians() * 0.5).tan();
        let constants = Constants {
            before: pair.before,
            turned: pair.turned,
            later: later.rows,
            extent: [half * view_aspect(cam.aspect, used.0, used.1), half],
            lens: cam.shift,
            used: [used.0 as f32, used.1 as f32],
            size: [frame.width as f32, frame.height as f32],
            jitter: depth.jitter.map(|j| j.clamp(-1.0, 1.0)),
            motion_scale: depth.mv_scale,
            near: cam.near,
            part: later.part.min(OWN_AHEAD_MOST),
            leads: leads as f32,
            held: if later.held { HELD_M } else { 0.0 },
        };
        let size = (dd.Width as u32, dd.Height);
        let done = gpu
            .ensure((size, (frame.width, frame.height), frame.format))
            .and_then(|()| {
                let timer = self.timer.get(
                    &gpu.device,
                    gpu.ticks,
                    &crate::cardtime::MOVES,
                    "move_between",
                );
                gpu.give(
                    queue,
                    copied,
                    frame,
                    (&depth.tex, motion, motion_format),
                    &constants,
                    timer,
                )
            });
        if let Err(why) = done {
            self.give_up(&why);
            return Err("the card's work failed");
        }
        Ok(Frame {
            tex: gpu.ours[5].clone(),
            depth: Some(Depth {
                tex: gpu.ours[3].clone(),
                serial: MOVED | (depth.serial - leads),
                size,
                motion: known.then(|| gpu.ours[4].clone()),
                mv_scale: [1.0; 2],
                ..depth.clone()
            }),
            ..frame.clone()
        })
    }
}

impl Gpu {
    unsafe fn new(device: ID3D12Device, queue: &ID3D12CommandQueue) -> Result<Gpu, String> {
        let e = |what: &'static str| {
            move |e: windows::core::Error| format!("{what} (move_between): {e}")
        };
        let range = D3D12_DESCRIPTOR_RANGE {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: READ as u32,
            BaseShaderRegister: 0,
            RegisterSpace: 0,
            OffsetInDescriptorsFromTableStart: 0,
        };
        let params = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                        NumDescriptorRanges: 1,
                        pDescriptorRanges: &range,
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    Constants: D3D12_ROOT_CONSTANTS {
                        ShaderRegister: 0,
                        RegisterSpace: 0,
                        Num32BitValues: CONSTANTS,
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            },
        ];
        let clamp = D3D12_TEXTURE_ADDRESS_MODE_CLAMP;
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: clamp,
            AddressV: clamp,
            AddressW: clamp,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            ..Default::default()
        };
        let root = render::serialize_root(
            &device,
            &D3D12_ROOT_SIGNATURE_DESC {
                NumParameters: params.len() as u32,
                pParameters: params.as_ptr(),
                NumStaticSamplers: 1,
                pStaticSamplers: &sampler,
                Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
            },
        )?;
        let shader = |entry: PCSTR, target: PCSTR| render::compile(SHADER, entry, target);
        let code = [
            shader(s!("vs"), s!("vs_5_0"))?,
            shader(s!("ps_moves"), s!("ps_5_0"))?,
            shader(s!("ps_lands"), s!("ps_5_0"))?,
            shader(s!("ps_places"), s!("ps_5_0"))?,
            shader(s!("ps_colors"), s!("ps_5_0"))?,
        ];
        let moves = pipeline(&device, &root, &code[0], &code[1], &OURS[..1])?;
        let lands = pipeline(&device, &root, &code[0], &code[2], &OURS[1..2])?;
        let places = pipeline(&device, &root, &code[0], &code[3], &OURS[2..])?;
        let heap = |kind, count: usize, flags| {
            device.CreateDescriptorHeap::<ID3D12DescriptorHeap>(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: count as u32,
                Flags: flags,
                NodeMask: 0,
            })
        };
        let views = heap(
            D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            READ,
            D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
        )
        .map_err(e("CreateDescriptorHeap"))?;
        let targets = heap(
            D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            OURS.len() + 1,
            D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
        )
        .map_err(e("CreateDescriptorHeap"))?;
        let allocator: ID3D12CommandAllocator = device
            .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
            .map_err(e("CreateCommandAllocator"))?;
        let list: ID3D12GraphicsCommandList = device
            .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
            .map_err(e("CreateCommandList"))?;
        list.Close().map_err(e("Close"))?;
        Ok(Gpu {
            root,
            code,
            moves,
            lands,
            places,
            colors: None,
            view_size: device
                .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
                as usize,
            target_size: device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV)
                as usize,
            views,
            targets,
            allocator,
            list,
            ours: Vec::new(),
            made_for: None,
            reads: [const { None }; 3],
            ticks: queue.GetTimestampFrequency().unwrap_or(0),
            device,
        })
    }

    fn target(&self, n: usize) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        // SAFETY: a plain call on a live heap.
        let start = unsafe { self.targets.GetCPUDescriptorHandleForHeapStart() };
        D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: start.ptr + n * self.target_size,
        }
    }

    /// Our textures for these sizes (the card does not use the old ones any more).
    unsafe fn ensure(&mut self, want: MadeFor) -> Result<(), String> {
        if self.made_for == Some(want) {
            return Ok(());
        }
        let (depth, color, format) = want;
        if self.made_for.is_none_or(|m| m.2 != format) || self.colors.is_none() {
            let code = (&self.code[0], &self.code[4]);
            self.colors = Some(pipeline(
                &self.device,
                &self.root,
                code.0,
                code.1,
                &[format],
            )?);
        }
        self.made_for = None;
        self.ours.clear();
        let formats = OURS.into_iter().chain([format]);
        for (n, format) in formats.enumerate() {
            let (width, height) = if n < OURS.len() { depth } else { color };
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Alignment: 0,
                Width: u64::from(width),
                Height: height,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
                Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            };
            let heap = D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_DEFAULT,
                ..Default::default()
            };
            let mut tex: Option<ID3D12Resource> = None;
            self.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, SHOWN, None, &mut tex)
                .map_err(|e| format!("CreateCommittedResource (move_between): {e}"))?;
            let tex = tex.ok_or("CreateCommittedResource gave no texture")?;
            self.device
                .CreateRenderTargetView(&tex, None, self.target(n));
            self.ours.push(tex);
        }
        self.made_for = Some(want);
        log!(
            "move_between: pictures of {}x{} moved by depth of {}x{}",
            color.0,
            color.1,
            depth.0,
            depth.1
        );
        Ok(())
    }

    unsafe fn give(
        &mut self,
        queue: &ID3D12CommandQueue,
        copied: &ID3D12Fence,
        frame: &Frame,
        (depth, motion, motion_format): (&ID3D12Resource, &ID3D12Resource, DXGI_FORMAT),
        constants: &Constants,
        timer: Option<&mut crate::cardtime::Timer>,
    ) -> Result<(), String> {
        let e = |what: &'static str| {
            move |e: windows::core::Error| format!("{what} (move_between): {e}")
        };
        let Some(colors) = &self.colors else {
            return Err("no pipeline".into());
        };
        self.allocator.Reset().map_err(e("Reset"))?;
        let list = &self.list;
        list.Reset(&self.allocator, &self.moves)
            .map_err(e("Reset"))?;
        let reads = [
            (depth, DXGI_FORMAT_R32_FLOAT),
            (motion, motion_format),
            (&frame.tex, frame.format),
            (&self.ours[0], OURS[0]),
            (&self.ours[2], OURS[2]),
            (&self.ours[1], OURS[1]),
        ];
        let start = self.views.GetCPUDescriptorHandleForHeapStart();
        for (n, (tex, format)) in reads.into_iter().enumerate() {
            self.device.CreateShaderResourceView(
                tex,
                Some(&render::srv_desc(format)),
                D3D12_CPU_DESCRIPTOR_HANDLE {
                    ptr: start.ptr + n * self.view_size,
                },
            );
        }
        let mut timed = timer.map(|t| {
            let running = t.start(list);
            (t, running)
        });
        list.SetGraphicsRootSignature(&self.root);
        list.SetDescriptorHeaps(&[Some(self.views.clone())]);
        list.SetGraphicsRootDescriptorTable(0, self.views.GetGPUDescriptorHandleForHeapStart());
        list.SetGraphicsRoot32BitConstants(1, CONSTANTS, std::ptr::from_ref(constants).cast(), 0);
        list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        let passes = [
            (&self.moves, 0..1, constants.used),
            (&self.lands, 1..2, constants.used),
            (&self.places, 2..5, constants.used),
            (colors, 5..6, constants.size),
        ];
        for (pass, into, [width, height]) in passes {
            let first = self.target(into.start);
            let count = into.len() as u32;
            for tex in &self.ours[into.clone()] {
                list.ResourceBarrier(&[transition(tex, SHOWN, DRAWN)]);
            }
            list.SetPipelineState(pass);
            list.RSSetViewports(&[D3D12_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: width,
                Height: height,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]);
            list.RSSetScissorRects(&[RECT {
                left: 0,
                top: 0,
                right: width as i32,
                bottom: height as i32,
            }]);
            // (One after the other in the heap.)
            list.OMSetRenderTargets(count, Some(&first), true, None);
            list.DrawInstanced(3, 1, 0, 0);
            for tex in &self.ours[into] {
                list.ResourceBarrier(&[transition(tex, DRAWN, SHOWN)]);
            }
            if let Some((t, running)) = &mut timed {
                t.mark(list, running);
            }
        }
        let timed = timed.map(|(t, running)| {
            let slot = t.stop(list, running);
            (t, slot)
        });
        list.Close().map_err(e("Close"))?;
        let given: ID3D12CommandList = list.cast().map_err(e("the command list"))?;
        queue
            .Wait(copied, frame.fence_value)
            .map_err(e("ID3D12CommandQueue::Wait"))?;
        // (Kept until the next list, which comes only when the card has finished this one.)
        self.reads = [depth, motion, &frame.tex].map(|t| Some(t.clone()));
        queue.ExecuteCommandLists(&[Some(given)]);
        if let Some((t, slot)) = timed {
            t.sent(slot);
        }
        Ok(())
    }
}

/// The pipeline of a pass over the whole of its targets.
unsafe fn pipeline(
    device: &ID3D12Device,
    root: &ID3D12RootSignature,
    vs: &[u8],
    ps: &[u8],
    formats: &[DXGI_FORMAT],
) -> Result<ID3D12PipelineState, String> {
    let code = |c: &[u8]| D3D12_SHADER_BYTECODE {
        pShaderBytecode: c.as_ptr().cast(),
        BytecodeLength: c.len(),
    };
    let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
        // SAFETY: a copy of the pointer without a reference of its own, never dropped.
        pRootSignature: ManuallyDrop::new(std::mem::transmute_copy(root)),
        VS: code(vs),
        PS: code(ps),
        SampleMask: u32::MAX,
        RasterizerState: D3D12_RASTERIZER_DESC {
            FillMode: D3D12_FILL_MODE_SOLID,
            CullMode: D3D12_CULL_MODE_NONE,
            DepthClipEnable: true.into(),
            ..Default::default()
        },
        PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
        NumRenderTargets: formats.len() as u32,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        ..Default::default()
    };
    for (n, format) in formats.iter().enumerate() {
        desc.BlendState.RenderTarget[n].RenderTargetWriteMask =
            D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
        desc.RTVFormats[n] = *format;
    }
    device
        .CreateGraphicsPipelineState(&desc)
        .map_err(|e| format!("CreateGraphicsPipelineState (move_between): {e}"))
}

#[cfg(test)]
#[path = "ahead_tests.rs"]
mod tests;
