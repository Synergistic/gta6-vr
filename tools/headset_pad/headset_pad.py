#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Sends a Bluetooth gamepad paired to a Linux VR headset (Steam Frame) to the PC that runs the game.

It reads the gamepad from /dev/input/event* and sends its state in small UDP packets to
vivr_host.dll on the PC (setting `net_pad`), which gives it to the game as an Xbox pad, and plays the
rumble that comes back. Python 3 and its standard library only; no root. See README.md beside this
file.

The packets are described in vivr_host/src/netpad.rs. They are signed with a key both sides have
(HMAC-SHA256), not encrypted.
"""

import argparse
import errno
import hashlib
import hmac
import ipaddress
import os
import secrets
import select
import signal
import socket
import struct
import sys
import time

try:
    import fcntl
except ImportError:  # Windows: only --fake and --new-key work there.
    fcntl = None

DEFAULT_PORT = 28771
KEY_LEAST = 16
# The PC refuses a counter more than 5 minutes off its clock (netpad.rs `CLOCK_US`), and has taken
# none of those. Ten seconds more: the two clocks are never quite the same.
TOO_FAR_US = (5 * 60 + 10) * 1_000_000

# --- The packet ------------------------------------------------------------------------------------

MAGIC = b"GVNP"
VERSION = 1
BODY = struct.Struct("<4sBBHQHBB4h")
RUMBLE_MAGIC = b"GVNR"
RUMBLE_BODY = struct.Struct("<4sB3sQIHH")

# The buttons of XINPUT_GAMEPAD.
BITS = {
    "UP": 0x0001, "DOWN": 0x0002, "LEFT": 0x0004, "RIGHT": 0x0008,
    "START": 0x0010, "BACK": 0x0020, "L3": 0x0040, "R3": 0x0080,
    "LB": 0x0100, "RB": 0x0200, "A": 0x1000, "B": 0x2000, "X": 0x4000, "Y": 0x8000,
}

# (buttons, left trigger, right trigger, left x, left y, right x, right y); up and right positive.
REST = (0, 0, 0, 0, 0, 0, 0)


def encode(key, seq, state):
    """One packet. `state` None: there is no pad now."""
    buttons, lt, rt, *sticks = state or REST
    body = BODY.pack(MAGIC, VERSION, 1 if state else 0, 0, seq, buttons, lt, rt, *sticks)
    return body + hmac.new(key, body, hashlib.sha256).digest()


def decode_rumble(key, packet):
    """(the counter of ours it answers, its number, low motor, high motor) of a packet from the PC.
    ValueError: it is not one."""
    if len(packet) != RUMBLE_BODY.size + 32 or packet[:4] != RUMBLE_MAGIC:
        raise ValueError("not a rumble packet")
    body, tag = packet[:RUMBLE_BODY.size], packet[RUMBLE_BODY.size:]
    if not hmac.compare_digest(hmac.new(key, body, hashlib.sha256).digest(), tag):
        raise ValueError("made with another key")
    _, version, zeros, answers, number, low, high = RUMBLE_BODY.unpack(body)
    if version != VERSION or any(zeros):
        raise ValueError("of another version")
    return answers, number, low, high


class Sender:
    """Sends states to the PC, each with a counter that only goes up, also after a restart, and
    takes the rumble that comes back.

    The counter is the clock. One that is set back is waited for (the counter goes up by one), as the
    PC knows the newer numbers already and would refuse the clock's. But a clock that was so far ahead
    that the PC took none of them starts a new run when it is set right."""

    def __init__(self, address, port, key):
        self.to = (address, port)
        self.key = key
        self.seq = 0
        self.first = None
        self.heard = (0, 0)
        self.refused = set()
        self.failing = False
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.sock.setblocking(False)
        try:
            # "Interactive voice": the Wi-Fi may put it before other traffic.
            self.sock.setsockopt(socket.IPPROTO_IP, socket.IP_TOS, 0xB8)
        except OSError:
            pass

    def send(self, state):
        now = time.time_ns() // 1000
        if self.seq - now > TOO_FAR_US:
            say("this headset's clock was set back more than 5 minutes: counting from the new time")
            self.seq = 0
            self.first = None
            self.heard = (0, 0)
        self.seq = max(self.seq + 1, now)
        if self.first is None:
            self.first = self.seq
        try:
            self.sock.sendto(encode(self.key, self.seq, state), self.to)
        except OSError as e:
            # The Wi-Fi may be away for a moment: go on, and say it once.
            if not self.failing:
                say(f"the network does not take the packets ({e.strerror}); trying on")
            self.failing = True
        else:
            if self.failing:
                say("the network takes the packets again")
            self.failing = False

    def refuse(self, why):
        if why not in self.refused:
            self.refused.add(why)
            say(f"a packet from the network is not used: {why} (said once)")

    def rumble(self):
        """The newest (low, high) the PC has sent since the last call; None: none."""
        newest = None
        for _ in range(100):
            try:
                packet = self.sock.recv(2048)
            except BlockingIOError:
                break
            except OSError as e:
                self.refuse(e.strerror or str(e))
                break
            try:
                answers, number, low, high = decode_rumble(self.key, packet)
            except ValueError as e:
                self.refuse(str(e))
                continue
            # It must answer a packet of this run, and be newer than the last: never a recording.
            # (One that comes twice or late is the network's doing, and nothing to tell.)
            if self.first is None or not self.first <= answers <= self.seq:
                self.refuse("it answers no packet of ours")
            elif (answers, number) > self.heard:
                self.heard = (answers, number)
                newest = (low, high)
        return newest


def say(text):
    print(text, flush=True)


# --- Linux input devices (linux/input.h, linux/input-event-codes.h) ----------------------------------

EVENT = struct.Struct("<qqHHi")  # input_event on 64-bit: two longs of time, type, code, value
EV_SYN, EV_KEY, EV_ABS, EV_FF = 0, 1, 3, 0x15
SYN_REPORT, SYN_DROPPED = 0, 3

BTN_SOUTH, BTN_EAST, BTN_C, BTN_NORTH, BTN_WEST, BTN_Z = range(0x130, 0x136)
BTN_TL, BTN_TR, BTN_TL2, BTN_TR2, BTN_SELECT, BTN_START = range(0x136, 0x13C)
BTN_THUMBL, BTN_THUMBR = 0x13D, 0x13E
BTN_DPAD_UP, BTN_DPAD_DOWN, BTN_DPAD_LEFT, BTN_DPAD_RIGHT = range(0x220, 0x224)
KEY_BACK = 158  # the View button of some Bluetooth pads
ABS_X, ABS_Y, ABS_Z, ABS_RX, ABS_RY, ABS_RZ = range(6)
ABS_GAS, ABS_BRAKE = 9, 10
ABS_HAT0X, ABS_HAT0Y = 0x10, 0x11

BUS_BLUETOOTH = 5
VENDOR_VALVE = 0x28DE  # the headset's own controllers, and Steam's virtual pads (28de:11ff)
VENDOR_SONY, VENDOR_NINTENDO = 0x054C, 0x057E


def ior(nr, size, write=False):
    """_IOR / _IOW('E', nr, size), the same on x86 and ARM."""
    return (1 if write else 2) << 30 | size << 16 | ord("E") << 8 | nr


EVIOCGRAB = ior(0x90, 4, write=True)

FF_RUMBLE = 0x50
# struct ff_effect on 64-bit, 48 bytes: type, id, direction, trigger (button, interval), replay
# (length and delay, ms), 2 bytes of padding, and a union of 32 bytes that has a pointer in it (so it
# is aligned to 8), here ff_rumble_effect: the strong (low) and the weak (high) motor.
EFFECT = struct.Struct("<HhHHHHHxxHH28x")
EVIOCSFF = ior(0x80, EFFECT.size, write=True)
EVIOCRMFF = ior(0x81, 4, write=True)
RUMBLE_STOP = 0.5  # without a word from the PC. The kernel stops by itself then too.


def effect(number, low, high):
    return bytearray(EFFECT.pack(FF_RUMBLE, number, 0, 0, 0, round(RUMBLE_STOP * 1000), 0, low, high))


def bits(data):
    return {i * 8 + b for i, byte in enumerate(data) for b in range(8) if byte >> b & 1}


def read_ioctl(fd, nr, size):
    buf = bytearray(size)
    fcntl.ioctl(fd, ior(nr, size), buf)
    return bytes(buf)


def sysfs(node, what):
    try:
        with open(f"/sys/class/input/{node}/device/{what}", encoding="utf-8", errors="replace") as f:
            return f.read().strip()
    except OSError:
        return ""


def sysfs_bits(text):
    """A capability bitmap as sysfs prints it: 64-bit words in hex, the highest first."""
    words = [int(w, 16) for w in text.split()]
    return {i * 64 + b for i, w in enumerate(reversed(words)) for b in range(64) if w >> b & 1}


def is_gamepad(keys, axes):
    """A gamepad: the A button and a left stick. (Mice, keyboards, touch pads and the motion sensors
    of pads have no BTN_SOUTH.)"""
    return BTN_SOUTH in keys and {ABS_X, ABS_Y} <= axes


class Found:
    """An input device as sysfs describes it, which needs no permission."""

    def __init__(self, node):
        self.path = f"/dev/input/{node}"
        self.name = "".join(c if c.isprintable() else "?" for c in sysfs(node, "name")) or "?"
        self.keys = sysfs_bits(sysfs(node, "capabilities/key"))
        self.axes = sysfs_bits(sysfs(node, "capabilities/abs"))
        ids = [sysfs(node, f"id/{k}") or "0" for k in ("bustype", "vendor", "product")]
        self.bus, self.vendor, self.product = (int(x, 16) for x in ids)
        # A pad some program made (uinput). A Bluetooth LE pad is in /devices/virtual/misc/uhid.
        real = os.path.realpath(f"/sys/class/input/{node}")
        self.virtual = "/devices/virtual/input/" in real

    def why_not(self):
        """Why it is not a pad to send; "" if it is."""
        if not is_gamepad(self.keys, self.axes):
            return "not a gamepad"
        if self.vendor == VENDOR_VALVE:
            return "Valve's own controller, or a virtual pad of Steam"
        if self.virtual:
            return "a virtual pad made by a program"
        return ""

    def error(self):
        """Why it cannot be read; "" if it can."""
        try:
            os.close(os.open(self.path, os.O_RDONLY | os.O_NONBLOCK))
        except OSError as e:
            return e.strerror or str(e)
        return ""

    def text(self):
        return f"{self.path}  {self.vendor:04x}:{self.product:04x}  {self.name}"


def find():
    try:
        nodes = [n for n in os.listdir("/sys/class/input") if n.startswith("event")]
    except OSError:
        return []
    return [Found(n) for n in sorted(nodes, key=lambda n: int(n[5:]))]


# --- From the kernel's codes to an Xbox pad ----------------------------------------------------------

COMMON = {
    BTN_SOUTH: "A", BTN_EAST: "B", BTN_TL: "LB", BTN_TR: "RB", BTN_SELECT: "BACK", KEY_BACK: "BACK",
    BTN_START: "START", BTN_THUMBL: "L3", BTN_THUMBR: "R3",
    BTN_DPAD_UP: "UP", BTN_DPAD_DOWN: "DOWN", BTN_DPAD_LEFT: "LEFT", BTN_DPAD_RIGHT: "RIGHT",
}
LAYOUTS = {
    # The kernel calls 0x133 both BTN_NORTH and BTN_X. Xbox pads and plain HID pads send it for X
    # (the left button); the drivers of Nintendo and Sony pads for the top one, which is Xbox's Y.
    "xbox": {**COMMON, BTN_NORTH: "X", BTN_WEST: "Y"},
    "nintendo": {**COMMON, BTN_NORTH: "Y", BTN_WEST: "X"},
    # Ten buttons counted one after the other from BTN_SOUTH (the first Bluetooth Xbox pads, and
    # pads that say they are one).
    "compact": dict(zip(range(BTN_SOUTH, BTN_SELECT),
                        ["A", "B", "X", "Y", "LB", "RB", "BACK", "START", "L3", "R3"])),
}


def layout_of(keys, vendor):
    if {BTN_C, BTN_Z} <= keys and not {BTN_START, BTN_THUMBL, BTN_THUMBR} & keys:
        return "compact"
    return "nintendo" if vendor in (VENDOR_SONY, VENDOR_NINTENDO) else "xbox"


class Mapper:
    """Keeps the pad's state from its events. `ranges`: axis -> (lowest, highest)."""

    def __init__(self, keys, ranges, vendor=0, layout="auto"):
        self.layout = layout_of(keys, vendor) if layout == "auto" else layout
        self.ranges = ranges
        self.names = LAYOUTS[self.layout]
        self.down = set()
        self.axes = {}
        have = set(ranges)
        if {ABS_RX, ABS_RY} <= have:
            self.right = (ABS_RX, ABS_RY)
            pairs = [(ABS_BRAKE, ABS_GAS), (ABS_Z, ABS_RZ)]
        else:
            self.right = (ABS_Z, ABS_RZ)
            pairs = [(ABS_BRAKE, ABS_GAS)]
        # The triggers as axes, or (None) as the buttons TL2 and TR2.
        self.triggers = next((p for p in pairs if set(p) <= have), None)
        self.sticks = {ABS_X, ABS_Y, *self.right}

    def key(self, code, value):
        # (2 is a repeat of a held key.)
        (self.down.add if value else self.down.discard)(code)

    def axis(self, code, value):
        self.axes[code] = value

    def first(self, code, value):
        """An axis as it is before its first event. The kernel says 0 until the pad has moved it,
        which on a stick counted from 0 up would be fully left or up: that is the middle."""
        low, high = self.ranges[code]
        if code in self.sticks and low >= 0 and value == low:
            value = (low + high + 1) // 2
        self.axes[code] = value

    def part(self, code):
        """An axis from 0 to 1."""
        low, high = self.ranges.get(code, (0, 0))
        if high <= low or code not in self.axes:
            return None
        return min(max((self.axes[code] - low) / (high - low), 0.0), 1.0)

    def stick(self, code, turn=1):
        part = self.part(code)
        if part is None:
            return 0
        low, high = self.ranges[code]
        # (An even count of steps has no middle step: 128 of 0..255 is the middle, not a push.)
        if low >= 0 and self.axes[code] == (low + high + 1) // 2:
            return 0
        return round((part * 2 - 1) * 32767) * turn

    def state(self):
        buttons = 0
        for code in self.down:
            buttons |= BITS.get(self.names.get(code), 0)
        for code, less, more in ((ABS_HAT0X, "LEFT", "RIGHT"), (ABS_HAT0Y, "UP", "DOWN")):
            v = self.axes.get(code, 0)
            if v:
                buttons |= BITS[less if v < 0 else more]
        if self.triggers:
            lt, rt = (round((self.part(a) or 0) * 255) for a in self.triggers)
        elif self.layout == "compact":
            lt = rt = 0
        else:
            lt, rt = (255 if b in self.down else 0 for b in (BTN_TL2, BTN_TR2))
        return (buttons, lt, rt, self.stick(ABS_X), self.stick(ABS_Y, -1),
                self.stick(self.right[0]), self.stick(self.right[1], -1))


