# Reconstruction coverage

## Reading the numbers

The [generated dashboard](README.md#rewrite-progress) counts functions from
the public ledger and [rewrite overlay](docs/rewrite-overlay.json) against
[mafia-re](https://github.com/Marvisak/mafia-re) (`2a0d9f5` denominators and
`game-vc6-matches` 99.5% VC6 reference: **4,511 / 4,511** named VC6 functions
ported across `Game.exe`, `LS3DF.dll`, `rw_data.dll`, and Czech `Setup.exe`,
plus **87 / 87** named VC6 `IJoy.dll` functions ported in
`lhr_decomp_parity::vc6_ijoy_parity` and live-wired into `lhr-app`).
Keep **source-ported parity** separate from **live-wired runtime execution**:
of the **58** modules in `lhr-decomp-parity`, **38** are directly live-called
by `lhr-engine`/`lhr-app`, **13** are re-exported contract modules, and **7**
remain standalone contract-only ports (`vc6_ls3df_igraph_*`, `vc6_menu_*`,
`vc6_tools_cache_main_parity`). A function count does not prove every caller
reaches it in play, nor does it measure visual equivalence or full-campaign
completion.

The [October 2026 ledger](docs/PROGRESS.md) remains frozen (311 accepted scoped
entries, 114 reviewed contracts, 0/12 strict system gate). Keep that historical
measure separate from the current engine.

## Campaign checks

Opt-in checks run on a local PC installation through the live Rust gameplay
host, verifying script progression, actors, vehicles, and clean teardown. Some
tests start at a checkpoint, skip recordings, or place the player near a
detector to isolate a later interaction. See
[campaign check commands](docs/RUNNING.md#campaign-checks-with-local-game-data)
and [campaign_tests.rs](crates/lhr-app/src/live_gameplay_host/campaign_tests.rs).

| Mode / Chapter | Paths exercised | Test boundary |
| --- | --- | --- |
| Chapter 1 | Escape the pursuit, deliver passengers, enter the taxi scene; abandon the car, read failure reason, and retry | Steering and pedals with and without skipping the 3 recordings; separate Windows DX12 test verifies map, failure, and retry in a real window |
| Chapter 2 | Drive all 5 taxi fares and enter the alley; escape the alley or fail under gunfire and at wrong turns | Taxi and alley are separate tests; alley starts on foot |
| Chapter 3 | Learn the vehicle, get equipment, damage the 3 parked cars, return to the bar, and request Chapter 4 | Places the player near selected city triggers |
| Chapter 4 | Briefing, Vincenzo pickup, Ralph FordA lesson, Sam & Paulie boarding, city collections, Motorest gunfight & rescue, countryside car chase, and interlude transition to Chapter 5 | Skips recordings, places the player near triggers/firing positions, and plays combat, escape, and mission transfers live |
| Chapter 5 | Briefing, Ralph Chevrolet lesson, Bob gate/garage escort, race car unlock, Bertone sabotage, return to autodrom, and transition to Chapter 6 | Skips recordings, places the player near triggers, and exercises carried-car transfer and full mission chain |
| Chapter 6 | Reach Fairplay, win after saving/reloading, lose, retry, return the Phaeton, and continue to Chapter 7; lockpick detection | City and race checks are separate; automated driver sends steering/pedals to the 5-lap race |
| Chapter 8 | Carry health and inventory through hotel and church, heal, fight reinforcements, return, and trigger next interlude; bomb failure | Interior encounters use checkpoint setups; door motion and collision precede entry |
| Chapter 20 | Leave apartment, visit gunsmith, enter gallery, fight guards, recover ammo, trigger both final encounters, and finish credits | Entrance uses gameplay inputs; later test positions at detectors/firing spots, skips middle recordings, and plays the ending in full |
| Ch. 4–5, 7, 9–19 (46 scenes) + `TUTORIAL` + `EXTREME` | [Progression probes](crates/lhr-engine/tests/retail_chapters_progression.rs) exercise 13 briefings, 20 action scenes and 13 secondary scenes, with save/reload in the 20 action scenes. [Objective probes](crates/lhr-engine/tests/retail_objectives/main.rs) exercise binary slots across the 46 scenes. [Tutorial and Extreme](crates/lhr-engine/tests/retail_all_chapters_m63.rs) have 30-tick boot and teardown checks. | Cold starts may have only a camera. Completing the objectives and transferring state across each entire chapter remains open. |
| Freeride (5/5 variants) | `freeride`, `freeridenoc`, `freekrajina`, `freekrajinanoc`, `freeitaly` spawn Tommy + `TomyhoAuto` via `FreerideSetup`/`FreerideSetupAfter`, survive 30 ticks (`!game_over`), and tear down cleanly (`zero_leaks=true`) | Interactive Czech `GM_FreeRide` setup modal wired in main menu; does not replace manual long-session play |

**Scene count reconciliation:** Retail `A1.dta` contains **70 scenes** (63
story scenes across 20 chapters + 4 intermezzos + `fmv konec` + `TUTORIAL` +
`EXTREME`), plus **5 Freeride maps**. The audit across 70 retail `A1.dta` scenes covers
3,606 scripts (95,612 emitted instructions, 0 unsupported opcodes),
actor instantiation, 5-tick boot, and zero-leak teardown in
[retail_all_chapters_m63.rs](crates/lhr-engine/tests/retail_all_chapters_m63.rs).
Full-objective tests cover **8/20 story chapters** (1, 2, 3, 4, 5, 6, 8 and 20).
The other 12 chapters have individual scene checks. `TUTORIAL`, `EXTREME`
and all five Freeride variants have 30-tick gameplay and teardown checks.
These routes have no side-by-side comparison against `Game.exe`.

[Objective probes](crates/lhr-engine/tests/retail_objectives/main.rs) check
46 scenes individually. Only the Chapter 7 transfer to Sarah carries the
previous session forward. The tests check selected objectives, inputs, actor
counts and teardown. In 21 scenes the selected player has a live actor and
frame. The other 25 start with a free camera. Their displacement measures
camera movement only. All 46 slot checks change health before loading and
exercise 20 subsequent ticks in the same session. Chapter 17 tests an explicitly equipped rifle
in the briefing and rejects an unarmed scope request in the prison.
Four compile interruptions are tracked separately from gameplay failures
(one detector in `MISE05-SALIERY`, two entities in `MISE10-LETISTE` and
one entity in `mise15-mesto`). These checks do not establish full chapter completion.

Traffic braking, driver patience, pedestrian detours and the grip and collision
adjustments are host simulations. Ordinary traffic remains lane-constrained.
The ambient horn uses an installed sound when available.

Notes on retail data edge cases observed during checks:
- In Chapter 1, the tested installation lacks scene/diff programs for four
  intro callback names (`KourCig1`, `KourCig1jiskry`, `KourVydech`,
  `StrelbaOn`); playback logs the missing callbacks and continues.
- In Chapter 20, the tested installation lacks `sounds/33000005.wav`; the ending
  test distinguishes missing files from silent audio mixes and does not verify
  physical speaker output.

## Remaining boundaries

| Area | Available in the Rust host | Known gaps and further work |
| --- | --- | --- |
| Assets and animation | Archive and loose-file loading, all 95 retail `.mnu` layouts, particle definitions, GPU skeletal skinning, 5DS animations, rifle stance, directional deaths, `.rep` cutscenes with 3D audio and facial morphs, parser fuzz tests | More derived actor formats, full scale-track parity, exact animation event timing |
| Movement and combat | Static/dynamic collision, waypoint navigation (`vc6_ai_pathweb_parity`), 15-weapon arsenal with Mosin-Nagant scope, vertical aiming, cover-using tactical AI, melee block/heavy strikes, drowning, ledge vaulting, panic/fleeing, 100% retail `MISE01`–`MISE20` opcodes | Full multi-minute objective playthroughs for Chapters 7 and 9–19 (46 individual scenes covered by probes across Ch. 4–5, 7, 9–19); rigid-body contact parity; item physics |
| Vehicles and police | 4-wheel raycast suspension, drivetrain/clutch/gearbox/Ackermann steering, VC6 live-wired car/damage/debris/railway/bridge/gunshot/explosion parity, crash deformation, 6-DOF drift/slopes/rollover, fuel stall, cracked glass, tram/drawbridge collisions, manual transmission, Autodrom racing + championship, 3-tier police with spike strips, Freeride services | Traffic lane changes, multi-unit officer coordination, side-by-side original tire/suspension curve comparison |
| Graphics and UI | `wgpu` renderer (Vulkan/DX12/Metal), dynamic lights, sun shadows, planar water and mirror reflections, headlight projectors, environment maps, fog, decals, roof-occluded rain, lensflares, Czech menus/HUD, Options/Controls, Profiles | Multi-light/cascaded shadow parity, pixel-level comparison with the original renderer, standalone `Setup.exe` UI not wired |
| Input, audio, and video | Keyboard and mouse with interactive rebinding, full 87/87 VC6 `IJoy.dll` joystick/wheel/FFB engine (`vc6_ijoy_parity`) live-wired with Windows XInput + rumble force feedback, native Wayland/X11, pure-Rust `.ogg` music, WAV streaming, uncompressed AVI, DTA-backed FMV video resolution, spatial 3D voice-overs with lip-sync, vehicle/world SFX, surface footsteps, Doppler/reverb, 14-track city radio | Native OS DirectInput/evdev/HID steering-wheel hardware bridge for Linux/macOS (the `IJoy.dll` state machine and software backend are live-wired); compressed `.bik`/Indeo `.avi` FMVs require external `ffmpeg` on `PATH`; macOS/Linux interactive audio/input verification |
| Saves and parity | Multi-slot + autosave browser (slots 0–5), cross-mission reload, mid-mission VM/world state, vehicle damage/garage/arsenal persistence, Options/Controls persistence, Profile CRUD, retail PC `Game.exe` binary `.sav` profile (1,052-byte payload) & `.000`–`.599` slot header/import/export codec (`binary_savegame::retail_game_exe`), 38/58 `lhr-decomp-parity` modules live-called in runtime | Arbitrary retail `Game.exe` mid-mission VM heap snapshots (actor binary chunks) are not cross-loadable; 7/58 `lhr-decomp-parity` modules remain standalone contract-only ports (`vc6_ls3df_igraph_*`, `vc6_menu_*`, `vc6_tools_cache_main_parity`) |

Automated synthetic suites ([e2e_smoke_harness.rs](crates/lhr-engine/tests/e2e_smoke_harness.rs),
[parser_fuzz.rs](crates/lhr-assets/tests/parser_fuzz.rs),
[parser_fuzz_and_perf.rs](crates/lhr-engine/tests/parser_fuzz_and_perf.rs))
verify binary parsers, 120-tick physics/AI/HUD performance, and golden-pixel
HUD rendering without game files. On Windows, the DX12 window test drives the
live keyboard handler with F12 captures and checks owner teardown across
restart and shutdown.

[Acceptance criteria](docs/GOALS.md) · [Runtime boundaries](docs/architecture/rust-compatibility-boundaries.md)
