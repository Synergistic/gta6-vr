# GTA VI VR for the Steam Frame

Open the door, sit down behind the wheel, and watch the street glide past your window. You are inside
GTA VI: your head is the camera, your hands are the character's hands, and the gun shoots where you
point it.

<p>
<img src="docs/guide/car-photo.jpg" alt="From the driver's seat: both hands on the steering wheel, palm trees and a parked truck outside" width="49%">
<img src="docs/guide/two-hands-photo.jpg" alt="On a beach, a pistol held with both hands" width="49%">
</p>

*Pictures from the original mod's play guide. In the headset the game's HUD is on a panel of its own
and the radar is on your wrist.*

This is a VR mod for a **Valve Steam Frame** streaming from a Windows PC with Steam Link and SteamVR. It is
tuned by playing on one, and this project has not tried it in any other headset. It is free software, an alpha,
and not the official mod. It grows out of [vilaherba-design/gta6-vr](https://github.com/vilaherba-design/gta6-vr), and it
would not exist without it: the way into the game, the body, the hands, the holsters, the reloading and the 3D
depth are the work of that project's authors. Thank you.

**On this page:** [What you get](#what-you-get) · [In numbers](#in-numbers) · [Controls](#controls) ·
[The VR menu](#the-vr-menu) · [What you need](#what-you-need) · [Install](#install) ·
[Start it](#start-it) · [Best settings to try first](#best-settings-to-try-first) ·
[Settings](#settings) · [Status](#status) · [Troubleshooting](#troubleshooting) ·
[Building](#building)

The [play guide](docs/GUIDE.md) has every control and menu page, with drawings
([guía en español](docs/GUIA.md)).

## What you get

Not all of this has been tried in a headset yet. [Status](#status) says what has, and what has not.

### The picture

- **Smoother motion.** The game draws about 30 pictures a second and the headset shows 90. The mod fills the
  frames between with the game's last pictures, moved by the depth and the motion the game worked out for them, so
  cars and streets glide. It shows the world about 20 thousandths of a second later, so that less has to be
  guessed. Your head is never late: all 90 frames follow it.
- **Real depth from one picture.** The game draws once. The mod makes a picture for each eye from it and its
  depth, and you choose how deep.
- **Sharp where you look.** With "Sharp middle" on, DLSS gives full detail to one part of the view, and that part
  can follow your eyes. It uses the Frame's eye tracking, if you let SteamVR share it. Where you look is not
  saved, logged or sent. If it is sharp beside where you look, "Line up sharp spot" puts it right; only how far it was off
  is kept.
- **Pixels where they count.** The game draws the shape your eyes see, not a wide screen.
- **One clean eye.** The 3D leaves a faint halo round things. `clean_eye` gives your dominant eye the game's own
  picture, untouched, and leaves the halo to the other eye.
- **Cutscenes around you.** You stand inside the scene and look about. They can be on a flat screen instead.

<img src="docs/guide/smooth.svg" alt="Top: the game gives about 30 pictures a second and the headset shows 90; in between, the last picture is moved on and the car glides. Bottom: from one picture and its depth come a left and a right eye picture, in which near things move more than far ones" width="860">

This is not the emulator's frame generation. That one must stay **off**: its frames don't know where your head is.

### Driving

- **Calm getting in and out.** The character ducks, twists and climbs; your view goes to the seat in one slow
  movement, and out through the door the same way.
- **The same seat in every car.** The mod finds the steering wheel and puts your eyes at the same height over it.
  Set the height once.
- **A steady ride.** The fast shaking of a bumpy road is kept out of your view. Hits reach it slowly and small, and
  it stays level when the car tips over. Climbing out of a car on its side, the picture is dark until you are down.
- **Hands on the wheel.** Your hands hold the wheel and turn with it. A short press of a grip frees that hand, and
  another puts it back.
- **Locked cars.** With a slim jim, or the phone that copies a key, your view goes to one good place and stays still
  until the door opens. If you like, copy the key by moving the phone in your hand before the door, and hotwire
  the car by taking a red and a green wire and holding their ends together (menu > Gestures; both off as they come).
- **Or from outside.** Third person in vehicles, on foot, or both, with your head still free to look around.

### Hands and weapons

Arms and fingers follow your controllers. Most of the gestures come from the original mod:

| To | Do this |
|----|---------|
| Draw or put away a weapon | Reach for it on your body and press the grip |
| Reload | Take a magazine from your belt and bring it to the gun |
| Work the gun | Pull the slide or the bolt, pump the shotgun, open the barrels |
| Steady a gun | Bring your other hand to it |
| Use a sniper rifle | Bring the scope to your eye |
| Throw | Hold the trigger, swing your arm, let go |
| Fight up close | Punch, or swing a knife or a bat |
| Use the world | Push doors, pick things up, climb ladders hand over hand |
| Get into a car | Close a grip on a front door's handle, or press the game's button |
| Steer | Close a grip on the wheel and turn it |

<img src="docs/guide/holsters.svg" alt="Where the weapons are: long guns over the shoulders, pistols at the hips, melee weapons and throwables at the chest" width="640">

<img src="docs/guide/reload.svg" alt="Reloading: left hand down to the belt, magazine up, into the gun" width="640">

Each gesture can be turned off, and the game's button does it then. You see only your hands as it comes; "Body
shown" has more of you, up to the whole body.

### Comfort

- **Turning:** smooth at a speed you choose, or in steps of 15 to 90 degrees. Pull the right stick back to look
  behind you.
- **Standing or sitting:** crouch, lean and take real steps, or turn on "Play seated".
- **Your size:** one calibration with your arms out measures your height and your arms.
- **Falls:** knocked down, your eyes go down calmly and never under the ground.
- **Your own light:** hold the time of day and the weather, if you like it that way.

## In numbers

From the mod's own logs on our test PC. The game's picture was 2880x1800, with DLSS at half scale and Ray
Reconstruction (model D) on. Your PC will give other numbers.

| What | On our test PC |
|------|----------------|
| Pictures the game draws in VR | typically 29 a second, mostly 26 to 32 |
| Pictures the headset shows | 90 a second |
| Headset frames that came late | 28 of 381,000, in 70 minutes of play |
| Automatic tests | over 1,300, for the maths, the settings and the picture |

## Controls

**The Frame's own controllers** are the game's Xbox pad, button for button. The grips are never a button: they
are your hands.

<img src="docs/guide/frame-controllers.svg" alt="The Steam Frame controllers: triggers LT and RT, bumpers LB and RB, sticks with L3 and R3, direction pad, A B X Y, View and Menu; the grips are your hands" width="860">

| Press | For |
|-------|-----|
| Left bumper, held | The weapon wheel |
| Both sticks, a moment | Bullet time |
| Menu button, short | The game's pause |
| Menu button, held for half a second | The VR menu |
| Both sticks, held for half a second | The VR menu too, unless you leave them to bullet time (`menu_open`) |

**A gamepad** plays too, with the view still on your head. Set "Controls" to Gamepad: the hand gestures are off
and the game aims with the right stick. A pad on the PC works as it is. A Bluetooth pad paired to the headset works,
rumble included, with [a small program](tools/headset_pad/README.md) that sends its buttons over your home
network, signed with your own key.

## The VR menu

It is in the game, in front of you, and as an app on the game's phone. Changes apply at once and are saved. The
direction pad moves, **A** chooses, **B** goes back, and you can walk, drive and shoot with it open.

| Page | What is there |
|------|---------------|
| VR (the first page) | VR on, Recenter, the pages below, and Exit game |
| Picture | 3D depth and its strength, smoother motion, the sharp middle and its lining up, width and height of the view, Steam Frame defaults |
| Driving | Seat height and distance, steady ride, calm steering, first or third person, forget seats |
| On foot | First or third person, smooth or snap turning and its speed, body follows view |
| Gestures | What your hands do: steer, reload, copy a key, hotwire, pick up, throw, hit, doors, climb, aim the WAiNK car scanner |
| Hands, weapons | Two-handed weapons, virtual stock, aim dot, how much of your body you see, hands at real size |
| Weapon in hand (in Hands, weapons) | Moves and turns the weapon you hold; each one keeps its own |
| Settings | Motion or Gamepad, Calibrate, play seated, menu size, time and weather, fill up ammo |
| Radar and HUD (in Settings) | Where the HUD floats, its size and brightness, the radar on your wrist or on the dash |
| Tests | What is being tried now: one press changes it, "All back to normal" undoes it |

What nobody changes while playing is in the launcher and in the settings files. The guide explains
[every row](docs/GUIDE.md#the-vr-menu).

## What you need

- GTA VI **build 1.0.2.1** and no other, legally dumped by you, already running on the emulator. **This
  repository does not and will not contain any game files, dumps, keys or emulator binaries.**
- An emulator of the larp family that loads mods from its `mods` folder: larp, VODKA or Vodka
  Continued. This project is played on Vodka Continued.
- A Valve Steam Frame with its controllers, connected to the PC with Steam Link, and SteamVR set as
  the OpenXR runtime.
- A Windows PC. The 3D depth needs DLSS as the emulator's upscaler. Without it both eyes see the same
  picture.
- [Rust](https://rustup.rs), to build the mod. There are no prebuilt releases of this project.

The original's layout for Quest Touch controllers is still in the mod, but this project has only been
played on a Steam Frame.

## Install

1. [Build](#building) the three DLLs.
2. Copy these six files into the emulator's mods folder:
   `vivr.dll`, `vivr_hud.dll`, `vivr_host.dll`, and the settings files
   [`vivr.toml`](vivr/vivr.toml), [`vivr_hud.toml`](vivr_hud/vivr_hud.toml) and
   [`vivr_host.toml`](vivr_host/vivr_host.toml).
   - larp: `<larp>\bin\mods\` (create it if it is not there).
   - VODKA and Vodka Continued: the `mods` folder beside `vodka.exe` or `vodka-continued.exe`.
3. If an older copy of the mod is there, replace all three DLLs. They have to match each other.
4. In SteamVR's settings, make SteamVR the OpenXR runtime.

To uninstall, delete those files.

**With the launcher** (optional, for VODKA and Vodka Continued): build `GTA6-VR.exe` in `launcher/` and
put the six files in a `mods` folder beside it, not in the emulator's. It checks your setup, has a page
for each group of settings, and starts the game with what VR needs, in English or Spanish. The guide
[describes it](docs/GUIDE.md#the-launcher-vodka).

## Start it

1. Put the headset on, connect to the PC with Steam Link, and only then start the game.
2. Start it with the emulator's frame generation **off**. On VODKA and Vodka Continued, the launcher and
   `scripts\play_vr_vodka.cmd` (set `VODKA_DIR` and `GTA6_DIR` first) do that for you. On larp, turn it
   off in the emulator's F10 menu and use `scripts\play_vr_larp.cmd` (`LARP_DIR` and `GTA6_DIR`). You
   first see the game on a flat screen.
3. Once you can walk, hold the **Menu button** for half a second. Choose "VR on", look straight ahead
   and choose "Recenter".
4. The first time, choose Picture > "Steam Frame defaults", and then Settings > "Calibrate". Press **A**, stand
   straight with your arms out to the sides, and hold still for 4 seconds.

On a keyboard: **Numpad0** turns VR on and off, **Numpad5** recenters, **Ctrl+Alt+M** opens the VR menu.
Every key can be changed in a `[keys]` section of `vivr.toml`, for example `toggle = "Ctrl+Alt+V"`.

## Best settings to try first

The mod comes set as it was liked best in the headset. What is left depends on your headset, your eyes or
your card. All but Ray Reconstruction changes while you play.

| Setting | Where | What you get |
|---------|-------|--------------|
| "Steam Frame defaults" | Picture | Draws only what you can see in a Steam Frame, with full detail where you look. For the second, turn on "Share eye tracking data to other apps on this PC" in SteamVR's Steam Link settings, then start SteamVR and the game again. |
| Ray Reconstruction, model D | The emulator's settings, or `LARP_RR=1` and `LARP_RR_PRESET=D` before you start it | The calmest hair, trees, signs and reflections of the models we tried. It costs us 2 to 3 pictures a second. |
| "Depth strength" | Picture | It comes at 0.4. 1.0 is real life; lower is flatter, with less of a halo round things. |
| `clean_eye = "right"` or `"left"` | `vivr_host.toml` | The halo stays out of your dominant eye: the one you aim with. |
| `ready_pictures = true` | `vivr_host.toml` | A steadier 90. In one session the headset held 90 a second with it on, and fell to about 75 with it off. |
| "Reload by hand": Only by hand | Gestures | On foot the game stops reloading for you. |

If the far sides or the top look black, raise the width or height of the view in Picture, or the
top of it in the launcher.

## Settings

The VR menu and the launcher write the settings for you. Edit the files for what they don't have; they explain
their lines. If a setting named here has no line yet, add one: in `vivr.toml`, under `[mod]`.

| File | Where | What |
|------|-------|------|
| [`vivr_host.toml`](vivr_host/vivr_host.toml) | Beside the DLLs | Picture, 3D depth, HUD panel, controllers. Most of it changes as soon as you save the file, with the game running. |
| [`vivr.toml`](vivr/vivr.toml) | Beside the DLLs | Camera, body, arms, weapons, vehicles, keys. |
| [`vivr_hud.toml`](vivr_hud/vivr_hud.toml) | Beside the DLLs | The optional HUD mod. |
| `settings.toml` | `<game>\mods\vivr\` | What the VR menu saves for the mod. It wins over `vivr.toml`. |

Some that players ask for, with the value each comes with:

| Setting | File | What it does |
|---------|------|--------------|
| `control_mode` (`"motion"`) | `vivr.toml` | `"gamepad"`: the game's own buttons, no hand gestures. |
| `camera`, `veh_camera` (`"first"`) | `vivr.toml` | `"third"`: from behind the character, or from behind the vehicle. |
| `third_stick` (`"smooth"`) | `vivr.toml` | On foot seen from behind, the right stick goes round the character like the game's own camera. `"steps"`: a flick is 45 degrees. `"off"`: only your head looks. The other `third_*` lines tune it. |
| `turn_rate` (60), `snap_turn` (0) | `vivr.toml` | How fast you turn, in degrees a second; or turn in steps of this many degrees. |
| `veh_eye_up`, `veh_eye_forward` (0.02, 0.10) | `vivr.toml` | Your seat, in metres. The height is added to the one the steering wheel gives. |
| `veh_ride` (`"high"`), `veh_calm_view` (on) | `vivr.toml` | How much of a rough road, and of hits and rollovers, is kept out of your view. |
| `veh_out_dark` (on) | `vivr.toml` | `false`: you see the climb out of a car on its side. |
| `crash_cinematic` (on) | `vivr.toml` | The game's slow-motion shot of a hard crash, on a flat screen. `false`: you stay in first person. |
| `holster`, `hand_throw`, `fists` (on) | `vivr.toml` | `false`: the weapon wheel, the game's own throw, its own punches. |
| `grab_by_hand` (on) | `vivr.toml` | Getting in by the door's handle: open, empty cars. `"all"`: every car. `false`: the button only. |
| `key_by_hand`, `wires_by_hand` (off) | `vivr.toml` | `true`: you copy a car's key, and hotwire, with your hands and not with the sticks. |
| `first_shot_fast` (on) | `vivr.toml` | On foot a light pull or a quick tap of the trigger shoots. `false`: as the game has it. |
| `body_shown` (`"hands"`) | `vivr.toml` | How much of your character you see: `"none"`, `"hands"`, `"forearms"`, `"arms"`, `"torso"` or `"full"`. |
| `phone_app` (on) | `vivr.toml` | The VR menu as an icon on the game's phone. `false`: nothing of it is put into the game. |
| `menu_walk` (on) | `vivr.toml` | `false`: the game gets nothing while the VR menu is open. |
| `menu_open` (`"both"`) | `vivr_host.toml` | `"button"`: only the Menu button opens the VR menu, and both sticks are bullet time at once. |
| `move_between` (`"wait_always"`) | `vivr_host.toml` | Smoother motion. `"all"`: nothing waits and more is guessed. `"false"`: off. |
| `move_dir` (`"head"`) | `vivr_host.toml` | `"hand"`: walk where your left hand points. |
| `net_pad` (off), `net_pad_key` | `vivr_host.toml` | The gamepad paired to the headset. The key is a secret: take it out before you give the file to anyone. |

The [play guide](docs/GUIDE.md#settings-files) covers the rest.

## Status

"Played" means by one player on one setup: a Steam Frame over Steam Link on home Wi-Fi, SteamVR, Windows 10, Vodka
Continued, game build 1.0.2.1. The very newest changes have only been started with a simulated headset
(`tools/practice_xr`); they are in the second and third list. What is in no list is not claimed to be tried.

**Played in the headset, and good:**

- Picture: smoother motion, the sharp part that follows your eyes and lining it up, one clean eye with the 3D
  depth, thin posts that stand still, whole power lines beside the sharp part, bullet holes in car windows, the street
  through the left side window at speed, shadows of cars on the road.
- Vehicles: steady ride, calm steering, calm getting in and out, hotwiring from inside with the sticks, the same seat
  height by the steering wheel, hands on the wheel, fewer jolts in a truck (`veh_calm_view`).
- Locked cars: the still view at the lock, the key and the wires, and a key copied by moving the phone
  (`key_by_hand`).
- On foot: smooth turning at a chosen speed, steadier hands, a crouch on one short press, only the hands shown, the aim
  dot in the world.
- Third person on foot and in cars, with its smooth right stick; the crash shot; bullet time in VR.
- The phone: the VR menu on it, the phone in your hand in a car, no black picture as it comes out, and the WAiNK
  car scanner aimed by hand, also at cars some 25 m away.
- Controls: the Frame's controllers as a pad, a gamepad paired to the headset with the game's rumble, playing on with
  the VR menu open, fill up ammo.

**Played once, and changed since. The new form is not confirmed:**

- A hotwire with your own hands (`wires_by_hand`, off): it started a car, but the wires hung in awkward places.
- The view at a safe (`safe_view`): good, and since then moved nearer to the keypad.
- The dark climb out of a car on its side (`veh_out_dark`): a little long; it is shorter now.
- The trigger (`first_shot_fast`): a quick tap after a pause was lost; now it is held until the shot.
- WAiNK's ring (`phone_aim_ready`): it went green before the scan was possible.
- A car that locks you in and drives off: the view jumped; it stays in the seat now.
- Turning in third person (`third_turn_rate`): a touch fast; slower now.

**Built and tested by program only:**

- Most of the hand gestures with the Frame's controllers, steering with a grip among them. They are the original
  mod's, and were not tried again.
- Getting in by the door's handle (`grab_by_hand`), calm falls and eyes above the ground (`fall_calm`, `eye_ground`),
  the clear picture when out of breath (`no_breathless_blur`), and no glasses, masks or hats before your eyes.
- The VR menu in its present ten pages, with fewer rows than before.
- In vehicles: the distance to the steering wheel (`veh_eye_reach`), the view that sets off as soon as you press to get
  in (`veh_entry_soon`), seats kept for the next time (`veh_seat_keep`), the short dim from third person
  (`veh_third_dim`), smoother motion above 200 km/h.
- Only the hands drawn at a car's lock (`veh_tool_hands_only`), and a hand that goes over to the phone once
  (`phone_hand_calm`).
- In use, but not judged: hands at real size (`drawn_size`), the radar on the dash (`ui_dash`, off).

**Better, but not finished:** the outline of people who walk by, the street through the right side window at speed, your
own shadow on the ground, black at the edge in very fast head turns.

**Known limits:**

- The game draws one picture, and two eyes are made from it by depth. What was hidden behind a near thing has to be
  filled in, so there is a faint halo at edges. More depth makes more of it.
- The shadow round the tyres of moving cars flickers, and dark wheel arches can show some ghosting.
- Trees can turn from a dark ball into leaves as you come near. A lower draw distance in the emulator makes it worse.
- With more of the body than the hands shown, a long sleeve can still stretch for a moment.
- The graphics card is the limit: everything above is work on top of a heavy game.
- Only game build 1.0.2.1. On another build the mod does not find what it looks for.
- It is an alpha. Expect faults and the odd crash.

## Troubleshooting

| Problem | Try this |
|---------|----------|
| Nothing in the headset | Connect with Steam Link before you start the game. Check that SteamVR is the OpenXR runtime and that `vivr_host.dll` is in the mods folder. |
| The controllers do nothing | Keep the headset on and close the Steam menu. While it is open the game is shown but gets no buttons. |
| The picture shakes or doubles | Turn off frame generation in the emulator. |
| The picture is soft | Use the sharpness rows [above](#best-settings-to-try-first). A 16:9 size wastes rows that your eyes never see: 2560x1440 looked soft to us, 2880x1800 with DLSS at half scale is what we play. The emulator only takes sizes from its own list. |
| The game closes as VR comes on | Set `postfx = false` in `vivr.toml` and turn motion blur off in the emulator. That cured it on our test PC; why is not proven. |
| The VR menu does not keep its settings | If `vivr.log` says "can't create the mod's folder", make an empty `mods` folder in the game's folder. |
| A seat came out wrong | Menu > Driving > "Forget seats": each car is measured anew. |
| You use Larp More Better 0.9.1 | The mod does not work with it: nothing shows in the headset. |

There is more in the guide, under [If something goes wrong](docs/GUIDE.md#if-something-goes-wrong).

For a bug report, keep `vivr_host.log` (in the mods folder) and `vivr.log` (there or in
`<game>\mods\`), and take your user name out of any paths in them first. These lines in
`vivr_host.log` show that the Frame's controllers are in use:

```
headset: XR_VALVE_frame_controller_interaction enabled (frame_controller)
headset: the Steam Frame controllers' own layout is in use: direction pad, bumpers = LB / RB, View = Back, Menu = Start
```

Please report this project's problems here, not to the original mod's authors.

## Building

You need [Rust](https://rustup.rs) (stable) with the MSVC toolchain: Visual Studio Build Tools, "Desktop
development with C++". In a command prompt, in the repository's folder:

```bat
set ONLY_BUILD=1
scripts\build_all.cmd
```

This builds the three DLLs and copies nothing. On larp, set `LARP_DIR` to your larp folder in place of
`ONLY_BUILD`, and the script also puts them, and the settings files that are not there yet, in
`%LARP_DIR%\bin\mods\`.

Each part can also be built by itself, with `cargo build --release` in its own folder:

| Folder | What you get | What it does |
|--------|--------------|--------------|
| `vivr/` | `target\x86_64-pc-windows-msvc\release\vivr.dll` | The mod inside the game: camera, body, arms, weapons, vehicles, the VR menu |
| `vivr_hud/` | `target\x86_64-pc-windows-msvc\release\vivr_hud.dll` | Fits the game's HUD to the headset (optional) |
| `vivr_host/` | `target\release\vivr_host.dll` | Loaded by the emulator: runs the headset, makes the eyes' pictures and those in between, gives the controllers to the game, loads the two mods above |
| `launcher/` | `target\release\GTA6-VR.exe` | The launcher (optional) |
| `tools/practice_xr/` | `target\release\practice_xr.dll` | For developers: a simulated headset, to start the game in VR with nobody wearing one |

It is nearly all Rust, with a little HLSL and C++. Every hook checks what it finds in the game first. If it is
not what was expected, the mod writes a line in the log and leaves the game alone.

To help, read [CONTRIBUTING.md](CONTRIBUTING.md). Tests and the project's rules are in
[CLAUDE.md](CLAUDE.md#build-and-test). Two documents in Spanish go deeper: how the parts
[talk to each other](docs/PROTOCOLO_POSE.md), and [the plan](docs/PLAN_VR.md) with lessons from other VR
mods.

## Licence and credits

GPL-3.0-or-later, as the original (see [LICENSE](LICENSE)).

- [vilaherba-design/gta6-vr](https://github.com/vilaherba-design/gta6-vr) and its contributors made the
  mod that this one is built on, from their release 0.9.209. If you play on a Quest 3, go there first.
- [VIper](https://github.com/viper-community/viper) is what lets a mod live inside the game.
- [larp-vr](https://github.com/egaliTechnology/larp-vr) and
  [LarpCity VR](https://github.com/Rivas1985/larp-vr) shared code and ideas under the same licence.

Every piece of code and idea from elsewhere is listed in [THIRD_PARTY.md](THIRD_PARTY.md).

This is an unofficial fan project, not affiliated with or endorsed by Rockstar Games, Take-Two
Interactive or Valve. GTA and Grand Theft Auto, and Steam and Steam Frame, are their owners'
trademarks.
