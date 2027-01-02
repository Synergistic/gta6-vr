//! A pad over the home network (`net_pad`, off by default): the pad is paired to the headset, a
//! small program there (`tools/headset_pad/`) sends its state, and slot 0 reads it as if it were
//! plugged into this PC (pad.rs).
//!
//! One UDP packet, 60 bytes, little endian:
//!
//! | At | Size | What                                                                       |
//! |----|------|----------------------------------------------------------------------------|
//! | 0  | 4    | `GVNP`                                                                     |
//! | 4  | 1    | version, 1                                                                 |
//! | 5  | 1    | 1: there is a pad; 0: the sender has none                                  |
//! | 6  | 2    | 0                                                                          |
//! | 8  | 8    | counter: the sender's clock, microseconds since 1970, always going up      |
//! | 16 | 2    | buttons, as `XINPUT_GAMEPAD`                                               |
//! | 18 | 2    | left and right trigger, 0 to 255                                           |
//! | 20 | 8    | left x, left y, right x, right y, i16, up and right positive               |
//! | 28 | 32   | HMAC-SHA256 of bytes 0 to 27 with the key both sides have                  |
//!
//! HMAC-SHA256 because the sender is plain Python, whose standard library has it (it has no
//! SipHash with a key of one's own), and it is short enough to write and test here.
//!
//! It is an input port on a PC, so: no key, no port; only private addresses; everything is checked
//! before anything is used; an old or repeated packet is refused (the counter); nothing but a pad's
//! state can be said. The state is not secret: it is not encrypted.
//!
//! The game's rumble goes back (`net_pad_rumble`), 56 bytes, only to the address and port the last
//! good packet came from, and only while they keep coming; no one else is ever answered:
//!
//! | At | Size | What                                                                       |
//! |----|------|----------------------------------------------------------------------------|
//! | 0  | 4    | `GVNR` (another word than the pad's, so neither can be taken for the other) |
//! | 4  | 1    | version, 1                                                                 |
//! | 5  | 3    | 0                                                                          |
//! | 8  | 8    | the counter of the pad packet last taken                                   |
//! | 16 | 4    | how many of these were sent before                                         |
//! | 20 | 4    | left (low) and right (high) motor, u16                                     |
//! | 24 | 32   | HMAC-SHA256 of bytes 0 to 23 with the same key                             |
//!
//! The sender takes one only with a counter of its own from this run, and only if the two numbers
//! together are above the last ones: no recorded packet is good again, whatever the clocks say. A
//! sender from before there was rumble never reads its socket, so these are lost on it, and a
//! sender that knows them gets none from an older DLL: each goes on with the other as before.
//!
//! The hooks read and write atomics and never wait for the receiving thread.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::padmap::Pad;
use crate::{config, log, DISABLED};

const MAGIC: &[u8; 4] = b"GVNP";
const VERSION: u8 = 1;
const RUMBLE_MAGIC: &[u8; 4] = b"GVNR";
const BODY: usize = 28;
const PACKET: usize = BODY + 32;
/// The buttons an XInput pad has (not the Guide button, nor the two bits nobody uses).
const BUTTONS: u16 = 0xF3FF;

/// A state older than this is a pad at rest: a lost connection holds no button.
const STALE_MS: u32 = 300;
/// And one older than this is no pad. In between it stays plugged in, at rest, so a short gap in
/// the Wi-Fi does not look to the game like a pad pulled out.
const GONE_MS: u32 = 3000;
/// How far the sender's clock may be from this PC's. It bounds what a recorded packet is good for
/// after the game is started again (the last counter is not kept).
const CLOCK_US: u64 = 5 * 60 * 1_000_000;
/// While one address sends good packets, another has to wait this long after its last one.
const ONE_SENDER: Duration = Duration::from_secs(1);
/// Rumble goes to a sender heard from this lately. It stops the pad itself after 0.5 s without.
const ACTIVE: Duration = Duration::from_millis(500);
/// Rumble packets are at least this far apart, and are repeated this often while a motor is on.
const RUMBLE_CLOSEST: Duration = Duration::from_millis(15);
const RUMBLE_AGAIN: Duration = Duration::from_millis(100);
/// Lines in the log about the same thing are at least this far apart.
const SAY_EVERY: Duration = Duration::from_secs(10);
/// A key shorter than this could be guessed from a recorded packet.
pub(crate) const KEY_LEAST: usize = 16;

