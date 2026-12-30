# Lost Heaven Reborn

Lost Heaven Reborn is an independent Rust engine for the original PC data of
*Mafia: The City of Lost Heaven* (2002), organized as a 9-crate acyclic
workspace (`lhr-assets`, `lhr-math-native`, `lhr-decomp-parity`,
`lhr-script-vm`, `lhr-render`, `lhr-ls3df`, `lhr-ui-hud`, `lhr-engine` with
`#![forbid(unsafe_code)]`, and `lhr-app` providing binary `lhr-engine`). You
need your own installation. The engine reads the game files in place. It runs
without the original executable, a decompiler or a separate asset conversion
step.

## What you can play

Choose *Nová hra* for the taxi chase or *Volná jízda* to explore the city.
The main menu also offers chapter selection, training, Extreme, the racing
championship and the car showroom. A direct scene start is useful for
inspection. It can lack equipment, a car or a script entry supplied by the
previous scene.

- **Story.** The original `scene2.bin` programs own objectives, checkpoints,
  failure, and scene transitions across **all 65/65 catalogued scenes** — all
  20/20 story chapters (63/63 story scenes), the retail 4-chapter intermezzo
  chain, plus graduated `TUTORIAL` and `EXTREME` — backed by **100% retail
  `MISE01`–`MISE20` VM opcodes (`328/328` + `199 CAR_SETPROJECTOR`)** and all
  **27/27 `C_mission::CreateActor` classes**, verified across **70/70 retail
  `A1.dta` scenes** (`3,606` scripts, `95,612` instructions, 0 unsupported
  opcodes, `zero_leaks=true`). Coverage spans cross-chapter, tactical, weather,
  vehicle, `AiGroups`, `TestLineV` `ENEMY_WATCH`, `217 CONSOLE_ADDTEXT`,
  `357 PLAY_AVI_INTRO` (in-window FMVs such as `fmv konec` and
  `fmv intermezzo05`), and setpiece/mode opcodes (airplanes, wagons/railways,
  crates/trucks, steamboat/bridge, actor duplication/deletion, remote
  cross-script registers, NPC kill events, `CTRL_READ*`, `TAXIDRIVER_ENABLE`,
  `PUMPER_CANWORK`, `CAR_INWATER`, and `FRAMEISTELEPHONE`). Recorded `.rep`
  Cutscenes 2.0 drive car lerp/SLERP + `CAR_REC_TYPE_PART`, camera
  `SetFrameSector`, 3D `S_cutscene_sound` WAVs, textured overlays, facial
  `S_cutscene_morph` morphs, and gaze targets. Mid-mission VM saves (`VMS2` +
  `WRL1`) and disk `AUTOSAVEGAME`/`AUTOSAVEGAMEFULL` (`mafiaNNN.000`) allow
  saving and reloading across native chapters. A change of scene requires the
  mission to reach its own transition.