def show(state):
    names = "+".join(n for n, b in BITS.items() if state[0] & b) or "-"
    return ("buttons {:<22} LT {:3} RT {:3}  left {:6},{:6}  right {:6},{:6}"
            .format(names, *state[1:]))


# --- An open pad -------------------------------------------------------------------------------------


class Pad:
    # Why it cannot rumble ("": it can), the effect the kernel keeps for us (-1: none yet), what it
    # is set to, and when it ends (None: it is not playing).
    no_rumble = "not opened"
    effect = -1
    motors = None
    until = None

    def __init__(self, path, layout):
        self.path = path
        try:
            self.fd = os.open(path, os.O_RDWR | os.O_NONBLOCK)
            self.no_rumble = ""
        except OSError as e:
            if e.errno not in (errno.EACCES, errno.EPERM, errno.EROFS):
                raise
            self.fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
            self.no_rumble = f"this user may only read the pad ({e.strerror})"
        try:
            self.name = read_ioctl(self.fd, 0x06, 256).split(b"\0")[0].decode("utf-8", "replace")
            _, vendor, _, _ = struct.unpack("<4H", read_ioctl(self.fd, 0x02, 8))
            keys = bits(read_ioctl(self.fd, 0x20 + EV_KEY, 96))
            axes = bits(read_ioctl(self.fd, 0x20 + EV_ABS, 8))
            if not is_gamepad(keys, axes):
                raise OSError(errno.ENODEV, "not a gamepad")
            ranges = {a: self.abs(a)[1:3] for a in axes}
            self.map = Mapper(keys, ranges, vendor, layout)
            self.moved = set()
            self.dropped = False
            self.events = 0
            self.resync()
            if not self.no_rumble and FF_RUMBLE not in bits(
                    read_ioctl(self.fd, 0x20 + EV_FF, 16)):
                self.no_rumble = "the headset's driver for this pad has none"
        except BaseException:
            os.close(self.fd)
            raise

    def abs(self, code):
        """EVIOCGABS: value, lowest, highest, fuzz, flat, resolution."""
        return struct.unpack("<6i", read_ioctl(self.fd, 0x40 + code, 24))

    def resync(self):
        """The whole state from the kernel: at the start, and after it dropped events."""
        self.map.down = bits(read_ioctl(self.fd, 0x18, 96))
        for a in self.map.ranges:
            (self.map.axis if a in self.moved else self.map.first)(a, self.abs(a)[0])

    def grabbed(self):
        """Another program has the pad for itself (EVIOCGRAB): no event would reach us. Asked by
        taking it and letting it go at once."""
        try:
            fcntl.ioctl(self.fd, EVIOCGRAB, 1)
        except OSError as e:
            return e.errno == errno.EBUSY
        fcntl.ioctl(self.fd, EVIOCGRAB, 0)
        return False

    def read(self):
        """Takes the events that wait. OSError: the pad has gone."""
        try:
            data = os.read(self.fd, EVENT.size * 64)
        except BlockingIOError:
            return
        if not data:
            raise OSError(errno.ENODEV, "the pad has gone")
        for _, _, kind, code, value in EVENT.iter_unpack(data):
            if kind == EV_SYN and code == SYN_DROPPED:
                self.dropped = True
            elif kind == EV_SYN and code == SYN_REPORT and self.dropped:
                self.dropped = False
                self.resync()
            elif self.dropped:
                continue
            elif kind == EV_KEY:
                self.events += 1
                self.map.key(code, value)
            elif kind == EV_ABS and code in self.map.ranges:
                self.events += 1
                self.moved.add(code)
                self.map.axis(code, value)

    def shake(self, low, high, now):
        """Rumbles for RUMBLE_STOP from now; (0, 0): stops. OSError: the pad has gone."""
        if self.no_rumble:
            return
        try:
            if low or high:
                if self.motors != (low, high):
                    # The kernel writes the number it gave to the effect into it.
                    data = effect(self.effect, low, high)
                    fcntl.ioctl(self.fd, EVIOCSFF, data)
                    self.effect = EFFECT.unpack(data)[1]
                    self.motors = (low, high)
                self.play(1)
                self.until = now + RUMBLE_STOP
            elif self.until is not None:
                self.until = None
                self.play(0)
        except OSError as e:
            if e.errno == errno.ENODEV:
                raise
            self.until = None
            self.no_rumble = f"the pad's driver refuses it ({e.strerror})"
            say(f"rumble: off: {self.no_rumble}")

    def play(self, times):
        os.write(self.fd, EVENT.pack(0, 0, EV_FF, self.effect, times))

    def rumble_over(self, now):
        """Stops a rumble the PC says nothing about any more."""
        if self.until is not None and now >= self.until:
            self.shake(0, 0, now)

    def close(self):
        """(The kernel also takes our effects away when the file is closed, however we end.)"""
        try:
            if self.effect >= 0:
                self.play(0)
                fcntl.ioctl(self.fd, EVIOCRMFF, self.effect)
        except OSError as e:
            if e.errno != errno.ENODEV:  # gone: said already, and nothing left to stop
                say(f"rumble: could not be stopped: {e.strerror}")
        finally:
            os.close(self.fd)


