# Build and run

The program reads a legally obtained original PC installation through `--root`.
Keep game files outside this repository. Rust 1.99.1 and `Cargo.lock` are pinned.
The original executable and reverse-engineering tools are not runtime inputs.

The menu opens the story, Freeride, Extreme, racing, training and the
Carcyclopedia. Select a campaign from its first scene when you want the
previous scene's equipment, vehicles and script entry. A direct load can
leave these inputs unset. See [coverage](../COVERAGE.md) for tested routes.

Use Vulkan on Linux, Metal on macOS and Vulkan or `WGPU_BACKEND=dx12` on
Windows. The startup probes below diagnose particular subsystems. For
interactive play, use the menu or `--play-mission`.

## Live gameplay, controls & showcase scripts

Launch the original Czech Main Menu or jump straight into any retail scene:

```sh
# Original Czech Main Menu (add --play-intro-logos for skippable in-window intro FMVs)
./scripts/run.sh --root /path/to/Mafia
./scripts/run.sh --root /path/to/Mafia --play-intro-logos

# Direct live gameplay (on Windows, defaults to Vulkan; set WGPU_BACKEND=dx12 for Direct3D 12)
./scripts/run.sh --play-mission --root /path/to/Mafia --mission MISE01
./scripts/run.sh --play-mission --root /path/to/Mafia --mission freeride
./scripts/run.sh --play-mission --root /path/to/Mafia --mission EXTREME
./scripts/run.sh --play-mission --root /path/to/Mafia --mission championship
./scripts/run.sh --play-mission --root /path/to/Mafia --mission autosalon
```

### Live gameplay & menu controls

Use WASD to walk or drive, Shift to sprint, Ctrl to crouch and Space to
jump / ledge-vault (`Do_Jump`) or apply the handbrake. Press E to interact,
board/exit or carjack a vehicle (animated entry/exit with door-obstruction
fallback). When stealing a car, the vehicle and the player's permissions
determine whether the attempt can start and how long it takes. Press E again
to enter after opening the lock. While driving — powered by Native Simulation
2.0 (`vehicle_layout` typed `VehicleView`/`VehicleMut` views, live `C_Vehicle`
4-wheel raycast suspension, native drivetrain/clutch/gearbox/Ackermann
steering, and pre-Lock crash vertex deformation) alongside 6-DOF vehicle
dynamics (slope gravity, airborne freefall + hard landing, 2D lateral
drift/surface grip, fuel stall at `car_fuel <= 0`, 2-stage cracked glass via
`maps/2ft19r.bmp` + `2ft19r+.bmp` incl. tram `RWINDOW_CRACKED`, and
tram/drawbridge OBB collisions) — use H for the horn, L for headlights, F5 for
the speed limiter, K for the player police siren, `,` / `.` for left/right turn
signals, R to recover a rolled-over car, X / PageUp and V / PageDown to shift
gears up/down when manual transmission is enabled in Options (`gear1.wav` SFX,
redline speed cap, Reverse `-1`), and N / B to switch across the 14-track Lost
Heaven city radio.

Select a weapon family with 1–6, or cycle across the full 15-weapon
`predmety.def` arsenal with `[` / `]` or the mouse wheel (cooldown, recoil,
damage, ballistic spread, and shotgun pellets dispatch by `active_item_id()`,
with true 3D ray-capsule vertical aiming on `CombatTarget`s and a native
`WebPath` + `clusters.seg` (`AiSegCorner`) tactical AI director featuring
`AiSensors`, cover crouch/peek, `beware_cross_fire` evasion, and a strict VM
`script_job` guard). Press the same
number key again to cycle through weapons in that family. Scripted chapters
use the character's inventory, so a slot may be empty. Press Q to holster or
draw, F or the left mouse button to fire or strike (hold for heavy melee
charge), B or right mouse button on foot for melee blocking, R to reload, and
Z to toggle the Mosin-Nagant telescopic sniper scope (FOV zoom and `sqrt`-free
reticle overlay). Use E near a searchable body, a first-aid cabinet, a door or
a movable box. Press Q while carrying a box to put it down. Press G to refuel
at a Gas Station (`$25`, with `C_pumper` attendants) or to use a nearby host
medkit where available. In Freeride, `GasStation`, `Garage` and `Gunshop`
locations appear as radar and full-map blips; press F6 near Salieri's Garage
(proximity-checked, up to 25 stored cars plus 19 Extreme prototypes, spawning
real drivable `ActorVtable::Car` vehicles with zero-leak teardown) and F7 near
Yellow Pete's Gunshop (proximity-checked Freeride cash economy), alongside
Lucas Bertone's Workshop and authentic 8-district Freeride taxi fares.

Hold the right mouse button or press F4 for mouse look. Use the arrow keys
to orbit the camera, C to change view, Tab or M for the map and F12 for a
screenshot. Esc closes the map, skips an active `.rep` recording or in-window
FMV (`357 PLAY_AVI_INTRO`, `--play-intro-logos`, `fmv konec`,
`fmv intermezzo05`), or opens the 7-item Czech pause menu (including the
multi-slot + autosave Save/Load metadata browser and *Nastavení*). R retries
after a mission failure or arrest. In the main menu, an animated `00menu` 3D
office camera smoothly frames each menu selection at 60 FPS `WaitUntil` pacing
with cached `Arc<Installation>` lookups and native `.mnu`-anchored GPU UI
widgets (`RetailMenuCatalog` + `*b"pupu"` fix across all 95 retail `.mnu`
files). All **65/65 catalogued scenes** (all 20/20 story chapters / 63 story
scenes + retail 4-chapter intermezzo chain + graduated `TUTORIAL` & `EXTREME`,
with 100% retail `MISE01`–`MISE20` VM opcodes `328/328` + `199 CAR_SETPROJECTOR`
and all `27/27` `C_mission::CreateActor` classes, verified across 70/70 retail
`A1.dta` scenes) are owned by native `scene2.bin` VM programs, which request
each transition; Enter does not skip an objective in script-driven scenes.

The **19-row Czech Options menu & 21-row Controls submenu (`LHR_OPTIONS_V2`)**
configures music/SFX volume, MPH/KMH speedometer, speed limiter default,
weather effects, MSAA 4×, anisotropic filtering (1×/4×/16× with CPU
alpha-aware box-filter mipmaps), draw-distance multiplier, `mouse_sensitivity`,
`invert_mouse_y`, `manual_transmission`, `sun_shadows` (Shadow Map 2.0:
`AlphaMode::ColorKey` cutout pass, GPU skinned shadow pass
`vs_shadow_skinned`/`vs_shadow_cutout_skinned`, forward frustum shift,
light-space texel snapping, bounding-sphere culling, lightmap attenuation),
`planar_reflections` (arbitrary-plane Householder planar reflections covering
both vertical wall mirrors such as `autosalon/zrcadlo.4ds` and horizontal water
with `C_tshift` UV scrolling and dynamic median water plane detection),
`DisplayMode` (Windowed/Borderless/Fullscreen), `ResolutionPreset`
(1280×720 to 3840×2160), `VSync`, and interactive keyboard & mouse rebinding
for **19 `BindableAction`s** (including WASD, Fire/Aim, and mouse buttons) with
context-aware conflict swapping (`rebind_with_swap`). GPU Architecture 3.0 and
Visual 3.0 add `MAX_DYNAMIC_LIGHTS = 64` storage-buffer lights, a static GPU
mesh residency pool (`ResidentSceneSnapshot` / `SceneGpuSync` with 300-frame
hysteresis + VB/IB revision tracking), GPU skeletal skinning
(`SkinWeightVertex` + `GpuBoneMatrixPair`), batched GPU 2D HUD
(`HudSpriteBatch` with circular radar clip & retail bitmap font atlas), up to 8
real 3D world-space projectors (`SceneProjector`, `maps/9projector.bmp`
headlight beams, brake/reverse projections, native `FrameKind::Projector`),
real 4DS `env_texture` (`maps/env2.bmp`, exact LS3DF `ENVMODE_*`/
`ENVBLEND_*`), static `effects.bin` textured animated particles &
`FrameKind::Emitor` billboards, per-sector `FogMode::{Linear, Exp, Exp2}` +
`VISF_NO_FOG`, 2-stage cracked glass (`maps/2ft19r.bmp` + `2ft19r+.bmp`),
smooth GPU vertex normals, opt-in directional + hemispheric dynamic mesh
lighting, no-Z-write `Blend`/`Additive` transparency, 3D persistent world
decals (skidmarks, bullet holes, ground blood), roof-occluded rain
(`is_camera_under_roof`), `TestLineV` LOS-occluded lensflares, fixed retail HUD
UV slicing (`1int.tga`/`0textura.tga`/`2int*.tga` MPH dials + analog RPM/Fuel
needles + speed-limiter lamp + dedicated `2int.tga` 50×50 Compass dial), and
responsive 1080p–4K/ultrawide HUD scaling. Audio and video decode all 37 retail
`.ogg` music tracks natively in **pure Rust via `lewton` (`=0.10.2`)** with
non-blocking `AsyncMusicTrackLoader`, stream PCM WAV natively in pure Rust, and
decode/stream uncompressed RIFF/AVI (`BI_RGB` + `01wb` PCM audio) natively in
pure Rust via `VideoDecoderBackend`, alongside per-vehicle `C_Vehicle_sounds`
banks + real `A0.dta` traffic/tram/police/explosion WAVs, surface-material-aware
footsteps (`FootstepSurface`), 4-channel 3D spatial voice-overs & concurrent
lip-sync (`ActiveSpeechPool`), and `runtime_audio` Doppler, 4-point Catmull-Rom
resampling, opt-in occlusion LPF/Schroeder reverb, and soft limiter. Optional
`ffmpeg` is used only for compressed `.bik`/`.avi` FMV playback
(`--play-video`, `--play-intro-logos`, `357 PLAY_AVI_INTRO`), streaming audio
(~1.06 MiB peak RAM) with audio-clock A/V sync.

In story mode, reach Fairplay through the preceding scene for the
five-lap race on the installed Autodrom circuit against twelve 3D opponents.
The script handles the result. Starting `mise06-autodrom` directly selects
the standalone race with three opponents. Use Enter when its results screen
offers a continuation.

The pause menu and main menu save/load browser store encrypted binary saves
under `LostHeavenReborn/savegame/mafiaNNN.SSS` in the user data directory:
`%LOCALAPPDATA%\LostHeavenReborn` on Windows,
`$HOME/Library/Application Support/LostHeavenReborn` on macOS, and
`$XDG_DATA_HOME/LostHeavenReborn` (or `$HOME/.local/share/LostHeavenReborn`) on
Linux. Each profile has an autosave slot (slot 0, `mafiaNNN.000`, written by
disk `AUTOSAVEGAME`/`AUTOSAVEGAMEFULL`) and 5 manual slots (slots 1–5,
`mafiaNNN.001`..`.005`) with metadata, `Delete`/`Backspace` slot deletion, and
automatic cross-mission scene reload. Backwards-compatible binary save
extensions (`GAR1`/`ARS1`/`AMO1`/`VMS1`/`VMS2`/`WRL1`, plus `LHR_SAVE_V2`)
capture full VM state (`gosub_stack`, name-keyed actor/frame registers) and
world state (doors, entities, detectors, broken world glass, objectives, timer,
unbreakable cars), unlocking mid-mission VM save/load on native story chapters.
Keep backups of existing profiles; arbitrary original `Game.exe` mid-mission
snapshots remain outside the supported restore path.