- **City and races.** Native Simulation 2.0 pairs typed `vehicle_layout` views
  (`VehicleView`/`VehicleMut`, eliminating 117 x86 register tokens) with live
  `C_Vehicle` 4-wheel raycast suspension, native drivetrain/clutch/gearbox/
  Ackermann steering, and pre-Lock crash vertex deformation alongside 6-DOF
  vehicle dynamics (`step_vehicle_drive_6dof`: slope gravity, airborne freefall
  + hard landing, 2D lateral drift/surface grip, rollover + `R` recovery), fuel
  stall (`car_fuel <= 0`), dynamic tram & raised drawbridge OBB collisions with
  mass-weighted PIT/T-bone impulses, 2-stage cracked glass (`maps/2ft19r.bmp` +
  `2ft19r+.bmp`, incl. tram `RWINDOW_CRACKED`), vehicle damage/destruction
  (preserved across saves) and extended `C_DropOut` parts, player police siren
  (`K`), turn signals (`,`/`.`), and optional manual transmission (`X`/`PageUp`
  shift up, `V`/`PageDown` shift down, `gear1.wav` SFX, redline cap, Reverse
  `-1`). Combat and world AI combine weapon-ID-dispatched cooldown/recoil/
  damage/ballistic spread & shotgun pellets across the 15-weapon `predmety.def`
  arsenal (with Mosin-Nagant scope `Z`), 3D ray-capsule vertical aiming, a
  native `WebPath` + `clusters.seg` (`AiSegCorner`) tactical AI director
  (`AiSensors`, cover crouch/peek, `beware_cross_fire` evasion, strict VM
  `script_job` guard), melee blocking (`B`/RMB) & heavy charge, 12 directional
  death animations, `MAT_WATER_DEATH` drowning, `Do_Jump` ledge vaulting,
  animated car boarding/exiting + carjacking, pedestrian panic/fleeing &
  drawbridge yielding, and witness-gated 3-tier police (tickets, hit-and-run,
  pursuits, and `C_irenka` roadblock spike strips). Freeride includes city
  services with `GasStation`/`Garage`/`Gunshop` map blips (`G` refueling +
  `C_pumper`, proximity-checked Salieri's Garage `F6` spawning real drivable
  `ActorVtable::Car` vehicles, proximity-checked Yellow Pete's Gunshop `F7`,
  Lucas Bertone Workshop, authentic 8-district taxi fares, and 14-track city
  radio `N`/`B`). In the story, Fairplay starts a five-lap race on the installed
  Autodrom circuit with 12 3D rivals (direct `mise06-autodrom` and the separate
  championship use 3 opponents).
- **Presentation.** The `wgpu` renderer (`#![forbid(unsafe_code)]` across
  `lhr-render`, `lhr-engine`, `lhr-assets`, `lhr-ls3df`, `lhr-ui-hud`,
  `lhr-script-vm`, and `lhr-decomp-parity`) implements GPU Architecture 3.0 and
  Visual 3.0: `MAX_DYNAMIC_LIGHTS = 64` storage-buffer lights, a static GPU
  mesh residency pool (`ResidentSceneSnapshot` / `SceneGpuSync` with 300-frame
  hysteresis + VB/IB revision tracking), GPU skeletal skinning
  (`SkinWeightVertex` + `GpuBoneMatrixPair` + skinned shadow pass
  `vs_shadow_skinned`/`vs_shadow_cutout_skinned`), batched GPU 2D HUD
  (`HudSpriteBatch` with circular radar clip & retail bitmap font atlas), up to
  8 real 3D world-space projectors (`SceneProjector`, `maps/9projector.bmp`
  headlight beams, brake/reverse projections, native `FrameKind::Projector`),
  arbitrary-plane Householder planar reflections (vertical wall mirrors such as
  `autosalon/zrcadlo.4ds` + horizontal water with `C_tshift` UV scrolling),
  real 4DS `env_texture` (`maps/env2.bmp`, exact LS3DF `ENVMODE_*`/
  `ENVBLEND_*`), static `effects.bin` textured animated particles &
  `FrameKind::Emitor` billboards, per-sector `FogMode::{Linear, Exp, Exp2}` +
  `VISF_NO_FOG` alongside `I3DLIGHT_LAYEREDFOG` height fog, smooth GPU vertex
  normals, directional + hemispheric dynamic mesh lighting, no-Z-write
  `Blend`/`Additive` transparency, CPU alpha-aware box-filter mipmaps making
  `4×`/`16×` anisotropic filtering effective, Shadow Map 2.0 (`ColorKey`
  cutout pass, forward frustum shift, light-space texel snapping, bounding-sphere
  culling, lightmap attenuation), 3D persistent world decals, roof-occluded
  rain, `TestLineV` LOS-occluded lensflares, and 2-stage cracked glass
  (`maps/2ft19r.bmp` + `2ft19r+.bmp`). Menus and overlays render through native
  `.mnu`-anchored GPU UI widgets (`RetailMenuCatalog` + `*b"pupu"` fix for all
  95 retail `.mnu` files), an animated `00menu` 3D office camera with 60 FPS
  `WaitUntil` pacing and cached `Arc<Installation>` lookups, fixed retail HUD
  UV slicing (`1int.tga`/`0textura.tga`/`2int*.tga` MPH dials + analog
  RPM/Fuel needles + speed-limiter lamp + dedicated `2int.tga` 50×50 Compass
  dial), a 19-row Czech Options menu & 21-row Controls submenu
  (`LHR_OPTIONS_V2`: MSAA 4×, anisotropic 1×/4×/16×, draw distance,
  `sun_shadows`, `planar_reflections`, `mouse_sensitivity`, `invert_mouse_y`,
  `manual_transmission`, `DisplayMode`, `ResolutionPreset`, `VSync`, and
  interactive keyboard & mouse rebinding across 19 `BindableAction`s with
  context-aware conflict swap), and Profile create/custom-name/rename/delete
  UI. Audio and video decode all 37 retail `.ogg` music tracks natively in pure
  Rust via `lewton` with non-blocking async loading, stream PCM WAV natively in
  pure Rust, and decode/stream uncompressed RIFF/AVI (`BI_RGB` + `01wb` PCM
  audio) natively in pure Rust via `VideoDecoderBackend` — with optional
  `ffmpeg` used only for compressed `.bik`/`.avi` FMVs (`--play-intro-logos`,
  `--play-video`, `357 PLAY_AVI_INTRO`, ~1.06 MiB peak audio RAM with A/V
  sync), alongside per-vehicle `C_Vehicle_sounds` banks, real `A0.dta` SFX,
  surface-material-aware footsteps, 4-channel 3D spatial voice-overs &
  concurrent lip-sync, `runtime_audio` DSP, and structured typed error enums
  (`SaveGameError`, `CarSimError`, `ActorInitError`, `MissionSessionError`,
  `VideoDecodeError`). Language and asset availability depend on the
  installation.