class Finder:
    """Looks for the pad to send, and says once why there is none."""

    def __init__(self, device, layout):
        self.device = device
        self.layout = layout
        self.said = None

    def say(self, text):
        if text != self.said:
            say(text)
            self.said = text

    def open(self):
        if self.device:
            paths = [self.device]
        else:
            pads = [f for f in find() if not f.why_not()]
            # A Bluetooth one first.
            pads.sort(key=lambda f: f.bus != BUS_BLUETOOTH)
            paths = [f.path for f in pads]
        why = "waiting for a gamepad (switch it on; `--list` shows what there is)"
        for path in paths:
            try:
                pad = Pad(path, self.layout)
            except PermissionError:
                why = denied(path)
                continue
            except OSError as e:
                why = f"{path} cannot be used: {e.strerror}"
                continue
            self.said = None
            say(f"gamepad: {pad.name} ({path}, layout {pad.map.layout})")
            say(f"rumble: none: {pad.no_rumble}" if pad.no_rumble else "rumble: this pad has it")
            if pad.grabbed():
                say(GRABBED)
            return pad
        self.say(why)
        return None


def denied(path):
    return (
        f"permission denied: {path} is a gamepad, but this user may not read it.\n"
        "  SteamOS gives gamepads to the user who is logged in at the device. Run this as that same\n"
        "  user (not another one), while it is logged in, and switch the pad off and on once. Do not\n"
        "  change the permissions of /dev/input by hand: every program could then read every key."
    )


