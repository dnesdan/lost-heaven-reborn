# Lost Heaven Reborn

Lost Heaven Reborn is an independent Rust engine for the original PC data of
*Mafia: The City of Lost Heaven* (2002). You need your own legally obtained PC
installation. The engine reads retail `A0`–`AC.dta` archives and loose assets
directly in place — without the original executable, a decompiler, or an asset
conversion step.

## What you can play

Launch into the Czech main menu to start *Nová hra*, *Volná jízda* (all 5 day,
night, countryside, and Little Italy maps), chapter select, *Výcvik*, *Extrémní
jízda*, the Autodrom racing championship, or *Autoencyklopedie*.

- **Story campaign.** Retail `scene2.bin` scripts drive objectives, detectors,
  cutscene recordings (`.rep`), failure states, and mission transitions across
  all 20 story chapters (70 retail `A1.dta` scenes), with mid-mission save/load,
  autosaves, and retail PC `Game.exe` `.sav` profile (1,052B) + `.000`–`.599`
  slot header import/export. Automated full-objective playthrough tests cover
  Chapters 1, 2, 3, 6, 8, and 20; all 46/46 scenes across the remaining 14
  chapters pass interactive progression + binary save/reload + zero-leak retail
  E2E verification (`retail_chapters_progression.rs`), and `TUTORIAL`, `EXTREME`,
  and all 5 Freeride variants pass 30-tick live retail E2E checks.
- **City, driving, and combat.** Drive across Lost Heaven with 6-DOF vehicle
  handling, optional manual transmission, fuel consumption, crash deformation,
  2-stage cracked glass, dynamic trams and drawbridges, ambient traffic and
  pedestrians, 3-tier police pursuits with roadblock spike strips, and Freeride
  services (gas stations, Salieri's Garage, Yellow Pete's Gunshop, taxi fares,
  and 14-track city radio). On foot, use the 15-weapon arsenal (including sniper
  scope and melee blocking), ledge vaulting, carjacking, and tactical AI cover.
- **Rendering, UI, audio, and video.** Renders via `wgpu` (Vulkan on Linux and
  Windows, Direct3D 12 via `WGPU_BACKEND=dx12` on Windows, Metal on macOS) with
  bilinear/anisotropic filtering, GPU skeletal skinning, dynamic lights,
  projectors, sun shadows, planar water/mirror reflections, parabolic
  environment maps, and retail-aligned 2D HUD and menus (keyboard + mouse).
  All 37 retail `.ogg` music tracks and PCM WAV effects decode natively in pure
  Rust; compressed `.bik` and Indeo `.avi` FMVs require optional `ffmpeg` on
  `PATH`.
- **Known limits.** Linux/macOS native OS steering-wheel hardware bridges
  (the full 87/87 VC6 `IJoy.dll` joystick/wheel/FFB engine is live-wired with
  Windows XInput + rumble), standalone `Setup.exe` UI, multi-light/cascaded
  shadow parity, and arbitrary retail `Game.exe` mid-mission VM heap dumps
  (beyond `.sav` profiles and `.000`–`.599` slot headers) are not implemented.
  See [Coverage](COVERAGE.md) for the full breakdown of live paths vs.
  remaining gaps.

## How to read the evidence

