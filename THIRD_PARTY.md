# Third-party code and credits

## Dependencies (linked, not copied)

| Project | Licence | Used by |
|---------|---------|---------|
| [VIper](https://github.com/viper-community/viper) (`viper-rt`; `viper` as a modified copy in `third_party/viper/`, changes in its `CHANGES.md`) | GPL-3.0-or-later | `vivr` |
| VIper's menu movie (`vivr/assets/menu.gfx`, unchanged copy of VIper's `crates/viper/menu/menu.gfx`, with the DejaVu Sans font embedded) | GPL-3.0-or-later; font: DejaVu licence (`vivr/assets/DejaVu-LICENSE`) | `vivr` (VR menu) |
| Letters of [DejaVu Sans](https://github.com/dejavu-fonts/dejavu-fonts) Condensed Bold 2.37 as outlines (`vivr/assets/phone_letters.txt`, points rounded to 256 to the em) | DejaVu licence (`vivr/assets/DejaVu-LICENSE`) | `vivr` (VR menu on the phone) |
| [libm](https://crates.io/crates/libm) | MIT OR Apache-2.0 | `vivr` |
| [VIper](https://github.com/viper-community/viper) (`viper-rt`; `viper` from `third_party/viper/`) | GPL-3.0-or-later | `vivr_hud` |
| [VIper](https://github.com/viper-community/viper) (`viper-layout`, the mod link-block layout used by the loader) | GPL-3.0-or-later | `vivr_host` |
| [windows](https://crates.io/crates/windows) | MIT OR Apache-2.0 | `vivr_host` |
| [openxr-sys](https://crates.io/crates/openxr-sys) | MIT OR Apache-2.0 | `vivr_host` |
| [blake3](https://crates.io/crates/blake3) | CC0-1.0 OR Apache-2.0 | `vivr_host` (HUD shader hashes) |
| [Slint](https://slint.dev) | GPL-3.0-only OR its royalty-free or commercial licences (used here under the GPL) | `launcher` |
| [rfd](https://crates.io/crates/rfd) | MIT | `launcher` |
| [serde](https://crates.io/crates/serde), [serde_json](https://crates.io/crates/serde_json) | MIT OR Apache-2.0 | `launcher` |
| [sha2](https://crates.io/crates/sha2) | MIT OR Apache-2.0 | `launcher` |
| [cc](https://crates.io/crates/cc) (build only) | MIT OR Apache-2.0 | `vivr_host` |

## Code copied from other projects

| Code | From | Licence |
|------|------|---------|
| `vivr_host/cpp/pd.cpp`, `pd_list.inl`, `pd_prepare.inl` (bridge to PureDark's AFW plugin, changes listed at the top of `pd.cpp`) | [larp-vr](https://github.com/egaliTechnology/larp-vr) v0.9.8, `crates/larp-gpu/src/vr/` | GPL-3.0 |
| Punch detection in `vivr_host/src/fist.rs` (follows `SwingMelee`: speeds, times and rumble) | [larp-vr](https://github.com/egaliTechnology/larp-vr) v0.9.14 to v0.9.16, `crates/larp-gpu/src/vr/mod.rs` | GPL-3.0 |
| Newer `vivr_host/cpp/pd_prepare.inl` (gaps filled from the eye's own last picture, checked with its depth; changes listed at its top) and the idea of `puredark_near` ("Disable AFW up close") | [larp-vr](https://github.com/egaliTechnology/larp-vr) v0.9.31, `crates/larp-gpu/src/vr/` | GPL-3.0 |
| The gun's kick (`vivr/src/kick.rs`), the magazine in the hand, its sounds and holding back the game's own reload (`vivr/src/magazine.rs`), when a gun asks for its slide or pump and which bones move (`vivr/src/action.rs`, `magazine.rs`), how a finger is laid at its angles (`lay_finger` in `vivr/src/fingers.rs`), how hard each kind of gun kicks (`vivr/src/arsenal.rs`); changes listed at the top of each file | [larp-vr](https://github.com/egaliTechnology/larp-vr) v0.9.34, `crates/larp-hle/src/gunplay.rs` and `arm_ik.rs`, with work of Rivas1985's LarpCity VR | GPL-3.0-or-later |
| Hitting with a melee weapon by swinging it (`vivr/src/blade.rs`, `vivr_host/src/fist.rs`), the idea of moving and turning each weapon in the hand from the headset (`vivr/src/adjust.rs`, written anew), and how a shotgun's barrels tip open: how far, about what and which bones (`vivr/src/barrels.rs`, `magazine.rs`); changes listed at the top of each file | [LarpCity VR](https://github.com/Rivas1985/larp-vr) v0.9.340 by Rivas1985, `crates/larp-hle/src/gunplay.rs`, `crates/larp-gpu/src/vr/mod.rs` and `weapon_calib.rs`, and the same in [larp-vr](https://github.com/egaliTechnology/larp-vr) v0.9.43 | GPL-3.0-or-later |
| How a cutscene is seen from inside: its camera's place with the head's look, the horizon level, the heading let go of the scene's camera until it goes far, no depth of field (`vivr/src/scene.rs`, rewritten; changes listed at its top) | [larp-vr](https://github.com/egaliTechnology/larp-vr) v0.9.42, `crates/larp-hle/src/vrcam.rs` | GPL-3.0-or-later |
| How the game's cinema bars are found in its interface and left out in a cutscene (`without_bar` in `vivr_host/src/render.rs`, rewritten; changes listed there) | [larp-vr](https://github.com/egaliTechnology/larp-vr) v0.9.42, `is_letterbox_bar` in `crates/larp-gpu/src/vr/vrstereo.hlsl` | GPL-3.0 |
| Whether the weapon wheel shows, read from the game's HUD, with its addresses (`vivr/src/wheel.rs`), and the virtual stock (`vivr/src/stock.rs`); changes listed at the top of each file | [larp-vr](https://github.com/egaliTechnology/larp-vr) v0.9.35, `crates/larp-hle/src/mouselook.rs` and `arm_ik.rs`, with work of Rivas1985's LarpCity VR | GPL-3.0-or-later |
| How the motion of two frames is joined for a DLSS per eye (depth-checked, the camera's motion where that fails; `vivr_host/src/eyedlss.rs`, rewritten for our cameras and formats) | [larp-vr](https://github.com/egaliTechnology/larp-vr) v0.9.36, `stereo_mvec` in `crates/larp-gpu/src/dlss.rs` | GPL-3.0 |
| The idea of DLSS on a box in the middle of the view with a cheaper pass round it, a faded seam and a box that stays put until it is well off ("CheekyFoveated DLSS"; `vivr_host/src/center.rs`: no code taken) | [larp-vr](https://github.com/egaliTechnology/larp-vr) v0.9.45, `crates/larp-gpu/src/dlss.rs` | GPL-3.0 |
| How a depth and a motion are picked for a pixel of the made eye's picture (the surface its colour is of), and how a point is placed with the camera of an older picture (first step of `vivr_host/src/othereye.hlsl`, rewritten) | [larp-vr](https://github.com/egaliTechnology/larp-vr) v0.9.31, `crates/larp-gpu/src/vr/pd_prepare.inl` | GPL-3.0 |
| Which of the game's code forgets a view's shift and what is done at each place, with its addresses (`vivr/src/lens.rs`, partly rewritten; changes listed at its top) | [larp-vr](https://github.com/egaliTechnology/larp-vr) v0.9.43, `crates/larp-gpu/src/vr/dual/stereo_hooks.rs`, with work of dariulone's [VI-vr-port](https://github.com/dariulone/VI-vr-port) | GPL-3.0-or-later |
| That the game does not draw a character at its skeleton's size, where that number is and that the hands' goals are divided by it (`vivr/src/bodysize.rs`; changes listed at its top) | [larp-vr](https://github.com/egaliTechnology/larp-vr) v0.9.53, `body_size` in `crates/larp-hle/src/arm_ik.rs`, by ARVRgold; rewritten as `bodysize.rs` in [gta6-vr pull request 38](https://github.com/vilaherba-design/gta6-vr/pull/38) | GPL-3.0-or-later |
| The addresses and the game's own bone names used by `vivr/src/magazine.rs` (facts of game 1.0.2.1, checked against the game's code and models while it runs), and the numbers, names, kinds and loading of the 26 guns in `vivr/src/arsenal.rs` that this mod's own log has not shown yet (facts too; the list itself is ours). Its hand poses are no longer used: those in `vivr/src/holds.rs` were worked out for this mod, as its top says | [VI-vr-port](https://github.com/dariulone/VI-vr-port) by dariulone, `crates/vr-runtime/src/vrik_hooks.rs` and `baked_weapon_poses.json`, through larp-vr v0.9.34 | GPL-3.0-or-later |
| Weapon fire rate at any frame rate, `vivr/src/cadence.rs` (changes listed at its top) | [Fire Rate Fix](https://github.com/kGierek/fire-rate-fix) 0.1.5 by lagman; it names Kerosene (MIT), VISE (MIT) and VIper as its sources | GPL-3.0-or-later |
| Where the game's phone keeps its home screen, tiles and events, the first bytes of the code around them and the handset's commands (`vivr/src/phoneui.rs`, written anew in Rust) | [VISE](https://github.com/letilav0/VISE) (Copyright (c) 2026 letilav0), `core/src/game_ui.cpp` and `docs/re-deep/phone-3d-apps-1.0.2.1.md`; [ViceHook](https://github.com/0x000NULL/vicehook) (Copyright (c) 2026 Ethan Aldrich), `src/flow.cpp` and `src/patterns.cpp`; [PumpDump](https://github.com/cursssed/PumpDump) (Copyright (c) 2026 Astolpho Sylvain (cursssed)), `src/platform/vise/handset/` | MIT (the licence's text is below) |
| Which command the WAiNK app asks for its car, that the answer can be replaced with a vehicle of one's own, and the flag that says its viewfinder is open (`vivr/src/phoneaim.rs`, written anew; no code copied) | [WainkScanner](https://github.com/Says24/WainkScanner) (Copyright (c) 2026 Says24); [WAiNK IT 2.0](https://github.com/CluckinDev/waink-it-2.0-gta6) (by CluckinDev) | MIT (the licence's text is below); GPL-3.0 |
| Where the game keeps the list of its active button prompts and how a row of it is read, and the ids of the commands for the player's interaction target and for prompts in the world (`vivr/src/offers.rs`) and for the place of a bone by its name and for opening a vehicle's door (`vivr/src/carhandle.rs`) and for what a person near by is and does (`vivr/src/touch.rs`; written anew, facts only, no code copied) | [VISE](https://github.com/letilav0/VISE) (Copyright (c) 2026 letilav0), `core/src/game_ui.cpp`, `docs/re-deep/outfits-and-peds-tasks-1.0.2.1.md` and `docs/re-deep/ambient-speech-1.0.2.1.md`; [ViceHook](https://github.com/0x000NULL/vicehook) (Copyright (c) 2026 Ethan Aldrich), its list of native names, and the ScriptHook VI NativeDB that it draws on | MIT (the licence's text is below); the NativeDB: CC BY 4.0 |
| How many weapons of each kind a character has room for (the check in the log of `vivr/src/holster.rs`; facts only, no code copied) | [VISE](https://github.com/letilav0/VISE) (Copyright (c) 2026 letilav0), `docs/re-deep/inventory-weapons-combat-1.0.2.1.md` | MIT (the licence's text is below) |
| How a tile of our own is put on the phone's home screen, its icon and its events (`vivr/src/phonetile.rs`, `vivr/src/phoneapp.rs`), and a picture of our own on the handset's screen (`vivr/src/handset.rs`), written anew in Rust | [VISE](https://github.com/letilav0/VISE) (Copyright (c) 2026 letilav0), `core/src/game_ui.cpp`; [ViceHook](https://github.com/0x000NULL/vicehook) (Copyright (c) 2026 Ethan Aldrich), `src/flow.cpp`; [PumpDump](https://github.com/cursssed/PumpDump) (Copyright (c) 2026 Astolpho Sylvain (cursssed)), `src/platform/vise/handset.rs` | MIT (the licence's text is below) |
| The commands and addresses for the distance of detail (`vivr/src/detail.rs`), and the command that tells a hotwire (`vivr/src/pedask.rs`); facts only | VISE; ViceHook; Vodka Continued; Tequila | MIT; CC BY 4.0; GPL-3.0-or-later |
| The three bytes that make the game draw its own masks for glass and particles, with their addresses (`game_masks` in `vivr_host/src/gamefix.rs`) | PengVIn commit `8193d6cd` (`FSR_MASKS`), through mothercore `7fb93ab9d1` and [pull request 681](https://git.gtahub.st/ClemEsBot1/vodka-continued/pulls/681) of Vodka Continued | GPL-3.0-or-later |
| The change that gives hair the sun's shadow, with its address and bytes (`hair_sun_shadow` in `vivr_host/src/gamefix.rs`) | larp-more-better, `apps/larp/src/hair.rs`, through vodka-rdna `cb8e29b` and pull request 4595 of Vodka by VGLALALA | GPL-3.0-or-later |
| What is known of the values in the depth texture's second plane (two bit tests for vehicles, in the note of `vivr_host/src/dump.rs`) | Vodka Continued 1.1.5, `crates/larp-gpu/src/fgcar/mask.rs` | GPL-3.0-or-later |
| The sharpening of the picture (`sharpen` in `vivr_host/src/render.rs`, after the formula of contrast adaptive sharpening, written for our passes) | [FidelityFX CAS](https://github.com/GPUOpen-Effects/FidelityFX-CAS) (Copyright (c) 2017-2020 Advanced Micro Devices, Inc.) | MIT (the licence's text is below) |
| The size of the picture on the game's handset, and what its screen needs to take one (`vivr/src/handset.rs`, `vivr/src/phonepage.rs`; facts only, no code copied) | [phone-kit](https://github.com/dazacode/phone-kit) by dazacode | MIT or Apache-2.0 |

PureDark's `PDAFWPlugin.dll` (optional, off by default) is not part of this repository or its
releases: the launcher downloads it from
[its author's release](https://github.com/PureDark/UEVR/releases/tag/UEVR_AFW_v1.0-beta.6) when the
player presses the button, or players download it themselves; the host only loads the build with the
SHA-256 pinned in `pd.cpp`.

The host DLL runs inside the Xbox Series emulator [larp](https://github.com/larpcity/larp) (GPL-3.0),
but does not link to it or include any of its code.

## Projects we learned from

| Project | Licence | Notes |
|---------|---------|-------|
| [Cyberpunk 2077 VR port](https://github.com/dariulone/cyberpunk-vr-port) | MIT | Frame/pose labelling, depth-based stereo (OSR). Code may be reused with its MIT notice. |
| [FRIK, Fallout 4 VR Body](https://github.com/rollingrock/Fallout-4-VR-Body) | GPL-3.0 | Body placement, head hiding, smoothing. Compatible with this repo's licence; keep its notices if code is reused. |
| [larp-vr](https://github.com/egaliTechnology/larp-vr) | GPL-3.0 | Moving the game's global camera with the eye (hair drawn from the right place), motion vectors for AFW. |
| OFXR-Bridge, HIGGS, PLANCK | GPL-3.0 | Ideas only so far. |
| VRIK (Skyrim VR), AFW | Closed source | Inspiration only. Never copy or decompile. |

If you add code from another project, add a row here and keep the original copyright notice in the
file.

## MIT licence

For the code above taken under it, with the copyright lines given in its row:

> Permission is hereby granted, free of charge, to any person obtaining a copy
> of this software and associated documentation files (the "Software"), to deal
> in the Software without restriction, including without limitation the rights
> to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
> copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all
> copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
> IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
> FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
> AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
> LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
> SOFTWARE.