GRABBED = (
    "  but another program on the headset has it for itself (an exclusive grab), so nothing will\n"
    "  come from it here. Likely Steam or its input service: see \"Nothing comes from the pad\" in\n"
    "  README.md."
)
SILENT = (
    "nothing has come from the pad for 15 s. If you have been pressing its buttons, look at \"Nothing\n"
    "comes from the pad\" in README.md. (If not, all is well.)"
)

# --- The loop ----------------------------------------------------------------------------------------

BUSY = 0.01  # between packets while something is held or moved: 100 a second
IDLE = 0.1  # at rest: the PC lets go of everything after 0.3 s without a packet
STAY_BUSY = 0.5  # after the last change, so the packet that lets go is sent many times
CLOSEST = 0.004  # between packets for a stick that moves; a button is sent at once
RESTING = 5000  # of 32767: a stick nearer to its middle is at rest (its true place is sent)


def held(state):
    return bool(state[0] or state[1] or state[2]) or any(abs(v) > RESTING for v in state[3:])


class Pace:
    """When to send."""

    def __init__(self):
        self.sent = None
        self.sent_at = self.changed_at = float("-inf")

    def wait(self, state, now):
        """Seconds until the next packet; 0: now."""
        if self.sent is None:
            return 0
        if state != self.sent:
            every = 0 if state[0] != self.sent[0] else CLOSEST
        elif held(state) or now - self.changed_at < STAY_BUSY:
            every = BUSY
        else:
            every = IDLE
        return max(0, self.sent_at + every - now)

    def was_sent(self, state, now):
        if state != self.sent:
            self.changed_at = now
        self.sent, self.sent_at = state, now


