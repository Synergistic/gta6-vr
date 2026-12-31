# A gamepad paired to the headset, for the game on the PC

A Bluetooth gamepad paired to a Steam Frame stays on the headset: Steam Link does not pass it on to
the PC while you play in VR. This small program runs on the headset, reads the gamepad and sends its
buttons and sticks over your home network. `vivr_host.dll` on the PC gives them to the game as an
Xbox pad, so it plays, and moves the VR menu (both sticks pressed for half a second), like a pad
plugged into the PC. The game's rumble comes back to it.

**Tried** on a Steam Frame with an 8BitDo SN30 Pro+ (X-input mode, Bluetooth), started over SSH: every
button, stick and trigger works. The rumble works on the real pad with
`--rumble-test`; **the game's own rumble is still to be confirmed.**

It needs no root, installs nothing and changes nothing of the system. If you can pair the gamepad
to the PC instead, do that: it is simpler.

| File | |
|---|---|
| `headset_pad.py` | the program (Python 3, nothing else needed) |
| `vivr-headset-pad.service` | starts it with the headset, if you want that |
| `test_headset_pad.py` | its tests, for developers |

## 1. Before you start

On the headset, turn on **Steam Settings > System > Enable Developer Mode** and set a password in the
**Developer** section. The user is `steamos` and the headset's name on the network is `frame`, unless
you changed it. (From Valve's Steam Frame documentation.)

The headset must be on your home network, the same one as the PC, also when the picture comes
through the Steam Frame's own USB adapter.

You need the PC's address: on the PC run `ipconfig` and take the IPv4 address of your home network
(it starts with `192.168.`, `10.` or `172.16.` to `172.31.`). Below it is `<PC address>`.

## 2. Put it on the headset

**From the PC, over SSH.** In this repository's folder, in PowerShell:

```
scp tools/headset_pad/headset_pad.py tools/headset_pad/vivr-headset-pad.service steamos@frame:
ssh steamos@frame
```

**Or on the headset's own desktop.** Get the two files into your home folder (a USB stick, or the
browser and this repository's page), and open a terminal (Konsole). Windows' Remote Desktop
Connection to `frame` shows the same desktop on your PC, where typing is easier.

From here on it is the same in both: these commands are for the headset's terminal.

```
python3 headset_pad.py --list
```

Your gamepad (switched on and paired) must show `GAMEPAD: this can be sent`. Then

```
python3 headset_pad.py --test
```

prints what you press, and sends nothing. Ctrl+C ends it. If X and Y are the wrong way round, add
`--layout nintendo` or `--layout xbox`.

```
python3 headset_pad.py --rumble-test
```

shakes the gamepad three times (left motor, right motor, both), without the PC. If it says that this
pad has no rumble, everything else works without it.

## 3. The key

Both sides need the same secret key, so that nothing else on your network can press buttons on your
PC. On the headset:

```
python3 headset_pad.py --new-key
```

It writes the key to `~/.config/vivr-headset-pad/key`, which only you can read, and shows the line for
the PC.

## 4. The PC

In `vivr_host.toml`, beside `vivr_host.dll`:

```toml
net_pad = true
net_pad_port = 28771
net_pad_key = "the key the headset showed"
net_pad_rumble = true   # or false, or how strong: 0 to 1
```

It is read while the game runs. Take the key out before you give that file to anyone. Set
`net_pad = false` to stop: the PC then does not listen at all.

**Windows firewall.** The first time, Windows may ask whether the program may receive connections:
allow it for **private networks only**. That window can hide behind the game. Or add the rule
yourself before you play, in PowerShell opened as administrator. It lets in only this port, only on
networks marked private, only from your own network:

```powershell
New-NetFirewallRule -DisplayName "GTA VI VR headset pad" -Direction Inbound -Protocol UDP -LocalPort 28771 -Profile Private -RemoteAddress LocalSubnet -Action Allow
```

- Your home network must be marked private: `Get-NetConnectionProfile` shows it.
- If you once answered "no" to Windows' question, there is a rule that blocks the program, and it wins
  over this one: remove it in "Windows Defender Firewall with Advanced Security > Inbound Rules".

Do not open this port in your router.

## 5. Start it

**By hand**, in the headset's terminal or over SSH:

```
python3 headset_pad.py --pc <PC address>
```

It runs until you close that terminal or the SSH connection.

**By itself, always** (no root). Once:

```
mkdir -p ~/.local/share/vivr-headset-pad ~/.config/systemd/user
cp headset_pad.py ~/.local/share/vivr-headset-pad/
cp vivr-headset-pad.service ~/.config/systemd/user/
echo 'VIVR_PAD_PC=<PC address>' > ~/.config/vivr-headset-pad/env
systemctl --user daemon-reload
systemctl --user enable --now vivr-headset-pad
```

What it says: `journalctl --user -u vivr-headset-pad -f`. After a change of the address:
`systemctl --user restart vivr-headset-pad`. It waits for the gamepad and finds it again when it was
switched off.

## 6. Does it work?

`vivr_host.log`, beside `vivr_host.toml`, says one of these:

| Line | Meaning |
|---|---|
| `net pad: listening on UDP port ...` and nothing after it | nothing arrives: the address, the firewall, or the two are not on the same network |
| `net pad: the headset's pad is connected` | it works |
| `net pad: the game's rumble goes to the headset's pad` | the game has asked for rumble, and it was sent |
| `... refused: made with another key` | the keys are not the same |
| `... refused: the headset's clock and this PC's ...` | set the right time on both; the headset's program goes on by itself |
| `net pad: net_pad is on but net_pad_key is empty` | as it says: it does not listen without a key |

**Without the headset**, from the PC itself with the game running (it needs Python 3 on the PC).
It presses every button once, so do it where that harms nothing:

```powershell
$env:VIVR_PAD_KEY = "the key"
python tools\headset_pad\headset_pad.py --fake --pc 127.0.0.1 --delay 5 --hold 0.4
```

The same `--fake` on the headset tries the network without a gamepad.

### No rumble

- `--rumble-test` does nothing or says no: it is the headset. `this user may only read the pad` is a
  matter of permission, `the headset's driver for this pad has none` one of the pad's mode.
- `--rumble-test` works but the game does not shake it: both sides must be new enough (an older
  `headset_pad.py` or `vivr_host.dll` goes on working, without rumble), and `net_pad_rumble` not `false`.
- A rumble that does not change at all for 1.5 s is ended, as the game sometimes forgets its last one
  (`vibration_limit = false` leaves it on).
- It stops by itself half a second after the PC falls silent, and when the program ends.

### Nothing comes from the pad

- **`permission denied`**: SteamOS lets the user who is logged in at the device read gamepads. Run it
  as that user, and switch the gamepad off and on. Do not open up `/dev/input` for everyone: any
  program could then read what you type.
- **"another program on the headset has it for itself"**, or silence: something holds the gamepad
  exclusively. Try turning Steam Input off for this gamepad in the headset's Steam controller
  settings, then switch the pad off and on. If the original is held but a virtual copy works, `--list`
  shows it, and `--device /dev/input/eventN` sends that one. (There is a lower way to read a gamepad,
  `/dev/hidraw*`, which such a hold does not stop. This program does not have it: its data is
  different for each gamepad and mode.)
- **Not in the list at all**: some gamepads have several modes, chosen with a switch or by the button
  held as they start. Try the X-input or the Switch mode.

The headset's own menus may also react to the gamepad: this program only listens to it.

**A new version**: copy `headset_pad.py` over the old one, in your home folder and (if you use the
service) in `~/.local/share/vivr-headset-pad/`, and start it again. The key stays.

## 7. Remove it

On the headset:

```
systemctl --user disable --now vivr-headset-pad
rm -r ~/.config/systemd/user/vivr-headset-pad.service ~/.local/share/vivr-headset-pad ~/.config/vivr-headset-pad
rm ~/headset_pad.py ~/vivr-headset-pad.service
```

On the PC: `net_pad = false` and an empty `net_pad_key` in `vivr_host.toml`, and as administrator
`Remove-NetFirewallRule -DisplayName "GTA VI VR headset pad"`.

## What it lets in

The PC takes only packets of the exact size and version, signed with the key (HMAC-SHA256), from a
private address, newer than the last one and not more than 5 minutes off the PC's clock. All they can
say is the state of a gamepad. It answers no one but the program whose packets it is taking, and only
with the rumble, signed with the same key. 0.3 s without a packet lets every button go, and
after 3 s there is no pad. The packets are signed, not encrypted: someone who already is on your
network could see what you press on the gamepad, but not press anything.
