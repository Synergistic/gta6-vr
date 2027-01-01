# GTA VI VR for the Steam Frame

A fork of [vilaherba-design/gta6-vr](https://github.com/vilaherba-design/gta6-vr), the virtual
reality mod for GTA VI on the larp family of Xbox Series emulators. The original is made for a
Quest 3 with Virtual Desktop. This project is one player's work to make it comfortable on a
**Valve Steam Frame** streamed from a PC with **SteamVR** (Steam Link).

The mod is the work of the original's authors, and this is not the official mod. It starts from
their release **v0.9.209** and keeps their licence, GPL-3.0-or-later. For the original mod, its
releases and its roadmap, read
[its README](https://github.com/vilaherba-design/gta6-vr#readme). Nothing here has been sent
upstream yet.

## What it is

You play GTA VI in first person from inside the game. The headset is your head and the
controllers are your hands.

- **View:** the camera is on your head. Each eye gets its own picture, made from the game's
  picture and its depth. The game's HUD and menus are on a panel in front of you, the radar is on
  your wrist, and cutscenes play around you.
- **Controllers:** the Steam Frame controllers are the game's Xbox pad, button for button. The
  grips are never a button: they are your hands.
- **Body:** the arms and fingers follow the controllers. The character crouches, leans and steps
  with you. You can play seated, and choose how much of the body is drawn.
- **Weapons:** the gun shoots where it points in your hand. Holsters on the body, two-handed
  holds, reloading by hand, fists, knives and bats by swinging, throwing by hand.
- **Vehicles:** first person from the seat, a hand on the steering wheel, a seat height you set.
- **Third person:** from behind the character on foot, from behind the vehicle, or both. Each is
  chosen by itself.
- **Gamepad mode:** no hand gestures, only the game's own buttons, on the headset's controllers or
  on a real gamepad. A gamepad paired to the headset can play too, with a small program.
- **A VR menu in the game** for all of it, saved as you change it.

It is an alpha: expect faults and the odd crash. What has been tried in a headset, and what has
only been built, is under [Status](#status).

## What you need

- GTA VI **build 1.0.2.1**, legally dumped by you, already running on the emulator. **This
  repository does not and will not contain any game files, dumps, keys or emulator binaries.**
- An emulator of the larp family that loads mods from its `mods` folder: larp, VODKA or Vodka
  Continued. This project is played on Vodka Continued.
- A Valve Steam Frame with its controllers, connected to the PC with Steam Link, and SteamVR set
  as the OpenXR runtime.
- A Windows PC. The 3D depth only works with DLSS as the emulator's upscaler; without it both
  eyes see the same picture.
- To build it: [Rust](https://rustup.rs) (stable) with the MSVC toolchain. There are no prebuilt
  releases of this project, so you build the DLLs yourself.

The original's layout for Quest Touch controllers is still in the mod, for other controllers and
OpenXR runtimes. This project has only been played on a Steam Frame.

## Install

1. Build the three DLLs (see [Building](#building)): `vivr.dll`, `vivr_hud.dll` and
   `vivr_host.dll`.
2. Copy them into the emulator's mods folder, with the three example settings files
   ([`vivr/vivr.toml`](vivr/vivr.toml), [`vivr_hud/vivr_hud.toml`](vivr_hud/vivr_hud.toml),
   [`vivr_host/vivr_host.toml`](vivr_host/vivr_host.toml)):
   - larp: `<larp>\bin\mods\` (create it if it is not there).
   - VODKA and Vodka Continued: the `mods` folder beside `vodka.exe` or `vodka-continued.exe`.
3. If an older copy of the mod is there, replace all three DLLs. They have to match each other.
4. In SteamVR's settings, make **SteamVR the OpenXR runtime**.

To uninstall, delete those files from the mods folder.

**The launcher** is optional and only for VODKA and Vodka Continued. `GTA6-VR.exe` checks the
setup, has a page for each group of settings and starts the game with what VR needs. Build it
with `cargo build --release` in `launcher/`. It reads the DLLs and settings from a `mods` folder
beside itself, so nothing is copied into the emulator. The
[play guide](docs/GUIDE.md#the-launcher-vodka) describes it.

## Start it

1. Turn **frame generation off** in the emulator. Generated frames have no head pose and make the
   picture shake. `scripts\play_vr_vodka.cmd` starts VODKA or Vodka Continued with it off (set
   `VODKA_DIR` and `GTA6_DIR` first); `scripts\play_vr_larp.cmd` starts larp (`LARP_DIR` and
   `GTA6_DIR`).
2. Put the headset on, connect to the PC with Steam Link, and only then start the game. You first
   see the game on a flat screen in the headset.
3. Once you are playing, press **both sticks in for half a second**: the VR menu. Choose "VR on",
   look straight ahead, and choose "Recenter".
4. The first time, calibrate on the menu's Settings > Body page: stand straight with your arms out to the
   sides, press **A** and hold still. This sets your height and arm length.

On a keyboard: **Numpad0** turns VR on and off, **Numpad5** recenters, **Ctrl+Alt+M** opens the VR
menu. No numeric keypad is needed: every key of the mod can be changed in a `[keys]` section of
`vivr.toml` and `vivr_hud.toml`, for example `toggle = "Ctrl+Alt+V"` and
`recenter = "Ctrl+Alt+R"`.

## In the headset

### Controllers

<img src="docs/guide/frame-controllers.svg" alt="The Steam Frame controllers: triggers LT and RT, bumpers LB and RB, sticks with L3 and R3, direction pad, A B X Y, View and Menu; the grips are your hands" width="860">

The mod asks SteamVR for the Steam Frame controllers' own layout
(`XR_VALVE_frame_controller_interaction`) and gives them to the game as an Xbox pad. Each control
is the pad's control of the same name:

| Frame controller | In the game |
|------------------|-------------|
| Sticks, and pressing them | Left / right stick, L3 / R3 |
| Triggers | LT / RT (aim / shoot; in a vehicle brake / gas) |
| Bumpers | LB / RB (left held: the weapon wheel; right: take cover) |
| A, B, X, Y | The pad's A, B, X, Y |
| Direction pad | D-pad. It also moves the VR menu |
| View, Menu | View (map), Start (pause menu) |
| Both sticks pressed for half a second | The VR menu |
| Grips | Your hands |

With a grip you draw and put away weapons at the holsters, take a magazine from the belt, pick
things up and throw them, move doors, climb ladders and hold the steering wheel. In a vehicle the
pad drives as it is (right trigger gas, left trigger brake, left stick steers), and a grip closed
on the wheel steers it by hand.

How each of these is done, with drawings, is in the [play guide](docs/GUIDE.md)
([guía en español](docs/GUIA.md)), starting with the
[Steam Frame controllers](docs/GUIDE.md#steam-frame-controllers).

### The VR menu

Open it with both sticks held in, or Ctrl+Alt+M. The left stick or the direction pad moves, **A**
chooses, **B** goes back. On a row that opens a page, right opens it and left goes back a page.
You don't walk while it is open. Changes apply at once and are saved.

The first page has what is changed in play; the rest is under Settings:

- **VR on**, **Recenter** and **Controls:** Motion (your hands) or Gamepad (the game's buttons).
- **Picture:** 3D depth, and how wide and high the game draws (less is sharper).
- **On foot:** first or third person, turning and walking.
- **Vehicles:** first or third person, the seat, a steadier ride. Lower the seat height if you look
  out at the top of the windscreen, then recenter.
- **Settings:** the HUD and the radar, calibrating your body, weapons, hands, controllers.
- **Exit game:** closes the game from the headset. It asks twice, and the game closes as it is, so
  save first.

Every page is listed in the [play guide](docs/GUIDE.md#the-vr-menu).

### With a gamepad

With "Controls" on Gamepad every hand gesture is off and the game aims by itself with the right
stick; the view still follows your head. On foot, "Look while running" lets you look around and
keep running the same way, and standing still the body turns quickly to where you look.

A gamepad paired to the PC works as it is. One paired to the Steam Frame stays there: Steam Link
does not pass it on during VR. [`tools/headset_pad`](tools/headset_pad/README.md) has a program for
the headset that sends its buttons to the PC over your home network and brings the game's rumble
back, and how to set it up. Both sides share a secret key: take it out of `vivr_host.toml` before
you give that file to anyone.

## Settings

The VR menu and the launcher write the settings for you. Edit the files by hand for what they
don't have; each line is explained in the example file.

| File | Where | What |
|------|-------|------|
| [`vivr_host.toml`](vivr_host/vivr_host.toml) | The mods folder, beside the DLLs | Picture in the headset, 3D depth, HUD panel, controllers. Read again whenever you save it, with the game running. |
| [`vivr.toml`](vivr/vivr.toml) | The mods folder | The mod in the game: camera, body, arms, weapons, keys. |
| [`vivr_hud.toml`](vivr_hud/vivr_hud.toml) | The mods folder | The optional HUD mod. |
| `settings.toml` | `<game>\mods\vivr\` | What the VR menu saves for the mod. It wins over `vivr.toml`. |

Some of them:

| Setting | File | What it does |
|---------|------|--------------|
| `frame_controller` (on) | `vivr_host.toml` | The Steam Frame layout above. `false` never asks SteamVR for it: the controllers then reach the mod as if they were Quest Touch ones, with the original's layout (grips as bumpers, a shift on the right stick, the left stick as pedals). Read when the game starts. |
| `wheel_hand` (on) | `vivr_host.toml` | A grip closed on the steering wheel steers it. |
| `body_shown` | `vivr.toml` | How much of your character you see: `"none"`, `"hands"`, `"arms"`, `"torso"` (down to the waist) or `"full"`. The head stays `head_hide`'s. Clothes are not cut with it. |
| `hide_clothes` (off) | `vivr.toml` | Takes the character's clothes off while VR is on and puts them back after. The game sees the character undressed meanwhile. Not working yet, see [Status](#status). |
| `ui_dash` (off) | `vivr_host.toml` | In a vehicle the radar leaves the HUD panel and sits on the dash like a GPS screen, fixed in the cabin. `ui_dash_right`, `ui_dash_up`, `ui_dash_ahead` and `ui_dash_width` place and size it. |
| `veh_eye_up`, `veh_eye_forward` | `vivr.toml` | Where your eyes sit in a vehicle (the menu's seat height). |
| `square_margin` (1.2) | `vivr_host.toml` | How much wider than your eyes see the game draws to the sides, 0.5 to 1.5. Lower is sharper. Under 1.0 the far sides are always black, as in a diving mask. |
| `square_turn_need` (on) | `vivr_host.toml` | The game draws wider only in head turns that need it, so slow looking around stays sharp. A little black may show at the edge if `square_margin` is near 1. `false`: wider in every turn. |
| `view_top` (1.0) | `vivr_host.toml` | The part of the view above the middle that the game draws, 0.4 to 1.0. Lower cuts only the top and makes the rest sharper. Menu > Picture > Size of the view > "Top of the view". |
| `dlss_center_follow` (`"off"`) | `vivr_host.toml` | With `dlss_center`: the sharp box stays round straight ahead (`"ahead"`) or goes where your eyes look (`"eyes"`, for headsets with eye tracking that share it; on a Steam Frame, SteamVR's "Share eye tracking data to other apps on this PC"). Where you look is not saved or sent. Builds only so far. |
| `stereo_far_depth` (off) | `vivr_host.toml` | With 3D depth: more depth on people, cars and streets, about the same on your hands. Menu > Picture > "More depth far away". |
| `stereo_whole` (0) | `vivr_host.toml` | With 3D depth, in place of `stereo_smooth`: the background beside near things is not bent at all; only the strip one eye sees past an edge is filled (1 mirrored, 2 stretched from a narrow band, 3 as `stereo_fill`). Builds only so far. |
| `stereo_steady` (0) | `vivr_host.toml` | With `stereo_smooth`: keeps the stretch beside near edges still from picture to picture (it can look like hot air round poles). 0 is off, try 0.85. Builds only so far. |
| `move_between` (off) | `vivr_host.toml` | Being tested: the headset shows each of the game's pictures two or three times; this moves the last one on in between, so cars and streets glide. `true`: all but your arms and the cabin; `"all"`: those too. Needs the two-eye 3D depth. |
| `stereo_smooth` (0) | `vivr_host.toml` | With 3D depth: calmer, cleaner edges round poles and people; the background beside them is stretched a little instead of torn. 0 is off, try 3. Builds only so far. |
| `stereo_quick` (on) | `vivr_host.toml` | The two eyes' pictures for about a fifth of the graphics card's work, with the same result. `false`: the older way, to compare. |
| `control_mode` (`"motion"`) | `vivr.toml` | `"gamepad"`: the game's own buttons and no hand gestures. The mod copies it into `vivr_host.toml`. |
| `body_with_view` (`"auto"`) | `vivr.toml` | On foot with empty hands the body is held to where you look while you push the stick, as with a weapon in your hands. Not while sprinting. `"auto"`: on in Gamepad mode (tried in a headset and preferred), off in Motion mode; `true` or `false`: that, in both. |
| `pad_look` (off) | `vivr.toml` | Gamepad mode, on foot: look around while you run, and a fast turn of the body when you stand. Off, Gamepad mode walks and turns as Motion mode does. |
| `camera`, `veh_camera` (`"first"`) | `vivr.toml` | `"third"`: from behind the character on foot, or from behind the vehicle. The `third_*` lines place the view. It goes through walls. |
| `crash_cinematic` (on) | `vivr.toml` | The game's slow-motion shot after a hard crash, on the flat screen. `false`: you stay in first person. |
| `veh_calm_entry` (on) | `vivr.toml` | Getting in, the view goes to the seat in one calm movement instead of following the character's head. |
| `veh_lean_hide` (off) | `vivr.toml` | In a vehicle, hides the torso while the character leans into your view by itself. |
| `drawn_size` (off) | `vivr.toml` | Being tested: the characters are drawn a little smaller (Lucia) or larger (Jason) than their skeletons, so the hands end 2 to 4 cm off the controllers; this puts them on them. |
| `veh_entry_view` (`"first"`) | `vivr.toml` | `"third"`: getting into a vehicle (from the door on, and hotwiring) and out of it is seen from behind; seated, the view is first person again. |
| `third_place` (`"game"`) | `vivr.toml` | Being tested: a view from behind (`camera`, `veh_camera`, `veh_entry_view`) is where the game's own camera is, which the game keeps out of walls; your head still turns it. `"own"`: at the distances of the settings, held before walls by the mod's own look (`third_walls`, on). |
| `test_time`, `test_weather` (`""`) | `vivr.toml` | The same light at every launch, to compare picture settings: `"HH:MM"` sets the game's clock and stops it there, a weather's name (`"Clear"`, `"Overcast"`, `"Rain"`...) holds that weather. Also in the VR menu (Settings > Advanced > Light for tests). Turn off for missions. |
| `traffic` (1.0) | `vivr.toml` | Less traffic while playing, to compare speed on one spot: the part of the moving and parked vehicles that is left (0.0 to 1.0). Never more than the launch gave; vehicles already there stay until they are out of sight. Keep 1.0 for missions. Also in the VR menu (Settings > Advanced > Light for tests). |
| `veh_exit_out` (off) | `vivr.toml` | Getting out of a car stays first person, with the view turned at once to face away from the car; never from behind. |
| `veh_ride` (`"medium"`) | `vivr.toml` | Driving, the vehicle's fast shaking on bumps is kept out of the view (`"off"`, `"low"`, `"medium"`, `"high"`); your own head is never smoothed. |
| `veh_entry_hide` (on) | `vivr.toml` | Getting in, hides the torso until your view and the character's head are together again. |
| `veh_entry_unseen` (off) | `vivr.toml` | Being tested: getting into a vehicle in first person, your character is not drawn at all until it sits upright in the seat, engine on or off; then all of it is back at once. |
| `veh_entry_path` (off) | `vivr.toml` | Being tested, with `veh_entry_unseen`: the view goes into the seat by a way of its own: down towards the dash while a hotwire lasts, then one slow rise as the engine starts. |
| `veh_entry_arms` (on) | `vivr.toml` | Getting into a vehicle the arms are the character's own (the door, a driver pulled out, a hotwire) until it sits upright in the seat; hand gestures do nothing meanwhile. |
| `veh_hand_idles` (off) | `vivr.toml` | With `arms_in_vehicle`: off, the game's idle gestures of a driver (a hand to the lap) are switched off with the game's own switch, which may not cover every gesture; on, they play. |
| `arms_in_vehicle` (off) | `vivr.toml` | Being tested: in a vehicle both hands start on the wheel (the game's arms); a short press of a hand's grip lets that hand follow its controller, and another puts it back. The grips do only that (and steering by hand): weapons come with the left bumper. Off: both arms are the game's unless a gun is out, and the left grip takes the pistol. |
| `veh_hands_hold` (on) | `vivr.toml` | With `arms_in_vehicle`, driving a car: the mod holds your hands on the wheel, turning with it, so the game's arm animations do not show. The wheel's angle is worked out from your steering. Off: the game's own arms on the wheel. |
| `veh_trunk_back` (0) | `vivr.toml` | Being tested: seated in a car, with the motion controllers, the character's trunk leans back by this many metres (0.10 to 0.25), clothes and all, so its chest and collar are out of your view. Nothing is hidden. 0 is off. |
| `net_pad` (off) | `vivr_host.toml` | Takes the gamepad paired to the headset. It needs `net_pad_key`, which is set by hand; `net_pad_port` and `net_pad_rumble` go with it. |
| `fps_lock` (off) | `vivr_host.toml` | Holds the game to a whole part of the headset's refresh. |
| `ready_pictures` (off, test) | `vivr_host.toml` | A new picture of the game goes to the headset once the card has finished it; until then the one before stays up and still follows your head. |
| `queue_high` (off, test) | `vivr_host.toml` | The headset's pictures go to the card ahead of the game's own work. Read when the game starts. |
| `stereo_car_far` (0 = off, test) | `vivr_host.toml` | In a vehicle, with 3D depth: what is farther than this many metres is shown as one flat backdrop, against rain and dirt on the glass looking torn. |

To do by button what the mod does by hand, turn these off one by one in `vivr.toml`:
`holster = false` (draw with the weapon wheel), `hand_throw = false`, `reload_only_hand = false`
(the game's own reload on X), `fists = false`.

## Status

"Played" here means on one setup: a Steam Frame over Steam Link on home Wi-Fi, SteamVR 2.19.7,
Windows 10, Vodka Continued 1.1.5, game build 1.0.2.1.

- **Played:** the Steam Frame layout as a pad, button for button; the direction pad in the VR
  menu (right opens a page, left goes back); the seat height in a car; "Exit game", which closed
  the game by itself (the two logs say so).
- **Seen in the headset:** `body_shown = "hands"`. The body went but the clothes stayed and were
  in the way: the game does not draw clothes from those bones.
- **Seen in the headset, and good:** third person, on foot and in vehicles; the seat in a bus;
  bullet time, which now stays in VR; the game's shot of a crash, on the flat screen without its
  black bars over your view; and a gamepad paired to the headset (8BitDo SN30 Pro+): every button,
  stick and trigger. That gamepad's rumble works in its own test (`--rumble-test`).
- **Tried once, not working yet:** `hide_clothes`. Only 1 of 43 items came off.
- **Measured in the log, in play:** `ready_pictures`. With it on, the headset's own loop held its
  90 frames a second while the game drew at 25 to 40; turned off in the same session it fell to
  about 75. `queue_high` was on as well and did not do this by itself.
- **Builds only, not yet seen in a headset:** steering with a grip on the wheel in the Steam Frame
  layout, `body_shown` as `"arms"` or `"torso"`, `ui_dash`, `stereo_car_far`; the game's own rumble
  on the gamepad paired to the headset; Gamepad mode's fast turn and free look (`pad_look`); `body_with_view` in Motion mode;
  `veh_calm_entry`; `veh_entry_view`; `veh_ride`; `veh_entry_hide`; `veh_lean_hide`; the sharper view while turning (`square_turn_need`);
  `stereo_quick`, only measured on recorded pictures; and `stereo_thin`, `stereo_fill_wide` and
  `stereo_knee`, which are tests and off.

Nothing else on this page is a claim that it was tried in a headset.

## Troubleshooting

The logs say what the mod found and did: `vivr_host.log` in the mods folder, and `vivr.log` in
the mods folder or in `<game>\mods\`. Keep both for a bug report, and take your user name out of
any paths in them first.

These lines in `vivr_host.log` show the Steam Frame parts are on:

```
settings: frame_controller=true
headset: XR_VALVE_frame_controller_interaction enabled (frame_controller)
headset: the Steam Frame controllers' own layout is in use: direction pad, bumpers = LB / RB, View = Back, Menu = Start
pad: the Steam Frame layout: sticks, triggers, bumpers, A B X Y, direction pad, View and Menu go to the game as they are; the grips are the hands' (holsters, things to take, the steering wheel)
pad: in a vehicle: the pad drives as it is (triggers, left stick); a grip closed on the wheel steers it by hand
pad: the wheel is held by the right hand
hud: the radar is on the vehicle's dash (ui_dash)
```

Seen on the setup under [Status](#status):

- **The controllers reach the game only while the headset is worn and the Steam menu is closed.**
  With the Steam menu open the game is shown but has no focus.
- **The game closed with an access violation when VR came on** until `postfx = false` was set in
  `vivr.toml` and motion blur was turned off in the emulator's own settings. With both it stays
  up. The cause is likely, not proven.
- **The VR menu saves into `mods\vivr` in the game's folder** and cannot make the `mods` folder
  itself: if the log says "can't create the mod's folder", create an empty `mods` folder there.
- **Larp More Better (0.9.1) does not work with the mod.** It loads the DLLs, but that build has
  the game baked into the emulator and none of the mod's hooks find what they look for, so
  nothing is shown in the headset.
- **Picture size.** The game's output is one picture per eye-shaped view, so a 16:9 size wastes
  rows: 2560x1440 looked soft. A 3:2 size such as 2160x1440 or 2880x1920 (the launcher's
  "Smooth" profile) fits better; the emulator only takes sizes from its own list. On this PC the
  game gave about 36 pictures a second in VR at 2560x1440 with DLSS at 0.58, and about 27 at
  2880x1920 with DLSS at 0.5: playable, not smooth.

The play guide has a table for [other problems](docs/GUIDE.md#if-something-goes-wrong).

## Building

[Rust](https://rustup.rs) (stable) with the MSVC toolchain (Visual Studio Build Tools, "Desktop
development with C++"). Each crate is its own workspace: build it from its own folder.

```bat
cd vivr       && cargo build --release   & rem -> target\x86_64-pc-windows-msvc\release\vivr.dll
cd vivr_hud   && cargo build --release   & rem -> target\x86_64-pc-windows-msvc\release\vivr_hud.dll
cd vivr_host  && cargo build --release   & rem -> target\release\vivr_host.dll
cd launcher   && cargo build --release   & rem -> target\release\GTA6-VR.exe (optional)
```

`scripts\build_all.cmd` builds the three DLLs. With `LARP_DIR` set to your larp folder it also
copies them to `%LARP_DIR%\bin\mods\`, with the example settings where there are none yet. With
`ONLY_BUILD=1` it copies nothing.

Tests, and the rules of the project, are in [CLAUDE.md](CLAUDE.md#build-and-test). To help, read
[CONTRIBUTING.md](CONTRIBUTING.md).

## How it is put together

| Part | What it is | What it does |
|------|------------|--------------|
| `vivr_host/` | `vivr_host.dll`, loaded by the emulator from its mods folder | Runs the OpenXR session on the emulator's D3D12 device, sends the game's picture to the headset with the head pose it was drawn with, gives the controllers to the game as an Xbox pad, and loads the two game mods below. |
| `vivr/` | `vivr.dll`, a game mod | Inside the game: camera, body, arms, weapons, vehicles, the VR menu. |
| `vivr_hud/` | `vivr_hud.dll`, a game mod, optional | Shrinks the game's HUD movies to the centre for the headset. |
| `launcher/` | `GTA6-VR.exe`, optional | Writes settings and starts the game on VODKA and Vodka Continued. |

The host and the mod talk through two shared-memory blocks, described in
[`docs/PROTOCOLO_POSE.md`](docs/PROTOCOLO_POSE.md). The plan and the lessons from other VR mods
are in [`docs/PLAN_VR.md`](docs/PLAN_VR.md). Both are in Spanish. Game memory addresses in the
code are for game build **1.0.2.1** only.

## Licence and credits

GPL-3.0-or-later, as the original (see [LICENSE](LICENSE)). The mod is the work of the authors
of [vilaherba-design/gta6-vr](https://github.com/vilaherba-design/gta6-vr); this project builds
on it. Third-party code and where ideas came from: [THIRD_PARTY.md](THIRD_PARTY.md).

This is an unofficial fan project, not affiliated with or endorsed by Rockstar Games, Take-Two
Interactive or Valve. GTA and Grand Theft Auto, and Steam and Steam Frame, are their owners'
trademarks.