def run(finder, sender):
    """Sends the pad for ever; `sender` None: only prints it."""
    while True:
        pad = finder.open()
        if not pad:
            time.sleep(1)
            continue
        if sender:
            sender.rumble()  # what came while there was no pad is over
        try:
            follow(pad, sender)
        except OSError as e:
            if e.errno not in (errno.ENODEV, errno.EIO):
                raise
            say("the pad has gone (switched off, or out of reach)")
        finally:
            pad.close()
            goodbye(sender)


def follow(pad, sender):
    pace = Pace()
    opened = time.monotonic()
    warned = False
    shown = None
    while True:
        now = time.monotonic()
        motors = sender.rumble() if sender else None
        if motors:
            pad.shake(*motors, now)
        pad.rumble_over(now)
        state = pad.map.state()
        wait = pace.wait(state, now)
        if wait <= 0:
            if sender:
                sender.send(state)
            pace.was_sent(state, now)
            if not sender and state != shown:
                say(show(state))
                shown = state
            wait = pace.wait(state, now)
        if not warned and not pad.events and now - opened > 15:
            warned = True
            say(GRABBED if pad.grabbed() else SILENT)
        if pad.until is not None:
            wait = min(wait, max(0, pad.until - now))
        if pad.fd in select.select([pad.fd, sender.sock] if sender else [pad.fd], [], [], wait)[0]:
            pad.read()


