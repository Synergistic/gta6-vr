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
- **Clothes:** with the body drawn (VR menu > Settings > Body > "Body shown"), a short-sleeved top looks best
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
2. Once you are playing (not in a menu or a cutscene), press **both sticks in for half a second**
   to open the VR menu and choose **VR on**. On the keyboard: **Numpad0**. The view is now your
   head.
3. Stand (or sit) the way you will play, look straight ahead and choose **Recenter** in the menu
   (on the keyboard: **Numpad5**).
4. The first time: VR menu > **Settings** > **Body** > **Calibrate**. Stand straight with your arms
   out to the sides (a T), press **A** and hold still until the message says it is calibrated. This sets your height and arm
   length so the body and hands fit you. If the arms still look short or long, measure from the
   tip of your shoulder to your wrist and set it in **Body** > **Arm length** (it applies at once).

<img src="guide/calibrate.svg" alt="Calibrating: stand straight with your arms out like a T, press A and hold still for 4 seconds" width="900">

In cutscenes you are inside the scene, in 3D: you see it from where it is filmed, look around with
your head, and every new shot starts in front of you. To see them on the flat screen instead, turn
off **Settings** > **HUD and screens** > **Scenes in 3D**. During phone calls, in shops and with other scripted cameras the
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
| Right stick | Turn (smooth, or snap turn if you set it in the menu). Pulled back: turn round (menu > On foot > "Look back") |
| Right stick pressed | R3, for as long as you hold it |
| Left trigger | Aim (LT) |
| Right trigger | Shoot (RT) |
| Left bumper | LB. Held: the weapon wheel |
| Right bumper | RB: take cover, leave cover; eat, drink and dive while they are possible |
| A, B, X, Y (all on the right hand) | The pad's A, B, X, Y |
| Direction pad (left hand) | D-pad. Up: phone. Down, a touch: the radar and the bars; held: the game's markers in the world. It also moves the VR menu |
| View button (left hand) | View / Back (map) |
| Menu button (right hand) | Start (pause menu) |
| Bumpers, in the pause menu | Previous / next tab |
| **Both sticks pressed for half a second** | **VR menu** |
| Grips | Your hands |

Your hands are the character's hands: the arms and fingers follow the controllers, and the
gun shoots where it points in your hand. With a grip you draw and put away weapons at the
holsters, take a magazine from the belt and food from the chest, pick things up and throw them,
move doors, climb ladders and hold the steering wheel. The sections below say how.

**The weapon wheel:** hold the left bumper and point with the right stick at what you want; the
right bumper changes between weapons and items. Let go of the left bumper to take it. The wheel
opens over the 3D view, on the game's panel; if you would rather have it on a flat screen, turn off
menu > Settings > Advanced > "Weapon wheel in 3D".

**The markers:** with the direction pad held down, each of the game's markers is drawn over its
place. Look at one to read about it. Setting it as the destination is the game's R3 (press the
right stick), and View shows it on the map. `markers_in_world = false` in `vivr_host.toml` puts
the markers back on the panel.

**B and bullet time:** B is the game's own B here, which crouches the character; you can also just
crouch yourself. Bullet time is the game's own L3+R3: both sticks pressed. Keep them in for half a
second and the VR menu opens.

`vivr_host.log` says `headset: the Steam Frame controllers' own layout is in use` and
`pad: the Steam Frame layout: ...` once this layout is in use. `frame_controller = false` in
`vivr_host.toml` never asks SteamVR for it: the Frame controllers then reach the mod as if they
were Quest Touch ones, with the [Quest Touch layout](#quest-touch-layout).

### Playing with a gamepad

Menu > "Controls" chooses how you play:

- **Motion** (as it comes): with your hands, as the rest of this guide says.
- **Gamepad:** with the game's own buttons, on the Steam Frame controllers held as a pad or on a real
  gamepad. Every hand gesture is off (holsters, reloading, throwing, doors, the steering wheel...), and
  the game aims with the right stick; a dot shows where. The view still follows your head. Your
  gesture settings are kept for when you go back to Motion.

On foot, Gamepad mode walks, runs and turns just as Motion mode does: the stick goes where you
look. An option changes that (menu > On foot > "Look while running", off as it comes):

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
8BitDo SN30 Pro+: every button, stick and trigger works, and so does the program's rumble test. The
game's own rumble is still to be confirmed.*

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
  hand on a pistol). It takes hold by itself and lets go when you move it away (menu > Settings > Weapons > "Two-handed weapons").