// --- SHA-256 (FIPS 180-4) and HMAC (RFC 2104) ------------------------------------------------------------

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

struct Sha256 {
    h: [u32; 8],
    block: [u8; 64],
    filled: usize,
    len: u64,
}

impl Sha256 {
    fn new() -> Self {
        Sha256 {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            block: [0; 64],
            filled: 0,
            len: 0,
        }
    }

    fn compress(&mut self) {
        let mut w = [0u32; 64];
        for (w, b) in w.iter_mut().zip(self.block.chunks_exact(4)) {
            *w = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let (a, b) = (w[i - 15], w[i - 2]);
            let s0 = a.rotate_right(7) ^ a.rotate_right(18) ^ (a >> 3);
            let s1 = b.rotate_right(17) ^ b.rotate_right(19) ^ (b >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add((e & f) ^ (!e & g))
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let t2 = s0.wrapping_add((a & b) ^ (a & c) ^ (b & c));
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2));
        }
        for (s, v) in self.h.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(v);
        }
    }

    fn add(&mut self, data: &[u8]) {
        for &b in data {
            self.block[self.filled] = b;
            self.filled += 1;
            if self.filled == 64 {
                self.compress();
                self.filled = 0;
            }
        }
        self.len = self.len.wrapping_add(data.len() as u64);
    }

    fn end(mut self) -> [u8; 32] {
        let bits = self.len.wrapping_mul(8);
        self.add(&[0x80]);
        while self.filled != 56 {
            self.add(&[0]);
        }
        self.add(&bits.to_be_bytes());
        let mut out = [0; 32];
        for (o, h) in out.chunks_exact_mut(4).zip(self.h) {
            o.copy_from_slice(&h.to_be_bytes());
        }
        out
    }
}

fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    let mut s = Sha256::new();
    for p in parts {
        s.add(p);
    }
    s.end()
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&sha256(&[key]));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let inner = sha256(&[&k.map(|b| b ^ 0x36), data]);
    sha256(&[&k.map(|b| b ^ 0x5c), &inner])
}

/// Equal, in a time that does not say where the first difference is.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len()
        && std::hint::black_box(a.iter().zip(b).fold(0, |d, (x, y)| d | (x ^ y))) == 0
}

// --- The packet ------------------------------------------------------------------------------------------

/// Why a packet was not used.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Refused {
    /// Not from a private address.
    Address,
    /// Not one of ours (length, magic, version, a field out of place).
    Shape,
    /// The tag is not the one our key makes.
    Key,
    /// The sender's clock is too far from this PC's.
    Clock,
    /// Its counter is not above the last one.
    Old,
    /// Another address is sending.
    Other,
}

impl Refused {
    const COUNT: usize = 6;

    fn text(self) -> &'static str {
        match self {
            Refused::Address => "not from a private network address",
            Refused::Shape => "not a pad packet of this version",
            Refused::Key => "made with another key (net_pad_key here and the key on the headset must be the same)",
            Refused::Clock => "the headset's clock and this PC's are more than 5 minutes apart: set both to the right time",
            Refused::Old => "an old or repeated packet",
            Refused::Other => "another device is already sending a pad",
        }
    }
}

