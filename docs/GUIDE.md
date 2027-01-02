# Play guide

*[Español](GUIA.md)*

How to turn VR on, set it up and play, with a Valve Steam Frame connected to the PC through Steam
Link and SteamVR. To build and install the mod, see the [README](../README.md#install).

This guide started as the original mod's play guide, which is written for Quest controllers and
Virtual Desktop. Here the Steam Frame controllers come first, and the original's layout for Quest
Touch controllers is in [its own section](#quest-touch-layout). What has been tried in a headset
on a Steam Frame, and what has only been built, is listed under
[Status](../README.md#status) in the README; the rest of this guide says what the mod does, not
that it was tried again on a Steam Frame.

<img src="guide/start.svg" alt="Four steps: connect the headset, start the game with GTA6-VR.exe, turn VR on with Numpad0, look ahead and recenter with Numpad5. The drawing says Virtual Desktop in the first step" width="900">

*The drawing is the original mod's and says Virtual Desktop in its first step. With a Steam Frame
that step is Steam Link: connect the headset first, then start the game.*

**In this guide:** [Before you start](#before-you-start) · [The launcher](#the-launcher-vodka) ·
[Turning VR on](#turning-vr-on) · [Steam Frame controllers](#steam-frame-controllers) ·
[Gamepad](#playing-with-a-gamepad) · [Weapons](#weapons) · [Throwing and picking up](#throwing-and-picking-up) · [Doors](#doors) ·
[Car](#in-a-car) · [Third person](#third-person) · [Aircraft and parachute](#in-the-air) · [Ladders](#ladders) ·
[Phone and food](#phone-food-and-water) · [Your body](#your-body-in-the-room) ·
[Keyboard](#keyboard-numlock-on) · [VR menu](#the-vr-menu) · [Settings files](#settings-files) ·
[Quest Touch layout](#quest-touch-layout) · [Known problems](#known-problems) ·
[If something goes wrong](#if-something-goes-wrong)

## Before you start

- **The mod:** the three DLLs and their settings files are in the emulator's mods folder, as the
  [README](../README.md#install) says.
- **Emulator settings (F10):** frame generation **off**. Generated frames have no head pose and
  make the picture shake. HDR **off** too; on VODKA and Vodka Continued the mod starts the game
  without HDR by itself (`hdr_off` in `vivr_host.toml`). Don't use larp's own first-person view
  (F7) in VR.
- **Headset:** put it on and connect it to the PC with Steam Link **before** starting the game.
  SteamVR must be the active OpenXR runtime (you set it in SteamVR's settings).
- **Keyboard:** NumLock **on** (the mod's keys are on the numpad). You can play without a
  keyboard: VR on, recentering and the settings are in the VR menu, which the controllers open.
  Every key can also be changed in a `[keys]` section of `vivr.toml` and `vivr_hud.toml`, for
  example `toggle = "Ctrl+Alt+V"` and `recenter = "Ctrl+Alt+R"`.
- **Clothes:** with the body drawn (VR menu > Hands, weapons > "Body shown"), a short-sleeved top looks best
  for now (a long sleeve can stretch for a moment).

## The launcher (VODKA)

`GTA6-VR.exe` is optional. It starts the game with what VR needs, without changing VODKA (except
DLSS 5, below). It works with `vodka.exe` and `vodka-continued.exe`, and comes in English and
Spanish, following Windows. Build it with `cargo build --release` in `launcher/`. It reads the
DLLs and the settings from a `mods` folder beside itself, so nothing is copied into the emulator.

<img src="launcher.png" alt="The launcher: checks, picture quality, 3D mode and the Play in VR button. In this picture the Headset line says Virtual Desktop" width="640">

*The picture is the original mod's. Its Headset line names the active OpenXR runtime: there
Virtual Desktop, with this setup SteamVR.*

- **Green, yellow, red:** ready, playable with something missing, or something to fix first.
- **DLSS:** how large the game draws before DLSS enlarges it. Balanced is the
  recommended one.
- **Profile:** Most detail leaves the picture as you have it. Smooth draws that VR session at
  2880x1920 instead of 3840x2160: a few more frames per second for slightly softer leaves and
  distance. Your game without the headset does not change.
- **3D > Normal:** one picture for both eyes, with depth worked out from it.
- **3D > Alternate eyes (experimental):** the game draws one eye at a time, for truer depth. It moves
  more smoothly with PureDark's add-on: press **Download PureDark** (9 MB, from its author's GitHub
  page). The choice is applied each time you press Play.
- **Other mods:** also load the mods in VODKA's own `mods` folder. Take any older `vivr` files out of
  it first.
- **DLSS 5:** if it is on in VODKA, the launcher turns it off for that VR session only. It puts the setting
  back as soon as the game has read it; if something closes badly before that, it does so the next time you
  open the launcher. To keep it on in VR too, set `"dlss5": true` in `gta6-vr.json` with the launcher closed.

### Settings in the launcher

The list on the left has a page for each part of the mod: Picture, HUD and radar, Controllers, Body and view,
Weapons, World and vehicles, and Advanced. You can also type a word in **Find a setting**.
The camera on foot is in Body and view, the one in vehicles in World and vehicles, and the kind of
controls and the gamepad paired to the headset in Controllers. That gamepad's secret key is not shown
there: you write it in `vivr_host.toml` yourself.

<img src="launcher-settings.png" alt="The Weapons page of the launcher, with switches, bars and choices" width="640">

- **Saved automatically**, in the same files the in-game VR menu uses, so both show the same values.
- **The arrow beside a setting** puts back the value the mod comes with. **Reset this page** does it for the
  whole page, except your height and arm length. **Undo**, at the bottom, takes back the last change.
- **With the game open**, picture and HUD settings change at once. Those the game only reads when it starts are locked until you close it.
- The first time it changes a file, it keeps a copy of it as `<file>.antes-launcher`.

## Turning VR on

1. Start the game: with the launcher, with `scripts\play_vr_vodka.cmd` (VODKA and Vodka Continued;
   set `VODKA_DIR` and `GTA6_DIR` first) or `scripts\play_vr_larp.cmd` (larp; `LARP_DIR` and
   `GTA6_DIR`), or from the emulator as usual. In the headset you first see the game on a big flat
   screen.
2. Once you are playing, hold the **Menu button, or both sticks
   pressed in, for half a second** to open the VR menu and choose **VR on**. On the keyboard: **Numpad0**. The view is now your
   head. In a cutscene, or while the game shows something with a camera of its own, one press is
   enough: VR comes on by itself a moment after it ends (the row says "waiting" meanwhile, for up to
   3 minutes). Press again to cancel. If the picture stays stuck in such a camera, one more press
   right after cancelling forces VR on.
3. Stand (or sit) the way you will play, look straight ahead and choose **Recenter** in the menu
   (on the keyboard: **Numpad5**).
4. The first time: VR menu > **Settings** > **Calibrate**. Stand straight with your arms
   out to the sides (a T), press **A** and hold still until the message says it is calibrated. This sets your height and arm
   length so the body and hands fit you. If the arms still look short or long, measure from the
   tip of your shoulder to your wrist and set "Arm length" in the launcher, with
   the game closed.

<img src="guide/calibrate.svg" alt="Calibrating: stand straight with your arms out like a T, press A and hold still for 4 seconds" width="900">

In cutscenes you are inside the scene, in 3D: you see it from where it is filmed, look around with
your head, and every new shot starts in front of you. To see them on the flat screen instead, turn
off "Scenes in 3D" in the launcher. During phone calls, in shops and with other scripted cameras the
headset goes back to the flat screen by itself, and returns to VR afterwards.

## Controls

### Steam Frame controllers

<img src="guide/frame-controllers.svg" alt="The Steam Frame controllers: every button is the Xbox pad's of the same name, and the grips are your hands" width="760">

The mod asks SteamVR for the Steam Frame controllers' own layout
(`XR_VALVE_frame_controller_interaction`) and gives them to the game as an Xbox pad. Each control
is the pad's control of the same name, and the mod changes none of them. The grips are never a
button: they are your hands.

| Frame controller | In the game |
|------------------|-------------|
| Left stick | Walk (towards where you look; side and back step without turning). With `move_dir = "hand"` in `vivr_host.toml`: towards where the left hand points |
| Left stick pressed | L3 |
| Right stick | Turn (smooth, at the speed of menu > On foot > "Turn speed", or snap turn if you set it there). Pulled back: turn round ("Look back" in the launcher) |
| Right stick pressed | R3, for as long as you hold it |
| Left trigger | Aim (LT) |
| Right trigger | Shoot (RT) |
| Left bumper | LB. Held: the weapon wheel |
| Right bumper | RB: take cover, leave cover; eat, drink and dive while they are possible |
| A, B, X, Y (all on the right hand) | The pad's A, B, X, Y |
| Direction pad (left hand) | D-pad. Up: phone. Down, a touch: the radar and the bars; held: the game's markers in the world. It also moves the VR menu |
| View button (left hand) | View / Back (map) |
| Menu button (right hand) | Start (pause menu), as you let go. **Held for half a second: the VR menu** |
| Bumpers, in the pause menu | Previous / next tab |
| **Both sticks pressed for half a second** | **VR menu** |
| Grips | Your hands |

Your hands are the character's hands: the arms and fingers follow the controllers, and the
gun shoots where it points in your hand. With a grip you draw and put away weapons at the
holsters, take a magazine from the belt, pick things up and throw them,
move doors, climb ladders and hold the steering wheel. The sections below say how.

**The weapon wheel:** hold the left bumper and point with the right stick at what you want; the
right bumper changes between weapons and items. Let go of the left bumper to take it. The wheel
opens over the 3D view, on the game's panel; if you would rather have it on a flat screen, turn off
"Weapon wheel in 3D" in the launcher.

**The markers:** with the direction pad held down, each of the game's markers is drawn over its
place. Look at one to read about it. Setting it as the destination is the game's R3 (press the
right stick), and View shows it on the map. `markers_in_world = false` in `vivr_host.toml` puts
the markers back on the panel.

**B and bullet time:** B is the game's own B here, which crouches the character; you can also just
crouch yourself. Bullet time is the game's own L3+R3: both sticks pressed for a
moment; it starts as you let go. Keep them in for half a second and the VR menu opens instead. To have
both sticks for bullet time alone, starting at once: in the launcher, "Open the VR menu" > "Only the Menu button"
(`menu_open = "button"` in `vivr_host.toml`).

`vivr_host.log` says `headset: the Steam Frame controllers' own layout is in use` and
`pad: the Steam Frame layout: ...` once this layout is in use. `frame_controller = false` in
`vivr_host.toml` never asks SteamVR for it: the Frame controllers then reach the mod as if they
were Quest Touch ones, with the [Quest Touch layout](#quest-touch-layout).

### Playing with a gamepad

Menu > Settings > "Controls" chooses how you play:

- **Motion** (as it comes): with your hands, as the rest of this guide says.
- **Gamepad:** with the game's own buttons, on the Steam Frame controllers held as a pad or on a real
  gamepad. Every hand gesture is off (holsters, reloading, throwing, doors, the steering wheel...), and
  the game aims with the right stick; a dot shows where. The view still follows your head. Your
  gesture settings are kept for when you go back to Motion.

On foot, Gamepad mode walks, runs and turns just as Motion mode does: the stick goes where you
look. An option changes that ("Look around while running" in the launcher, off as it comes):

- **Running:** while you hold the left stick you can look around and keep running the same way. The
  right stick bends the path.
- **Standing:** the body turns quickly to where you look, so the next push of the stick goes there.

*The fast turn and the free look have only been built so far: not yet tried in a headset.*

"Body follows view" (menu > On foot; as it comes, on in Gamepad mode, where it was tried in a headset and preferred, and off in Motion mode; "On" or "Off" set it for both) holds the body to where you look while you walk with empty hands, as it is with a weapon in your hands, so ahead goes that way at once; sprinting stays the game's own.

**A gamepad paired to the headset:** Steam Link does not pass it on to the PC during VR. A small
program on the Steam Frame sends it over your home network instead, and brings the game's rumble back.
[Its own page](../tools/headset_pad/README.md) says how to set it up. On the PC, in `vivr_host.toml`:
`net_pad = true`, and in `net_pad_key` the key the headset shows. That key is a secret: take it out
before you give the file to anyone. `net_pad_rumble` is how strong it shakes (0 to 1). *Tried with an
8BitDo SN30 Pro+: every button, stick and trigger works, and so does the game's rumble.*

### Weapons

<img src="guide/holsters.svg" alt="Where the weapons are: long guns over the shoulders, pistols at the hips, melee weapons and throwables at the chest" width="900">

- **Draw a weapon:** take your hand to where the weapon is carried and press the grip:
  pistols at the hips (first one right, second one left), long guns over the shoulders, the rest
  (melee, throwables) at the chest. The controller buzzes when your hand is in a holster. The right hip is
  for the right hand only. `holster = false` in `vivr.toml` turns the holsters off: you then draw
  with the weapon wheel.
- **Put it away:** take the weapon back to its place (or an empty one) and press the grip.

<img src="guide/two-hands.svg" alt="A long gun with the left hand under the barrel, and a pistol held with both hands" width="900">

- **Two hands:** bring your left hand to the gun (under the barrel on a rifle, next to the right
  hand on a pistol). It takes hold by itself and lets go when you move it away (menu > Hands, weapons > "Two-handed weapons").

<img src="guide/two-hands-photo.jpg" alt="A pistol held with both hands in the game" width="640">

<img src="guide/reload.svg" alt="Reloading: left hand down to the belt, magazine up, into the gun" width="900">

- **Reload by hand:** with the left hand, reach down to the belt and close the grip to take a magazine.
  Keep it closed and bring the magazine to the gun; open your hand on the way and you drop it. A ring shows where to go: amber means "over there", green means "you are there"
  ("Guide lights" in the launcher). One row sets how you reload, menu > Gestures > "Reload by hand": **Both** (as it
  comes: the game still reloads for you too), **Only by hand** (on foot it is all yours; in a vehicle the game reloads
  as always) or **Off** (only the game does).
- **Each gun its own way** (the same row; the launcher has each of these by
  itself, and the row then says "mixed" until you change it there; the magazine that drops is `mag_drops` in `vivr.toml`):
  - The empty magazine drops by itself. To drop one that is not empty, press **X**
    and take another from the belt.
  - A **pistol** loaded from empty: draw the slide back with your left hand.
  - A **rifle or submachine gun** loaded from empty: draw its handle back with your left hand.
  - A **pump shotgun**: after every shot, draw the pump back and push it ahead with your left hand.
  - **Shotguns and revolvers** take one round at a time.
  - A **double-barrel shotgun** opens: with your left hand on the barrels, close its grip and pull down
    fast. Put the shells in while it hangs open, and lift the barrels from below to shut it. It does not
    fire while open. **X** opens and shuts it too.
- **Light trigger:** on foot, with a loaded gun in your hand, a fifth of the trigger's way is enough to shoot
  (`first_shot_fast = false` in `vivr.toml`: about half way, as the game has it). Not in Gamepad mode. *Builds only
  so far.*
- **Fill up ammo** (menu > Settings): as many rounds as you can carry, for every weapon you have. *Builds
  only so far.*
- **Virtual stock:** a long gun held with both hands trembles less, as with its stock at your
  shoulder. Menu > Hands, weapons > "Virtual stock" says how much (Medium by default) or turns it off.
- **Straight bullets:** your bullets go exactly where the gun points, with no random spread.
  `no_spread` in `vivr.toml`, or the launcher ("Straight bullets"): 1 lets the pellets of shotguns spread, 0
  leaves the game's own spread.
- **Rifle scopes:** with a sniper rifle, bring it up to your eye and look along it: you see
  through the scope, and the bullet goes where the cross is. Lower the rifle to leave it.
  In the launcher "Scope zoom" goes from 2 to 10 times, and "Rifle scope" turns it off.
- **Fists:** on foot with empty hands, hold a trigger to close that hand and swing it fast to punch
  (`fists = false` in `vivr.toml` turns it off). The left trigger alone still talks, loots and
  locks on.
- **Knives and bats:** hold the right trigger and swing your arm fast to hit. Menu > Gestures > "Knives and bats"
  turns it off, and then the trigger attacks.
- **A weapon sits badly in your hand?** Take it, open the menu and go to Hands, weapons > "Weapon in hand": move it
  (ahead, up, right), turn it (muzzle up, to a side) or roll it, and you see it move. Each weapon keeps its
  own, also after you close the game. "Back to normal" undoes it.
- **Aim dot:** a dot where the bullet will hit, on as it comes. Ctrl+Numpad0 hides or shows it (also in the menu:
  Hands, weapons > "Aim dot"). On foot it lies on what the shot meets, as deep as
  that.

### Throwing and picking up

<img src="guide/throw.svg" alt="Throwing: hold the trigger, swing your arm, let go of the trigger" width="900">

- **Grenades and bottles:** hold the trigger, swing your arm and let go: they fly the way you throw
  them. With the hand still, the game throws as usual (menu > Gestures > "Throw by hand").

<img src="guide/pick-up.svg" alt="Picking things up: bring an empty hand, close the grip when it buzzes, swing and let go to throw" width="900">

- **Loose things:** bring an empty hand to something small. If the controller buzzes, close the grip to
  take it; swing and let go to throw it (menu > Gestures > "Pick things up").

### Doors

- **By hand:** put an empty hand on a door, close the grip when the controller buzzes, and pull or push. The
  door follows your hand. You can also push it with an open hand (menu > Gestures > "Doors by hand").
- Locked doors stay locked. Walking into a door still opens it, as always.

### In a car

<img src="guide/car-photo.jpg" alt="The view from the driver's seat, hands on the wheel" width="640">

- The view is the car's cabin; lean to look out of the window.
- **Where you sit:** if you look out at the top of the windscreen, lower menu > Driving >
  "Seat height" and recenter. "Seat forward" moves your eyes ahead or back.
- **The same height in every car:** once you sit at the wheel and look ahead, the mod sees where the
  steering wheel is and your eyes glide to the same height over it, whichever car it is. "Seat height"
  is added to that, so set it once; if you had tuned it before, start again from 0. It needs the 3D
  depth. To turn it off: "Seat height from the steering wheel" in the launcher (`veh_eye_wheel` in
  `vivr.toml`). The distance to the wheel is set the same way (`veh_eye_reach`). *The distance is built
  only so far: not yet tried in a headset.*
- **Each car's seat is remembered** for the next time you play (`mods\vivr\seats.txt`), once it was measured in some
  quiet driving. If one came out wrong: menu > Driving > "Forget seats". *Builds only so far.*
- **Getting in:** the view goes to the seat in one calm movement and waits there, instead of following
  the character's head (`veh_calm_entry = false` in `vivr.toml`: as before).
- **Getting in seen from behind:** in the launcher, "View getting in and out" > Third person shows the character get in (and hotwire) from behind, from the door on, and puts you in the seat when the character sits still; getting out the same. With that on First person, "Unseen getting out" beside it: getting out of a car your character is not drawn and your view turns calmly to the door ("Turn to the door": how long it takes).
- **Bumpy roads:** the vehicle's fast shaking is kept out of your view; menu > Driving > "Steady ride" sets how much (Off, Low, Medium, High, Lock; it comes on High). Lock keeps your view level on hills too.
- **Hits and rollovers:** they reach your view slowly and small, and it stays level in a vehicle that tips over (`veh_calm_view`). Climbing out of one on its side, or thrown out at speed, the picture is black until your character stands (`veh_out_dark`). Both are new and not yet tried in a headset; they are on the Tests page.
- **Getting in, you do not see the character:** it is not drawn until it sits. With "Unseen getting in" off in the launcher you see its arms at work, and only its torso is left out until your view and its head are together again (`veh_entry_hide` in `vivr.toml`).
- **At a locked car,** while you work with the slim jim or copy its key with the phone, your view goes to one good
  place and stays still until the door opens (`veh_tool_view` in `vivr.toml`), and the panel shows the game's picture
  for it whole (`ui_games` in `vivr_host.toml`), as it does at the wires.
- **Copying a key by hand:** turn on menu > Gestures > "Key by hand" (`key_by_hand` in `vivr.toml`, off as it comes). As
  the game's picture for it comes, bring the phone before the door: the door is the stick's circle (a small
  green ring shows where you push), and where you see the phone on it is the right stick. The stick still works. *Liked in the headset; the circle
  on the door came after that and is not tried yet.*
- **At a safe:** turn on menu > Tests > "View at a safe" (`safe_view` in `vivr.toml`, on as it comes). Your view goes before
  your character's hands and stays still until it gets up. *Builds only so far.*
- **Out of breath after a long sprint** the picture stays clear: the game's blurred border and paler colours are left out (`no_breathless_blur` in `vivr.toml`; menu > Tests > "Clear when winded"). *Not tried yet.*
- **At a locked car only your hands are drawn,** with the slim jim or the phone in them (`veh_tool_hands_only` in `vivr.toml`, or the launcher). Not in Gamepad mode. *Builds only so far.*
- **After a hard crash** the game's slow-motion shot is on the flat screen, and then you are back in
  first person. To stay in first person, turn off "Crash shot" in the launcher. Your own bullet
  time stays in VR.
- **The pad drives as it is:** right trigger gas, left trigger brake, left stick steers. Getting in
  and out works as usual (the game's button for it).
- **Steer by hand:** put a hand where the wheel is and close its grip. Turn it as you would turn
  the wheel. One hand is enough, and you can go hand over hand: while one holds on, the wheel stays turned.
  Whichever of the left stick and the wheel is pushed further steers (menu > Gestures >
  "Steer by hand"). *With the Steam Frame controllers this has only been built so far: not yet
  tried in a headset.*
- **The grips free your hands:** both hands start on the wheel. A short press of a grip lets that hand follow its
  controller, and another puts it back. The **left bumper** draws the pistol. On Quest Touch controllers, which have
  no bumpers, that is the left grip with the right stick held pressed in.
- **The left grip for the pistol instead:** turn off menu > Gestures > "Grip frees a hand". The left grip then takes
  the wheel when that hand is at the wheel of a car, and your pistol anywhere
  else, for example by the window or raised to aim. To have it only for the pistol, turn
  off "Both hands on the wheel" in the launcher too. On motorbikes and boats only the right hand
  steers.
- **The pistol** stays in the left hand when you let go of the grip: point with it. In a vehicle
  the game shoots with RB, the right bumper. The pistol goes away when that hand takes the wheel,
  when you let go of the grip with the hand down in your lap, or after some 15 to 20 seconds without
  using it (`veh_gun_stays = false` in `vivr.toml`: as soon as you let go).
- **Look back:** hold the right stick back to see what is behind you; let go to look ahead again
  ("Look back" in the launcher).
- **Edges round poles and people flicker** with 3D depth: see that `stereo_smooth` in `vivr_host.toml` is 3, as it
  comes (the launcher's "Calm edges").
- **Rain and dirt on the glass** can look torn with 3D depth. In the launcher, "Flat far scenery in
  vehicles" shows what is farther than that many metres as one flat backdrop (0 = off; try 6). *Built only so far: not yet tried in a headset.*

The other buttons are the game's own, in any vehicle on land or water:

| Button | What it does |
|--------|--------------|
| Y | Get out |
| A | Handbrake |
| B | Headlights; held, duck |
| X | Hit; in a car, throws the door open |
| Left stick pressed | Horn, or nitrous if it has it |
| Direction pad left or right | Indicators |
| Direction pad held left | Vehicle menu |
| Direction pad held right | Partner menu |
| Direction pad down | A touch: the radar. Held: the markers |

### Third person

Third person shows you the game from behind, with your head still free to look around. Menu > On foot >
"Camera on foot" and menu > Driving > "Camera in vehicles" are two choices: you can have one without the other.

- **On foot** you see the whole character. Look round with your head. The right stick is like the game's own camera, with
  the character in the middle: hold the stick to go round the
  character, and over it or under it as in the game: pushed ahead the view goes down and looks up
  (`third_updown = "over"` in `vivr.toml`: the other way round; `third_turn_rate`, or the launcher: how fast). The view tilts to your character (`third_tilt` in `vivr.toml`: how much). It stays
  there while you stand; as you walk or run it goes back slowly to its height and behind you (`third_come_most` in `vivr.toml`:
  how fast, 0 = never). Recenter puts it back too. In the launcher, "Right stick in third person" > Steps: a flick to a side puts the view an eighth of
  a turn further round the character, and pulled back it goes behind it. Off: only your head looks.
- **Aiming a weapon,** the right stick is the game's fine aim while you hold the left trigger, and the view
  turns with it.
- **In a vehicle** the view turns with it and stays level. Pull the right stick back to see it from in
  front.
- **How far and how high:** the game's own camera says. With `third_place = "own"` in `vivr.toml` the
  `third_*` lines there do (also in the launcher).
- You play with the buttons: your hands do nothing. In a vehicle a grip closed where the wheel would be
  still steers; turn off "Steer by hand" if that gets in the way.
- **Walls:** the game's own camera is kept out of walls, and the view with it. With `third_place = "own"`
  the mod looks for walls itself (`third_walls`) and brings the view in. *The mod's own look for walls
  is built only so far: not yet tried in a headset.*

### In the air

- **Planes and helicopters:** the right trigger gives power, the left one takes it away. The left stick
  flies, X and B turn. Press the left stick for the landing gear, and hold the right one back to look behind.
- **Shooting:** only from armed ones. They start with no weapon chosen: hold the left bumper, point
  at a weapon with the right stick and let go. The right bumper shoots.
- **Parachute:** A opens it while you fall. Each trigger is the brake of its side, and the view turns
  with you ("Turn with the parachute" in the launcher). To shoot, hold the left trigger and
  press the right bumper: one bullet each time.

### Ladders

<img src="guide/ladder.svg" alt="Climbing: walk at the ladder, close a grip up high, pull down" width="900">

- Walk straight at the ladder to take hold. Then close a grip and pull down to climb, hand over hand,
  or use the left stick (menu > Gestures > "Climb by hand").

### Phone, food and water

- **Phone:** press up on the direction pad to take it out. Then the direction pad moves through it,
  **A** chooses and **B** goes back.
- **WAiNK, by pointing:** with the car scanner open, on foot, point your right hand at a car as you would a gun. A
  faint beam shows where: a ring on a car, amber at first and green once you can scan it (hold RB, the right bumper),
  and an orange dot on anything else. That is the car it scans, whatever you look at (menu > Gestures > "Aim WAiNK by hand", on as it comes; it does nothing with Controls on Gamepad).
  Cars more than 16 m away are `phone_aim_far`: the farthest scanned so far was at 30 m. When the ring turns green is
  still a guess (Tests > "WAiNK's green"). *The amber ring is not tried in the headset yet.*
- **Eating, drinking and diving** are the game's RB: the right bumper, while they are possible.
- **Radar on the wrist** (menu > Settings > Radar and HUD > "Radar on wrist"): look at the back of your left wrist, like a watch,
  to see the radar and your ammunition.
- **Radar on the dash** (menu > Settings > Radar and HUD > "Radar on the dash", off by default): in a vehicle the
  radar leaves the panel and sits on the dash like a GPS screen, fixed in the cabin. That row
  turns it on; the launcher moves it ("Radar on the dash: to the right", "height", "ahead") and sizes it
  ("width"). *In use in the headset, but not judged yet.*

### Your body in the room

<img src="guide/body.svg" alt="Crouch, walk in your room, or play seated" width="900">

- Crouch and lean for real: the character crouches and leans with you.
- **Sitting down:** menu > Settings > "Play seated", once you are sitting straight. The character stands.
- Take real steps: the character walks with you until it is under your head again.
- **How much of the body you see:** menu > Hands, weapons > "Body shown": no body, hands only, hands
  and forearms, arms only, torso and arms, or the full body. It comes on Hands only. What is not shown, clothes and all, is left
  out of your own view only: the character stays dressed.
- **Hands a little off your controllers?** Menu > Hands, weapons > "Hands at real size" (on as it comes) moves them
  the 2 to 4 cm between the character's skeleton and how the game draws it. *In use in the headset, but not yet
  measured there against a real hand.*

### Keyboard (NumLock on)

<img src="guide/keyboard.svg" alt="The keys on the number pad: 0 turns VR on and off, 5 recenters" width="900">

| Key | What it does |
|-----|--------------|
| Numpad0 | VR on / off |
| Numpad5 | Recenter (where you look becomes "ahead") |
| Ctrl+Alt+M | VR menu |
| Ctrl+Numpad0 | Aim dot on / off |
| Ctrl+Alt+Num1 | HUD for the headset on / off (HUD mod) |
| Ctrl+Alt+Num2 / Num3 | HUD smaller / bigger |
| Ctrl+Alt+Num8 / Num5 | HUD up / down |
| Ctrl+Alt+Num0 | Centre reticle on / off |
| Ctrl+Alt+Num4 / Num6 | HUD left / right |

The other Ctrl/Shift + numpad keys are developer tests: avoid them while playing.

## The VR menu

Open it with the **Menu button held for half a second**, **both sticks held in for half a second**, or
**Ctrl+Alt+M**. An Xbox pad works the same way: its Menu (Start) button or both of its sticks held,
then its direction pad, A and B. A short press is still the game's, given when you let
go: the Menu button pauses, both sticks are bullet time. It works before VR is on too. While the
game's own menu or map is open the button is the game's, and the VR menu does not open. "Open the VR menu" in the launcher
(`menu_open` in `vivr_host.toml`) leaves only one of the two; the other is then the game's at once.
A short press of the Menu button closes the VR menu. The
direction pad moves: up and down pick a row, left and right change its value. **A** chooses and
**B** goes back (on the first page, B closes the menu). On a row that opens a page, right opens it
and left goes back a page. With the keyboard: arrows, Enter, Backspace. Changes apply at once
and are saved.

**You go on playing with the menu open:** both sticks, the triggers, bumpers, grips, X and Y are the
game's as ever. Only the direction pad (the phone too), A, B, Menu and View are not, until it is
closed. Controllers without a direction pad (Quest) move in the menu with the left stick, and
the game then gets nothing until you close it. "Play with the VR menu open" off in the launcher
(`menu_walk = false` in `vivr.toml`) makes it so for all: the left stick moves in the menu too.

The menu is short on purpose: what is changed while playing. Everything else is in the launcher and in the settings
files. A page is opened from the row of its name.

| Page | What you set there |
|------|--------------------|
| First page | VR on (as Numpad0), **Recenter** (where you look becomes "ahead", as Numpad5), and the pages Picture, Driving, On foot, Gestures, Hands, weapons, Settings and Tests, and last **Exit game** |
| Picture | 3D depth, depth strength, smoother motion; sharp middle, line up sharp spot and undo it; width and height of the view; **Steam Frame defaults** sets the sharp middle and the view to what was found best in a Steam Frame (the sharp middle follows your eyes from the next start of the game) |
| Driving | Seat height, seat forward, steady ride, calm steering, camera in vehicles (first or third person), forget seats |
| On foot | Camera on foot (first or third person), turn (smooth, or snap turns of 15° to 90°), turn speed (Slow 60, Medium 100 or Fast 150 degrees a second, or the game's own), body follows view |
| Gestures | What your hands do themselves: steer by hand, grip frees a hand, reload by hand, key by hand, wires by hand, pick things up, throw by hand, knives and bats, doors by hand, climb by hand, aim WAiNK by hand. All of it is off with Controls on Gamepad |
| Hands, weapons | Two-handed weapons, virtual stock, aim dot, body shown, hands at real size |
| ... > Weapon in hand | The weapon you hold: where it sits in your hand and how it is turned; back to normal |
| Settings | **Controls** (Motion or Gamepad), **Calibrate** (height and arms), play seated, menu size, time of day, weather, fill up ammo |
| ... > Radar and HUD | HUD distance, size, height and brightness; radar on wrist; radar on the dash |
| Tests | What is being tried now. One press of A changes to the next value (A is the normal one); **All back to normal** sets them all to A, but for what you chose by feel; **Record the camera** keeps what the game's own camera does for 90 s, with VR off meanwhile, in a file beside `vivr_host.toml`. "Next start": it shows when the game starts next. Each change is in `vivr.log` with the time |

Some of these rows:

- **Picture > Smoother motion** fills in between the game's pictures, so cars and streets glide. "World" leaves
  your arms and the cabin as the game drew them. "Wait in cars" and "Wait always" (as it comes) show the world a
  little later, between two pictures the game drew, so less has to be guessed; your head is never late.
- **Picture > Sharp middle** gives full detail to one part of the picture and less to the edges, for less work
  on the graphics card. "The middle follows" in the launcher says where that part sits: the picture's middle, straight ahead,
  or where you look (this needs eye tracking shared in SteamVR, in Steam Link's settings).
- **Picture > Line up sharp spot** is for when it is sharp beside where you look, as after the headset
  has moved on your face: press it, look at the dot straight ahead for two seconds, and a message says that it is done. **Undo
  lining up** puts it back. Only how far it was off is kept, as `dlss_center_eyes_offset` in `vivr_host.toml`.
- **Picture > Width of the view** and **Height of the view** are how much the game draws: 1.00 is what your
  eyes see. Lower is sharper, and under 1.00 black shows at the sides, or at the top and bottom. "Top of
  the view" in the launcher cuts only the top: try 0.80.
- **Driving > Seat height:** lower it if you look out at the top of the windscreen, then recenter.
- **Gestures > Grip frees a hand:** both hands start on the wheel; a short press of a grip lets that hand
  follow its controller, and another puts it back. Weapons then come with the left bumper.
- **Gestures > Reload by hand** is one row for seven settings (`reload_hand`, `reload_only_hand`, `rack_slide`,
  `pull_bolt`, `pump_shots`, `loose_rounds` and `break_open`). If you set them one by one in the launcher, the row
  says "mixed" and leaves them alone until you press it: the first press sets them all alike, to the way shown.
- **Settings > Time of day** and **Weather:** put them on Runs and on Changes for missions.
- **Exit game** (first page) closes the game from the headset. It asks twice: press A, and a moment later A again. The
  game closes as it is, so save first.

These had a row once and are now in the launcher, which explains each, and in the files as before:

- **Picture:** straight background, more depth far away, flat far scenery, the middle follows, top of the view, picture
  size, wider while turning. "Straight background" on Stretch keeps the shape of what is behind near things; "Clean
  edges" does that too and takes off the light outline round people, hands and hair, so the depth can go up again (it
  helps most from a depth strength of 0.4 up). With `clean_eye` on, Off looked best in the headset. In its place, with it
  off, `stereo_smooth` and `stereo_steady` in `vivr_host.toml` (the launcher's "Calm edges" and "Steady edges") calm the
  flicker of edges; with it on they do nothing. "Picture size" is for when the world moves with you or against you as you
  turn your head. "Wider while turning" is for less black at the edge, and only in turns that need it
  (`square_turn_need = false` in `vivr_host.toml`: in every turn).
- **Screens and HUD:** what the headset shows, HUD on its own panel, follow your gaze, scenes in 3D, the flat screen's
  distance and width, where the radar sits on the dash, hide the crosshair, locks and wires on the panel, weapon wheel in 3D.
- **Vehicles:** height from the steering wheel, hands held on the wheel, both hands on the wheel, torso back, remember
  seats, getting in and out, turn to the door, the crash shot, only hands at locks.
- **On foot and in the air:** look back, look around while running, right stick in third person, turn with the parachute.
- **Hands and weapons:** height and arm length, steady hands, recoil, aim dot opacity and size, rifle scope and its zoom.
- **Controllers:** vibration, each gun its own, dead zone, what opens this menu, playing with it open, guide lights.

What you had chosen in the menu stays as it was. The launcher changes the mod's own (those of `vivr.toml`) with the game
closed, and the host's at any time.

Settings that nobody changes while playing have no row either: in `vivr_host.toml`
`clean_eye` (one eye sees the game's picture as it is, the other has all the depth), `stereo_held` (the depth of the gun you hold, or none at all while you aim), `fps_lock`, `delay_frames`, `predict_ms`, `stereo_smooth` and `stereo_steady`; in `vivr.toml` the `third_*` lines, `sharp` (no camera effects), `no_spread`,
`body_lean`, `turn_body`, `turn_angle`,
`strafe`, `head_hide` (your own head: out of your view alone, or `"bone"`, out of shadows and mirrors too), `head_position`, `camera_lead`, `mag_drops`, `mag_show`, `reload_sounds`,
`gun_fingers` and `gun_on_back`. Most are also in the launcher. If you had changed one of the second list
in the menu, it is in `settings.toml`, which wins: change it there. Third person and scenes in 3D need
`head_position` and `camera_lead` on, as they come.

"Flat far scenery" has only been built so far: not yet tried in a headset.

## Settings files

The settings files are in the emulator's mods folder, beside the DLLs. The menu and the launcher
write them for you; edit them by hand only for things they don't have (each line is explained in
the file):

- `vivr_host.toml`: picture in the headset, 3D depth, HUD panel, controllers.
  Saved changes apply at once, even with the game running.
- `vivr.toml`: the mod (camera, body, arms, weapons, keys).
- `vivr_hud.toml`: the HUD mod.
- `settings.toml` in `<game>\mods\vivr\`: what the VR menu saves for the mod. It wins over
  `vivr.toml`.

## Quest Touch layout

This is the original mod's layout. It is used with Quest Touch controllers, with other controllers
that an OpenXR runtime gives to the mod as Touch ones, and with the Steam Frame controllers when
`frame_controller = false` is set in `vivr_host.toml`. These controllers have fewer buttons than a
pad, so the grips and the right stick stand in for the missing ones. This project has only been
played on a Steam Frame; this section is kept from the original's guide.

Everything in this guide that is done with a grip as a hand (holsters, magazines, doors, ladders,
picking up, the steering wheel) is the same in this layout. What differs is below.

### Quest Touch: on foot

<img src="guide/controllers.svg" alt="What each button of the two Quest controllers does on foot" width="900">

*Quest controllers.*

<img src="guide/combos.svg" alt="Button combinations on Quest controllers: both sticks pressed for the VR menu; right stick pressed and tilted for the d-pad and the phone; right stick plus menu button for the map; left grip held for the weapon wheel; right stick plus right grip for cover; left trigger plus right grip to grab someone; the grips for the tabs of the pause menu" width="900">

*Quest controllers.*

| Controller | In the game |
|------------|-------------|
| Left stick | Walk (towards where you look; side and back step without turning) |
| Right stick | Turn (smooth, at the speed of menu > On foot > "Turn speed", or snap turn if you set it there). Pulled back: turn round ("Look back" in the launcher) |
| Right trigger | Shoot (RT) |
| Left trigger | Aim (LT) |
| A, X, Y | The pad's A, X, Y (X and Y are on the left controller) |
| B | Bullet time (the game's L3+R3); `b_bullet_time = false` in `vivr_host.toml` turns it off. No button crouches: crouch yourself |
| Left stick click | L3 |
| Right stick click (press and let go) | R3 |
| Menu button (left hand) | Start (pause menu), as you let go. **Held for half a second: the VR menu** |
| Right stick pressed in and tilted | D-pad (up: phone). The left stick goes on walking |
| Right stick pressed in + menu button | View / Back (map) |
| Right stick pressed in and tilted down | A touch: the radar and the bars. Held: the game's markers in the world. Each is over its place. Look at one to read about it; the right trigger sets it as the destination, the menu button shows it on the map |
| Left grip held, on foot | Weapon wheel (LB), except at the belt (magazine) |
| Right stick pressed in + right grip | Take cover, leave cover (RB) |
| Left trigger + right grip, empty hands | Grab the person in front of you; let go of both to release |
| Grips, in the pause menu | Previous / next tab |
| **Both sticks held in for half a second** | **VR menu** |
| Grips | Take and put away weapons from the body (holsters), pick things up, climb ladders |

- **The weapon wheel:** hold the left grip closed and point with the right stick at what you want; the
  right grip changes between weapons and items. Open the grip to take it. At your belt
  the grip takes a magazine.
- **Phone:** press the right stick in and tilt it up to take it out (the d-pad's up). Then the right stick
  moves through it, **A** chooses and **B** goes back.
- **Eating, drinking and diving** are the game's RB: the right grip, only while they are possible.

### Quest Touch: in a car

<img src="guide/car.svg" alt="What the Quest controllers do in a car" width="900">

*Quest controllers.*

- Left stick drives (forward = accelerate, back = brake/reverse), right trigger = handbrake.
- **Press the left grip** to draw your pistol. It stays in the left hand when you let go: point with it
  and shoot with the **left trigger**. While you hold the grip the right stick drives too. While
  that hand is on the wheel its trigger does not shoot.
- **Steer by hand:** as in [In a car](#in-a-car). With a hand on the wheel the stick is for the
  pedals; it steers only if you push it well to a side. Let go with both and the left stick steers again.
- **Look back:** hold the right stick back. Not while the left grip is closed on the pistol: that
  stick drives then.
- The other buttons are those of the table in [In a car](#in-a-car), with A the handbrake as the
  right trigger is, and the direction pad being the right stick pressed in and tilted.

### Quest Touch: in the air

<img src="guide/aircraft.svg" alt="What the Quest controllers do in a plane or a helicopter" width="900">

*Quest controllers.*

- **Planes and helicopters:** the right trigger gives power, the left one takes it away. The left stick
  flies, X and B turn. Click the left stick for the landing gear, and hold the right one back to look behind.
- **Shooting:** only from armed ones. They start with no weapon chosen: press the right stick in, close the
  left grip, point at a weapon with the right stick and let go. The right grip shoots.

<img src="guide/parachute.svg" alt="What the Quest controllers do with the parachute" width="900">

*Quest controllers.*

- **Parachute:** A opens it while you fall. Each trigger is the brake of its side. To shoot, hold the
  left trigger and close the right grip: one bullet each time.

## Known problems

From the original mod's guide, seen on its authors' setup and not checked again on a Steam Frame:

- Flash grenades are untested.
- Looking straight down while crouched, a corner of the sleeve can still be cut.
- The game sometimes closes about 5 seconds after starting. It also happens without any mod: start it
  again.

This project's own are in the README, under [Status](../README.md#status) and
[Troubleshooting](../README.md#troubleshooting).

## If something goes wrong

| Problem | Try this |
|---------|----------|
| Nothing in the headset | Put the headset on and connect it with Steam Link before starting the game. Check that SteamVR is the active OpenXR runtime (SteamVR's settings) and that `vivr_host.dll` is in the emulator's mods folder. |
| The controllers do nothing | Keep the headset on and close the Steam menu: with it open the game is shown but does not get the controllers. On VODKA, the emulator may be reading pads through `SDL3.dll`: start it with the launcher or `play_vr_vodka.cmd`, or set the environment variable `LARP_SDL=0` (VODKA 0.7.7 or newer), or move `SDL3.dll` out of the VODKA folder. |
| The picture shakes or doubles | Frame generation off in the emulator (F10). |
| The world feels too big or zoomed | Menu > Picture > "3D depth" (needs DLSS as the emulator's upscaler). If the world moves with you or against you when you turn your head: "Picture size" in the launcher. |
| The picture is soft, or the far sides are black | Menu > Picture > "Width of the view": lower it for a sharper picture; under 1.00 the far sides are black. |
| In a vehicle you look out at the top of the windscreen | Menu > Driving > "Seat height": lower it, then recenter. |
| Hands or body don't fit you | Menu > Settings > Calibrate, then fine-tune "Arm length" in the launcher with a tape measure. |
| The view points the wrong way | Menu > Recenter, or Numpad5. |
| Motion sickness | Menu > On foot > "Turn speed": Slow, or "Turn": a snap turn. Menu > Driving > "Steady ride": High. Keep the game's frame rate as high as you can. |
| The game closed | Keep `vivr_host.log` and `vivr.log` (see below). |

More, seen on this project's own setup, is under [Troubleshooting](../README.md#troubleshooting)
in the README.

**Bug reports:** keep the two logs, `vivr_host.log` (in the mods folder) and `vivr.log` (in the
mods folder or in `<game>\mods\`), take your user name out of any paths in them, and report the
problem in this project's repository. Don't send this project's problems to the original mod's
issue tracker: its authors don't maintain this version.
