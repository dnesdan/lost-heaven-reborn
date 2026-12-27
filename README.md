# Lost Heaven Reborn

Lost Heaven Reborn is an independent Rust engine for the original PC data of
*Mafia: The City of Lost Heaven* (2002). You need your own installation.
The engine reads the game files in place. It runs without the original
executable, a decompiler or a separate asset conversion step.

## What you can play

Choose *Nová hra* for the taxi chase or *Volná jízda* to explore the city.
The main menu also offers chapter selection, training, Extreme, the racing
championship and the car showroom. A direct scene start is useful for
inspection. It can lack equipment, a car or a script entry supplied by the
previous scene.

- **Story.** The original `scene2.bin` programs drive objectives, checkpoints,
  failure and scene changes in 17 scenes across chapters 1, 2, 3, 6, 8 and
  20. The engine executes those instructions against the live player,
  vehicles, characters, detectors, doors and inventory. Follow the objective
  and use the world. Enter confirms menu choices. A change of scene
  requires the mission to reach its own transition.
- **City and races.** Traffic, pedestrians, police pursuits, car damage and
  engine fires operate in the same gameplay session. In the story,
  Fairplay starts a five-lap race with twelve opponents. A direct start
  at `mise06-autodrom` and the separate championship use three opponents.
- **Presentation.** The wgpu renderer draws the installation's scenes and
  animated models. The host plays recorded sequences, speech and effects
  from local data. Language and asset availability depend on the installation.

## How to read the evidence

This is a work in progress. Other chapters still use host-written progression
where the script engine lacks support. The host also supplies movement,
combat and racing behavior. Some tests start at a checkpoint or place the
player near a detector to isolate a later interaction. A clean scene close
and a successful script path answer different questions.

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

Rust 1.99.1 and locked dependencies are required. Use your own legally
obtained original PC installation as the asset root. Graphics backend: Vulkan
on Linux, Metal on macOS, and Vulkan by default on Windows (set
`WGPU_BACKEND=dx12` on Windows to select Direct3D 12).

```sh
./scripts/setup.sh
./scripts/test.sh

# Launch the original Czech main menu (Nová hra -> MISE01, Volná jízda -> Freeride)
./scripts/run.sh --root /path/to/Mafia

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

# Play or capture a Mafia video (.avi / .bik / .mp4) with PlayLogo letterboxing
./scripts/run.sh --root /path/to/Mafia --play-video intro --play-video-capture video.png

# Standalone vehicle driving & skeletal animation inspection
./scripts/run.sh --root /path/to/Mafia --model models/taxi00.4ds --car-driving
./scripts/run.sh --root /path/to/Mafia --model models/TommyTAXIDRIVER.4ds --animation anims/breath01a.5ds --skeletal-animation
```

### In-game controls

| Action | Default input |
| --- | --- |
| Move or drive, sprint, crouch | WASD, Shift, Ctrl |
| Jump or use the handbrake | Space |
| Interact, enter or leave a car, search a body | E |
| Select a weapon family, draw or holster | 1–6, Q |
| Fire or strike, reload | Left mouse button or F, R |
| Look around, lock mouse look, cycle camera | Hold right mouse button, F4, C |
| Map, headlights, horn, speed limiter | Tab or M, L, H, F5 |
| Skip a recording, close the map or pause | Esc |
| Retry after failure, capture a screenshot | R, F12 |

Weapon selection depends on what the character holds. A scripted medicine
cabinet, a shop or a vehicle can require a particular objective or a key.
The pause menu can restart the scene or save a game. Rust saves use the
`savegame/mafiaNNN.NNN` naming convention. Keep separate backups of original
profiles and saves. Arbitrary original mid-mission snapshots remain outside
the supported restore path.

[Full setup, probe, and run commands](docs/RUNNING.md).

## Engine Lab

Optional native scene/model browser with procedural scenes and presets.
Start without game files:

```sh
source scripts/common.sh
cargo run --locked -p lhr-engine --features engine-lab -- --synthetic --lab
```

[Controls, presets and captures](docs/RUNNING.md#engine-lab).

Code is MIT licensed. Game assets and trademarks belong to their owners.