/// The counter and the state (`None`: the sender has no pad) of a packet made with `key`.
fn parse(p: &[u8], key: &[u8]) -> Result<(u64, Option<Pad>), Refused> {
    if p.len() != PACKET || &p[..4] != MAGIC || p[4] != VERSION {
        return Err(Refused::Shape);
    }
    if key.len() < KEY_LEAST || !same(&hmac_sha256(key, &p[..BODY]), &p[BODY..]) {
        return Err(Refused::Key);
    }
    if p[5] > 1 || p[6] != 0 || p[7] != 0 {
        return Err(Refused::Shape);
    }
    let mut seq = [0; 8];
    seq.copy_from_slice(&p[8..16]);
    let stick = |at: usize| i16::from_le_bytes([p[at], p[at + 1]]);
    let pad = Pad {
        buttons: u16::from_le_bytes([p[16], p[17]]) & BUTTONS,
        lt: p[18],
        rt: p[19],
        lx: stick(20),
        ly: stick(22),
        rx: stick(24),
        ry: stick(26),
        ..Pad::default()
    };
    Ok((u64::from_le_bytes(seq), (p[5] == 1).then_some(pad)))
}

/// Private (RFC 1918), link-local and this PC itself.
fn private(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(v) if v.is_private() || v.is_link_local() || v.is_loopback())
}

/// Decides which packets count. One for the whole run: turning the setting off and on does not
/// make old packets good again.
#[derive(Default)]
struct Gate {
    last: u64,
    from: Option<(IpAddr, Instant)>,
}

impl Gate {
    fn take(
        &mut self,
        p: &[u8],
        from: IpAddr,
        key: &[u8],
        now: Instant,
        clock_us: u64,
    ) -> Result<Option<Pad>, Refused> {
        if !private(from) {
            return Err(Refused::Address);
        }
        let (seq, pad) = parse(p, key)?;
        if seq.abs_diff(clock_us) > CLOCK_US {
            return Err(Refused::Clock);
        }
        if seq <= self.last {
            return Err(Refused::Old);
        }
        if self
            .from
            .is_some_and(|(ip, at)| ip != from && now.saturating_duration_since(at) < ONE_SENDER)
        {
            return Err(Refused::Other);
        }
        self.last = seq;
        self.from = Some((from, now));
        Ok(pad)
    }
}

// --- The newest state, for the hook ----------------------------------------------------------------------

/// Two atomics: buttons, triggers and the time in one, the sticks in the other. A read between the
/// two writes gets the buttons of one packet and the sticks of the next: harmless.
struct Latest {
    /// Buttons (bits 48 up), LT (40), RT (32), milliseconds of [`clock_ms`]; 0: no pad.
    keys: AtomicU64,
    /// Left x (bits 48 up), left y, right x, right y.
    sticks: AtomicU64,
}

impl Latest {
    const fn new() -> Self {
        Latest {
            keys: AtomicU64::new(0),
            sticks: AtomicU64::new(0),
        }
    }

    fn put(&self, pad: Option<Pad>, now_ms: u32) {
        let Some(p) = pad else {
            self.keys.store(0, Ordering::Release);
            return;
        };
        let half = |v: i16, at: u32| u64::from(v as u16) << at;
        self.sticks.store(
            half(p.lx, 48) | half(p.ly, 32) | half(p.rx, 16) | half(p.ry, 0),
            Ordering::Release,
        );
        self.keys.store(
            u64::from(p.buttons) << 48
                | u64::from(p.lt) << 40
                | u64::from(p.rt) << 32
                | u64::from(now_ms.max(1)),
            Ordering::Release,
        );
    }

    /// `None`: no pad. A state that is old is a pad at rest first, then none.
    fn read(&self, now_ms: impl FnOnce() -> u32) -> Option<Pad> {
        let k = self.keys.load(Ordering::Acquire);
        if k == 0 {
            return None;
        }
        let s = self.sticks.load(Ordering::Acquire);
        // (As a signed step: a packet that came after `now_ms` was read is not an old one.)
        let age = (now_ms().wrapping_sub(k as u32) as i32).max(0) as u32;
        if age > GONE_MS {
            return None;
        }
        if age > STALE_MS {
            return Some(Pad::default());
        }
        Some(Pad {
            buttons: (k >> 48) as u16,
            lt: (k >> 40) as u8,
            rt: (k >> 32) as u8,
            lx: (s >> 48) as i16,
            ly: (s >> 32) as i16,
            rx: (s >> 16) as i16,
            ry: s as i16,
            ..Pad::default()
        })
    }
}

