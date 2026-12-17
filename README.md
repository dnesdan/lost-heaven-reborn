# Lost Heaven Reborn

An independent Rust reimplementation of *Mafia: The City of Lost Heaven*
(2002), using your legally obtained original PC assets. The goal is a playable
first mission from the original menu through completion. The campaign is not
playable; all six first-mission gates remain open.

## Status

- **Runs today:** the original main menu (New Game and Exit only), static
  scene inspection of any mission, and `--car-driving`, which drives a car
  with the reconstructed vehicle physics through the static MISE01 city
  (no traffic, no scripts, pedestrians unanimated).
- **Loads but does not play:** MISE01 intake loads 3,183 scene objects,
  293 actors, 39 scripts, the navigation and road graphs, runs GameInit's
  prefix and runs the first scheduling tick of the mission scripts (5 entity
  and 32 detector programs) until the first command without a reconstructed
  owner (`autosavegame`), and disposes every owner. This
  happens only in headless probes; the windowed game does not run it yet.
- **Host stand-ins, not original gameplay:** the MISE01 walk, the 8 s
  intro timer and "drive 150 m to complete" in the windowed menu path.
- **Freeride:** `--freeride-start-probe` reaches the original Setup and
  common Init with an explicit diagnostic car selection, then stops; it is
  not playable.
- **Next:** one interactive runtime spine (GameLoopSingle, mission
  Open/Tick/Close, game Init/Tick, script VM and actor ticks) shared by
  MISE01 and Freeride. See [goals](docs/GOALS.md), [coverage](COVERAGE.md)
  and [running](docs/RUNNING.md); history lives in `git log`.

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
| `Game.exe` | 1162/4914* | 670 | 80 |
| `LS3DF.dll` | 1000/1714 | 603 | 32 |
| `rw_data.dll` | 24/62 + 38 covered | 17 | 0 |
| `Setup.exe (supplied configuration)` | 5/172 | 5 | 0 |

*Estimate: frozen inventory union. PS2 `SLUS_206.71` supplies linker naming evidence only, without function coverage. Installer/bootstrap helpers (`DrvMgt.dll`, `INet.dll`, `IJoy.dll`, codecs) are unmeasured boundaries, not zero ports.

Script VM: 398 base + 121 entity opcodes decoded; executing frontier advances with the probe (USE_LIGHTCACHE (180); GAME_NIGHTMISSION (81) executes; in Freeride, GameInitStart completes after SETTRAFFSECTORSND (317) and FREERIDE_TRAFFSETUP (389); MISE01 runs 300 live gameplay ticks across all 5 entities and 32 detectors (incl. supervisor/POLICEMANAGER_ADD, AUTOSAVEGAME 129, STREAM_CREATE 181) with 0 isolated frontiers, staging objective 1960001, subtitle 7200 ('Podzim 1930') and 5 police records).

Gap: All 62 own functions address-evidenced and audited: 24 behavior ports with Rust code+tests plus 38 construction-covered (4 XCU thunks proven by the live .CRT$XCU table + raw CALL/JMP decode, 12 further CRT startup, empty/synthetic dtors, placement-delete no-op, 16 STL templates; covering symbols + transparent evidence, contract tier only). Region 0x1000-0x1170 fully mapped contiguous, no gaps; Binja-only gap is zero. Oct 26-Nov 3 non-rw_data intake batches (actor factories, VM families, vehicle owners) remain unaudited and count at zero.

<!-- rewrite-progress:end -->

## Build and run

Rust 1.99.1 and locked dependencies are required. Use your own legally
obtained original PC installation as the asset root.

```sh
./scripts/setup.sh
./scripts/test.sh
./scripts/run.sh --root /path/to/Mafia
./scripts/run.sh --root /path/to/Mafia --model models/taxi00.4ds --car-driving
./scripts/run.sh --root /path/to/Mafia --model models/TommyTAXIDRIVER.4ds --animation anims/breath01a.5ds --skeletal-animation
```

Driving: W/S accelerate/brake, A/D steer, Space handbrake, R reload.
Inspection: arrows and W/S move the camera; `--mission mise01` opens the
scene for static inspection. In the menu, New Game opens the static INTRO
scene and Esc then loads MISE01 with host stand-ins: on-foot walking (WASD,
Shift runs, arrows orbit, R/F zoom), an intro timer (C, Enter skips) and
boarding the staged taxi (E), where 150 m of driving counts as completion.
On the last Windows test this path showed only the sky backdrop.
Mission scripts, traffic, scene collision and recorded-actor playback do not
run in the window.
[Setup and run commands](docs/RUNNING.md).

## Engine Lab

Optional native scene/model browser with procedural scenes and presets.
Start without game files:

```sh
source scripts/common.sh
cargo run --locked -p lhr-engine --features engine-lab -- --synthetic --lab
```

[Controls, presets and captures](docs/RUNNING.md#engine-lab).

Code is MIT licensed. Game assets and trademarks belong to their owners.