def rumble_test(finder):
    """Shakes the pad, each motor and both, without the PC."""
    pad = finder.open()
    if not pad:
        sys.exit("no gamepad to shake")
    try:
        for name, low, high in (("the strong motor (left)", 0xFFFF, 0),
                                ("the weak motor (right)", 0, 0xFFFF),
                                ("both, at half strength", 0x8000, 0x8000)):
            if pad.no_rumble:
                sys.exit("this pad cannot rumble here: see the line above")
            say(f"  {name}")
            pad.shake(low, high, time.monotonic())
            time.sleep(0.4)
            pad.shake(0, 0, time.monotonic())
            time.sleep(0.4)
        if pad.no_rumble:
            sys.exit("this pad cannot rumble here: see the line above")
    except OSError as e:
        sys.exit(f"the pad has gone: {e.strerror}")
    finally:
        pad.close()
    say("Done. If you felt three shakes, the game's rumble can work too.")


def goodbye(sender):
    """Tells the PC that there is no pad now, so that it does not have to wait for the silence."""
    if sender:
        for _ in range(3):
            sender.send(None)
            time.sleep(0.005)


def fake_states():
    """Every control by itself, in the order the test in netpad_tests.rs expects."""
    for name in ("A", "B", "X", "Y", "LB", "RB", "BACK", "START", "L3", "R3",
                 "UP", "DOWN", "LEFT", "RIGHT"):
        yield name, (BITS[name], 0, 0, 0, 0, 0, 0)
    for name, at, value in (
        ("LT", 1, 255), ("RT", 2, 255),
        ("left stick up", 4, 32767), ("left stick down", 4, -32767),
        ("left stick left", 3, -32767), ("left stick right", 3, 32767),
        ("right stick up", 6, 32767), ("right stick down", 6, -32767),
        ("right stick left", 5, -32767), ("right stick right", 5, 32767),
    ):
        state = list(REST)
        state[at] = value
        yield name, tuple(state)