static LATEST: Latest = Latest::new();

fn clock_ms() -> u32 {
    static BORN: OnceLock<Instant> = OnceLock::new();
    BORN.get_or_init(Instant::now).elapsed().as_millis() as u32
}

/// The network's pad now, for the hook. `None`: there is none (or `net_pad` is off).
pub(crate) fn latest() -> Option<Pad> {
    LATEST.read(clock_ms)
}

/// For pad.rs's test: a state that came `age_ms` ago.
#[cfg(test)]
pub(crate) fn put_for_test(pad: Option<Pad>, age_ms: u32) {
    LATEST.put(pad, clock_ms().wrapping_sub(age_ms));
}

// --- The rumble ------------------------------------------------------------------------------------------

fn rumble_packet(key: &[u8], answers: u64, n: u32, motors: [u16; 2]) -> [u8; 56] {
    let mut p = [0; 56];
    p[..4].copy_from_slice(RUMBLE_MAGIC);
    p[4] = VERSION;
    p[8..16].copy_from_slice(&answers.to_le_bytes());
    p[16..20].copy_from_slice(&n.to_le_bytes());
    p[20..22].copy_from_slice(&motors[0].to_le_bytes());
    p[22..24].copy_from_slice(&motors[1].to_le_bytes());
    let tag = hmac_sha256(key, &p[..24]);
    p[24..].copy_from_slice(&tag);
    p
}

/// What the game asks of the motors now, as the settings have it (left, right).
fn rumble_wanted() -> [u16; 2] {
    let c = config::get();
    let (low, high) = crate::pad::rumble();
    [low, high].map(|v| (v * c.net_pad_rumble * 65535.0).round() as u16)
}

/// Silences an order that does not change at all: the emulator passes on only what the game says,
/// and the game does not always take its last one back (rumble.rs, whose other limits are for the
/// hands: a pad may rumble with the engine as long as it runs).
#[derive(Default)]
struct Still {
    level: [u16; 2],
    since: Option<Instant>,
}

impl Still {
    const SAME_FOR: Duration = Duration::from_millis(1500);
    /// Of 65535. A change smaller than this is none.
    const LITTLE: u16 = 1300;

    fn step(&mut self, asked: [u16; 2], now: Instant) -> [u16; 2] {
        let since = *self.since.get_or_insert(now);
        let other =
            asked == [0; 2] || (0..2).any(|i| asked[i].abs_diff(self.level[i]) > Self::LITTLE);
        if other {
            self.level = asked;
            self.since = Some(now);
            return asked;
        }
        if now.saturating_duration_since(since) >= Self::SAME_FOR {
            return [0; 2];
        }
        asked
    }
}

/// When to send the motors: a change soon, a motor that is on again and again (the pad stops
/// without), one that stopped three times in all, in case one is lost.
#[derive(Default)]
struct Shake {
    sent: [u16; 2],
    at: Option<Instant>,
    again: u32,
    n: u32,
}

impl Shake {
    fn step(&mut self, motors: [u16; 2], now: Instant) -> bool {
        let since = self
            .at
            .map_or(Duration::MAX, |t| now.saturating_duration_since(t));
        let on = motors != [0; 2];
        if motors != self.sent {
            if since < RUMBLE_CLOSEST {
                return false;
            }
            self.again = 2;
        } else if since < RUMBLE_AGAIN || (!on && self.again == 0) {
            return false;
        } else if !on {
            self.again -= 1;
        }
        self.sent = motors;
        self.at = Some(now);
        true
    }
}