#### Main menu shortcuts

| Key | Action |
| --- | --- |
| 1 | Start the story |
| 2 or F, 4 or N | Start Freeride or cycle its preset |
| 3 or S | Open the scene selector |
| 5 or L, 6 or O | Open the multi-slot + autosave load browser (`Delete`/`Backspace` deletes) or 19-row options / 21-row controls |
| 7 or T, 8 or X | Start training or Extreme |
| G | Choose championship class with Left/Right and difficulty with Up/Down, then start with Enter |
| C or 9, P or 0 | Credits or Profiles (`N` create custom name, `F2`/`R` rename, `Delete` delete, `Enter` select) |

In the showroom, Left/Right or A/D browse cars, Up/Down zoom, R toggles
the turntable and Esc returns to the menu.

### Campaign checks with local game data

From the repository root in PowerShell, point `LHR_GAME_ROOT` at a
separate test installation or a working copy of the game data.

```powershell
$env:LHR_GAME_ROOT = 'D:\Games\Mafia'
cargo test --release --locked -p lhr-app --bin lhr-engine campaign_tests:: -- --ignored --test-threads=1
```

These opt-in tests load original scenes through the gameplay host without a
window. They check state changes and resource ownership. Several tests skip
recordings or position the player near later triggers to isolate an
interaction. Run the whole filter in one process to exercise repeated scene
changes and disposal. Read the individual tests for each route.

On Windows the following test opens a real window. It drives the normal
keyboard handler, skips the opening recording, opens and closes the map,
leaves the taxi and retries after the resulting failure. It checks F12
captures and owner counts using an isolated profile. Set
`LHR_WINDOW_TEST_DIR` to choose a parent directory for the captures.
The default is the system temporary directory.

```powershell
$env:WGPU_BACKEND = 'dx12'
cargo test --release --locked -p lhr-app --bin lhr-engine window_tests::installed_window_taxi_failure_and_retry -- --ignored --nocapture --test-threads=1
```

An automated synthetic and opt-in retail E2E smoke harness lives in
`crates/lhr-engine/tests/e2e_smoke_harness.rs`, alongside the 70-scene retail
`A1.dta` VM/actor verification suite (`crates/lhr-engine/tests/retail_all_chapters_m63.rs`,
auto-skipping when game data is absent), deterministic binary parser fuzz
suites, a 120-tick headless benchmark, and a golden-pixel HUD regression test:

```powershell
cargo test --locked -p lhr-engine --test e2e_smoke_harness
cargo test --locked -p lhr-assets --test parser_fuzz
cargo test --locked -p lhr-engine --test parser_fuzz_and_perf
$env:LHR_GAME_ROOT = 'D:\Games\Mafia'
cargo test --release --locked -p lhr-engine --test e2e_smoke_harness -- --ignored --test-threads=1
cargo test --release --locked -p lhr-engine --test retail_all_chapters_m63 -- --nocapture --test-threads=1
```

### Headless `--gameplay-script` showcases

These commands send scripted input to the headless renderer. Inspect the
resulting frame and the close report. To capture the audio mixed during
these ticks, add `--gameplay-audio-out` with a WAV path. The tick count is
an upper bound. An open interaction menu, a failure, a mission end or a
request for another scene can end a capture earlier.

```sh
# MISE01 opening chase, bounded capture
./scripts/run.sh --gameplay-capture out.png --root /path/to/Mafia --mission MISE01 \
  --gameplay-script mise01-playthrough --gameplay-ticks 1050

# View a scene from the installation through the gameplay renderer
./scripts/run.sh --gameplay-capture gallery.png --root /path/to/Mafia --mission MISE20-GALERY \
  --gameplay-script idle --gameplay-ticks 240

# M38 3D Carcyclopedia showroom showcase (live .4ds vehicle on NGon02 turntable + parchment specs)
./scripts/run.sh --gameplay-capture carcyclopedia.png --root /path/to/Mafia --mission autosalon \
  --gameplay-script carcyclopedia-showcase --gameplay-ticks 120

# M43 Lost Heaven Grand Prix Racing Championship showcase (3-race championship, standings & lap timer)
./scripts/run.sh --gameplay-capture championship.png --root /path/to/Mafia --mission mise06-autodrom \
  --gameplay-script championship-showcase --gameplay-ticks 240

# M43 3-tier C_shvestky police pursuit showcase (Ticket -> Arrest -> Shootout & 3D roadblocks)
./scripts/run.sh --gameplay-capture police.png --root /path/to/Mafia --mission freeride \
  --gameplay-script police-showcase --gameplay-ticks 240
```

Supported `--gameplay-script` values: `idle`, `walk-forward`, `drive-forward`,
`drive-turn-right`, `board-and-drive`, `city-showcase`, `mise01-playthrough`,
`freeride-taxi`, `combat-showcase`, `locomotion-showcase`, `autodrom-race`,
`taxi-shift`, `weapon-showcase`, `morello-party`, `parnik-mission`,
`molotov-showcase`, `gallery-finale`, `combat-mechanics-showcase`,
`carcyclopedia-showcase`, `championship-showcase`, and `police-showcase`.

## Installation asset check

```sh
cargo run --locked -p lhr-assets --example inspect -- --check-installation /path/to/Mafia \
    'Missions\freeride\clusters.seg' 'Missions\freeride\scene2.bin'
```

The inspector reads each requested relative path through the installation
reader. Output gives the argument's ordinal and one of `readable`, `missing`
or `read-error`. A successful read also reports the byte count. A refused
path or a failed read of the selected archive or loose source is a read error.
The inspector checks readability without parsing the payload format,
extracting data, or starting the game.
Exit codes are `0` when all entries are readable, `1` for any missing entry
or read error, and `2` for missing arguments or installation setup failure.

## Original Freeride startup diagnostic

```sh
./scripts/run.sh --freeride-start-probe --root /path/to/Mafia --probe-model-dir Models
```

By default this diagnostic is headless and fixes the original mission name to `freeride`. It
excludes `--mission`, campaign probes, standalone car-driving, model-selection
and unrelated presentation flags; optional `--probe-render-capture FILE.png`
attempts the existing GPU presentation at common Init's reached Scene render.
It supplies no substitute map, default car or implicit
model directory. It exits unsuccessfully while startup is blocked.

The fresh-session sequence is ClosePrevious, original source Open, collision,
mission-number reset, SaveGameNewGame, FreerideSetup, Init, FreerideSetupAfter,
GameLoopSingle and Close. Only the reached prefix executes. After a complete
Open, synthetic tests and a headless run on the original installation reach
actual PLAYER/CAR construction and actual model roots named `Tommy` and
`TomyhoAuto`. Startup reads `tables/carindex.def` and `tables/playerindex.def`
through the same loose/DTA installation owner. Without a selection it stops
before GetCarModel: the actual GM_FreeRide menu is not reconstructed, and neither
the profile nor an invented default supplies a car/location choice. Init and all later
steps remain unentered at that stop. Source Open failures stop earlier. The
original-data run completes collision loading and terminal disposal with zero
remaining represented owners; its nonzero exit still denotes blocked startup.

For dependency diagnostics only, `--freeride-selection
CAR,FLAGS,LOCATION,TRAFFIC,PEDESTRIANS,POLICE` supplies all six inputs explicitly.
The first three are unsigned decimal words (CAR is the original database
descriptor, not a model filename); densities are parsed as f32 without clamping.
The input writes the real StoreA/StoreB state before Open and survives
SaveGameNewGame, which only clears active. Setup reads car at GetCarModel,
location after car cache Open, and flags only after car Init. The later script
command `FREERIDE_TRAFFSETUP` applies the densities only for profiles with a
Freeride unlock value of at least 3; the fresh profile does not take that branch.
Invalid car indices stop instead of using the native caller's unwritten name
buffer or inventing a fallback. Scene lookup searches primary-sector children
by original name with the native `0xffff` mask, then tries literal `emeth_1` only
when no requested marker exists. Missing both markers skips placement, not Setup.
Found markers supply position/direction separately for the car and player, then
the real model owners perform Update, AddFrame and creator Release in native
order. Car Init, optional roof-off, Tommy cache Open, player Init and AddActor
follow. Native false Init returns and failure HRESULTs are recorded but ignored;
host errors retain their reached prefix and stop. Roof-off (`flags & 0x100`) has
no reconstructed owner and stops explicitly. Synthetic fixtures and the
original-data run below complete Setup without that flag and enter common Init,
which stops at the unavailable Scene render in the default headless
ResetMissionState path, not gameplay.
On original assets, selection `1,0,1,1,1,1` resolves `fordttud00.i3d` and `emeth_1`,
places both models and transfers them to the Scene, opens Tommy, initializes
both actors successfully and adds them in native order. The prior Car Init
high-byte-name failure is resolved by the evidenced LS3DF initial-C-locale
comparison, independent of the Game CRT. Names are not decoded, renamed or
ignored; embedded NUL and unreconstructed locale-dependent comparisons still
stop. Terminal disposal succeeds with zero represented mission owners.
Source/numeric/cache errors can stop earlier. This option is not native menu execution,
an interactive mode, or Freeride acceptance.

With `--probe-render-capture /tmp/freeride-init.png`, the same one-shot startup
attempts a GPU image of the retained Scene only when Init reaches its render.
Failure before that call produces no image; a capture failure retains the muted
prefix and stops. The later loading-menu Draw/Present has no composed owner and
is explicitly refused, not treated as a successful presentation. A captured
frame is not a successful game tick or playable control.
The original-data capture with selection `1,0,1,1,1,1` now succeeds after the
source-backed spot-light selection/cone branch; Init stops at PlayerNavi's
loading-screen presentation. Terminal disposal again releases all represented
mission owners, including the prepared visual buffers. Spot lighting retains
the existing checked PC24 numeric domain and receives no whole-function credit.

With `--probe-window-pc24-layout SCALE_X,SCALE_Y,LEFT_MARGIN`, the diagnostic
instead opens a window and uses one swapchain for actual source Open loading
frames, the retained Init Scene, and reached Init loading frames. It requires
a surface-compatible GPU and a non-sRGB target supported by that surface.
Supply positive finite scales and a finite left margin explicitly; PC24
round-to-nearest is a diagnostic condition, not evidence of the original
incoming control word or layout. It cannot be combined with
`--probe-render-capture`. The window hosts one attempt, not an interactive
menu or game loop: it installs no active cursor, and Open's camera-less 3D
Render and global blend step remain diagnostic. The report counts scheduled
presents, not observed frames. A reached error stops startup without replay.
On Windows with Direct3D 12, the original-data selection above scheduled 25
Open loading frames, the Init scene and one Init loading frame at 800×600
with layout `1,1,0`. Since `ShadowModels` completes, the run schedules two
Init loading frames (see below). On November 23, 2026, the first run completed
`GameInitStart`, including `TraffSndSect` and `FREERIDE_TRAFFSETUP` (389),
then stopped at `SegmentsLoad` with `original asset unavailable`.