Distinguish **source-ported function counts** (Rust ports tracked against
[`mafia-re`](https://github.com/Marvisak/mafia-re) in the dashboard below,
with **38/58** `lhr-decomp-parity` modules directly live-called by
`lhr-engine`/`lhr-app`, 13 re-exported contract modules, and 7 standalone
contract-only ports) from **live-wired runtime execution** (interactive
gameplay and end-to-end retail tests). See [Coverage](COVERAGE.md),
[Reconstruction goals](docs/GOALS.md), [Progress notes](docs/PROGRESS.md), and
[Screenshots](docs/screenshots/README.md).

<!-- rewrite-progress:start -->
## Rewrite progress

<p align="center">
<img src="docs/rewrite/game.svg" width="49%">
<img src="docs/rewrite/ls3df.svg" width="49%">
<img src="docs/rewrite/rw_data.svg" width="49%">
<img src="docs/rewrite/setup.svg" width="49%">
</p>

The cards count each binary's own functions, without the C runtime linked into it. *Implemented* is how many of them have reviewed Rust source with tests. *Stubs* are placeholders: functions that only return an error, are named `*_unsupported`/`*_unavailable`/`*_stub`, or whose evidence marks them STUB; they are listed for traceability and excluded from Implemented. *Verified* is how many implemented functions carry original-data or instruction-level differential evidence on top. There is no reccmp score here: byte-exact C++ matching does not apply to behavioral Rust ports. The function counts come from audited `mafia-re` (`2a0d9f5`, `--nolib`) own-function inventories (excluding CRT and external libraries). `rw_data.dll` additionally reports construction-covered CRT/startup/empty/synthetic helpers (no separate code; covering construction + transparent evidence, contract tier only) apart from behavior ports. Static pseudocode retention, scoped ports, tests and original-runtime comparisons are independent measures and are never combined into one percentage.

| Binary | Implemented | Verified | Stubs (excluded) |
| --- | ---: | ---: | ---: |
| `Game.exe` | 3648/4573 (79.8%) | 668 | 0 |
| `LS3DF.dll` | 1179/1361 (86.6%) | 603 | 0 |
| `rw_data.dll` | 24/62 (38.7%) + 38 covered | 17 | 0 |
| `Setup.exe (supplied configuration)` | 14/17 (82.4%) | 5 | 0 |

Note: PS2 `SLUS_206.71` supplies linker naming evidence only, without function coverage. Installer/bootstrap helpers (`DrvMgt.dll`, `INet.dll`, `IJoy.dll`, codecs) are unmeasured boundaries, not zero ports.

Script VM: 398 base + 121 entity opcodes decoded; executing frontier advances with the probe (all 328 observed retail scene2.bin opcodes dispatched across 70 retail A1.dta scenes; 6/20 chapters full playthrough + 46/46 Ch. 4–5/7/9–19 scenes interactive progression & save/reload E2E + 5/5 Freeride variants verified on retail data; some opcodes remain host-approximated or deferred).

Gap: Denominators use audited mafia-re (2a0d9f5, --nolib) own-function counts (no CRT or external libraries). All 4,511 named VC6-matched functions across Game.exe (3,400/3,400), LS3DF.dll (1,072/1,072), rw_data.dll (26/26), and Czech Setup.exe (13/13) are ported and unit-tested; remaining denominator slots are compiler-generated thunks/templates/inline helpers. rw_data.dll has 24 behavior ports + 38 construction-covered helpers (62/62). All 87/87 named VC6 IJoy.dll functions (DirectInput joystick/wheel/FFB) are ported in lhr-decomp-parity::vc6_ijoy_parity and live-wired into lhr-app::host_gamepad (remaining 10 of 97 own slots are CRT/thunk glue). Across lhr-decomp-parity's 58 modules, 38 are directly live-called from lhr-engine/lhr-app, 13 are re-exported contract modules, and 7 remain standalone contract-only ports.

<!-- rewrite-progress:end -->

## Build and run

Requires Rust 1.99.1 and your own PC Mafia installation. All 9 workspace crates
build with locked dependencies (7 of 9 enforce `#![forbid(unsafe_code)]`;
`lhr-app` provides binary `lhr-engine`).

```sh
./scripts/setup.sh
./scripts/test.sh

# Czech main menu (add --play-intro-logos for skippable intro FMVs via optional ffmpeg)
./scripts/run.sh --root /path/to/Mafia

# Jump directly into live gameplay (Windows Direct3D 12: set WGPU_BACKEND=dx12)
./scripts/run.sh --play-mission --root /path/to/Mafia --mission MISE01
./scripts/run.sh --play-mission --root /path/to/Mafia --mission freeride
./scripts/run.sh --play-mission --root /path/to/Mafia --mission freeridenoc

# Headless scripted screenshot capture
./scripts/run.sh --gameplay-capture out.png --root /path/to/Mafia --mission freeride \
  --gameplay-script city-showcase --gameplay-ticks 90
```

### Controls

| Action | Default input |
| --- | --- |
| Move / drive, sprint, crouch | WASD, Shift, Ctrl |
| Jump / vault or handbrake | Space |
| Interact, enter/exit/carjack vehicle, search body | E |
| Select weapon, cycle weapons, draw/holster | 1–6, `[` / `]` or wheel, Q |
| Fire / strike (hold for heavy), melee block, reload, scope | LMB or F, B or RMB, R, Z |
| Look around, toggle mouse look, cycle camera | Hold RMB, F4, C |
| Map, headlights, horn, speed limiter, siren, turn signals | Tab or M, L, H, F5, K, `,` / `.` |
| Manual gears up / down (when enabled in Options) | X / PageUp, V / PageDown |
| Refuel / medkit, Salieri's Garage, Yellow Pete's Gunshop | G, F6, F7 |
| City radio next / previous track | N, B |
| Skip cutscene/FMV, close map or pause | Esc |
| Rollover recovery / retry, screenshot | R, F12 |

All menu modals support keyboard and mouse (hover, left-click, right-click
Back, wheel scroll), and 19 actions can be rebound in *Nastavení*. Saves are
stored under `LostHeavenReborn/savegame/` in your platform user data directory.
See [Running & setup guide](docs/RUNNING.md) for platform instructions,
[campaign checks](docs/RUNNING.md#campaign-checks-with-local-game-data), and
diagnostic probes.

## Engine Lab

Optional standalone scene/model viewer that runs without game data:

```sh
source scripts/common.sh
cargo run --locked -p lhr-app --features engine-lab -- --synthetic --lab
```

See [Engine Lab controls and presets](docs/RUNNING.md#engine-lab).

Code is MIT licensed (see [LICENSE](LICENSE) and
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)). Game assets and trademarks
belong to their respective owners.