## How to read the evidence

This is a work in progress. Distinguish **source-ported parity** (reviewed Rust
ports of `Game.exe`/`LS3DF.dll`/`rw_data.dll`/`Setup.exe` functions counted in
the dashboard below) from **live-wired runtime execution** (which paths are
actively connected and exercised in interactive play and tests). Although all
20 story chapters plus `TUTORIAL` and `EXTREME` (`65/65` catalogued scenes) are
graduated to native `scene2.bin` VM ownership and 70/70 retail `A1.dta` scenes
pass script compilation, boot, and zero-leak teardown checks, host subsystems
still drive parts of movement, combat, vehicles, racing, and non-story modes,
and installed-data interactive campaign tests currently verify Chapters 1, 2, 3,
6, 8, and 20 rather than every branch of a continuous playthrough.
Some tests start at a checkpoint or place the player near a detector to isolate
a later interaction. A clean scene close and a successful script path answer
different questions.

[Coverage](COVERAGE.md) lists the paths exercised and known gaps.
[Reconstruction goals](docs/GOALS.md) describes the acceptance criteria.
The generated dashboard counts mapped functions against the pinned
[`mafia-re`](https://github.com/Marvisak/mafia-re) reference. A function
match alone cannot establish that all callers reach it during play.

<!-- rewrite-progress:start -->
## Rewrite progress

<p align="center">
<img src="docs/rewrite/game.svg" width="49%">
<img src="docs/rewrite/ls3df.svg" width="49%">
<img src="docs/rewrite/rw_data.svg" width="49%">
<img src="docs/rewrite/setup.svg" width="49%">
</p>

The cards count each binary's own functions, without the C runtime linked into it. *Implemented* is how many of them have reviewed Rust source with tests. *Stubs* are placeholders: functions that only return an error, are named `*_unsupported`/`*_unavailable`/`*_stub`, or whose evidence marks them STUB; they are listed for traceability and excluded from Implemented. *Verified* is how many implemented functions carry original-data or instruction-level differential evidence on top. There is no reccmp score here: byte-exact C++ matching does not apply to behavioral Rust ports. The function counts are exact but for `Game.exe`'s, an estimate until its code has been worked through. `rw_data.dll` additionally reports construction-covered CRT/startup/empty/synthetic helpers (no separate code; covering construction + transparent evidence, contract tier only) apart from behavior ports. Static pseudocode retention, scoped ports, tests and original-runtime comparisons are independent measures and are never combined into one percentage.

| Binary | Implemented | Verified | Stubs (excluded) |
| --- | ---: | ---: | ---: |
| `Game.exe` | 3097/4914* | 669 | 0 |
| `LS3DF.dll` | 1127/1714 | 603 | 0 |
| `rw_data.dll` | 24/62 + 38 covered | 17 | 0 |
| `Setup.exe (supplied configuration)` | 14/172 | 5 | 0 |

*Estimate: frozen inventory union. PS2 `SLUS_206.71` supplies linker naming evidence only, without function coverage. Installer/bootstrap helpers (`DrvMgt.dll`, `INet.dll`, `IJoy.dll`, codecs) are unmeasured boundaries, not zero ports.

Script VM: 398 base + 121 entity opcodes decoded; executing frontier advances with the probe (USE_LIGHTCACHE (180); GAME_NIGHTMISSION (81) executes; in Freeride, GameInitStart completes after SETTRAFFSECTORSND (317) and FREERIDE_TRAFFSETUP (389); MISE01 runs 300 live gameplay ticks across all 5 entities and 32 detectors (incl. supervisor/POLICEMANAGER_ADD, AUTOSAVEGAME 129, STREAM_CREATE 181) with 0 isolated frontiers, staging objective 1960001, subtitle 7200 ('Podzim 1930') and 5 police records).

Gap: All 62 own functions address-evidenced and audited: 24 behavior ports with Rust code+tests plus 38 construction-covered (4 XCU thunks proven by the live .CRT$XCU table + raw CALL/JMP decode, 12 further CRT startup, empty/synthetic dtors, placement-delete no-op, 16 STL templates; covering symbols + transparent evidence, contract tier only). Region 0x1000-0x1170 fully mapped contiguous, no gaps; Binja-only gap is zero. Oct 26-Nov 3 non-rw_data intake batches (actor factories, VM families, vehicle owners) remain unaudited and count at zero.

<!-- rewrite-progress:end -->

## Build and run

Rust 1.99.1 and locked dependencies are required across the 9-crate workspace
(application binary `lhr-engine` is provided by `lhr-app`). Use your own
legally obtained original PC installation as the asset root. Graphics backend:
Vulkan on Linux (native Wayland + X11 via `winit`), Metal on macOS, and Vulkan by
default on Windows (set `WGPU_BACKEND=dx12` on Windows to select Direct3D 12).
All 37 retail `.ogg` music tracks (`lewton`), PCM WAV streams, and uncompressed
RIFF/AVI (`BI_RGB` + `01wb` PCM) cinematics decode natively in pure Rust;
`ffmpeg` on `PATH` is optional and needed only for compressed `.bik`/`.avi`
FMVs. On Windows, `scripts/test.sh` runs Rust checks natively and requires WSL
for the full POSIX Python suites (portable progress checks also run standalone
via Windows `python`).

```sh
./scripts/setup.sh
./scripts/test.sh

# Launch the original Czech main menu (add --play-intro-logos for skippable intro FMVs)
./scripts/run.sh --root /path/to/Mafia
./scripts/run.sh --root /path/to/Mafia --play-intro-logos

# Jump directly into live interactive gameplay (set WGPU_BACKEND=dx12 on Windows for Direct3D 12)
./scripts/run.sh --play-mission --root /path/to/Mafia --mission MISE01
./scripts/run.sh --play-mission --root /path/to/Mafia --mission freeride

# Headless rendering checks with scripted inputs
./scripts/run.sh --gameplay-capture out.png --root /path/to/Mafia --mission MISE01 \
  --gameplay-script mise01-playthrough --gameplay-ticks 1050
./scripts/run.sh --gameplay-capture carcyclopedia.png --root /path/to/Mafia --mission autosalon \
  --gameplay-script carcyclopedia-showcase --gameplay-ticks 120
./scripts/run.sh --gameplay-capture championship.png --root /path/to/Mafia --mission mise06-autodrom \
  --gameplay-script championship-showcase --gameplay-ticks 240
./scripts/run.sh --gameplay-capture police.png --root /path/to/Mafia --mission freeride \
  --gameplay-script police-showcase --gameplay-ticks 240

# Play or capture a Mafia video (.avi / .bik / .mp4) with PlayLogo letterboxing (optional ffmpeg)
./scripts/run.sh --root /path/to/Mafia --play-video intro --play-video-capture video.png

# Standalone vehicle driving & skeletal animation inspection
./scripts/run.sh --root /path/to/Mafia --model models/taxi00.4ds --car-driving
./scripts/run.sh --root /path/to/Mafia --model models/TommyTAXIDRIVER.4ds --animation anims/breath01a.5ds --skeletal-animation
```

### In-game controls

| Action | Default input |
| --- | --- |
| Move or drive, sprint, crouch | WASD, Shift, Ctrl |
| Jump / ledge vault or handbrake | Space |
| Interact, enter/exit/carjack a car, search a body | E |
| Select a weapon family, cycle weapons, draw or holster | 1–6, `[` / `]` or mouse wheel, Q |
| Fire or strike (hold for heavy melee), melee block (on foot), reload, sniper scope (Mosin-Nagant) | Left mouse button or F, B or Right mouse button, R, Z |
| Look around, lock mouse look, cycle camera | Hold right mouse button, F4, C |
| Map, headlights, horn, speed limiter, police siren, turn signals | Tab or M, L, H, F5, K, `,` / `.` |
| Manual transmission shift up / shift down (when enabled in Options) | X / PageUp, V / PageDown |
| Gas station refuel (`$25`) / host medkit, Salieri's Garage (proximity), Yellow Pete's Gunshop (proximity) | G, F6, F7 |
| City radio next / previous track (14 tracks, in vehicle) | N, B |
| Skip a recording or FMV, close the map or pause | Esc |
| Rollover recovery / retry after failure, capture a screenshot | R, F12 |

Nineteen gameplay actions (`BindableAction`, including WASD, Fire/Aim, and
mouse buttons) can be interactively rebound via keyboard or mouse capture with
context-aware conflict swapping inside the 19-row Czech Options menu & 21-row
Controls submenu (`LHR_OPTIONS_V2`, rendered with native `.mnu`-anchored GPU UI
widgets). Weapon selection depends on what the
character holds; a scripted medicine cabinet, shop, or vehicle can require a
particular objective, proximity, or key. The 7-item Czech pause menu and main
menu include a multi-slot + autosave metadata browser (autosave slot 0 + manual
slots 1–5, `Delete`/`Backspace` deletion, automatic cross-mission scene reload)
and *Nastavení*. Rust saves are stored under `LostHeavenReborn/savegame/mafiaNNN.SSS`
in the platform user data directory (`%LOCALAPPDATA%` on Windows,
`$HOME/Library/Application Support` on macOS, `$XDG_DATA_HOME` or
`$HOME/.local/share` on Linux) with backwards-compatible binary save extensions
(`GAR1`/`ARS1`/`AMO1`/`VMS1`/`VMS2`/`WRL1`, unlocking full mid-mission VM &
world save/load on native chapters plus disk `AUTOSAVEGAME` -> `mafiaNNN.000`)
and `LHR_SAVE_V2`. Keep separate backups of original profiles and saves;
arbitrary original `Game.exe` mid-mission snapshots remain outside the
supported restore path.

[Full setup, probe, and run commands](docs/RUNNING.md).

## Engine Lab

Optional native scene/model browser with procedural scenes and presets.
Start without game files:

```sh
source scripts/common.sh
cargo run --locked -p lhr-app --features engine-lab -- --synthetic --lab
```

[Controls, presets and captures](docs/RUNNING.md#engine-lab).

Code is MIT licensed. Game assets and trademarks belong to their owners.
