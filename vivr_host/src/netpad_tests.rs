use super::*;
use crate::padmap;

const KEY: &[u8] = b"test-key-0123456789";
const CLOCK: u64 = 1_700_000_000_000_000;
const HOME: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 0, 2));

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn packet(seq: u64, pad: Option<Pad>, key: &[u8]) -> Vec<u8> {
    let mut p = MAGIC.to_vec();
    p.extend([VERSION, u8::from(pad.is_some()), 0, 0]);
    p.extend(seq.to_le_bytes());
    let pad = pad.unwrap_or_default();
    p.extend(pad.buttons.to_le_bytes());
    p.extend([pad.lt, pad.rt]);
    for v in [pad.lx, pad.ly, pad.rx, pad.ry] {
        p.extend(v.to_le_bytes());
    }
    let tag = hmac_sha256(key, &p);
    p.extend(tag);
    p
}

fn some_pad() -> Pad {
    Pad {
        buttons: padmap::A | padmap::DPAD_LEFT | padmap::START,
        lt: 7,
        rt: 255,
        lx: -32768,
        ly: 32767,
        rx: 1,
        ry: -2,
        ..Pad::default()
    }
}

#[test]
fn the_hash_is_sha256_and_the_tag_is_hmac() {
    // FIPS 180-4's examples, and RFC 4231's cases 1, 2 and 6 (a key longer than a block).
    assert_eq!(
        hex(&sha256(&[b""])),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        hex(&sha256(&[b"a", b"bc"])),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        hex(&sha256(&[
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
        ])),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    assert_eq!(
        hex(&hmac_sha256(&[0x0b; 20], b"Hi There")),
        "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
    );
    assert_eq!(
        hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
    assert_eq!(
        hex(&hmac_sha256(
            &[0xaa; 131],
            b"Test Using Larger Than Block-Size Key - Hash Key First"
        )),
        "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
    );
}

/// The same bytes as in `tools/headset_pad/test_headset_pad.py`.
const VECTOR: &str = "47564e500101000000401e18240a0600\
                      141007ff0080ff7f0100feff\
                      4ca962d5b0210983f3ccd89e0f1da967e95de00ed5ef1d38912db7037ca0a1b9";

#[test]
fn a_packet_is_the_one_the_sender_makes() {
    let p = packet(CLOCK, Some(some_pad()), KEY);
    assert_eq!(p.len(), PACKET);
    assert_eq!(hex(&p), VECTOR);
    assert_eq!(parse(&p, KEY), Ok((CLOCK, Some(some_pad()))));
    let none = packet(CLOCK, None, KEY);
    assert_eq!(parse(&none, KEY), Ok((CLOCK, None)));
}

#[test]
fn what_is_not_ours_is_refused() {
    let good = packet(CLOCK, Some(some_pad()), KEY);
    // Every length but the right one, and any byte changed.
    for n in 0..PACKET {
        assert_eq!(parse(&good[..n], KEY), Err(Refused::Shape));
    }
    let mut long = good.clone();
    long.push(0);
    assert_eq!(parse(&long, KEY), Err(Refused::Shape));
    for i in 0..PACKET {
        let mut p = good.clone();
        p[i] ^= 1;
        let why = if i < 5 { Refused::Shape } else { Refused::Key };
        assert_eq!(parse(&p, KEY), Err(why), "byte {i}");
    }
    // Another key; none; one too short, even when both sides have it.
    assert_eq!(parse(&good, b"another-key-0123456"), Err(Refused::Key));
    assert_eq!(parse(&packet(CLOCK, None, b""), b""), Err(Refused::Key));
    assert_eq!(
        parse(&packet(CLOCK, None, b"short"), b"short"),
        Err(Refused::Key)
    );
    // A good tag over fields that say something this version does not know.
    for (at, v) in [(5, 2), (6, 1), (7, 1)] {
        let mut p = good[..BODY].to_vec();
        p[at] = v;
        let tag = hmac_sha256(KEY, &p);
        p.extend(tag);
        assert_eq!(parse(&p, KEY), Err(Refused::Shape));
    }
    // The buttons a pad does not have never get through.
    let all = Pad {
        buttons: 0xFFFF,
        ..Pad::default()
    };
    let got = parse(&packet(CLOCK, Some(all), KEY), KEY).unwrap().1;
    assert_eq!(got.unwrap().buttons, BUTTONS);
}

#[test]
fn only_newer_packets_from_one_near_sender_count() {
    let mut g = Gate::default();
    let t = Instant::now();
    let at = |seq| packet(seq, Some(some_pad()), KEY);
    let ip = |a, b, c, d| IpAddr::V4(Ipv4Addr::new(a, b, c, d));
    assert_eq!(
        g.take(&at(CLOCK), ip(8, 8, 8, 8), KEY, t, CLOCK),
        Err(Refused::Address)
    );
    assert!(g.take(&at(CLOCK), HOME, KEY, t, CLOCK).is_ok());
    // The same one again, and an older one.
    for seq in [CLOCK, CLOCK - 1] {
        assert_eq!(g.take(&at(seq), HOME, KEY, t, CLOCK), Err(Refused::Old));
    }
    // One with another key does not move the counter.
    let bad = packet(CLOCK + 9, None, b"another-key-0123456");
    assert_eq!(g.take(&bad, HOME, KEY, t, CLOCK), Err(Refused::Key));
    assert!(g.take(&at(CLOCK + 1), HOME, KEY, t, CLOCK).is_ok());
    // A sender started again: its clock went on, so its counter did.
    assert!(g.take(&at(CLOCK + 2_000_000), HOME, KEY, t, CLOCK).is_ok());
    // Another device: only when the first has been quiet.
    let other = ip(10, 0, 0, 7);
    let p = at(CLOCK + 3_000_000);
    assert_eq!(g.take(&p, other, KEY, t, CLOCK), Err(Refused::Other));
    assert!(g.take(&p, other, KEY, t + ONE_SENDER, CLOCK).is_ok());
    // A recorded packet after the game was started again, and a clock far ahead.
    for seq in [CLOCK - CLOCK_US - 1, CLOCK + CLOCK_US + 1, u64::MAX, 0] {
        assert_eq!(
            Gate::default().take(&at(seq), HOME, KEY, t, CLOCK),
            Err(Refused::Clock)
        );
    }
}

#[test]
fn only_private_addresses() {
    for (ip, want) in [
        ("10.1.2.3", true),
        ("172.16.0.1", true),
        ("172.32.0.1", false),
        ("192.168.4.5", true),
        ("169.254.1.1", true),
        ("127.0.0.1", true),
        ("100.64.0.1", false),
        ("1.1.1.1", false),
        ("::1", false),
    ] {
        assert_eq!(private(ip.parse().unwrap()), want, "{ip}");
    }
}

#[test]
fn an_old_state_lets_everything_go() {
    let l = Latest::new();
    assert_eq!(l.read(|| 5), None);
    l.put(Some(some_pad()), 1000);
    assert_eq!(l.read(|| 1000), Some(some_pad()));
    assert_eq!(l.read(|| 1000 + STALE_MS), Some(some_pad()));
    assert_eq!(l.read(|| 1001 + STALE_MS), Some(Pad::default()));
    assert_eq!(l.read(|| 1000 + GONE_MS), Some(Pad::default()));
    assert_eq!(l.read(|| 1001 + GONE_MS), None);
    // Written just after the clock was read; and the clock going round.
    assert_eq!(l.read(|| 999), Some(some_pad()));
    l.put(Some(some_pad()), u32::MAX);
    assert_eq!(l.read(|| 10), Some(some_pad()));
    // The sender's own word that the pad has gone.
    l.put(None, 20);
    assert_eq!(l.read(|| 20), None);
}

/// Runs the receiver on a port of its own over loopback while `send` runs, and gives what the hook
/// would have read, each state once, in order.
fn over_loopback(send: impl FnOnce(u16) + Send) -> Vec<Option<Pad>> {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = socket.local_addr().unwrap().port();
    let latest = Latest::new();
    let done = AtomicBool::new(false);
    let mut seen = vec![None];
    std::thread::scope(|s| {
        s.spawn(|| {
            receive(&socket, KEY, &mut Gate::default(), &latest, || {
                !done.load(Ordering::SeqCst)
            })
        });
        let sender = s.spawn(move || send(port));
        while !sender.is_finished() {
            let now = latest.read(clock_ms);
            if seen.last() != Some(&now) {
                seen.push(now);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(50));
        let now = latest.read(clock_ms);
        if seen.last() != Some(&now) {
            seen.push(now);
        }
        done.store(true, Ordering::SeqCst);
        sender.join().unwrap();
    });
    seen
}

fn unix_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_micros() as u64
}

#[test]
fn a_pad_over_loopback() {
    let seen = over_loopback(|port| {
        let s = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let to = (Ipv4Addr::LOCALHOST, port);
        // Rubbish, one too long, a wrong key: no answer, no state.
        s.send_to(b"hello", to).unwrap();
        s.send_to(&[0; 1400], to).unwrap();
        let wrong = packet(unix_us(), Some(some_pad()), b"another-key-0123456");
        s.send_to(&wrong, to).unwrap();
        s.set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        assert!(s.recv_from(&mut [0; 64]).is_err(), "nothing is sent back");
        // A button held, and then the connection is lost.
        let p = packet(unix_us(), Some(some_pad()), KEY);
        s.send_to(&p, to).unwrap();
        std::thread::sleep(Duration::from_millis(u64::from(STALE_MS) + 200));
        // The same packet again does not press it again; a new one does.
        s.send_to(&p, to).unwrap();
        std::thread::sleep(Duration::from_millis(150));
        s.send_to(&packet(unix_us(), Some(some_pad()), KEY), to)
            .unwrap();
        std::thread::sleep(Duration::from_millis(150));
        s.send_to(&packet(unix_us(), None, KEY), to).unwrap();
    });
    assert_eq!(
        seen,
        [
            None,
            Some(some_pad()),
            Some(Pad::default()),
            Some(some_pad()),
            None
        ]
    );
}

/// The headset's own program, in its fake mode, against this receiver:
/// `VIVR_PYTHON=<python> cargo test --release -- --ignored --nocapture the_headsets_program`
#[test]
#[ignore = "needs Python 3 (VIVR_PYTHON)"]
fn the_headsets_program_over_loopback() {
    let python = std::env::var("VIVR_PYTHON").unwrap_or_else(|_| "python".into());
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../tools/headset_pad/headset_pad.py"
    );
    let seen = over_loopback(|port| {
        let out = std::process::Command::new(python)
            .args(["-I", script, "--fake", "--pc", "127.0.0.1", "--port"])
            .arg(port.to_string())
            .env("VIVR_PAD_KEY", std::str::from_utf8(KEY).unwrap())
            .output()
            .unwrap();
        println!("{}", String::from_utf8_lossy(&out.stdout));
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    });
    let pads: Vec<Pad> = seen.iter().flatten().copied().collect();
    println!("{} different states read", pads.len());
    // Each control by itself, in the order the program says it plays them.
    let one = |f: fn(&mut Pad)| {
        let mut p = Pad::default();
        f(&mut p);
        p
    };
    let mut want: Vec<Pad> = [
        padmap::A,
        padmap::B,
        padmap::X,
        padmap::Y,
        padmap::LEFT_SHOULDER,
        padmap::RIGHT_SHOULDER,
        padmap::BACK,
        padmap::START,
        padmap::LEFT_THUMB,
        padmap::RIGHT_THUMB,
        padmap::DPAD_UP,
        padmap::DPAD_DOWN,
        padmap::DPAD_LEFT,
        padmap::DPAD_RIGHT,
    ]
    .map(|buttons| Pad {
        buttons,
        ..Pad::default()
    })
    .to_vec();
    want.extend([
        one(|p| p.lt = 255),
        one(|p| p.rt = 255),
        one(|p| p.ly = 32767),
        one(|p| p.ly = -32767),
        one(|p| p.lx = -32767),
        one(|p| p.lx = 32767),
        one(|p| p.ry = 32767),
        one(|p| p.ry = -32767),
        one(|p| p.rx = -32767),
        one(|p| p.rx = 32767),
    ]);
    let pressed: Vec<Pad> = pads.into_iter().filter(|p| *p != Pad::default()).collect();
    assert_eq!(pressed, want);
    assert_eq!(seen.last(), Some(&None), "it says goodbye");
}
