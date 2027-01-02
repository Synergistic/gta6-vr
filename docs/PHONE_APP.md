# The VR menu on the game's phone

`phone_app = true` in `vivr.toml` (on as it comes, read when the game starts) puts two icons at the
end of the phone's home screen:

- **VR**: the settled VR menu, all pages.
- **VR Tests**: only what is being tried now, one press between A and B.

With `phone_app = false` nothing of the app runs and none of the game's functions is changed for it, nor for the
watcher (`phone_watch`), which runs only together with the app. The page "Tests" of the menu on the buttons is
there either way.

If there is room for one icon only, it is "VR" and its first page asks "Menu" or "Tests".

**The app is in use in the headset** (confirmed there: the icons stay and open, no black picture as the phone comes
out, B closes it, run 53 and 60). It was built from what other mods found on the same
build and from unit tests, and corrected after one session with the watcher (`phone_watch`, lines `vr phone: ...`
in `vivr.log`; run 46, 01-01-2027, game 1.0.2.1, five openings of the phone on foot and in a vehicle). What that
session settled, and what was open then, is listed below as it was noted at the time.

## What is under test

One table, `TESTS_ROWS` in `vivr/src/vrmenu.rs`, for the phone's app and for the page "Tests" of the menu on
the buttons. One line is one experiment:

    trial("Clean eye", "clean_eye", H, &[("Off", 0.0, "off"), ("Right", 1.0, "right")], When::Now, "..."),