A catalog check found `scene2.bin` for Freeride and `clusters.seg` for other
missions, but no `Missions\freeride\clusters.seg` in the 13 registered archives
present in this installation or in the loose mission directory. A second DX12
run with the same inputs reported `MissingOriginalAsset` for that exact path
at open. Errors reading a selected source remain distinct from absence. The
second run scheduled the same frames and completed terminal disposal; it did
not reach player/car coupling or a gameplay tick.

The original loader reads the header without checking whether open or read
succeeded. In an isolated Wine 8.0 and D8VK run, the original PC executable
failed to open `Missions\freeride\clusters.seg`, returned zero to Init, and
continued into playable Day City with Little Italy as the starting district.
Accelerating moved the Falconer Yellowcar from the parking area toward the
street. The debugger set the city unlock flag in the test profile's running
process. In a repeat run with the same isolated profile, `dtaOpen` returned
`-1` and the first `dtaRead` returned `0xffffffff` for the 16-byte header
request. The loader again returned zero to Init and Day City loaded.
To repeat the observation on Windows, use a disposable guest with its own
registry and saves, an unmodified copy of the same installation, and a test
profile with Day City unlocked. Confirm the segment file is absent, select
Day City and Little Italy in the original menu, and record whether the
player gains control. A debugger can record the loader's return value
separately.

The Rust segment loader now returns false and reports `MissingSource` when
the installation lookup finds no segment file. It retains the initialized
cluster with zero records. A source read error or truncated file still
interrupts Init. After a normal segment-loader return, Init clears the
new-mission flag and checks `intern_load`. If set, it calls
`LoadTyres` on the car actors' shared vehicle tables. A missing tyre file
returns false and leaves only the built-in user tyre; a short read interrupts
the load. Either normal tyre return reaches `LoadMaterials`. The Freeride
diagnostic reads the startup definitions (items, materials, particles, voices)
after the indicator asset prefix and before opening the mission. A missing
file ends that intake normally, retaining earlier tables. A read error stops
startup instead. The installation supplies complete file images, not native
short-read timing. A car constructed before mission Init can still use the
existing lazy table reader. At Init, the retained material records replace
those rows without reopening the file. If intake never returned, Init refuses to replace
the materials; if it returned with zero material records, the original loader
publishes its single default row.

With that segment loader, a December 12, 2026 DX12 window run of the
selection and layout above passed `SegmentsLoad` (`MissingSource`) and
completed `HydrantsAndWheels` (wheel animations 400 ms each). Freeride's
`GameInitStart` has no `noanimpreload` either, so `ShadowModels` runs the 43
`AddShadowModel` calls: each creates a shadow frame through the session
driver and opens `models\<name>.6ds` from the installation. On this
installation 38 opens of 37 distinct files return `I3D_OK` (`deliveryS` and
`deliverys` resolve to the same file through the case-insensitive
installation lookup) and 5 return `I3DERR_NOFILE` (`xedosS`, `broukS`,
`toyotaS`, `fordthd`, `fordtrons`); as in the original, those shadows are
kept with an empty definition. The step then presents the 0.1 loading frame
and the start stops at `PlayerSelect`. The run scheduled 25 Open loading
presents, one Init scene present and two Init loading presents. Terminal
disposal then releases the 43 shadow frames in `DoneIntern`'s order and
leaves no owner. This is host cleanup: the original `DoneIntern` returns
early unless `intern_loaded`, which only the end of `Init` sets, so after
this interrupted `Init` it would release nothing. The shadows' visuals are
host records, not `I3D_shadow_visual` frames. The one-shot window
runs the whole attempt inside one redraw and exits afterwards, so each
`ProcessWinMessages` of `LoadAnimation` is counted as not pumped; events
queued meanwhile are discarded at exit.

A December 14, 2026 rerun of the same DX12 window command, after
`PlayerSelect` was connected, completes that step. It selects the player
FreerideSetup created (the only `ACTOR_PLAYER`) and adds the 6 mission cars
to the radar. It also puts the scene camera behind and above the player
(his frame's local position minus twice its direction, plus 2 on y),
creates the game's `C_don_ocas` actor, makes the empty pedestrian list
visible, clears it and resets the links of the 2 doors. The start then
stops at `ActorsGameInit`, with the same 25 Open loading presents, one Init
scene present and two Init loading presents. Terminal disposal leaves no
owner; besides the shadow frames it deletes the `C_don_ocas` actor. This is
host cleanup as well: the original releases it only in `C_game::Done`,
which returns at once while `initialized` is false, and only the end of
`Init` sets that flag, so after this interrupted `Init` nothing would
release it.

A later December 14, 2026 rerun, after `ActorsGameInit` was connected,
still stops at that step, now before any of its effects. The step first
runs a host check (native `Init` has none) that this rewrite has a
`GameInit` for the class of every mission actor, and that no actor is an
`ACTOR_CAR` while `C_Vehicle::CalmVehicle` is unported. Only `C_detector`'s
and the plain `C_actor`'s (the base `C_actor::GameInit`, which the detector's
calls first) are ported; neither mission has a plain `C_actor`. Freeride's
75 detectors are owned, but 9 classes are not: `C_door` (2,
the first at actor 0), `C_bridge` (2), `C_railway` (38), `C_pumper` (3),
`C_traffic_generator` (5), `C_car` (6), `C_traffic_car` (1), `C_box_new`
(286) and `C_player` (1). The step refuses with that list and changes
nothing: the holes and scratches are not cleared, no `GameInit` runs and no
progress is presented. The presents and the terminal disposal are as in the
previous run.

A third December 14, 2026 rerun, after `C_box_new::GameInit` was ported,
stops at the same check with `C_box_new` (286, the first at actor 131) now
listed as owned beside the 75 detectors: 361 of the 419 actors. The 8
classes still unowned refuse the step before any effect, so no box
`GameInit` ran on this data. The ported body (`InitBox` or `InitWheel`,
then `C_PhThing::GameInit`) puts the thing's collision into the session's
moving-object grid (`DynInsert`, `DynUpdate`) and creates its sound frame
through the session driver, linked to the primary sector; the session tests
run it for boxes and detectors together. A census before the disposal,
labelled as a prediction because `ActorsGameInit` was not entered, reads
the boxes as loaded through the same validated hierarchy box `GameInit`
reads: all 286 would be boxes (no wheels), all read `LoadData` variant 2,
282 name a hit sound and 282 a material, InitBox would take the cubic
inertia arm for 165, the longest-y arm for 35 and the longest-z arm for 86,
every sphere radius would be a square root, and the positions would fall
in 144 grid cells with none clamped at an edge. No box lacks a frame or
has a dead one, no bounds read fails, and one cached hierarchy box was
stale (its validity flag clear) and was refreshed by the read. Since this
port `C_box_new::Init` also runs `C_PhThing::Init` (the matrices and
`DebustizeFrame`) at load. Terminal disposal leaves no owner; the owner
counts now include the grid's objects. A host step that releases a box's
sound frame and erases its grid entry before the actors are deleted stands
in for `C_PhThing::GameDone`, which native `Done` never reaches after an
interrupted `Init`; on this data it had nothing to release.

A fourth December 14, 2026 rerun, after `C_door::GameInit` was ported,
lists `C_door` (2, from actor 0) as owned beside the detectors and boxes:
363 of the 419 actors. The check now names `C_bridge` (first at actor 2)
and 7 unowned classes in all, and still refuses the step before any
effect, so no door `GameInit` ran on this data either: what follows about
the body comes from the session tests, not from this run. The ported body runs
a door's linked child door first, relinks the frame into the primary or
omni sector, puts its box into the session's moving-object grid, lists its
"open"/"close" action with the game's `C_using_object` (`AddObject`),
calls `SetState` for a door loaded open and turns the frame to its angle.
No door sound plays during `ActorsGameInit` in the original either,
because the game's `initialized` flag is set only after the actors loop.
Where the original would play a door sound (later, once the game is
initialized), this rewrite's `SetState` refuses instead, because the sound
options, the game time and `Play3DSound` have no owner; that refusal is a
host stop, not original behaviour. A door census reads the two doors as
loaded: "mrize dve 08" loaded open, in the omni sector, `open_away` 1,
`reverse` 1 and `max_angle` 1.5707964, sounds
`d_spar1op.wav`/`d_spar1cl.wav`/`d_woodlo.wav`; "Box24" closed, in the
omni sector, `open_away` 0, `max_angle` 1.5707977, sounds
`g_door1o.wav`/`g_door1c.wav`/`d_woodlo.wav`. Neither frame has a parent
or child door, and both pass the step's admission. `C_traffic_generator`
(5) is still unowned: its `GameInit` creates pedestrian models through a
frame-actor buffer and poses (`CreatePose`, `SetPose("neck")`) that have no
typed session owner yet. A host step, not the original's, takes a door's
using object out of the list and erases its grid entry before the actors
are deleted, where the original would run `C_door::GameDone` from
`C_game::Done` (which returns at once after an interrupted `Init`); on
this data it had nothing to release, and terminal disposal leaves no
owner.

