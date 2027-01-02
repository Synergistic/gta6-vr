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

#[test]
fn a_rumble_packet_is_the_one_the_sender_expects() {
    // The same bytes as RUMBLE_VECTOR in tools/headset_pad/test_headset_pad.py.
    let p = rumble_packet(KEY, CLOCK, 7, [0x8000, 0xFFFF]);
    assert_eq!(
        hex(&p),
        "47564e520100000000401e18240a0600070000000080ffff\
         a1ec05c7d85f74cbf1d474cd23e470330d0b2d2d5a537e4f3d54fbaf639fe5e5"
    );
    // Sent back to this side it is nothing.
    assert_eq!(parse(&p, KEY), Err(Refused::Shape));
}

#[test]
fn a_motor_is_repeated_and_its_end_too() {
    let (mut s, t) = (Shake::default(), Instant::now());
    let at = |ms| t + Duration::from_millis(ms);
    // Nothing to say while nothing was ever asked.
    assert!(!s.step([0, 0], at(0)));
    assert!(s.step([9, 9], at(10)));
    // A change waits for its turn, and a motor that is on is said again.
    assert!(!s.step([8, 9], at(20)));
    assert!(s.step([8, 9], at(25)));
    assert!(!s.step([8, 9], at(124)));
    assert!(s.step([8, 9], at(125)));
    // The end: three times, then silence.
    let said = (0..100)
        .filter(|i| s.step([0, 0], at(140 + i * 10)))
        .count();
    assert_eq!(said, 3);
}

#[test]
fn an_order_never_taken_back_ends() {
    let (mut s, t) = (Still::default(), Instant::now());
    let at = |ms| t + Duration::from_millis(ms);
    assert_eq!(s.step([30000, 0], at(0)), [30000, 0]);
    assert_eq!(s.step([30100, 0], at(1400)), [30100, 0]);
    assert_eq!(s.step([30000, 0], at(1500)), [0, 0]);
    assert_eq!(s.step([30000, 0], at(9000)), [0, 0]);
    assert_eq!(s.step([40000, 0], at(9100)), [40000, 0]);
    // An engine, never quite the same, goes on.
    for i in 0..100 {
        let v = [20000 + (i % 2) * 3000, 0];
        assert_eq!(s.step(v, at(9200 + u64::from(i) * 100)), v);
    }
}

#[test]
fn rumble_goes_only_to_the_accepted_sender() {
    // The second motor says how the game's order changes while the test runs.
    static HIGH: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(1000);
    let rumble = || [65535, HIGH.load(Ordering::SeqCst)];
    over_loopback(rumble, |port| {
        let to = (Ipv4Addr::LOCALHOST, port);
        let open = || {
            let s = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            s.set_read_timeout(Some(Duration::from_millis(150)))
                .unwrap();
            s
        };
        let (good, bad) = (open(), open());
        let mut buf = [0; 100];
        bad.send_to(&packet(unix_us(), None, b"another-key-0123456"), to)
            .unwrap();
        // One pad packet, from the good one: rumble for a while after it, and then none.
        let seq = unix_us();
        good.send_to(&packet(seq, Some(some_pad()), KEY), to)
            .unwrap();
        let mut got = Vec::new();
        let begin = Instant::now();
        let mut changed = None;
        while let Ok((n, _)) = good.recv_from(&mut buf) {
            got.push(buf[..n].to_vec());
            if got.len() == 2 {
                HIGH.store(50_000, Ordering::SeqCst);
                changed = Some(Instant::now());
            } else if let (3, Some(at)) = (got.len(), changed) {
                println!("a change came after {} ms", at.elapsed().as_millis());
                assert!(at.elapsed() < Duration::from_millis(80));
            }
        }
        assert!(begin.elapsed() < Duration::from_millis(900));
        assert!((4..=8).contains(&got.len()), "{}", got.len());
        for (i, p) in got.iter().enumerate() {
            let high = if i < 2 { 1000 } else { 50_000 };
            assert_eq!(p[..], rumble_packet(KEY, seq, i as u32 + 1, [65535, high]));
        }
        assert!(bad.recv_from(&mut buf).is_err(), "no answer to anyone else");
        // A pad that says goodbye gets none either.
        good.send_to(&packet(unix_us(), None, KEY), to).unwrap();
        assert!(good.recv_from(&mut buf).is_err());
    });
}

/// Runs the receiver on a port of its own over loopback while `send` runs, and gives what the hook
/// would have read, each state once, in order.
fn over_loopback(
    rumble: impl Fn() -> [u16; 2] + Send,
    send: impl FnOnce(u16) + Send,
) -> Vec<Option<Pad>> {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = socket.local_addr().unwrap().port();
    let latest = Latest::new();
    let done = AtomicBool::new(false);
    let mut seen = vec![None];
    std::thread::scope(|s| {
        s.spawn(|| {
            receive(&socket, KEY, &mut Gate::default(), &latest, rumble, || {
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
    let none = || [0; 2];
    let seen = over_loopback(none, |port| {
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
        // (More than once, as a single packet can be lost, over loopback too.)
        for _ in 0..3 {
            s.send_to(&packet(unix_us(), None, KEY), to).unwrap();
            std::thread::sleep(Duration::from_millis(15));
        }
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
    // The rumble is on for the first second and then off.
    let begin = OnceLock::new();
    let rumble = move || {
        let on = begin.get_or_init(Instant::now).elapsed() < Duration::from_secs(1);
        if on {
            [0x8000, 0xFFFF]
        } else {
            [0; 2]
        }
    };
    let seen = over_loopback(rumble, |port| {
        let out = std::process::Command::new(python)
            .args(["-I", script, "--fake", "--pc", "127.0.0.1", "--port"])
            .arg(port.to_string())
            .env("VIVR_PAD_KEY", std::str::from_utf8(KEY).unwrap())
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        println!("{text}");
        let told: Vec<&str> = text.lines().filter(|l| l.contains("rumble")).collect();
        assert_eq!(told.len(), 2, "{told:?}");
        assert!(told[0].contains("low 32768 high 65535"));
        assert!(told[1].contains("low 0 high 0"));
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