<img src="guide/two-hands-photo.jpg" alt="A pistol held with both hands in the game" width="640">

<img src="guide/reload.svg" alt="Reloading: left hand down to the belt, magazine up, into the gun" width="900">

- **Reload by hand:** with the left hand, reach down to the belt and close the grip to take a magazine.
  Keep it closed and bring the magazine to the gun; open your hand on the way and you drop it. A ring shows where to go: amber means "over there", green means "you are there"
  (menu > Settings > Controllers > "Guide lights"). On foot the game no longer reloads for you; to have that back, turn
  off Settings > Weapons > Reloading > "Reload only by hand". In a vehicle the game reloads as always.
- **Each gun its own way** (menu > Settings > Weapons > Reloading; the magazine that drops is `mag_drops` in `vivr.toml`):
  - The empty magazine drops by itself. To drop one that is not empty, press **X**
    and take another from the belt.
  - A **pistol** loaded from empty: draw the slide back with your left hand.
  - A **rifle or submachine gun** loaded from empty: draw its handle back with your left hand.
  - A **pump shotgun**: after every shot, draw the pump back and push it ahead with your left hand.
  - **Shotguns and revolvers** take one round at a time.
  - A **double-barrel shotgun** opens: with your left hand on the barrels, close its grip and pull down
    fast. Put the shells in while it hangs open, and lift the barrels from below to shut it. It does not
    fire while open. **X** opens and shuts it too.
- **Virtual stock:** a long gun held with both hands trembles less, as with its stock at your
  shoulder. Settings > Weapons > "Virtual stock" says how much (Medium by default) or turns it off.
- **Straight bullets:** your bullets go exactly where the gun points, with no random spread.
  `no_spread` in `vivr.toml`, or the launcher ("Straight bullets"): 1 lets the pellets of shotguns spread, 0
  leaves the game's own spread.
- **Rifle scopes:** with a sniper rifle, bring it up to your eye and look along it: you see
  through the scope, and the bullet goes where the cross is. Lower the rifle to leave it.
  Settings > Weapons > Aiming > "Scope zoom" goes from 2 to 10 times; "Rifle scope" turns it off.
- **Fists:** on foot with empty hands, hold a trigger to close that hand and swing it fast to punch
  (`fists = false` in `vivr.toml` turns it off). The left trigger alone still talks, loots and
  locks on.
- **Knives and bats:** hold the right trigger and swing your arm fast to hit. Settings > Hands > "Knives and bats"
  turns it off, and then the trigger attacks.
- **A weapon sits badly in your hand?** Take it, open the menu and go to Settings > Weapons > "Weapon in hand": move it
  (ahead, up, right), turn it (muzzle up, to a side) or roll it, and you see it move. Each weapon keeps its
  own, also after you close the game. "Back to normal" undoes it.
- **Aim dot:** Ctrl+Numpad0 shows or hides a dot where the bullet will hit (also in the menu:
  Settings > Weapons > Aiming > "Aim dot").

### Throwing and picking up

<img src="guide/throw.svg" alt="Throwing: hold the trigger, swing your arm, let go of the trigger" width="900">

- **Grenades and bottles:** hold the trigger, swing your arm and let go: they fly the way you throw
  them. With the hand still, the game throws as usual (menu > Settings > Hands > "Throw by hand").

<img src="guide/pick-up.svg" alt="Picking things up: bring an empty hand, close the grip when it buzzes, swing and let go to throw" width="900">