// --- The receiving thread --------------------------------------------------------------------------------

/// What the settings ask for now: the port and the key; `None`: nothing.
fn wanted() -> Option<(u16, String)> {
    let c = config::get();
    if !c.enabled || !c.net_pad || DISABLED.load(Ordering::Relaxed) {
        return None;
    }
    Some((c.net_pad_port, config::net_pad_key()))
}

/// Called whenever the settings were read: starts the thread the first time `net_pad` is on (it
/// follows the settings by itself from then on). Never on: no thread, no socket.
pub(crate) fn settings_read() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if wanted().is_none() || STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let made = std::thread::Builder::new()
        .name("vivr_host net pad".into())
        .spawn(|| {
            // A fault here ends the network's pad, not the rest of the host.
            if std::panic::catch_unwind(run).is_err() {
                log!("net pad: PANIC: the network's pad is off for this run");
            }
            LATEST.put(None, 0);
        });
    if let Err(e) = made {
        log!("net pad: the thread could not be started: {e}");
    }
}

fn run() {
    let mut gate = Gate::default();
    let mut said = String::new();
    let mut say = |text: String| {
        if text != said {
            log!("net pad: {text}");
            said = text;
        }
    };
    loop {
        if DISABLED.load(Ordering::Relaxed) {
            return;
        }
        let Some((port, key)) = wanted() else {
            say("off".into());
            std::thread::sleep(Duration::from_millis(500));
            continue;
        };
        if key.len() < KEY_LEAST {
            say(format!(
                "net_pad is on but net_pad_key is {}: not listening (it needs at least {KEY_LEAST} characters, the same on the headset)",
                if key.is_empty() { "empty" } else { "too short" }
            ));
            std::thread::sleep(Duration::from_millis(500));
            continue;
        }
        let socket = match UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)) {
            Ok(s) => s,
            Err(e) => {
                say(format!(
                    "UDP port {port} could not be opened ({e}): trying again"
                ));
                std::thread::sleep(Duration::from_secs(5));
                continue;
            }
        };
        say(format!(
            "listening on UDP port {port} for the headset's pad (if nothing comes, look at the Windows firewall)"
        ));
        receive(
            &socket,
            key.as_bytes(),
            &mut gate,
            &LATEST,
            rumble_wanted,
            || wanted().is_some_and(|(p, k)| p == port && k == key),
        );
        LATEST.put(None, 0);
        say("stopped listening (the settings changed)".into());
    }
}

/// What the log last said of the pad, and of the packets refused.
struct Told {
    state: Option<&'static str>,
    state_at: Option<Instant>,
    refused: [u32; Refused::COUNT],
    refused_at: [Option<Instant>; Refused::COUNT],
}

impl Told {
    const NEW: Told = Told {
        state: None,
        state_at: None,
        refused: [0; Refused::COUNT],
        refused_at: [None; Refused::COUNT],
    };

    fn state(&mut self, state: &'static str, now: Instant) {
        if self.state != Some(state) && due(self.state_at, now) {
            self.state = Some(state);
            self.state_at = Some(now);
            log!("net pad: {state}");
        }
    }

    fn refused(&mut self, why: Refused, now: Instant) {
        let i = why as usize;
        self.refused[i] = self.refused[i].saturating_add(1);
        if due(self.refused_at[i], now) {
            log!(
                "net pad: {} packet(s) refused: {}",
                self.refused[i],
                why.text()
            );
            self.refused[i] = 0;
            self.refused_at[i] = Some(now);
        }
    }
}

fn due(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|t| now.saturating_duration_since(t) >= SAY_EVERY)
}