A fifth December 14, 2026 rerun, after `C_traffic_generator::GameInit` and
the `C_traffic_element::CreateModel` it calls were ported, lists
`C_traffic_generator` (5, from actor 103) as owned beside the doors,
detectors and boxes: 368 of the 419 actors. The check names `C_bridge`
(first at actor 2) and 6 unowned classes in all, and still refuses the step
before any effect, so no pedestrian was made on this data: what follows
about the body comes from the session tests, not from this run. The ported
body sets the active limit from the generator's `ratio_all`, shuffles the
order of the pedestrian slots with the game's C runtime `rand` (ten swaps
per slot), and makes each listed model with `CreateModel`:
the frame is reused from the frame-actor buffer or opened through the model
cache, named, hidden and kept out of shadows, gets a pose set on its
frame named "neck" through the model arena's pose registry, takes a scale and a three-letter
kind from its `back1` property, and gets a collision box and a "talk"
using object that is not listed with `C_using_object`. The body then counts
the police pedestrians and sets the generators' statics. A census before
the disposal is a prediction, because `ActorsGameInit` was not entered:
by the data alone the 5 generators would make 125 pedestrians (27, 8, 29,
24 and 37), and each of the 48 distinct model names counted opens from
`Models\` in a scratch arena, with a "base" child and a frame named
"neck". `pol01.I3D` and
`pol03.I3D` read `back1` "ABB100", a police kind. `civil05.i3d`, counted
twice by actor 175, reads `back1` as "ACA097" followed by two CR LF pairs.
That is 10 characters, so `CreateModel` leaves the model's kind bytes
unwritten. The original then reads whatever the allocation held, because
the element constructor never writes those bytes. The build of that rerun
stopped that generator's `GameInit` with an explicit error at that read;
the seventh rerun below reads the bytes through a host policy instead. A
host step, not the original's, releases each generator's pedestrian frames, actor slots and poses before the actors are deleted.
The original would hand them back in `C_traffic_generator::GameDone`, from
`C_game::Done`, which returns at once after an interrupted `Init`. On this
data that step had nothing to release. Terminal disposal leaves no owner,
and the owner counts now include traffic elements, poses and frame-actor
buffer entries.
A sixth December 14, 2026 rerun moves that refusal into the preflight. For
each traffic generator it predicts every counted model without effect:
first the frame-actor buffer as `GameInit` would consume it, then the model
cache's `Open` policy, loading each model directory into a scratch arena,
then the `back1` read. In that build it refused a generator whose model
does not load, has no `back1` child, or has a `back1` property that is not
6 characters (64 or more would overrun `CreateModel`'s 64-byte copy
buffer), with the mid-loop error kept as a backstop. The step is still refused for
`C_bridge` and the other unowned classes first, and the message then adds
"owned actors that would refuse too: mission actor 107:
C_traffic_generator::GameInit of generator actor 175 would read an
unwritten model_type[2] (no effect made): models[11] "civil05.i3d" x2:
Models\civil05.i3d: back1 property "ACA097\r\n\r\n" is 10 characters,
not 6". The census therefore admitted 88 pedestrians: actor 175's 37 were
refused. `C_game::Init` calls `srand(time(NULL))`; its only call site is
GAME 0x5a0e78. The rewrite seeds that stream from the host clock, which
cannot be fixed, so runs are not reproducible; the probe prints the seed.
The other native `rand` consumers (cars, bridges, railways, humans and
others) are not bound to this stream yet. So even with an equal seed, the
draws would not come in the original's order. Terminal disposal leaves no
owner, with zero traffic elements, poses, pose faults and frame-actor
buffer entries.
A seventh December 14, 2026 rerun applies a host policy to those bytes.
This is a choice made for an undefined native read, not the original's
behaviour. Natively, `model_type` bytes that `CreateModel` never wrote are
leftover heap memory: the element constructor (GAME 0x4513a0) never writes
them, and `operator new` (GAME 0x6106fc, through `_nh_malloc` and
`_heap_alloc` to a CRT small-block allocator or `HeapAlloc(_crtheap, 0)`)
does not zero the block: the `HeapAlloc` call passes no zeroing flag, and
the CRT's small-block allocators do not zero by design. The rewrite reads them as 0, the value fresh zeroed Windows
pages give. With 0 the pedestrian is a civilian and is not counted as
police. The policy applies when `Open` fails with a native result word,
when there is no `back1` child, and when the `back1` property is not 6
characters. The preflight still refuses, with no effect, for a host loader
error (such as a missing file), a `back1` property of 64 or more
characters, and an unreadable "base" child. On this data the stop names
only the unowned classes ("unowned GameInit for C_bridge (first at actor
2); ... owned C_door×2@0, C_detector×75@45, C_traffic_generator×5@103,
C_box_new×286@131"), and the census admits all 125 pedestrians. The probe
lists the policy: "model_type unwritten → host policy 0 ...: 2 elements
(civil05.i3d ×2 [generator 175: Models\civil05.i3d: back1 property
"ACA097\r\n\r\n" is 10 characters, not 6])". The same rerun records a
pose word found on a controller without a pose owner as a pose fault, where
the earlier build panicked. A fault shows in `pose_faults`, and terminal
disposal refuses while any is recorded. On this data there are none.
Terminal disposal leaves no owner.
An eighth December 14, 2026 rerun adds typed `C_pumper` state (constructor
and `LoadData`), `C_animations_machine_de_luxe::LoadTrack`, `C_web_path::FindNodeID`,
and a read-only `C_pumper` census; `C_pumper::GameInit` remains unowned
because five session dependencies have no owner yet (`GetAnimIndex` over
`_anim_index_`, hose `SetAnimation`/`Tick(0)` from `anim_cache`,
`C_animations_machine_de_luxe::SetAnim`, `InitSounds`/`ConstructSound` over
the sound table, and `C_pumper::ground` over `TestLineV`). The `ActorsGameInit`
stop message now annotates `C_pumper×3@42 [first unowned: GetAnimIndex GAME
0x408760 (no session _anim_index_)]` alongside the other 5 unowned classes
(still 368 of 419 actors owned). On Freeride the census reads the 3
attendants (`pumpar2`/`pumpar1`/`pumpar`, ids 2/1/0, `home` 670/668/666 at
web nodes 13498/6006/4379 with 1 connection each, `pump` 671/669/667 at
nodes 13523/5981/4348, `dabing` 301004, `sounds` `[30, 121..125]`), finds
all 4 bone children (`r_hand`, `neck`, `l_hand`, `notify`) and no scene
cigarettes, predicts both cigarette models (`FMVcigareta2.I3D`,
`FMVcigara.i3d`) loading from `Models\`, and predicts `turn1.tck` (version
4, 59 position and 59 direction keys) while `Nuda01.tck` and `Nuda02.tck`
are absent (`-1`). However, the four scene/primary-sector lookups per
attendant (`_pumpa_hadice*`, `_pumpa*`, `_pumpa_camera*`, `_pumpa_pumpa*`)
refuse with `FrameLookupError::UnsupportedName` because `enum_subtree`
currently rejects high-byte (non-ASCII) frame names present in Freeride's
primary sector. Terminal disposal leaves no owner, with the same 25 Open
loading presents, 1 Init scene present and 2 Init loading presents.
A December 15, 2026 rerun switches `enum_subtree` onto the evidenced LS3DF
initial-C-locale comparator (`frame_name_comparison::enum_name_matches`,
LS3DF RVA `0x1c020` / `__strcmpi` `0x98830`), installs the session-owned
`_anim_index_` (`InitAnimIndex` GAME `0x4086b0` / `GetAnimIndex` `0x408760`
over `ORIGINAL_ANIMATION_CATALOG`), and completes `C_pumper::C_pumper`
(`0x47c540`, resolving `ANIM_BREATH01A` to index `0`). On Freeride all 12
previous `UnsupportedName` refusals disappear: all 3 attendants find their
parented `FRAME_MODEL` hose (`_pumpa_hadice2/1/0`) and `_pumpa*`,
`_pumpa_camera*` and `_pumpa_pumpa*` frames with zero refusals. The census
also resolves `ANIM_PUMPAR_HADICE` (`pumpar hadice.i3d`[575], `end_ms=22880`)
and `ANIM_PUMPAR` (`pumpar.i3d`[574], `end_ms=22920`, `notify` notes `0x2a`
at 6800 ms and `0x2b` at 15200 ms, predicted `pump_time=8400` ms) into a
scratch animation set. The `ActorsGameInit` preflight now inspects the first
attendant's hose and annotates `C_pumper×3@42 [first unowned: hose
SetAnimation/Tick LS3DF 0x337b0 (no anim_cache set to model path)]`,
matching `pumper_census`. Terminal disposal leaves no owner, with the same 25
Open loading presents, 1 Init scene present and 2 Init loading presents.
A second December 15, 2026 rerun bridges driver-owned `AnimationSetKey` sets
directly onto `ModelArena` (`SetAnimation` LS3DF `0x337b0`, `GetAnimationSet`
`0x33860`, `Tick` sampling directly from the native word image with real
`AddRef`/`Release` through `AnimationSetArena` and full release on model
`Clear`/`Close`) and ports `C_animations_machine_de_luxe::SetAnim` (GAME
`0x40e950`, replacing the stub), `C_pumper::SetAnim` (`0x47f8e0`), and
`C_pumper::GetAnimName` (`0x480f40`). Both `HoseAnimation` and
`MachineSetAnim` leave `C_pumper`'s blocker list; the `ActorsGameInit`
preflight now annotates `C_pumper×3@42 [first unowned: InitSounds GAME
0x480e20 (no session sound table for ConstructSound 0x55f820)]` (matching
`pumper_census`, which leaves only `Sounds` and `Ground`). On Freeride the
read-only scratch census decodes and samples every channel at `t = 0` for all
three original animations: `pumpar hadice.i3d`[575] (`end_ms=22880`,
`t0=Ok(16)`), `breath01a.i3d`[0] (`end_ms=5240`, `t0=Ok(21)`), and
`pumpar.i3d`[574] (`end_ms=22920`, `t0=Ok(21)`, `notify` `6800..15200`,
`pump_time=8400` ms). Terminal disposal leaves no owner, with the same 25 Open
loading presents, 1 Init scene present and 2 Init loading presents.
A third December 15, 2026 rerun wires the session-owned `sound_table`
(`tables\sounds.dat`, `C_sound_table::Load` GAME `0x55f390` at process start
`0x5bfd4b`), `C_sound_table::ConstructSound` (`0x55f820`) over the live
`sound_cache`, `RuntimeAudio`, and shared `GameRandom`, the session
`actor_sound_buffer` (`C_mission::actor_sounds` `+0xcc`, `FrmActBuff_StoreActorSound`
`0x546830` / `FrmActBuff_GetActorSound` `0x546aa0` / `FrmActBuff_ClearAll`
`0x546b70`), and `C_pumper::InitSounds` / `InitSound` / `ReleaseSounds`
(`0x480e20` / `0x480e40` / `0x480f00`). `Sounds` leaves `C_pumper`'s blocker
list; the `ActorsGameInit` preflight now annotates `C_pumper×3@42 [first
unowned: C_pumper::ground GAME 0x47f830 (no session TestLineV 0x5c6b10)]`
(matching `pumper_census`, leaving `Ground` as the sole remaining unowned
dependency of `C_pumper::GameInit`). On Freeride `tables\sounds.dat` loads
311 rows at session startup, and the read-only census confirms all 6 attendant
sound IDs resolve with every referenced WAV present under `Sounds\` (`id=30`:
`s011.wav`..`s015.wav`; `id=121`..`125`: `pumpa1.wav`..`pumpa5.wav`, 1 variant
each). Terminal disposal adds a host `PumperRelease` phase for interrupted
`Init` cleanup of pumper-held sounds and `actor_sound_buffer` (counted in
`MissionOwnedCounts::actor_sound_buffer`); terminal disposal leaves no owner,
with the same 25 Open loading presents, 1 Init scene present and 2 Init
loading presents.
A December 16, 2026 rerun connects live session collision line queries on
`GameCollision` (`DynSetNextCollOwner` GAME `0x5c3d10`,
`DynSetNextCollOwnerMult` `0x5c3d60`, `LineInDynamics` `0x5c5040`, and
`TestLineV` / `_TestLineV` `0x5d5910` -> `0x5c6b10` over the live
`CollisionLevel` and `DynamicCells`), ports `C_pumper::ground` (`0x47f830`)
and `C_pumper::GameInit` (`0x47caa0`) in full binary order (including
session-owned `.tck` `animation_tracks` GAME `0x63d2d8` and full host
`PumperRelease` disposal of sounds, dynamic collisions, cigarette models,
hose/idle animations, and `notify` callback), and promotes `C_pumper` to an
owned class in `ActorsGameInit`. On Freeride owned actors rise to 371 of 419
(88.5%: `C_door×2`, `C_pumper×3`, `C_detector×75`, `C_traffic_generator×5`,
`C_box_new×286`), leaving 5 unowned classes (`C_bridge×2@2`, `C_railway×38@4`,
`C_car×6@108`, `C_traffic_car×1@115`, `C_player×1@418`) with zero owned
refusals. Because unowned classes still refuse `ActorsGameInit` before any
effect, `C_pumper::GameInit` has not run on Freeride data (its full body and
disposal are verified by synthetic session tests); the read-only census runs
static `TestLineV` from each attendant's home web node against Freeride's live
`tree.klz` and predicts clean ground hits for all 3 attendants (`pumpar2`:
`[-112.89126, 8.469791, -138.62611]`, `pumpar1`: `[-1377.0204, -6.912922,
-62.435123]`, `pumpar`: `[-1779.9609, -4.9091587, -211.45119]`). Terminal
disposal leaves no owner, with the same 25 Open loading presents, 1 Init scene
present and 2 Init loading presents.
A December 17, 2026 rerun ports `g_collision::FindCollsByFrame` (GAME
`0x5ca5c0`, scanning `XtObb`, `Aabb`, `Sphere`, `Obb`, `Cylinder` in native
order) with live level-volume `COLLHF_MOVING` and OBB/XTOBB matrix updates,
`C_traffic_car::GetBridgeCarCount` (`0x4ba930`), `C_actor::GameDone`
(`0x4063e0`), `C_bridge::ShutDown` (`0x56a7b0`), `C_bridge::GameDone`
(`0x56a600`), and full `C_bridge::GameInit` (`0x569510`), `C_bridge::AI`
(`0x567fb0`), and `C_bridge::Update` (`0x568540`) (including `tables\parnik.def`,
two `lodriver.i3d` steamships, and the 60 warmup ticks), and promotes `C_bridge`
to an owned class in `ActorsGameInit`. Two pre-existing LS3DF lookup gaps
surfaced by the real-data bridge census were also fixed against pinned
`LS3DF.dll`: `I3D_scene::FindFrame` (`0x49210`) now walks through
`I3D_frame::GetChildFrame` (`0x1c360`, comparing full model-prefixed `m_pName`
instead of `m_pOrigName`), and `I3D_frame::LoadImage` (`0x1d1c0`) now registers
non-empty loaded frame names into `fast_tree` when `RS_FAST_FIND` is enabled.
On Freeride owned actors rise to 373 of 419 (89.0%: `C_door×2@0`,
`C_bridge×2@2`, `C_pumper×3@42`, `C_detector×75@45`, `C_traffic_generator×5@103`,
`C_box_new×286@131`), leaving 4 unowned classes (`C_railway×38@4`, `C_car×6@108`,
`C_traffic_car×1@115`, `C_player×1@418`) with zero owned refusals. Because
unowned classes still refuse `ActorsGameInit` before any effect,
`C_bridge::GameInit` has not run on Freeride data (its full body, 60 warmup
ticks, `AI`/`Update`/`ShutDown`/`GameDone`, and zero-leak disposal are verified
by synthetic session tests); the read-only `C_bridge` census confirms both
bridges (`LLsklap01`/`LLsklap02` index 0 and `sklapx01`/`sklapx02` index 1)
resolve `5/5` leaf collision OBBs, all `6/6` `watercity.RED*` visual semaphore
lights, `watercity.nadparnik1`/`2`, `tables\parnik.def` (680 bytes), and
`Models\lodriver.i3d`. Terminal disposal adds a host `BridgeRelease` phase for
interrupted `Init` cleanup; unlike native `C_bridge::GameDone` (`0x56a600`),
which releases steamship `model`/`leonardo`/`kate` frames but leaks
`parnik[i].sound`, host `BridgeRelease` also releases `parnik[i].sound` so
terminal disposal leaves zero owners, with the same 25 Open loading presents,
1 Init scene present and 2 Init loading presents.

`LoadParticles` reads the particle count from the same startup intake. With
zero complete records, the vehicle table receives one zeroed entry without an
emitter. Otherwise each record gets an emitter and a model from the scene
driver. The model cache opens the record's model; when its first child is a
visual, the emitter copies it, joins the mission scene's primary sector and
takes the record's parameters. Any other result releases both frames and keeps
an entry without an emitter. `SetParticles` first closes the previous
emitters, then publishes the new table. The session tests complete
`CarTables` with zero records and with emitter-less entries; live emitters are
tested at the actor-world level and in the MISE01 load probe with
`--probe-model-dir Models` (23 records, 22 live emitters), where Init next
completes `HydrantsAndWheels` (both wheel animations open through the anim
cache over `Anims\`, 400 ms each), completes `ShadowModels` (MISE01's
`GameInitStart` has no `noanimpreload`, so `anim_preload` stays set and the
43 shadow models load: 38 opens of 37 distinct files succeed and 5 files
are missing, as for Freeride) and completes `PlayerSelect`. The one
`ACTOR_PLAYER` (not a cutscene's) becomes the player at
(238.61, -0.96, 181.94), 2 cars go to the radar, the camera moves behind
him, the game's `C_don_ocas` actor is created and the one door's links are
reset. Init then stops at `ActorsGameInit`. Each `LoadAnimation` calls
`ProcessWinMessages`
once; the headless probe creates no window (a host configuration; the
original always has its IGraph window), so it reports each as an empty
drain, and no key input is supplied. Terminal disposal leaves no owner; its
release of the shadows and its deletion of the `C_don_ocas` actor are host
cleanup of an interrupted `Init`, as for Freeride. A December 14, 2026
rerun with `ActorsGameInit` connected stops in its check, before any
effect, as for Freeride: MISE01's 32 detectors are owned, its other 10
classes are not (`C_railway` 27 from actor 0, `C_entity` 5, `C_player` 1,
`C_car` 2, `C_bridge` 2, `C_pumper` 3, `C_traffic_car` 1,
`C_traffic_generator` 3, `C_door` 1, `C_box_new` 216). When the whole list
is owned, as in the session tests with boxes and detectors, the step clears the
holes and scratches (with `intern_load` set), runs each actor's `GameInit`
and presents `_show_progress_(i * step + 0.1)` every `every` actors, where
`step` is `0.6 / size` and `every` is `size / 20` above 20 actors, else
the size: one present for up to 20 actors, one per actor from 21 to 39,
and 20 to 29 above that. A third December 14, 2026 rerun, after
`C_box_new::GameInit` was ported, lists `C_box_new` (216 from actor 77) as
owned with the 32 detectors, 248 of the 293 actors; the other 9 classes
still refuse the step before any effect, so no box `GameInit` ran. Its box
census is a prediction from the data as loaded: 216 boxes and no wheels,
all `LoadData` variant 2, all 216 with a hit sound and a material,
predicted inertia arms cubic 136, longest-y 5 and longest-z 75,
square-root sphere radii only, 102 grid cells and no clamped position; no
frameless box, dead frame, failed or stale bounds read. Terminal disposal
leaves no owner, with zero grid objects; the host `PhThingRelease` step had
nothing to release. A fourth December 14, 2026 rerun, after
`C_door::GameInit` was ported, lists `C_door` (1 at actor 72) as owned:
249 of the 293 actors. The 8 classes still unowned, `C_traffic_generator`
(3 from actor 69) among them, refuse the step before any effect, so no
door `GameInit` ran. The door census reads "dvere_frontX" as loaded:
closed, not in the omni sector, `open_away` 1, `reverse` 0, `max_angle`
1.5707964, no parent or child door, sounds
`d_woodop.wav`/`d_woodcl.wav`/`d_woodlo.wav`, admitted.
Terminal disposal leaves no owner, with zero grid objects and zero using
objects.
A fifth December 14, 2026 rerun, after `C_traffic_generator::GameInit` was
ported, lists `C_traffic_generator` (3 from actor 69) as owned: 252 of the
293 actors. The 7 classes still unowned, from `C_railway` (first at
actor 0), refuse the step before any effect, so no pedestrian was made. The
census, a prediction from the data as loaded, admitted 84 pedestrians (20,
28 and 36) before the model prediction was added to the preflight. Each of
the 40 distinct model names counted opens from `Models\` with a "base"
child and a frame named "neck". No counted model is a
police kind: `pol01.I3D` is listed by actor 118 with a count of 0. Actor
120 counts `civil05.i3d` twice, whose `back1` property is not 6
characters, so at that rerun its `GameInit` would have stopped with an
explicit error at the police read, as described for Freeride. Terminal disposal leaves no owner,
with zero traffic elements, poses and frame-actor buffer entries.
The sixth rerun, with the model prediction in the preflight, adds to the
unowned-class refusal "owned actors that would refuse too: mission
actor 71: C_traffic_generator::GameInit of generator actor 120 would read
an unwritten model_type[2] (no effect made): models[11] "civil05.i3d" x2:
Models\civil05.i3d: back1 property "ACA097\r\n\r\n" is 10 characters,
not 6". The census then admitted 48 pedestrians (20 and 28). Terminal
disposal leaves no owner, with zero pose faults.
The seventh rerun, with the host policy described for Freeride, stops only
at the unowned classes ("unowned GameInit for C_railway (first at actor 0);
... owned C_detector×32@35, C_traffic_generator×3@69, C_door×1@72,
C_box_new×216@77"). The census admits all 84 pedestrians and lists
"model_type unwritten → host policy 0 ...: 2 elements (civil05.i3d ×2
[generator 120: ...])". Terminal disposal leaves no owner, with zero pose
faults.
An eighth December 14, 2026 rerun adds the `C_pumper` survey and census
described for Freeride (`C_pumper::GameInit` stays unowned, annotated in
the `ActorsGameInit` stop as `C_pumper×3@41 [first unowned: GetAnimIndex
GAME 0x408760 (no session _anim_index_)]`; still 252 of 293 actors owned).
On MISE01 the census reads the 3 attendants (`pumpar2`/`pumpar1`/`pumpar`,
ids 2/1/0, `home` 670/668/666 at web nodes 12112/4870/3806 with 1
connection each, `pump` 671/669/667 at nodes 12134/4846/3775, `dabing`
301004, `sounds` `[30, 121..125]`), finds all 4 bones (`r_hand`, `neck`,
`l_hand`, `notify`), no scene cigarettes, a parented `FRAME_MODEL` hose
(`_pumpa_hadice*`) and all three `_pumpa*`, `_pumpa_camera*`,
`_pumpa_pumpa*` frames with no lookup refusal, and predicts both cigarette
models loading from `Models\` and `turn1.tck` (59 position and 59 direction
keys; `Nuda01.tck` and `Nuda02.tck` absent, `-1`). Terminal disposal leaves
no owner.
A December 15, 2026 rerun with `enum_subtree` C-locale matching and the
session-owned `_anim_index_` advances `C_pumper`'s preflight annotation to
`C_pumper×3@41 [first unowned: hose SetAnimation/Tick LS3DF 0x337b0 (no
anim_cache set to model path)]` (matching `pumper_census`, with `AnimIndex`
removed from each attendant's blocker list), while resolving `pumpar
hadice.i3d`[575] (`end_ms=22880`) and `pumpar.i3d`[574] (`end_ms=22920`,
`notify` notes `6800..15200`, predicted `pump_time=8400` ms) in a scratch
set. Terminal disposal leaves no owner.
A second December 15, 2026 rerun with driver `AnimationSetKey` -> `ModelArena`
(`SetAnimation`/`Tick`) and `C_animations_machine_de_luxe::SetAnim` (`0x40e950`)
/ `C_pumper::SetAnim` (`0x47f8e0`) / `C_pumper::GetAnimName` (`0x480f40`)
advances `C_pumper`'s preflight annotation to `C_pumper×3@41 [first unowned:
InitSounds GAME 0x480e20 (no session sound table for ConstructSound
0x55f820)]` (matching `pumper_census`), and confirms all three original `.5ds`
sets decode and sample cleanly at `t = 0`: `pumpar hadice.i3d`[575]
(`end_ms=22880`, `t0=Ok(16)`), `breath01a.i3d`[0] (`end_ms=5240`,
`t0=Ok(21)`), and `pumpar.i3d`[574] (`end_ms=22920`, `t0=Ok(21)`, `notify`
`6800..15200`, `pump_time=8400` ms). Terminal disposal leaves no owner.
A third December 15, 2026 rerun with the session-owned `sound_table`
(`tables\sounds.dat`, 311 rows), `ConstructSound` (`0x55f820`),
`actor_sound_buffer`, and `C_pumper::InitSounds` / `InitSound` / `ReleaseSounds`
(`0x480e20` / `0x480e40` / `0x480f00`) advances `C_pumper`'s preflight
annotation to `C_pumper×3@41 [first unowned: C_pumper::ground GAME 0x47f830
(no session TestLineV 0x5c6b10)]` (matching `pumper_census`) and confirms all 6
attendant sound IDs (`id=30`: `s011.wav`..`s015.wav`; `id=121`..`125`:
`pumpa1.wav`..`pumpa5.wav`) resolve cleanly under `Sounds\`. Terminal disposal
leaves no owner. A December 16, 2026 rerun promotes `C_pumper` to an owned
class in `ActorsGameInit` after wiring `GameCollision::test_line_v` /
`line_in_dynamics`, `C_pumper::ground` (`0x47f830`), and `C_pumper::GameInit`
(`0x47caa0`): MISE01 owned actors rise to 255 of 293 (87.0%: `C_detector×32@35`,
`C_pumper×3@41`, `C_traffic_generator×3@69`, `C_door×1@72`, `C_box_new×216@77`),
leaving 6 unowned classes (`C_railway×27@0`, `C_entity×5@27`, `C_player×1@32`,
`C_car×2@33`, `C_bridge×2@38`, `C_traffic_car×1@45`) with zero owned refusals.
The read-only `C_pumper` census runs `TestLineV` against MISE01's live 4.6 MB
`tree.klz` and predicts clean ground hits for all 3 attendants (`pumpar2`:
`[-112.89126, 8.469791, -138.62611]`, `pumpar1`: `[-1377.0204, -6.912922,
-62.435123]`, `pumpar`: `[-1779.9609, -4.9091587, -211.45119]`). Terminal
disposal leaves no owner. A December 17, 2026 rerun promotes `C_bridge` to an
owned class in `ActorsGameInit` alongside the `I3D_scene::FindFrame` /
`I3D_frame::LoadImage` fast-tree fixes described for Freeride: MISE01
`LoadCollision` resolves 1908 of 5999 links (`set_space_calls=773`, up from
1632/613 before `LoadImage` registered `scene.i3d` frames in `fast_tree`), and
owned actors rise to 257 of 293 (87.7%: `C_detector×32@35`, `C_bridge×2@38`,
`C_pumper×3@41`, `C_traffic_generator×3@69`, `C_door×1@72`, `C_box_new×216@77`),
leaving 5 unowned classes (`C_railway×27@0`, `C_entity×5@27`, `C_player×1@32`,
`C_car×2@33`, `C_traffic_car×1@45`) with zero owned refusals. The read-only
`C_bridge` census confirms both MISE01 bridges (`LLsklap01`/`LLsklap02` index 0
with `6/6` leaf collision OBBs and `sklapx01`/`sklapx02` index 1 with `5/5`
leaf collision OBBs) resolve all `6/6` `watercity.RED*` lights,
`watercity.nadparnik1`/`2`, `tables\parnik.def` (680 bytes), and
`Models\lodriver.i3d`. Terminal disposal leaves no owner.

With `intern_load` clear, `CarTables` skips its loaders (tyres, materials
and particles). The loader branches are tested with synthetic
inputs. In the November 26, 2026 DX12 diagnostic on the same installation,
made before emitters were connected, Init reported `MissingSource`, then
loaded tyres and materials. It stopped at `LoadParticles` for 23 complete
definitions. The diagnostic scheduled 25 Open loading presents, one Init scene
present and one Init loading present, then completed terminal disposal. No
gameplay tick ran. The offscreen capture form of the Freeride probe
(`--freeride-start-probe` with `--probe-render-capture`) stops earlier, at
`PlayerNavi`, because it does not draw the Freeride loading screen.

`SETTRAFFSECTORSND` (317) registers a matching primary scene sector for vehicle
sounds; it does not start audio or traffic. With the fresh profile used in this
run, opcode 389 copies only the race-car mask to the stealable-car mask. When
the profile's unsigned Freeride unlock value is at least 3, it first copies the
selected traffic, police and pedestrian densities to the car and pedestrian
traffic settings. That branch is covered by synthetic tests, not by this run.
Existing profile files are not decoded or silently treated as fresh profiles.

The script compiler rejects non-ASCII bytes in quoted sector names before
`SETTRAFFSECTORSND` runs, even if the scene contains a matching name.

Native application database state is session-owned here and retained through
terminal mission disposal. Cross-session application ownership is not composed.
Its startup intake does not emulate AllDefault, repeated native database Init,
native allocation failures or short reads; it preserves completed tables and
refuses replay after a host failure. Lookup uses the evidenced low-16-bit index,
top-byte variant and `%s%02d.i3d`, including the optional +10 second-model variant.

The existing LoadSaveCarDatabase interface for race/garage lookups still has only
test implementations; the startup owner is not connected to those gates yet.

The report includes reached steps and retained owners, then explicitly disposes
the same content and model owners. Disposal is terminal host cleanup, not the
native active-mission Close or a repeatable gameplay lifecycle. Setup cannot
be replayed after an interruption. Constructor seeds, device-free input and
headless presentation remain disclosed host policies. No successful game ticks,
interactive Freeride, player/car coupling, traffic or runtime parity is claimed.

## Linux — tested with Vulkan

Install a C compiler and linker, `pkg-config`, ALSA development headers, a
Vulkan loader and driver, Wayland and/or X11 runtime libraries, Python 3 and
`curl`. On Debian, `build-essential pkg-config libasound2-dev` supplies the
build-side packages; install a Vulkan driver and display runtime suitable for
your machine. `lhr-app` enables both native Wayland (`wayland`,
`wayland-dlopen`, `wayland-csd-adwaita`) and X11 through `winit`.

For a Debian desktop, one package example is:

```sh
sudo apt update
sudo apt install -y build-essential pkg-config libasound2-dev libvulkan1 mesa-vulkan-drivers xorg python3 curl
```

Choose the Vulkan driver and display server appropriate for your machine.
From the repository root:

```sh
./scripts/setup.sh
./scripts/test.sh
./scripts/run.sh --root /path/to/Mafia
./scripts/run.sh --root /path/to/Mafia --model models/taxi00.4ds --car-driving
./scripts/run.sh --root /path/to/Mafia --model models/TommyTAXIDRIVER.4ds --animation anims/breath01a.5ds --skeletal-animation --headless --animation-steps 100 --capture /tmp/tommy.png
./scripts/run.sh --root /path/to/Mafia --mission mise01 --headless --capture /tmp/mise01.png
./scripts/run.sh --root /path/to/Mafia --mission mise01 --mission-load-probe --probe-model-dir Models
./scripts/run.sh --root /path/to/Mafia --mission intro --mission-load-probe --probe-model-dir Models
source scripts/common.sh
cargo run --locked -p lhr-app --features engine-lab -- --root /path/to/Mafia --model models/taxi00.4ds --car-driving --lab
```

`setup.sh` downloads the pinned Rust toolchain and locked crates; it does not
install system build packages. The optional `./scripts/setup.sh --graphics`
installs a local software Vulkan runtime only on Debian 13 x86_64. Set
`LHR_SOFTWARE_VULKAN=1` to select that installed runtime. A headless capture
still needs a working Vulkan device.

Driving opens a window: W/S accelerate and brake, A/D steer, Space applies the
handbrake, R reloads, and Escape exits. `--mission mise01` captures an
inspection view; it does not start authored mission progression. To capture a
bounded window run, add `--frames 300 --capture /tmp/driving.png` to a windowed
command. `--car-driving` cannot be combined with `--headless`.

Driving keyboard presses are latched until the next actual 16 ms simulation
step, so a press/release between redraws is not lost. A released tap applies
to one catch-up step; held input stays continuous. Focus loss, UI capture,
pause and reload clear pending input. This is host input behavior, with no
original-input parity or controller/aim-assist claim.

The optional Engine Lab needs the `engine-lab` feature and a window;
F1 toggles its panel, F2 pauses,
F3 steps and F4 reloads. It is disabled in the default build. The CPU
`--mission-load-probe` runs before the window/audio device path (unless
`--probe-window-pc24-layout` opens its own diagnostic window) and does not
execute gameplay. Pass `--probe-model-dir Models` explicitly for model intake;
its intentional default is an empty directory list, so a run without that
argument proves no model geometry.

For a fresh installation with no numbered profile save, the probe now applies
the original 60-row control defaults to a real control/keyboard state in an
explicit keyboard/mouse-only host mode. Joystick bindings remain in the profile
but are rejected by the device-free runtime, as `SetControl` requires. No
joystick discovery or platform input polling is claimed. In the strict native
startup probe, pre-existing numbered profile saves are refused rather than
silently replaced with defaults (the interactive `GM_ProfileSelect` menu
decodes `GStream`-encrypted `savegame/mafiaNNN.sav` / `mafiaNNN.000` profiles).
With the earlier dependencies satisfied, Init can complete
force-feedback capability initialization and `blood_manager.GameInit`.
Neither step starts gameplay. `DiffClear` empties the actual
borrowed frame/actor lists and resets the pending-diff flag and crash-object
counter without deleting the referenced objects. `LoadDiffData`, runtime crash
actor updates and nonempty `ClearDiffData` teardown remain uncomposed.

The live mission owner now binds the `C_mission::Open` mute/restore effects
and the first `Tick` restore-volume gate to the shared Rust PCM master gain.
`skip_frames` delays that one-shot Tick effect; an interrupted audio write
retains the already-consumed flag. This is bounded host audio behavior, not a
complete mission Tick, native DirectSound volume curve or playable GameInit.

`MissionLoadSession::open_source_in_order` loads actual world, weather,
sector, navigation, road and scene2 owners in the represented Open order on
a fresh session. It requires a caller renderer between audio mute and the
scene2 read. Missing scene2 restores audio without creating a map/camera;
present corrupt or unsupported content retains its reached loader error.
Scripts and Init stay blocked until the entire sequence, including the final
cache read, succeeds. It shares loading helpers with the existing probe;
Game reset, vehicle/progress/media markers, native active Close and playable
startup remain outside this source-loading path.

The `C_game::Init` ResetMissionState prefix now executes the first scalar
stores, reads weather ON/COUNT from the current retained Scene, and stages
the weather-buffer reset before the host sound mute. It stops explicitly at
the unimplemented scene Render effect; an Open-only input probe lacks a
constructed Scene and stops earlier at that missing owner. Later Init and
script scheduling remain unavailable, with no additional function credit.
The CPU load probe now also prints the first reached `C_game::Init` driver
boundary and the actual retained scalar/weather/PCM observations. This
ordered inspection deliberately runs after the separate `GameInitStart`
script diagnostic; the two independent probes do not establish an executable
native gameplay sequence.
The script diagnostic uses the session's represented game fields for
`game_nightmission` and `noanimpreload`. It now refuses unowned light-cache
and city-traffic effects at their reached instruction instead of counting
them as successful. A previously successful diagnostic can therefore stop
earlier; its program counter and executed state remain available for review.
For explicit host calls, `MissionLoadSession` also exposes
`initialize_owned_entity_programs`, `initialize_owned_detector_programs`,
`tick_owned_entity_programs` and `tick_owned_detector_programs`. They use the
retained actors, Scene and game fields, the session precision scope and the
caller's shared dispatch budget. A host dispatch lease restores the same
embedded program on errors and panic; interrupted state stays blocked against
replay. Diagnostics may mutate state and retire other actors, but current-owner
lifetime/source changes refuse before effects. Replacing the entire borrowed
`ActorWorld` violates the callback contract and loses restoration; it cannot
attach the old program to a new world or mask the original panic. These calls
do not establish a native tick order. Once `ActorsGameInit` has been entered,
the detectors' programs belong to their `GameInit`, and
`initialize_owned_detector_programs` refuses with `OwnedByActorsGameInit`.
The load probe's `GameInitStart` scheduling diagnostic calls them. It starts
the detector programs itself only after an `Init` attempt that did not
enter `ActorsGameInit`. When the composed start did not enter `Init`, the
diagnostic runs before the probe's ordered `Init`; its line then reads
`detector_init=skipped before Init` and no detector is ticked, so the host
pass cannot take the later `ActorsGameInit`'s fresh admission. When
`ActorsGameInit` completed, the line reads `detector_init=ActorsGameInit`.
Terminal source disposal also checks embedded actor programs before entering
any destructor. After an explicitly stopped runtime, dispose its Rust VM
storage through `discard_actor_program_runtimes_host` (and the existing
global-program counterpart) before terminal source cleanup. A detached
program must first return to its actor. This is host cleanup for a fresh
session, not original GameDone or proof of a playable mission restart.
`discard_terminal` still refuses while a runtime is retained;
`discard_terminal_after_interrupted_init_host` runs both host discards and
then the terminal disposal, and the probes use it after an interrupted Init
(their `Program runtimes released by the host before terminal disposal`
line).
The retained mission also exposes an explicit `SceneRenderBackend` callback
for that same first `C_game::Init` render effect. When supplied, it delegates
through `ModelArena::scene_render_with_backend` with the live Scene identity;
only after a completed callback does it mark the pending volume restoration
and reach the next unavailable `stop_sounds` operation. The default CPU probe
has no GPU renderer and continues to stop at `Scene::Render`.
The load probe also attempts one CPU presentation snapshot from the same
retained `MissionLoadSession` Scene, camera and visibility owner. It reports
the resulting mesh and pass counts, or the first missing render dependency,
before terminal disposal. This is not a GPU readback or a playable frame.
To verify the *same* Scene on the GPU, add `--probe-render-capture FILE.png`
to `--mission-load-probe`. This explicitly requests an offscreen 800x600
readback with the source mesh lighting, and reports GPU errors separately
from input and disposal failures. The capture now runs at the reached render
boundary of the composed new-game Init (after `SaveGameNewGame`) when
the start reaches it, otherwise of the independent ordered Init inspection,
after the live audio mute. A failed
or unreached presentation is not retried outside that order. Successful
presentation advances through the remaining ordered Init dependencies;
the probe now loads the startup definition tables before Open, so MISE01
completes `CarTables`, `HydrantsAndWheels`, `ShadowModels` and
`PlayerSelect` and stops at `ActorsGameInit` (in its class check), not
completed GameInit. Of the 23 particle definitions, 22 get live emitters with
`--probe-model-dir Models`; the unnamed record keeps none. Without a model
directory every model open fails and all 23 entries stay without emitters.
Terminal disposal closes the emitters as host cleanup; the original game
closes them only in the next `SetParticles` or at process exit
(`CloseSystem`).
`--probe-window-pc24-layout SCALE_X,SCALE_Y,LEFT_MARGIN` instead hosts the
same composed start in the one-shot diagnostic window described for Freeride;
it excludes the capture and the loading-present refusal and is not playable.
The windowed probe exits with an error when a present fails or the start never
presents the Init scene; the separate ordered Init inspection stays headless.
Store captures outside the source tree;
the source textures and original game data are not redistributable.

Historically at engine `041eed8`, INTRO's CPU probe completed source loading and
exited 0, while MISE01's CPU probe intentionally exited 1 at unsupported car
actor kind 4, cursor 3,805,059; both disposed all tracked owners, without
running GameInit or mission scripts. At tested base `9345c77`, both INTRO and
MISE01 CPU probes with `--probe-model-dir Models` report `PrefixComplete` and
return 0: INTRO reaches 358 objects / 28 actors, MISE01 reaches 3183 objects /
293 actors, and both release all tracked owners at disposal. This covers only
the admitted loading prefix including a `GameInitStart` prefix; it does not
complete MissionOpen, later GameInit, mission scheduling, objectives, or
gameplay. The corresponding INTRO headless GPU source view
currently shows only sky/clouds, without recorded camera playback.

The owned base VM and recording-prefix regressions use synthetic inputs:

```sh
source scripts/common.sh
cargo test --locked -p lhr-engine --lib original_program::owned_runtime
cargo test --locked -p lhr-engine --lib cutscene_owner
```

These tests exercise the low-level owner APIs directly on synthetic inputs,
independent of the interactive `--play-mission` host loop documented above.

The explicit skeletal command is an existing host inspection path, separate
from the new model-owned controller and mission actors. Its 100 controlled
steps sample 1,600 ms; this command and the zero-step baseline were rendered
successfully at `b3b6b67`, changing 18,563 pixels. Omit `--headless`,
`--animation-steps` and `--capture` to open the animated model in a window;
this batch verified the headless command, not the window controls.

## Windows — native build and run

Install the official Rust 1.99.1 MSVC toolchain, Visual Studio Build Tools with
the C++ workload and Windows SDK, and a graphics driver for Vulkan or Direct3D 12. Use
PowerShell in the repository root. The Bash setup scripts are not native Windows
commands. Windows uses Vulkan by default (`wgpu::Backends::VULKAN` on Windows, with
`WGPU_BACKEND=dx12` enabling Direct3D 12; Linux uses Vulkan and macOS uses
Metal). To run the live application, headless captures, or Freeride startup
window through Direct3D 12, set `$env:WGPU_BACKEND = "dx12"` in PowerShell
before launching. Remove the variable to restore the Vulkan default.

```powershell
rustup toolchain install 1.99.1 --profile minimal --component rustfmt --component clippy
cargo +1.99.1 fetch --locked
cargo +1.99.1 build --workspace --locked
cargo +1.99.1 run --locked -p lhr-app -- --root "C:\Games\Mafia"
cargo +1.99.1 run --locked -p lhr-app -- --root "C:\Games\Mafia" --model models/taxi00.4ds --car-driving
cargo +1.99.1 run --locked -p lhr-app -- --root "C:\Games\Mafia" --mission mise01 --mission-load-probe --probe-model-dir Models
cargo +1.99.1 run --locked -p lhr-app --features engine-lab -- --root "C:\Games\Mafia" --model models/taxi00.4ds --car-driving --lab
```

These commands follow the current CLI and dependency configuration (application
binary `lhr-engine` is built from package `lhr-app` in the 9-crate workspace).
Initial native Windows baseline results at `5d22891` (Rust 1.99.1 MSVC + VS
Build Tools, RX 6700 XT) verified `cargo check`/`cargo test`/`cargo build`, the
MISE01 CPU `--mission-load-probe` (`3183` objects / `293` actors,
`PrefixComplete`), and headless captures. Subsequent Milestones 22–69 verified
native Windows Vulkan / Direct3D 12 (`WGPU_BACKEND=dx12`) interactive gameplay,
Czech Main Menu with native `.mnu`-anchored GPU UI widgets (`RetailMenuCatalog`
+ `*b"pupu"` fix for all 95 retail `.mnu` files), animated `00menu` 3D office
camera & 60 FPS `WaitUntil` pacing, Profile create/rename/delete UI, 79/79
retail scenes, **100% retail `MISE01`–`MISE20` VM opcodes (`328/328` +
`199 CAR_SETPROJECTOR`)** and **27/27 `C_mission::CreateActor` classes** across
all 65/65 catalogued scenes (20/20 story chapters + 4-chapter intermezzo chain
+ `TUTORIAL` & `EXTREME`, verified across 70/70 retail `A1.dta` scenes with
`3,606` scripts, `95,612` instructions, 0 unsupported opcodes, and
`zero_leaks=true`), `.rep` Cutscenes 2.0, pure-Rust `lewton` Ogg Vorbis music +
async loading, pure-Rust PCM WAV streaming & uncompressed RIFF/AVI (`BI_RGB` +
`01wb` PCM) decoding via `VideoDecoderBackend` (optional `ffmpeg` only for
compressed `.bik`/`.avi` FMVs with ~1.06 MiB streaming audio and skippable
in-window playback), per-vehicle/`A0.dta` SFX, surface-aware footsteps,
4-channel 3D spatial speech & lip-sync, `runtime_audio` DSP, GPU Architecture
3.0 (`MAX_DYNAMIC_LIGHTS = 64` storage buffer, `ResidentSceneSnapshot`/
`SceneGpuSync` static mesh residency pool with 300-frame hysteresis + VB/IB
revision tracking, GPU skeletal skinning + skinned shadow pass, batched GPU 2D
HUD `HudSpriteBatch` with circular radar clip & retail bitmap font atlas),
Visual 3.0 (up to 8 world-space `SceneProjector`s with `maps/9projector.bmp` +
`FrameKind::Projector`, arbitrary-plane Householder planar reflections incl.
vertical mirrors like `autosalon/zrcadlo.4ds` & horizontal water, real 4DS
`env_texture` `maps/env2.bmp` + `ENVMODE_*`/`ENVBLEND_*`, static `effects.bin`
textured animated particles & `FrameKind::Emitor` billboards, per-sector
`FogMode::{Linear, Exp, Exp2}` + `VISF_NO_FOG`, 2-stage cracked glass
`maps/2ft19r.bmp`+`2ft19r+.bmp` incl. tram `RWINDOW_CRACKED`, smooth normals,
dynamic mesh lighting, no-Z-write blending, CPU alpha-aware mipmaps, Shadow Map
2.0, 3D persistent decals + roof-occluded rain), Native Simulation 2.0 (typed
`vehicle_layout` views `VehicleView`/`VehicleMut`, live `C_Vehicle` 4-wheel
raycast suspension + drivetrain/clutch/gearbox/Ackermann + pre-Lock vertex
deformation, native `WebPath` + `clusters.seg` `AiSegCorner` tactical AI
director), 19-row Czech Options & 21-row Controls with interactive keyboard &
mouse rebinding (19 `BindableAction`s + conflict swap), 6-DOF vehicle dynamics,
dynamic tram/drawbridge OBBs, witness-gated police + spike strips, `VMS2`+`WRL1`
mid-mission VM saves + disk `AUTOSAVEGAME` + multi-slot metadata browser with
cross-mission reload, typed error enums (`SaveGameError`, `CarSimError`,
`ActorInitError`, `MissionSessionError`, `VideoDecodeError`), 9-crate acyclic
workspace split with `#![forbid(unsafe_code)]` on 7 crates (incl. `lhr-engine`),
zero production `.unwrap()`s in `lhr-app`'s `main.rs`/`live_gameplay_host.rs`,
deterministic parser fuzzing / 120-tick benchmark / golden-pixel HUD regression
tests, synthetic + retail E2E smoke harness (`LHR_GAME_ROOT`), and
`zero_leaks=true` teardown.
`cargo +1.99.1 test --workspace --locked` runs the Rust tests, but does not
replace all checks in `scripts/test.sh`.