- **Loose things:** bring an empty hand to something small. If the controller buzzes, close the grip to
  take it; swing and let go to throw it (menu > Settings > Hands > "Pick things up").

### Doors

- **By hand:** put an empty hand on a door, close the grip when the controller buzzes, and pull or push. The
  door follows your hand. You can also push it with an open hand (menu > Settings > Hands > "Doors by hand").
- Locked doors stay locked. Walking into a door still opens it, as always.

### In a car

<img src="guide/car-photo.jpg" alt="The view from the driver's seat, hands on the wheel" width="640">

- The view is the car's cabin; lean to look out of the window.
- **Where you sit:** if you look out at the top of the windscreen, lower menu > Vehicles >
  "Seat height" and recenter. "Seat forward" moves your eyes ahead or back.
- **Getting in:** the view goes to the seat in one calm movement and waits there, instead of following
  the character's head (`veh_calm_entry = false` in `vivr.toml`: as before). *Built only so far: not yet
  tried in a headset.*
- **Getting in seen from behind:** menu > Vehicles > Outside views > "Getting in view" > Third person shows the character get in (and hotwire) from behind, from the door on, and puts you in the seat when the character sits still; getting out the same. "Get out facing out" on the same page keeps getting out of a car in first person instead, with your view turned to face away from the car. *The start at the door and "Get out facing out" are built only so far: not yet tried in a headset.*
- **Bumpy roads:** the vehicle's fast shaking is kept out of your view; menu > Vehicles > "Steady ride" sets how much (Off, Low, Medium, High). *Built only so far: not yet tried in a headset.*
- **Getting in, you do not see the character's back or neck:** its torso is not drawn until your view and its head are together again (menu > Vehicles > Body and steering > "Hide torso on entry"). *Built only so far: not yet tried in a headset.*
- **If the character leans into your view by itself:** menu > Vehicles > Body and steering > "Hide torso on lean"
  leaves its torso out meanwhile. *Built only so far: not yet tried in a headset.*
- **After a hard crash** the game's slow-motion shot is on the flat screen, and then you are back in
  first person. To stay in first person, turn off menu > Vehicles > Outside views > "Crash cinematic". Your own bullet
  time stays in VR.