name, setting, whose file (`H` the host's, `M` the mod's), values (the normal one first: A), when a change
shows, and what to look at. To drop an experiment, drop its line. To keep one, move its line to the page it
belongs to and make it a `pick`, `flag` or `num`. The tests see to it that the setting exists, takes each
value, has no second row (but for the settings in `SETTLED`, which the player also chooses in the menu: "All back to
normal" leaves those alone), and is marked `When::NextStart` if the host reads it only then.

Each change is logged: `vr tests: 21:04:33 clean_eye = right (B: Right), was A: Off`. What waits for
the next start says so in the log and in its row ("A: Off now, B: On next start").

## How it is worked

Direction pad, left or right stick; A chooses; B goes back a page, and from the first page to the home screen.
While the app is open the host keeps the pad from the game, as for the menu over the view, and a B that closed it
stays hidden from the game until it is let go. A short press of the Menu button does nothing in the app; held for
half a second (or both sticks), the app closes and the menu over the view opens. With the phone out and the app
closed, the Menu button and B are the game's as before.

## What it rests on

"Seen" is what the watcher's log said. Should it say something else one day, the place named is the one to change.

| # | Assumption | In the code | Seen in run 46 |
|---|---|---|---|
| 1 | The game's code is where VISE and ViceHook found it | `phoneui.rs` `CODE` | **Confirmed** for 13 of 13. **Open** for the 14th, "next event", which the watcher of that run did not know: now `code as expected: 14 of 14` |
| 2 | The detours go in | `phonehooks.rs` `filling`, `watch`, `serve` | **Confirmed** for the watcher's four. **Open** for the app's other four: `vr phone app: ready` |
| 3 | The handset's commands exist | `handset.rs` `IDS` | **Confirmed** for 8 of 14, none missing. **Open** for the six that draw: `vr phone app: ready` too |
| 4 | The home screen is filled by a script each time the phone opens, and a text of the card under the tiles comes right after the last tile | `phoneui.rs` `CARD_TEXTS`, `phonehooks.rs` `create_text_detour` | **Confirmed** at all five openings: 14 put in, 14 read, the text 0 to 1 ms later, no tile after it. **Corrected**: the list is also emptied, twice and for good, as the phone goes away. That is no fault, our tiles count as gone from then on, and the watcher says `the list stays empty: the phone goes away`. After the pause menu the list is not filled again: tiles stay |
| 5 | The list lies at +0x28 and reads as one | `phoneui.rs` `TILES_AT`, `tiles` | **Confirmed**; **corrected**: the array is 16 long from the start, not as long as the list |
| 6 | Room for two more icons | `phonetile.rs` `append_all` | **Confirmed, and no more than two**: 14 tiles, room for 16. Should the story add an app, there is one icon that asks; with two more, none |
| 7 | The home screen is found by its name and may move | `phonetile.rs` `Script::home` | **Confirmed** by name with the phone out. It was never seen to move (the code follows it if it does). **Open**: that it has its name already while the list is filled, as VISE has it; if not, `no icon: no home screen by its name now` |
| 8 | Tiles say what has the focus, by their id, and A says "open the app" | `phonetile.rs` `Focus::event` | **Confirmed**: every tile, its id and its number, about 70 ms after the button; `open the app`; `back`. When the phone opens and after the pause menu the focus is on tile 0. Once, an A right after the opening gave `0x42ab4b87` and `accept` and went into an app: what that is, is **open**; the script gets it as before |
| 9 | The name and "Select" under the tiles are the fields at +0x90 and +0x98, and buttons are listened to at +0x40 | `phoneui.rs` `NAME_SHOWN`, `SELECT_SHOWN`, `INPUTS` | **Confirmed** by how they change: buttons from 0.6 to 1.2 s after the opening, the name from 0.3 s, "Select" gone on the camera in a vehicle and on tile 12, and back on the next tile. **Corrected**: +0x9C is not the selected tile (always 4); only the watcher used it. **Open**: that the label at +0x44 follows the focus (the watcher now says whose it is; the app does not use it) |
| 10 | The phone in the hand has a render target of the game's on its screen | `handset.rs` `Screen::step` | **Confirmed**: right hand, target 35 each time, on foot and in a vehicle. **Corrected**: for up to 0.6 s there is none (-1); the app now waits for it, 4 s at most. Once the game took the phone out by itself next to a vehicle, with no home screen and -1 throughout: no icons there |
| 11 | With the menu open the phone gets no buttons, and it stays out | `vrmenu.rs` `on_hook_call` | **Confirmed**: 0 events meanwhile, phone out. **Open**: that the B which closes the app does not reach the phone: after it there must be no `button: back` |

## What the watcher cannot show

These, and what is open above, are only seen with the app on. If one does not hold, the app's own line (`vr phone app: ...`) says so.

| Assumption | In the code | If not |
|---|---|---|
| New objects lie in the 2 MB from `YOUNG` | `phonetile.rs` `Script::is_new` | `no icon: the new box does not lie among the new objects`; the list stays as it was |
| The interface draws our texture for a tile | `phoneapp.rs` `icon_image` | the tile is there without its picture |
| The script asks for its next event in every picture | `phonehooks.rs` `peek_detour` | the timer draws; `closed (...): ... drawn a times by the phone's script and b by the timer` counts both |
| The handset takes our render target, and it stands upright | `handset.rs` `Handlers` | nothing in the log can say so: what the game says is on the screen may be its own while ours is seen (run 52: 35 for 4 s). `vr phone app: ... ms: target a on the handset's screen in place of b` says what was done; the player has to look. Upside down or mirrored: the last four numbers in `Handlers::draw` |
| The letters can be read at that size | `phonepage.rs` sizes | larger there; a test says if a text no longer fits |

Any of these but the first ends the app for the session: no icon at the next opening, one line in the log, and the
phone with its own screen. When the list could not be read or written, our box is taken out of its array again and the
next opening is another try; `the write that was refused: ...` then says where, and what the system says of the page.

Run 51, the first with it on: no icon, `the list cannot be written`. Our own look at the address was wrong: it took a
number at a multiple of 4 for no address at all. All before that write went well: the new box and tile came, lay among
the new objects and read back.

## To check it after a change

1. Save by hand first, and keep that save. On foot, standing still, in a quiet place, not in a mission.
   The headset is on and VR runs before the phone is opened: without the headset's host there are no icons.
2. Wait for `vr phone app: ready` in the log (a few seconds after the game is there), then open the phone and do nothing
   for two seconds. Log: `both icons are on the home screen`. They are the last two, in the last row: down, then right.
3. Move over all the tiles and back; open one of the game's apps and leave it. Nothing there may be different. Put the phone
   away and take it out again: both icons are there again, once each.
4. Open "VR", move, change one value, B back to the home screen, B to put the phone away. The player must not crouch.
   Log: `opened (Menu)`, `closed (the player left it): ...; the phone has its own screen again`, and `button: back` only
   for the second B.
5. The same with "VR Tests", and once put the phone away in a hurry (get hit, get into a car).

If anything is wrong: put the phone away, and set `phone_app = false` before the next start.

## What it does to the game

It adds objects to the list of the open home screen, which the game's script empties and fills anew each time the phone
opens. It writes to no other object of the game and to none of the numbers the game saves. Whether any
part of that list finds its way into a save is not known: hence step 1.