### Full test suite on Windows (Git Bash + WSL)

Run `scripts/test.sh` from Git Bash. The fmt/check/test/clippy steps use the
native MSVC toolchain from `scripts/common.sh`. Note that `scripts/test.sh` has
no native-Windows Python fallback: because the full Python test suite exercises
Linux POSIX behaviour (`/proc`, `prctl`, process groups, file modes, and
symlinks), `scripts/test.sh` requires WSL and stops with an error if WSL or any
required Linux tool is missing. Independently of `scripts/test.sh`, the
portable progress/dashboard checks (`python scripts/progress.py --check`,
`python scripts/rewrite_progress.py --check`, and
`python -m unittest tests/test_progress.py`) run standalone on native Windows
Python. The WSL, distribution, tool and line-ending checks run before the cargo
steps when invoking `scripts/test.sh`.

- The distribution is selected explicitly, because the WSL default may be
  `docker-desktop`. The default is `Debian`; override it with
  `LHR_WSL_DISTRO=<name> scripts/test.sh`. `wsl.exe -l -v` lists the installed
  distributions.
- The distribution must provide Bash, Python 3.11+, `git`, `tar`, `grep`,
  findutils (`find`) and coreutils (`dirname`, `uname`, `env`, `mktemp`,
  `stat`, `rm`, `mkdir`, `sort`, `cp`, `tr`). On Debian, install them with
  `sudo apt install bash python3 git tar grep findutils coreutils`.
  Analysis installation tools such as `curl`, `unzip`, Node and npm are not
  required by the tests: setup validates the private path before checking
  installer prerequisites. Its symlink-refusal test uses an isolated PATH
  containing only the tools needed for that validation. The tests download nothing.
