#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""python -I tools/headset_pad/test_headset_pad.py   (any system; no pad, no network)"""

import importlib.util
import os
import tempfile
import unittest
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("headset_pad", os.path.join(HERE, "headset_pad.py"))
hp = importlib.util.module_from_spec(spec)
spec.loader.exec_module(hp)

B = hp.BITS
KEY = b"test-key-0123456789"
STATE = (B["A"] | B["LEFT"] | B["START"], 7, 255, -32768, 32767, 1, -2)
# The same bytes as VECTOR in vivr_host/src/netpad_tests.rs.
VECTOR = (
    "47564e500101000000401e18240a0600"
    "141007ff0080ff7f0100feff"
    "4ca962d5b0210983f3ccd89e0f1da967e95de00ed5ef1d38912db7037ca0a1b9"
)

XBOX_KEYS = {hp.BTN_SOUTH, hp.BTN_EAST, hp.BTN_NORTH, hp.BTN_WEST, hp.BTN_TL, hp.BTN_TR,
             hp.BTN_SELECT, hp.BTN_START, hp.BTN_THUMBL, hp.BTN_THUMBR}
S16 = (-32768, 32767)
HATS = {hp.ABS_HAT0X: (-1, 1), hp.ABS_HAT0Y: (-1, 1)}


def xpad():
    r = {a: S16 for a in (hp.ABS_X, hp.ABS_Y, hp.ABS_RX, hp.ABS_RY)}
    return hp.Mapper(XBOX_KEYS, {**r, hp.ABS_Z: (0, 1023), hp.ABS_RZ: (0, 1023), **HATS}, 0x045E)


class Packet(unittest.TestCase):
    def test_same_bytes_as_the_receiver_expects(self):
        self.assertEqual(hp.encode(KEY, 1_700_000_000_000_000, STATE).hex(), VECTOR)

    def test_no_pad(self):
        p = hp.encode(KEY, 5, None)
        self.assertEqual((len(p), p[5], p[16:28]), (60, 0, bytes(12)))

    def test_the_counter_only_goes_up(self):
        s = hp.Sender("127.0.0.1", 9, KEY)
        self.addCleanup(s.sock.close)
        s.sock.close()
        s.sock = mock.Mock()
        seen = []
        # The clock goes back: the counter does not.
        for t in (2_000_000, 1_000_000, 1_000_000, 9_000_000):
            with mock.patch.object(hp.time, "time_ns", return_value=t):
                s.send(hp.REST)
            seen.append(s.seq)
        self.assertEqual(seen, [2000, 2001, 2002, 9000])