def fake(sender, delay, hold):
    for left in range(delay, 0, -1):
        say(f"starting in {left}...")
        sender.send(REST)
        end = time.monotonic() + 1
        while time.monotonic() < end:
            time.sleep(0.1)
            sender.send(REST)
    told = None
    for name, state in fake_states():
        say(f"  {name}")
        for what, seconds in ((state, hold), (REST, hold / 2)):
            end = time.monotonic() + seconds
            while time.monotonic() < end:
                sender.send(what)
                time.sleep(BUSY)
                motors = sender.rumble()
                if motors and motors != told:
                    told = motors
                    say("  rumble from the PC: low {} high {}".format(*motors))


# --- Command line ------------------------------------------------------------------------------------


def config_dir():
    base = os.environ.get("XDG_CONFIG_HOME") or os.path.join(os.path.expanduser("~"), ".config")
    return os.path.join(base, "vivr-headset-pad")


def make_key(path):
    # No letters or digits that look like others; 20 of 31 signs are 99 bits.
    signs = "abcdefghjkmnpqrstuvwxyz23456789"
    word = "".join(secrets.choice(signs) for _ in range(20))
    key = "-".join(word[i:i + 5] for i in range(0, 20, 5))
    os.makedirs(os.path.dirname(os.path.abspath(path)), mode=0o700, exist_ok=True)
    try:
        fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    except FileExistsError:
        sys.exit(f"{path} is already there. Delete it first if you want another key.")
    with os.fdopen(fd, "w", encoding="ascii") as f:
        f.write(key + "\n")
    say(f"key written to {path}\nPut this line in vivr_host.toml on the PC:\n\n"
        f'net_pad_key = "{key}"\n')