- WSL copies the working tree into a private `0700` directory on the Linux
  filesystem and runs the tests there. The copy includes tracked and
  untracked, non-ignored files, and their bytes are unchanged. The directory
  is removed afterwards. On the `/mnt/<drive>` mount every file reports mode
  `0777`, and path resolution is slow enough that `test_rewrite_progress.py`
  did not finish within 10 minutes. Inside the copy, `core.autocrlf` is
  disabled for the tests' temporary repositories only.
- `.gitattributes` keeps `*.sh` at LF. The runner reports any `scripts/*.sh`
  that still has CRLF, for example from a checkout made before the attribute
  existed. Re-checkout each unmodified file with
  `rm scripts/<name>.sh && git checkout -- scripts/<name>.sh`.

## macOS — build and Metal rendering tested; audio and interaction not yet

Install Xcode Command Line Tools, Python 3 and `curl`. `setup.sh` accepts
Apple Silicon and Intel Macs. The selected graphics backend is Metal; audio
uses CoreAudio.

```sh
xcode-select --install
./scripts/setup.sh
source scripts/common.sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
python3 -m unittest discover -s tests -p 'test_progress.py'
python3 scripts/progress.py --check
./scripts/run.sh --root /path/to/Mafia
./scripts/run.sh --root /path/to/Mafia --model models/taxi00.4ds --car-driving
./scripts/run.sh --root /path/to/Mafia --mission mise01 --mission-load-probe --probe-model-dir Models
cargo run --locked -p lhr-app --features engine-lab -- --root /path/to/Mafia --model models/taxi00.4ds --car-driving --lab
```