- **The pad drives as it is:** right trigger gas, left trigger brake, left stick steers. Getting in
  and out works as usual (the game's button for it).
- **Steer by hand:** put a hand where the wheel is and close its grip. Turn it as you would turn
  the wheel. One hand is enough, and you can go hand over hand: while one holds on, the wheel stays turned.
  Whichever of the left stick and the wheel is pushed further steers (menu > Vehicles > Body and steering >
  "Steer by hand"). *With the Steam Frame controllers this has only been built so far: not yet
  tried in a headset.*
- **The left grip** takes the wheel when that hand is at the wheel of a car, and your pistol anywhere
  else, for example by the window or raised to aim. To have the left grip only for the pistol, turn
  off menu > Vehicles > Body and steering > "Both hands on wheel". On motorbikes and boats only the right hand
  steers.
- **The pistol** stays in the left hand when you let go of the grip: point with it. In a vehicle
  the game shoots with RB, the right bumper. The pistol goes away when that hand takes the wheel,
  when you let go of the grip with the hand down in your lap, or after some 15 to 20 seconds without
  using it (`veh_gun_stays = false` in `vivr.toml`: as soon as you let go).
- **Look back:** hold the right stick back to see what is behind you; let go to look ahead again
  (menu > On foot > "Look back").
- **Motorbikes:** lean your body back to lift the front wheel (menu > Vehicles > Body and steering > "Lean on
  the bike").
- **Edges round poles and people flicker** with 3D depth: try `stereo_smooth = 3` in `vivr_host.toml`
  (the launcher's "Calm edges"; being tested).
- **Rain and dirt on the glass** can look torn with 3D depth. Menu > Settings > Advanced > "Flat far
  scenery" shows what is farther than that many metres as one flat backdrop (0 = off; the menu
  suggests 6). *Built only so far: not yet tried in a headset.*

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
"Camera on foot" and menu > Vehicles > "Camera in vehicles" are two choices: you can have one without the other.

- **On foot** you see the whole character. The right stick takes the view round it.
- **In a vehicle** the view turns with it and stays level. Pull the right stick back to see it from in
  front.
- **How far and how high:** On foot > "Third person view" (also how far to a side), and Vehicles > "Outside
  views".
- You play with the buttons: your hands do nothing. In a vehicle a grip closed where the wheel would be
  still steers; turn off "Steer by hand" if that gets in the way.
- Walls do not stop the view yet: it goes through them.

### In the air

- **Planes and helicopters:** the right trigger gives power, the left one takes it away. The left stick
  flies, X and B turn. Press the left stick for the landing gear, and hold the right one back to look behind.
- **Shooting:** only from armed ones. They start with no weapon chosen: hold the left bumper, point
  at a weapon with the right stick and let go. The right bumper shoots.
- **Parachute:** A opens it while you fall. Each trigger is the brake of its side, and the view turns
  with you (menu > Vehicles > Body and steering > "Turn with the chute"). To shoot, hold the left trigger and
  press the right bumper: one bullet each time.

### Ladders

<img src="guide/ladder.svg" alt="Climbing: walk at the ladder, close a grip up high, pull down" width="900">

- Walk straight at the ladder to take hold. Then close a grip and pull down to climb, hand over hand,
  or use the left stick (menu > Settings > Hands > "Climb by hand").

### Phone, food and water

- **Phone:** press up on the direction pad to take it out. Then the direction pad moves through it,
  **A** chooses and **B** goes back.
- **Eating, drinking and diving** are the game's RB: the right bumper, while they are possible.
- **Food from the chest** (menu > Settings > Hands > "Food from chest"): close the left grip at the left of your chest
  and go straight up to your mouth: the food comes out, the controller buzzes, and at your mouth you get
  health back. Let go before that and it goes back.
- **Radar on the wrist** (menu > Settings > HUD and screens > Radar > "Radar on wrist"): look at the back of your left wrist, like a watch,
  to see the radar and your ammunition.
- **Radar on the dash** (menu > Settings > HUD and screens > Radar > "Radar on the dash", off by default): in a vehicle the
  radar leaves the panel and sits on the dash like a GPS screen, fixed in the cabin. That row
  turns it on; the ones below it move it ("To the right", "Height", "Ahead") and size it
  ("Size"). *Built only so far: not yet tried in a headset.*

### Your body in the room

<img src="guide/body.svg" alt="Crouch, walk in your room, or play seated" width="900">

- Crouch and lean for real: the character crouches and leans with you.
- **Sitting down:** menu > Settings > Body > "Play seated", once you are sitting straight. The character stands.
- Take real steps: the character walks with you until it is under your head again.
- **How much of the body you see:** menu > Settings > Body > "Body shown": no body, hands only, arms only,
  torso and arms, or the full body. Clothes are not cut with it.
- **Hands a little off your controllers?** Menu > Settings > Body > "Hands at real size" (off as it comes) moves them
  the 2 to 4 cm between the character's skeleton and how the game draws it. *Built only so far: not yet tried
  in a headset.*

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

Open it with **both sticks held in for half a second**, or **Ctrl+Alt+M**. An Xbox pad works the
same way: both of its sticks held in, then its left stick or direction pad, A and B (a short press
of both sticks is still the game's bullet time, given when you let go). The left stick or the
direction pad moves: up and down pick a row, left and right change its value. **A** chooses and
**B** goes back (on the first page, B closes the menu). On a row that opens a page, right opens it
and left goes back a page. With the keyboard: arrows, Enter, Backspace. You don't walk while the
menu is open. Changes apply at once and are saved.

The first page has what is used most; a page is opened from the row of its name.

| Page | What you set there |
|------|--------------------|
| First page | VR on (as Numpad0), **Recenter** (where you look becomes "ahead", as Numpad5), **Controls** (Motion or Gamepad), the pages Picture, On foot, Vehicles and Settings, and **Exit game** |
| Picture | 3D depth, depth strength, more depth far away, sharp middle, sharp part follows |
| Picture > Size of the view | Width, height and top of the view; **Steam Frame defaults** sets all three to what was found best in a Steam Frame |
| On foot | Camera on foot (first or third person), turn (smooth, or snap turns of 15° to 90°), look back, body follows view, look while running |
| On foot > Third person view | Distance, height, to the side |
| Vehicles | Camera in vehicles (first or third person), seat height, seat forward, steady ride |
| Vehicles > Outside views | Distance and height of the third person view, getting in view, crash cinematic |
| Vehicles > Body and steering | Hide torso on entry, hide torso on lean, steer by hand, both hands on wheel, lean on the bike, turn with the chute |
| Settings | A list of the pages below: what you set once |
| Settings > HUD and screens | Scenes in 3D, distance and width of the flat screen, menu size |
| ... > HUD panel | Distance, size, height, follow your gaze, brightness |
| ... > Radar | Radar on wrist; radar on the dash, and where it sits: to the right, height, ahead, size |
| Settings > Body | **Calibrate** (height and arms), height, arm length, play seated, body shown, hands at real size |
| Settings > Weapons | Two-handed weapons, virtual stock, weapon kick |
| ... > Weapon in hand | The weapon you hold: where it sits in your hand and how it is turned; back to normal |
| ... > Reloading | Reload only by hand, pull the slide, pull the bolt, pump the shotgun, rounds one by one, open the barrels |
| ... > Aiming | Aim dot, its opacity and size, hide the crosshair, rifle scope, scope zoom |
| Settings > Hands | Pick things up, throw by hand, knives and bats, doors by hand, climb by hand, food from chest |
| Settings > Controllers | Vibration, vibration by gun, dead zone, guide lights |
| Settings > Advanced | Show the game (auto, screen, VR), HUD on its own panel, picture size, extra width in turns, flat far scenery, weapon wheel in 3D |

Some of these rows:

- **Picture > Sharp middle** gives full detail to one part of the picture and less to the edges, for less work
  on the graphics card. **Sharp part follows** says where that part sits: the picture's middle, straight ahead,
  or where you look (this needs eye tracking shared in SteamVR, in Steam Link's settings).
- **Picture > Size of the view > Width of the view** and **Height of the view** are how much the game draws: 1.00 is what your
  eyes see. Lower is sharper, and under 1.00 black shows at the sides, or at the top and bottom. **Top of
  the view** cuts only the top: try 0.80.
- **Vehicles > Seat height:** lower it if you look out at the top of the windscreen, then recenter.
- **Exit game** closes the game from the headset. It asks twice: press A, and a moment later A again. The
  game closes as it is, so save first.
- **Settings > Advanced** is only for when something looks or works wrong, and is best left alone.
  "Picture size" is for when the world moves with you or against you as you turn your head. "Extra width in
  turns" draws wider while you turn your head fast, and only in turns that need it
  (`square_turn_need = false` in `vivr_host.toml`: in every turn): more means less black at the edge.

Settings that nobody changes while playing have no row, and are still in the files: in `vivr_host.toml`
`fps_lock`, `delay_frames` and `predict_ms`; in `vivr.toml` `sharp` (no camera effects), `no_spread`,
`hide_clothes` (it does not work yet, see [Status](../README.md#status)), `body_lean`, `turn_body`, `turn_angle`,
`strafe`, `head_hide`, `head_position`, `camera_lead`, `mag_drops`, `mag_show`, `reload_sounds`,
`gun_fingers` and `gun_on_back`. Most are also in the launcher. If you had changed one of the second list
in the menu, it is in `settings.toml`, which wins: change it there. Third person and scenes in 3D need
`head_position` and `camera_lead` on, as they come.

The radar on the dash and "Flat far scenery" have only been built so far: not yet tried in a
headset.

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
| Right stick | Turn (smooth, or snap turn if you set it in the menu). Pulled back: turn round (menu > On foot > "Look back") |
| Right trigger | Shoot (RT) |
| Left trigger | Aim (LT) |
| A, X, Y | The pad's A, X, Y (X and Y are on the left controller) |
| B | Bullet time (the game's L3+R3); `b_bullet_time = false` in `vivr_host.toml` turns it off. No button crouches: crouch yourself |
| Left stick click | L3 |
| Right stick click (press and let go) | R3 |
| Menu button (left hand) | Start (pause menu) |
| Right stick pressed in and tilted | D-pad (up: phone). The left stick goes on walking |
| Right stick pressed in + menu button | View / Back (map) |
| Right stick pressed in and tilted down | A touch: the radar and the bars. Held: the game's markers in the world. Each is over its place. Look at one to read about it; the right trigger sets it as the destination, the menu button shows it on the map |
| Left grip held, on foot | Weapon wheel (LB), except at the belt (magazine) and when it pulls food from the chest |
| Right stick pressed in + right grip | Take cover, leave cover (RB) |
| Left trigger + right grip, empty hands | Grab the person in front of you; let go of both to release |
| Grips, in the pause menu | Previous / next tab |
| **Both sticks held in for half a second** | **VR menu** |
| Grips | Take and put away weapons from the body (holsters), pick things up, climb ladders |

- **The weapon wheel:** hold the left grip closed and point with the right stick at what you want; the
  right grip changes between weapons and items. Open the grip to take it. At your belt
  the grip takes a magazine, and at the left of your chest it takes out food if the hand goes up at
  once; with the hand kept still there, the grip opens the weapon wheel.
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
[Troubleshooting](../README.md#troubleshooting). Among them: with less than the full body shown,
the clothes stay and can be in the way.

## If something goes wrong

| Problem | Try this |
|---------|----------|
| Nothing in the headset | Put the headset on and connect it with Steam Link before starting the game. Check that SteamVR is the active OpenXR runtime (SteamVR's settings) and that `vivr_host.dll` is in the emulator's mods folder. |
| The controllers do nothing | Keep the headset on and close the Steam menu: with it open the game is shown but does not get the controllers. On VODKA, the emulator may be reading pads through `SDL3.dll`: start it with the launcher or `play_vr_vodka.cmd`, or set the environment variable `LARP_SDL=0` (VODKA 0.7.7 or newer), or move `SDL3.dll` out of the VODKA folder. |
| The picture shakes or doubles | Frame generation off in the emulator (F10). |
| The world feels too big or zoomed | Menu > Picture > "3D depth" (needs DLSS as the emulator's upscaler). If the world moves with you or against you when you turn your head: Settings > Advanced > "Picture size". |
| The picture is soft, or the far sides are black | Menu > Picture > Size of the view > "Width of the view": lower it for a sharper picture; under 1.00 the far sides are black. |
| In a vehicle you look out at the top of the windscreen | Menu > Vehicles > "Seat height": lower it, then recenter. |
| Hands or body don't fit you | Menu > Settings > Body > Calibrate, then fine-tune "Arm length" there with a tape measure. |
| The view points the wrong way | Menu > Recenter, or Numpad5. |
| Motion sickness | Menu > On foot > "Turn": a snap turn. Menu > Vehicles > "Steady ride": High. Keep the game's frame rate as high as you can. |
| The game closed | Keep `vivr_host.log` and `vivr.log` (see below). |

More, seen on this project's own setup, is under [Troubleshooting](../README.md#troubleshooting)
in the README.

**Bug reports:** keep the two logs, `vivr_host.log` (in the mods folder) and `vivr.log` (in the
mods folder or in `<game>\mods\`), take your user name out of any paths in them, and report the
problem in this project's repository. Don't send this project's problems to the original mod's
issue tracker: its authors don't maintain this version.