def read_key(path):
    key = os.environ.get("VIVR_PAD_KEY", "")
    where = "VIVR_PAD_KEY"
    if not key:
        where = path
        try:
            with open(path, encoding="utf-8") as f:
                key = f.read()
            if os.name == "posix" and os.stat(path).st_mode & 0o077:
                say(f"careful: other users can read {path}. Close it: chmod 600 {path}")
        except OSError as e:
            sys.exit(f"no key: {path}: {e.strerror}. Make one with --new-key.")
    key = key.strip()
    if len(key) < KEY_LEAST:
        sys.exit(f"the key in {where} is too short: at least {KEY_LEAST} characters")
    return key.encode()


def resolve(name):
    if not name:
        sys.exit("the PC's address is missing: --pc ADDRESS, or VIVR_PAD_PC")
    try:
        address = socket.getaddrinfo(name, None, socket.AF_INET, socket.SOCK_DGRAM)[0][4][0]
    except OSError as e:
        sys.exit(f"the PC's address is not understood ({e.strerror}). Use its IPv4 address.")
    ip = ipaddress.ip_address(address)
    if not (ip.is_private or ip.is_loopback or ip.is_link_local):
        sys.exit("that is not an address of a home network: nothing is sent over the internet")
    return address


def list_devices():
    found = find()
    if not found:
        sys.exit("no input devices found (this needs Linux)")
    for f in found:
        why = f.why_not()
        if not why:
            error = f.error()
            why = f"GAMEPAD, but it cannot be read: {error}" if error else "GAMEPAD: this can be sent"
        say(f"{f.text()}\n    {why}")


def main():
    p = argparse.ArgumentParser(
        description="Sends the gamepad paired to this headset to the PC that runs the game.")
    p.add_argument("--pc", default=os.environ.get("VIVR_PAD_PC", ""),
                   help="the PC's address on the home network (or VIVR_PAD_PC)")
    p.add_argument("--port", type=int, default=os.environ.get("VIVR_PAD_PORT") or DEFAULT_PORT,
                   help=f"net_pad_port on the PC (or VIVR_PAD_PORT; {DEFAULT_PORT})")
    p.add_argument("--key-file", default=os.path.join(config_dir(), "key"),
                   help="file with the key (%(default)s); VIVR_PAD_KEY counts before it")
    p.add_argument("--device", help="this /dev/input/eventN, whatever it is")
    p.add_argument("--layout", choices=["auto", *LAYOUTS], default="auto",
                   help="if X and Y (or all buttons) come out wrong")
    p.add_argument("--delay", type=int, default=0, help="--fake: seconds to wait first")
    p.add_argument("--hold", type=float, default=0.1, help="--fake: seconds each control is held")
    what = p.add_mutually_exclusive_group()
    what.add_argument("--list", action="store_true", help="show the input devices")
    what.add_argument("--test", action="store_true", help="print what the pad does; send nothing")
    what.add_argument("--rumble-test", action="store_true",
                      help="shake the pad for a moment, without the PC")
    what.add_argument("--fake", action="store_true",
                      help="send every control once, without a pad (also from the PC itself)")
    what.add_argument("--new-key", action="store_true", help="make a key and show it")
    a = p.parse_args()
    if a.new_key:
        return make_key(a.key_file)
    if a.list:
        return list_devices()
    if not a.fake and fcntl is None:
        sys.exit("this reads gamepads on Linux (the headset); on the PC only --fake works")
    if not 1024 <= a.port <= 65535:
        sys.exit("the port must be from 1024 to 65535")
    # systemd stops a service with SIGTERM: leave by the same way as Ctrl+C.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    if a.rumble_test:
        return rumble_test(Finder(a.device, a.layout))
    sender = None if a.test else Sender(resolve(a.pc), a.port, read_key(a.key_file))
    try:
        if a.fake:
            fake(sender, a.delay, a.hold)
        else:
            run(Finder(a.device, a.layout), sender)
    except KeyboardInterrupt:
        pass
    finally:
        goodbye(sender)


if __name__ == "__main__":
    main()