Native macOS Apple Silicon builds and Metal rendering are verified (see below);
audio, interactive input, and Intel Macs remain unverified. `--graphics` is a
Debian-only setup option. The full `scripts/test.sh` also exercises the Linux
analysis wrapper, which requires `/proc`, CPU affinity and `prctl`; use the
portable checks listed above on macOS.

### macOS Metal runs (Apple Silicon, verified 2026-11-03)

Native build and Metal rendering run on macOS; audio and interactive input are
not yet verified. The winit AppKit backend compiles automatically (no manifest
change), so windowed commands open native windows:

```sh
./scripts/run.sh --root /path/to/Mafia --model models/TommyTAXIDRIVER.4ds --animation anims/breath01a.5ds --skeletal-animation --headless --animation-steps 100 --capture /tmp/tommy.png
./scripts/run.sh --root /path/to/Mafia --mission mise01 --headless --capture /tmp/mise01.png
./scripts/run.sh --root /path/to/Mafia --mission mise01 --frames 120 --capture /tmp/mise01-win.png
```

The skeletal capture renders a textured animated model; the MISE01 capture
renders the mission scene (bridge, construction site, city blocks; inspection
view, no HUD). The bounded windowed run presents native frames and captures
bit-identically to the headless run. Interactive driving, menu input and audio
on macOS remain unverified.

