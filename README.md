# GTA VI VR for the Steam Frame

A fork of [vilaherba-design/gta6-vr](https://github.com/vilaherba-design/gta6-vr), the virtual
reality mod for GTA VI on the larp family of Xbox Series emulators. Upstream is made for a Quest 3
with Virtual Desktop. This fork is one player's work to make it comfortable on a **Valve Steam
Frame** streamed from a PC with **SteamVR** (Steam Link).

It is not the official mod. For what the mod is, how it works, the full play guide, the launcher
and the roadmap, read [upstream's README](https://github.com/vilaherba-design/gta6-vr#readme).
Nothing here has been sent upstream yet.

The work is on the branch [`steam-frame-controllers`](../../tree/steam-frame-controllers), from
upstream's release **v0.9.209**. `main` is upstream's, untouched.

<img src="docs/guide/frame-controllers.svg" alt="The Steam Frame controllers as a plain gamepad: triggers LT and RT, bumpers LB and RB, sticks with L3 and R3, direction pad, A B X Y, View and Menu; the grips are not used" width="860">

## What this fork adds

| Setting | What it does | State |
|---------|--------------|-------|
| `frame_controller = true` (`vivr_host.toml`) | Asks SteamVR for the Steam Frame controllers' own layout (`XR_VALVE_frame_controller_interaction`), so the real direction pad, the bumpers and the View button reach the game. Never required: without the extension the mod carries on with upstream's Touch layout. | Played on a Steam Frame. |
| `gamepad_plain = true` (`vivr_host.toml`) | The controllers are an Xbox pad, button for button, as in the picture. Upstream's own layout (grips as bumpers, a shift on the right stick, the left stick as pedals) is left out. | Played on a Steam Frame; the player found it much easier than the VR layout. |
| `ui_dash = true` (`vivr_host.toml`, or VR menu > HUD > Radar on the dash) | In a vehicle the radar leaves the floating HUD panel and sits on the dash like a GPS screen, fixed in the cabin. The same menu page moves and sizes it. | Builds only: not yet seen in a headset. |
| The direction pad in the VR menu | With `frame_controller`, the direction pad moves the mod's VR menu, as the left stick does. | Builds only: not yet seen in a headset. |
| English everywhere | The Spanish that was left on screen (HUD messages, "midiendo…" on calibration, the names SteamVR shows for the bindings) and in the host's log is English. | The HUD and log texts were seen; the calibration word is builds only. |

All settings are off by default. "Played" means on one setup: Steam Frame over Steam Link on home
Wi-Fi, SteamVR 2.19.7, Windows 10, Vodka Continued 1.1.5, game build 1.0.2.1.

## Install

You need what upstream needs: GTA VI **build 1.0.2.1**, legally dumped by you, already running on
an emulator the mod supports. **This repository does not and will not contain any game files,
dumps, keys or emulator binaries.**

1. Set up upstream's release **v0.9.209** first, following
   [its instructions](https://github.com/vilaherba-design/gta6-vr#install-players), and check
   that it starts.
2. Build this fork's three DLLs (see [Building](#building)) and put `vivr.dll`, `vivr_host.dll` and
   `vivr_hud.dll` over the ones from upstream's zip. All three: they have to match each other.
   There are no releases here.
3. In `vivr_host.toml`, beside the DLLs:

   ```toml
   frame_controller = true
   gamepad_plain = true     # the controllers as a plain Xbox pad
   wheel_hand = false       # with gamepad_plain: steer with the stick
   ui_dash = true           # the radar on the dash in vehicles
   ```

   and, to do everything by button as on a pad, in `vivr.toml`: `holster = false`,
   `fists = false`, `hand_throw = false`, `reload_only_hand = false`.
4. In SteamVR's settings, make **SteamVR the OpenXR runtime**.
5. Put the headset on, connect to the PC with Steam Link, and only then start the game.
6. In game, press **both sticks in for half a second**: the VR menu. Choose "VR on", look straight
   ahead, choose "Recenter". Calibrate your height on the Body page.

## Things to know on a Steam Frame

- **The controllers reach the game only while the headset is worn and the Steam menu is closed.**
  With the Steam menu open the game is shown but has no focus.
- **No numeric keypad needed.** Every key of the mod can be changed in a `[keys]` section of
  `vivr.toml` and `vivr_hud.toml`, for example `toggle = "Ctrl+Alt+V"` and
  `recenter = "Ctrl+Alt+R"`. With the controllers working you rarely need a keyboard at all.
- **The game closed with an access violation when VR came on** until `postfx = false` was set in
  `vivr.toml` and motion blur was turned off in the emulator's own settings. With both it stays up.
  Seen on Vodka Continued 1.1.5; the cause is likely, not proven.
- **The VR menu saves into `mods\vivr` in the game's folder** and cannot make the `mods` folder
  itself: if the log says "can't create the mod's folder", create an empty `mods` folder there.
- **Larp More Better (0.9.1) does not work with the mod.** It loads the DLLs, but that build has
  the game baked into the emulator and none of the mod's hooks find what they look for, so nothing
  is shown in the headset.
- **An add-on on the headset that adds hand-tracked "controllers"** kept the real controllers from
  reaching the PC on this setup. With it removed and both machines restarted, they came up. If
  `vivr_host.log` never says `the Quest controllers are in use`, look at what else on the headset
  announces controllers.
- **Picture size.** The game's output is one picture per eye-shaped view, so a 16:9 size wastes
  rows: 2560x1440 looked soft. A 3:2 size such as 2160x1440 or 2880x1920 (upstream's "Smooth")
  fits better; the emulator only takes sizes from its own list. On this PC the game gave about 36 pictures a second in VR at 2560x1440 with DLSS at
  0.58, and about 27 at 2880x1920 with DLSS at 0.5: playable, not smooth.

Lines in `vivr_host.log` that show the fork's parts are on:

```
settings: frame_controller=true gamepad_plain=true
headset: XR_VALVE_frame_controller_interaction enabled (frame_controller)
headset: the Steam Frame controllers' own layout is in use: direction pad, bumpers = LB / RB, View = Back, Menu = Start
pad: plain pad (gamepad_plain): sticks, triggers, bumpers, A B X Y, direction pad, View and Menu go to the game as they are
hud: the radar is on the vehicle's dash (ui_dash)
```

## Building

[Rust](https://rustup.rs) (stable, 1.85 or newer) with the MSVC toolchain (Visual Studio Build
Tools, "Desktop development with C++").

```bat
cd vivr       && cargo build --release   & rem -> target\x86_64-pc-windows-msvc\release\vivr.dll
cd vivr_hud   && cargo build --release   & rem -> target\x86_64-pc-windows-msvc\release\vivr_hud.dll
cd vivr_host  && cargo build --release   & rem -> target\release\vivr_host.dll
```

Tests and the project's rules are in [CLAUDE.md](CLAUDE.md). The play guide, with this fork's
controller notes, is in [docs/GUIDE.md](docs/GUIDE.md#steam-frame-controllers-experimental).

## License

GPL-3.0-or-later, as upstream (see [LICENSE](LICENSE)). Third-party code and where ideas came
from: [THIRD_PARTY.md](THIRD_PARTY.md). The mod is the work of upstream's authors; this fork only
adds what is listed above.

This is an unofficial fan project, not affiliated with or endorsed by Rockstar Games, Take-Two
Interactive or Valve. GTA and Grand Theft Auto, and Steam and Steam Frame, are their owners'
trademarks.