class Mapping(unittest.TestCase):
    def test_xbox(self):
        m = xpad()
        self.assertEqual((m.layout, m.state()), ("xbox", hp.REST))
        for code, name in ((hp.BTN_SOUTH, "A"), (hp.BTN_NORTH, "X"), (hp.BTN_WEST, "Y"),
                           (hp.BTN_THUMBR, "R3"), (hp.BTN_SELECT, "BACK")):
            m.key(code, 1)
            self.assertEqual(m.state()[0], B[name])
            m.key(code, 0)
        m.axis(hp.ABS_X, -32768)
        m.axis(hp.ABS_Y, -32768)  # up
        m.axis(hp.ABS_RY, 32767)  # down
        m.axis(hp.ABS_RZ, 1023)
        m.axis(hp.ABS_HAT0Y, -1)
        m.axis(hp.ABS_HAT0X, 1)
        self.assertEqual(m.state(), (B["UP"] | B["RIGHT"], 0, 255, -32767, 32767, 0, -32767))

    def test_nintendo(self):
        """hid-nintendo: buttons by place, ZL and ZR as buttons, sticks of its own range."""
        r = {a: (-32767, 32767) for a in (hp.ABS_X, hp.ABS_Y, hp.ABS_RX, hp.ABS_RY)}
        m = hp.Mapper(XBOX_KEYS | {hp.BTN_TL2, hp.BTN_TR2}, {**r, **HATS}, 0x057E)
        self.assertEqual(m.layout, "nintendo")
        for code in (hp.BTN_NORTH, hp.BTN_TL2):
            m.key(code, 1)
        self.assertEqual(m.state(), (B["Y"], 255, 0, 0, 0, 0, 0))
        m.key(hp.BTN_NORTH, 0)
        m.key(hp.BTN_WEST, 1)
        self.assertEqual(m.state()[0], B["X"])

    def test_bluetooth_hid(self):
        """Android style: the right stick on Z and RZ, the triggers on BRAKE and GAS, 0 to 255."""
        r = {a: (0, 255) for a in (hp.ABS_X, hp.ABS_Y, hp.ABS_Z, hp.ABS_RZ, hp.ABS_GAS, hp.ABS_BRAKE)}
        keys = set(range(hp.BTN_SOUTH, hp.BTN_THUMBR + 1))
        m = hp.Mapper(keys, {**r, **HATS}, 0x2DC8)
        self.assertEqual(m.layout, "xbox")
        # Before the pad has said anything the kernel says 0: not pushed to the corner.
        for a in r:
            m.first(a, 0)
        self.assertEqual(m.state(), hp.REST)
        m.axis(hp.ABS_X, 0)
        m.axis(hp.ABS_Z, 255)
        m.axis(hp.ABS_RZ, 128)
        m.axis(hp.ABS_BRAKE, 255)
        # The triggers' own buttons add nothing: the axes say how deep.
        m.key(hp.BTN_TR2, 1)
        self.assertEqual(m.state(), (0, 255, 0, -32767, 0, 32767, 0))

    def test_compact(self):
        keys = set(range(hp.BTN_SOUTH, hp.BTN_SOUTH + 10))
        r = {a: (0, 65535) for a in (hp.ABS_X, hp.ABS_Y, hp.ABS_RX, hp.ABS_RY)}
        m = hp.Mapper(keys, {**r, hp.ABS_Z: (0, 1023), hp.ABS_RZ: (0, 1023)}, 0x045E)
        self.assertEqual(m.layout, "compact")
        got = []
        for code in sorted(keys):
            m.key(code, 1)
            got.append(m.state())
            m.key(code, 0)
        want = ["A", "B", "X", "Y", "LB", "RB", "BACK", "START", "L3", "R3"]
        self.assertEqual(got, [(B[n], 0, 0, 0, 0, 0, 0) for n in want])

    def test_dpad_buttons(self):
        m = hp.Mapper(XBOX_KEYS | {hp.BTN_DPAD_LEFT}, {hp.ABS_X: S16, hp.ABS_Y: S16})
        m.key(hp.BTN_DPAD_LEFT, 1)
        self.assertEqual(m.state()[0], B["LEFT"])


class Devices(unittest.TestCase):
    def test_what_is_a_gamepad(self):
        self.assertTrue(hp.is_gamepad(XBOX_KEYS, {0, 1, 2}))
        self.assertFalse(hp.is_gamepad(set(range(1, 200)), set()))  # a keyboard
        self.assertFalse(hp.is_gamepad(set(), {0, 1, 2, 3, 4, 5}))  # a pad's motion sensors

    def test_which_are_left_out(self):
        def found(vendor, virtual):
            f = object.__new__(hp.Found)
            f.keys, f.axes, f.vendor, f.virtual = XBOX_KEYS, {0, 1}, vendor, virtual
            return f.why_not()

        self.assertEqual(found(0x2DC8, False), "")
        self.assertIn("Valve", found(0x28DE, False))
        self.assertIn("virtual", found(0x045E, True))

    def test_bitmaps_and_ioctl_numbers(self):
        self.assertEqual(hp.sysfs_bits("7cdb000000000000 0 0 0 0"),
                         {4 * 64 + b for b in (48, 49, 51, 52, 54, 55, 58, 59, 60, 61, 62)})
        self.assertEqual(hp.bits(b"\x01\x80"), {0, 15})
        # EVIOCGID, EVIOCGABS(0), EVIOCGRAB as in linux/input.h.
        self.assertEqual((hp.ior(2, 8), hp.ior(0x40, 24), hp.EVIOCGRAB),
                         (0x80084502, 0x80184540, 0x40044590))
        self.assertEqual(hp.EVENT.size, 24)