/// Takes packets into `latest`, and sends `rumble` to whom they come from, while `go_on` says so
/// (asked four times a second).
fn receive(
    socket: &UdpSocket,
    key: &[u8],
    gate: &mut Gate,
    latest: &Latest,
    rumble: impl Fn() -> [u16; 2],
    mut go_on: impl FnMut() -> bool,
) {
    const ASK: Duration = Duration::from_millis(250);
    // How soon a rumble is seen while a pad is there: its packets are fewer when it rests.
    const LOOK: Duration = Duration::from_millis(10);
    if let Err(e) = socket.set_read_timeout(Some(ASK)) {
        log!("net pad: the socket cannot be used: {e}");
        std::thread::sleep(Duration::from_secs(5));
        return;
    }
    let mut told = Told::NEW;
    let mut asked = Instant::now();
    let mut good: Option<(Instant, bool)> = None;
    let mut to: Option<SocketAddr> = None;
    let mut timeout = ASK;
    let (mut still, mut shake) = (Still::default(), Shake::default());
    let (mut rumbled, mut rumble_failed) = (false, false);
    let mut send = |shake: &mut Shake, to: SocketAddr, answers: u64, motors: [u16; 2]| {
        shake.n = shake.n.wrapping_add(1);
        match socket.send_to(&rumble_packet(key, answers, shake.n, motors), to) {
            Ok(_) if !rumbled && motors != [0; 2] => {
                rumbled = true;
                log!("net pad: the game's rumble goes to the headset's pad");
            }
            Err(e) if !rumble_failed => {
                rumble_failed = true;
                log!("net pad: the rumble could not be sent (said once): {e}");
            }
            _ => {}
        }
    };
    // A longer packet than ours does not fit, which Windows says as an error.
    let mut buf = [0u8; PACKET + 1];
    loop {
        let got = socket.recv_from(&mut buf);
        let now = Instant::now();
        match got {
            Ok((n, from)) => {
                let clock = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_micros() as u64);
                match gate.take(&buf[..n], SocketAddr::ip(&from), key, now, clock) {
                    Ok(pad) => {
                        latest.put(pad, clock_ms());
                        good = Some((now, pad.is_some()));
                        to = Some(from);
                    }
                    Err(why) => told.refused(why, now),
                }
            }
            Err(e) => match (e.kind(), e.raw_os_error()) {
                (std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut, _) => {}
                // The sender has just ended, and a rumble found its port closed.
                (std::io::ErrorKind::ConnectionReset, _) => {}
                // WSAEMSGSIZE
                (_, Some(10040)) => told.refused(Refused::Shape, now),
                // Anything else: not in a tight loop.
                _ => std::thread::sleep(Duration::from_millis(50)),
            },
        }
        match good {
            Some((at, _)) if now.saturating_duration_since(at) >= ONE_SENDER => told.state(
                "the headset's pad is lost (nothing comes any more): all let go",
                now,
            ),
            Some((_, true)) => told.state("the headset's pad is connected: it plays as pad 1", now),
            Some((_, false)) => told.state("the headset is there but has no pad now", now),
            None => {}
        }
        if now.saturating_duration_since(asked) >= ASK {
            asked = now;
            if !go_on() {
                break;
            }
        }
        let active = to.filter(|_| {
            good.is_some_and(|(at, pad)| pad && now.saturating_duration_since(at) < ACTIVE)
        });
        if let Some(to) = active {
            let asked = rumble();
            let motors = if config::get().vibration_limit {
                still.step(asked, now)
            } else {
                asked
            };
            if shake.step(motors, now) {
                send(&mut shake, to, gate.last, motors);
            }
        }
        let want = if active.is_some() { LOOK } else { ASK };
        if want != timeout && socket.set_read_timeout(Some(want)).is_ok() {
            timeout = want;
        }
    }
    // Switched off: the pad must not have to wait for the silence.
    if let Some(to) = to.filter(|_| shake.sent != [0; 2]) {
        send(&mut shake, to, gate.last, [0; 2]);
    }
}

#[cfg(test)]
#[path = "netpad_tests.rs"]
mod tests;