## Engine Lab

Build the optional native panel with the same locked dependencies:

```sh
source scripts/common.sh
cargo run --locked -p lhr-app --features engine-lab -- --synthetic --lab
cargo run --locked -p lhr-app --features engine-lab -- --synthetic --lab --root /path/to/Mafia
cargo run --locked -p lhr-app --features engine-lab -- --root /path/to/Mafia --mission mise01 --lab
```

| Tab | Controls |
| --- | --- |
| Scene | Material gallery, outdoor courtyard, geometry playground and light/fog study; searchable installed mission/model catalog; direct relative paths; model, car inspection and driving entry points. |
| Environment | Source reset, daylight/dusk/mist/rain/snow presets; background, sun direction/color/intensity, ambient light, exposure, saturation, distance fog, precipitation and wind; normals and UV views. |
| Camera | FOV, frame subject, six directions, motion speed, auto orbit, one bookmark per loaded scene; chase distance/height/look-ahead for driving. |
| Model | Whole-preview translation, rotation, scale and turntable; select, isolate, hide and frame a material group; reset. Available for procedural scenes and standalone models. |
| Materials | Live animated-material owners, color/environment frame indices, independent clocks, delay/remainder, loop mode and current textures. Reading the panel does not advance lazy getters or consume random values. |
| Vehicle | Keyboard or manual throttle/brake/steering/handbrake, neutral inputs and actual control feedback. Requires driving mode. |
| Diagnostics | Active source, camera pose, draw/triangle/vertex counts, frame interval, actual runtime counters, startup replacement rows, canonical mission intake counts and retained Scene/Car cleanup failures. |

Diagnostics also shows a bounded 120-redraw history with p50, p95, maximum
intervals and counts above the 60/30 Hz frame budgets. The bars report actual
host redraw spacing (including stalls), not GPU timestamps or simulation time;
focus changes and scene reloads reset the history.

F1 toggles the panel, F2 pauses simulation, F3 dispatches one 16 ms step and F4
reloads. Original scene/model owners retain a driver timeline for animated
materials even when gameplay callbacks are unavailable. Procedural scenes have
no original simulation callbacks. **Animate preview** controls
weather animation, auto orbit and turntable separately; runtime pause also freezes
those previews, with one preview advance per deliberate simulation step.

Outside the panel: arrows orbit, W/S zoom, J/L pan sideways, I/K pan vertically;
right-drag orbits, middle-drag pans and the wheel zooms. Driving retains W/S,
A/D and Space for the vehicle and uses the chase camera. Focus loss clears held
controls and pending steps. Camera bookmarks and draw selections reset when the
source changes. Reload resets scene-local previews and completed-update counts,
while preserving the driver timeline used to admit new material owners. The host
sampling clock is rebased after loading so load duration is not dispatched as a
simulation step. Installed mission names accept the same bounded ASCII letters,
digits, underscores and hyphens as the command-line probe.

Material rows show the last resolved state; a draw must reach its lazy getter
before a texture frame changes. Environment animation state is retained, and
4DS `env_texture` maps (`ENVMODE_*`/`ENVBLEND_*`) are bound in scene frames by
`lhr-render`. Diagnostics distinguish source intake from authored mission
execution and report the exact retained loading boundary. Inspection never
retries or clears an interrupted cleanup owner.

The catalog reads selected archive names and bounded loose directories without
loading every asset. Discovered content can still be unsupported by the original
loader. A failed selection or preset import reports an error and keeps the current
scene/settings; unrecoverable owner cleanup faults remain fatal.

**Portable preset** saves and loads a versioned `.lhr-lab` file. It contains FOV,
chase/navigation parameters, environment and model-preview settings. Camera pose
bookmarks, asset paths, held vehicle inputs and draw indices are not serialized.
Saving uses a temporary file and replacement; importing validates the complete
file before applying it. Local preset files are ignored by Git.

For reproducible scene-only captures (no panel), choose a public scene and an
optional saved preset:

```sh
cargo run --locked -p lhr-app -- --synthetic --lab-scene courtyard --headless --capture /tmp/courtyard.png
cargo run --locked -p lhr-app -- --synthetic --lab-scene lights --lab-preset /tmp/mist.lhr-lab --headless --capture /tmp/mist.png
```

Scene names are `gallery`, `courtyard`, `primitives` and `lights`. Without
`--lab-scene`, the original `--synthetic` capture remains the small color quad;
`--synthetic --lab` starts the gallery. Headless previews sample time zero.

Lab lighting uses face normals derived in the shader; it has no shadow maps or
smooth-normal reconstruction. Rain and snow are screen-space visual previews,
without collisions, accumulation or wet-surface physics. Original Scene owners,
saved lighting, camera passes, physics and game assets are unchanged by these
overrides. Canonical scenes and live cars deliberately disable draw-index editing
and model transforms because their visible material groups change with LOD and
visibility. Source restores the loaded appearance; model/camera resets are separate.

After `scripts/test.sh`, check the optional profile explicitly:

```sh
cargo test --workspace --locked --features lhr-app/engine-lab
cargo clippy --workspace --all-targets --locked --features lhr-app/engine-lab -- -D warnings
cargo test -p lhr-render --locked -- --ignored --test-threads=1
```

The last command requires a working graphics adapter (Vulkan, Metal, or
Direct3D 12 on Windows). Native macOS/Metal
and original installation interaction need separate runs; synthetic checks do not
establish either result.