def ready_pad(*reads):
    """An open pad whose reads give these events."""
    pad = object.__new__(hp.Pad)
    pad.fd, pad.map, pad.moved, pad.dropped, pad.events = -1, xpad(), set(), False, 0
    data = [b"".join(hp.EVENT.pack(0, 0, *e) for e in r) for r in reads]
    return pad, mock.patch.object(hp.os, "read", side_effect=data)


class Events(unittest.TestCase):
    def test_reads_events(self):
        pad, reads = ready_pad([(1, hp.BTN_SOUTH, 1), (3, hp.ABS_X, 32767), (0, 0, 0)])
        with reads:
            pad.read()
        self.assertEqual(pad.map.state(), (B["A"], 0, 0, 32767, 0, 0, 0))

    def test_after_dropped_events_it_asks_for_the_state(self):
        pad, reads = ready_pad([(0, hp.SYN_DROPPED, 0), (1, hp.BTN_EAST, 1), (0, 0, 0)])
        with reads, mock.patch.object(pad, "resync") as resync:
            pad.read()
        resync.assert_called_once()
        self.assertEqual(pad.map.state()[0], 0)

    def test_a_pad_that_went(self):
        pad, reads = ready_pad([])
        with reads, self.assertRaises(OSError):
            pad.read()


class Rate(unittest.TestCase):
    def test_pace(self):
        p = hp.Pace()
        self.assertEqual(p.wait(hp.REST, 0), 0)
        p.was_sent(hp.REST, 0)
        self.assertAlmostEqual(p.wait(hp.REST, 10), 0)
        p.was_sent(hp.REST, 10)
        self.assertAlmostEqual(p.wait(hp.REST, 10), hp.IDLE)
        press = (B["A"], 0, 0, 0, 0, 0, 0)
        self.assertEqual(p.wait(press, 10), 0)  # a button: at once
        push = (0, 0, 0, 200, 0, 0, 0)
        self.assertAlmostEqual(p.wait(push, 10), hp.CLOSEST)
        p.was_sent(press, 11)
        self.assertAlmostEqual(p.wait(press, 11), hp.BUSY)
        # Let go: sent often for a while, in case the first of them is lost.
        p.was_sent(hp.REST, 12)
        self.assertAlmostEqual(p.wait(hp.REST, 12), hp.BUSY)
        p.was_sent(hp.REST, 12.6)
        self.assertAlmostEqual(p.wait(hp.REST, 12.6), hp.IDLE)


class Key(unittest.TestCase):
    def test_new_key(self):
        with tempfile.TemporaryDirectory() as d, mock.patch.object(hp, "say") as said:
            path = os.path.join(d, "x", "key")
            hp.make_key(path)
            with mock.patch.dict(os.environ, {"VIVR_PAD_KEY": ""}):
                key = hp.read_key(path)
            self.assertEqual(len(key), 23)
            self.assertIn(f'net_pad_key = "{key.decode()}"', said.call_args_list[0].args[0])
            with self.assertRaises(SystemExit):
                hp.make_key(path)  # never over an old one

    def test_short_key_and_far_address(self):
        with mock.patch.dict(os.environ, {"VIVR_PAD_KEY": "short"}), self.assertRaises(SystemExit):
            hp.read_key("")
        with self.assertRaises(SystemExit):
            hp.resolve("8.8.8.8")
        self.assertEqual(hp.resolve("192.168.0.2"), "192.168.0.2")


if __name__ == "__main__":
    unittest.main()
