# Build and run

Lost Heaven Reborn reads a legally obtained PC installation of *Mafia: The City
of Lost Heaven* (2002) via `--root`. Keep game files outside this repository.
Rust 1.99.1 and `Cargo.lock` are pinned; `Game.exe` and reverse-engineering
tools are never used at runtime.

Graphics backends: Vulkan on Linux (Wayland and X11), Metal on macOS, and
Vulkan by default on Windows (set `WGPU_BACKEND=dx12` on Windows for Direct3D
12). Retail `.ogg` music, PCM WAV audio, and uncompressed AVI decode natively
in Rust; compressed retail `.bik` and Indeo `.avi` FMVs require external
`ffmpeg` on `PATH`.

## Live gameplay and controls

Launch the Czech main menu or jump directly into a retail scene:

```sh
# Czech main menu (add --play-intro-logos for skippable in-window intro FMVs)
./scripts/run.sh --root /path/to/Mafia
./scripts/run.sh --root /path/to/Mafia --play-intro-logos

# Direct live gameplay
./scripts/run.sh --play-mission --root /path/to/Mafia --mission MISE01
./scripts/run.sh --play-mission --root /path/to/Mafia --mission freeride
./scripts/run.sh --play-mission --root /path/to/Mafia --mission EXTREME
./scripts/run.sh --play-mission --root /path/to/Mafia --mission championship
./scripts/run.sh --play-mission --root /path/to/Mafia --mission autosalon

# Play or capture a Mafia video (.avi / .bik / .mp4; optional ffmpeg for compressed FMVs)
./scripts/run.sh --root /path/to/Mafia --play-video intro --play-video-capture video.png

# Standalone vehicle driving & skeletal animation inspection
./scripts/run.sh --root /path/to/Mafia --model models/taxi00.4ds --car-driving
./scripts/run.sh --root /path/to/Mafia --model models/TommyTAXIDRIVER.4ds \
  --animation anims/breath01a.5ds --skeletal-animation
```

Start a campaign from its first scene when you want equipment, vehicles, and
script state carried forward. Direct scene loads can leave those inputs unset.
See [COVERAGE.md](../COVERAGE.md) for tested routes and known gaps.

### Controls and menus

- **Movement & interaction:** `WASD` move/drive, `Shift` sprint, `Ctrl` crouch,
  `Space` jump/ledge vault or handbrake, `E` interact, board/exit/carjack a
  vehicle, open doors, pick up boxes (`Q` puts a box down), or search bodies.
- **Driving:** `H` horn, `L` headlights, `F5` speed limiter, `K` police siren,
  `,` / `.` turn signals, `R` rollover recovery, `X` / `PageUp` and `V` /
  `PageDown` manual gear shifts (when enabled in Options), `N` / `B` city radio.
- **Combat:** `1`–`6` weapon families (press again to cycle within a family),
  `[` / `]` or mouse wheel cycle weapons, `Q` draw/holster, `LMB` or `F`
  fire/strike (hold for heavy melee), `B` or `RMB` melee block on foot, `R`
  reload, `Z` Mosin-Nagant sniper scope.
- **Camera, map, and menus:** Hold `RMB` or press `F4` for mouse look, arrow
  keys orbit camera, `C` cycle view, `Tab` or `M` map, `F12` screenshot, `Esc`
  close map / skip `.rep` cutscene or FMV / open pause menu, `R` retry after
  failure or arrest.
- **Freeride services:** `G` refuel at gas stations (`$25`) or use a nearby
  medkit, `F6` near Salieri's Garage, `F7` near Yellow Pete's Gunshop.
- **Options, mouse UI, and saves:** Menus and modals support both keyboard and
  mouse clicks. The Options and Controls menus configure audio, display mode,
  resolution, VSync, MSAA, anisotropic filtering, draw distance, sun shadows,
  planar reflections, mouse sensitivity/invert, manual transmission, and
  keyboard/mouse rebinding with conflict swap. Profiles can be created,
  renamed, and deleted in-game.
- **Save directory:** LHR writes its own encrypted saves (autosave slot 0 +
  manual slots 1–5) to `LostHeavenReborn/savegame/mafiaNNN.SSS` under
  `%LOCALAPPDATA%` (Windows), `~/Library/Application Support` (macOS), or
  `$XDG_DATA_HOME` / `~/.local/share` (Linux). Binary `Game.exe` savegames are
  not compatible; keep separate backups of original profiles.
- **Racing:** Reaching Fairplay through the story starts the five-lap Autodrom
  race against 12 rivals. Starting `mise06-autodrom` directly or choosing the
  standalone championship runs against 3 rivals.

#### Main menu shortcuts

| Key | Action |
| --- | --- |
| `1` | Start story (*Nová hra*) |
| `2` or `F`, `4` or `N` | Start Freeride or cycle preset |
| `3` or `S` | Open scene selector |
| `5` or `L`, `6` or `O` | Open Load browser (`Delete`/`Backspace` deletes) or Options/Controls |
| `7` or `T`, `8` or `X` | Start Training or Extreme |
| `G` | Championship (`Left`/`Right` class, `Up`/`Down` difficulty, `Enter` start) |
| `C` or `9`, `P` or `0` | Credits or Profiles (`N` create, `F2`/`R` rename, `Delete` delete, `Enter` select) |

In the car showroom (`autosalon`), `Left`/`Right` or `A`/`D` browse cars,
`Up`/`Down` zoom, `R` toggles the turntable, and `Esc` returns to the menu.

## Campaign checks with local game data

Point `LHR_GAME_ROOT` at a local PC installation to run opt-in retail tests
(PowerShell examples from the repository root):

```powershell
$env:LHR_GAME_ROOT = 'D:\Games\Mafia'
cargo test --release --locked -p lhr-app --bin lhr-engine campaign_tests:: -- --ignored --test-threads=1

# Windows real-window test (map, taxi abandonment failure, retry, F12 captures)
# Set LHR_WINDOW_TEST_DIR to override the capture output directory.
$env:WGPU_BACKEND = 'dx12'
cargo test --release --locked -p lhr-app --bin lhr-engine window_tests::installed_window_taxi_failure_and_retry -- --ignored --nocapture --test-threads=1

# Synthetic smoke, parser fuzz, perf, and opt-in retail E2E / 70-scene VM checks
cargo test --locked -p lhr-engine --test e2e_smoke_harness
cargo test --locked -p lhr-assets --test parser_fuzz
cargo test --locked -p lhr-engine --test parser_fuzz_and_perf
cargo test --release --locked -p lhr-engine --test e2e_smoke_harness -- --ignored --test-threads=1
cargo test --release --locked -p lhr-engine --test retail_all_chapters_m63 -- --nocapture --test-threads=1

# Headless objective probes for chapters 4, 5, 7 and 9-19.
# Nine tests across 46 scenes. Missing installation data fails an explicit run.
cargo test --release --locked -p lhr-engine --test retail_objectives --no-fail-fast -- --ignored --nocapture --test-threads=1
```

## Headless `--gameplay-script` showcases

Send scripted input to the headless renderer (add `--gameplay-audio-out FILE.wav`
to capture mixed audio). `--gameplay-ticks` is an upper bound; failures, menus,
or scene transitions can stop a run earlier.

```sh
./scripts/run.sh --gameplay-capture out.png --root /path/to/Mafia --mission MISE01 \
  --gameplay-script mise01-playthrough --gameplay-ticks 1050
./scripts/run.sh --gameplay-capture gallery.png --root /path/to/Mafia --mission MISE20-GALERY \
  --gameplay-script idle --gameplay-ticks 240
./scripts/run.sh --gameplay-capture carcyclopedia.png --root /path/to/Mafia --mission autosalon \
  --gameplay-script carcyclopedia-showcase --gameplay-ticks 120
./scripts/run.sh --gameplay-capture championship.png --root /path/to/Mafia --mission mise06-autodrom \
  --gameplay-script championship-showcase --gameplay-ticks 240
./scripts/run.sh --gameplay-capture police.png --root /path/to/Mafia --mission freeride \
  --gameplay-script police-showcase --gameplay-ticks 240
```

Supported scripts: `idle`, `walk-forward`, `drive-forward`, `drive-turn-right`,
`board-and-drive`, `city-showcase`, `mise01-playthrough`, `freeride-taxi`,
`combat-showcase`, `locomotion-showcase`, `autodrom-race`, `taxi-shift`,
`weapon-showcase`, `morello-party`, `parnik-mission`, `molotov-showcase`,
`gallery-finale`, `combat-mechanics-showcase`, `carcyclopedia-showcase`,
`championship-showcase`, and `police-showcase`.

## Installation asset check

Verify that specific relative paths are readable from archives or loose files
without starting the engine (exit `0` all readable, `1` missing/read error, `2`
usage/setup error):

```sh
cargo run --locked -p lhr-assets --example inspect -- --check-installation /path/to/Mafia \
  'Missions\freeride\clusters.seg' 'Missions\freeride\scene2.bin'
```

## Diagnostic probes

Low-level startup probes inspect the native loading/init prefix and terminal
owner disposal without launching interactive gameplay. Store captures outside
the repository.

| Flag / command | Purpose | Notes |
| --- | --- | --- |
| `--freeride-start-probe --root DIR --probe-model-dir Models` | Headless Freeride startup/init prefix check | Exits nonzero while native `ActorsGameInit` has unowned actor classes |
| `--freeride-selection CAR,FLAGS,LOC,TRAF,PED,POL` | Supply explicit Freeride selection words/densities | Diagnostic only (e.g. `1,0,1,1,1,1`); not native menu execution |
| `--mission-load-probe --mission NAME --probe-model-dir Models` | Headless mission source-open and init prefix check | Pass `--probe-model-dir Models` explicitly; default list is empty |
| `--probe-render-capture FILE.png` | Offscreen 800×600 GPU readback at Init Scene render | Mutually exclusive with `--probe-window-pc24-layout` |
| `--probe-window-pc24-layout SX,SY,MARGIN` | One-shot diagnostic swapchain window (e.g. `1,1,0`) | Non-interactive; reports scheduled loading/scene presents |
| `cargo test --locked -p lhr-engine --lib original_program::owned_runtime` | Synthetic base VM owner unit tests | Independent of `--play-mission` |
| `cargo test --locked -p lhr-engine --lib cutscene_owner` | Synthetic `.rep` recording owner unit tests | Independent of `--play-mission` |

## Platform build and run

### Linux (Vulkan)

Install a C toolchain, `pkg-config`, ALSA headers, Vulkan loader/driver,
Wayland/X11 libraries, Python 3, and `curl`. On Debian:

```sh
sudo apt update
sudo apt install -y build-essential pkg-config libasound2-dev libvulkan1 mesa-vulkan-drivers xorg python3 curl
./scripts/setup.sh
./scripts/test.sh
./scripts/run.sh --root /path/to/Mafia
```

`./scripts/setup.sh --graphics` installs a local software Vulkan runtime on
Debian 13 x86_64 (`LHR_SOFTWARE_VULKAN=1`). In standalone `--car-driving` mode,
`W`/`S` accelerate/brake, `A`/`D` steer, `Space` handbrake, `R` reload, `Esc`
exit (`--frames 300 --capture out.png` captures a bounded windowed run;
`--car-driving` cannot be combined with `--headless`).

### Windows (Vulkan / Direct3D 12)

Install Rust 1.99.1 MSVC, Visual Studio Build Tools (C++ workload + Windows
SDK), and a Vulkan or Direct3D 12 driver. Run from PowerShell in the repository
root (set `$env:WGPU_BACKEND = "dx12"` to use Direct3D 12 instead of Vulkan):

```powershell
rustup toolchain install 1.99.1 --profile minimal --component rustfmt --component clippy
cargo +1.99.1 fetch --locked
cargo +1.99.1 build --workspace --locked
cargo +1.99.1 run --locked -p lhr-app -- --root "C:\Games\Mafia"
```

#### Full test suite on Windows (Git Bash + WSL)

`scripts/test.sh` runs Rust checks natively via MSVC, then runs the POSIX
Python suites inside WSL (default distro `Debian`; override with
`LHR_WSL_DISTRO=<name>`). Standalone progress checks (`python scripts/progress.py --check`,
`python scripts/rewrite_progress.py --check`, `python -m unittest tests/test_progress.py`)
also run directly on Windows Python.

- WSL needs `bash python3 git tar grep findutils coreutils`.
- The runner copies the working tree to a temporary `0700` Linux directory so
  file modes and path speed are accurate, then removes it.
- Keep `scripts/*.sh` with LF line endings (`.gitattributes` enforces this).

### macOS (Metal)

Install Xcode Command Line Tools, Python 3, and `curl`. Metal rendering and
native builds are verified on Apple Silicon; audio, interactive input, and
Intel Macs are not yet verified. Use the portable check commands instead of
Linux-only `scripts/test.sh`:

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
```

## Engine Lab

Optional native scene and model browser (disabled in default builds):

```sh
source scripts/common.sh
cargo run --locked -p lhr-app --features engine-lab -- --synthetic --lab
cargo run --locked -p lhr-app --features engine-lab -- --root /path/to/Mafia --mission mise01 --lab
```

| Tab | Controls |
| --- | --- |
| Scene | Procedural scenes (`gallery`, `courtyard`, `primitives`, `lights`), searchable mission/model catalog, direct paths, car driving entry. |
| Environment | Daylight/dusk/mist/rain/snow presets, sun/ambient/exposure/fog/weather overrides, normals and UV views. |
| Camera | FOV, frame subject, six directions, auto orbit, per-scene bookmark, driving chase parameters. |
| Model | Preview transform, turntable, material group isolate/hide/frame (procedural and standalone models). |
| Materials | Live animated-material clocks, frame indices, loop modes, and bound textures. |
| Vehicle | Keyboard or manual throttle/brake/steering/handbrake in driving mode. |
| Diagnostics | Draw/triangle/vertex counts, 120-frame redraw interval history, intake counts, cleanup status. |

**Controls:** `F1` toggle panel, `F2` pause, `F3` single 16 ms step, `F4`
reload. Outside the panel: arrows orbit, `W`/`S` zoom, `J`/`L` and `I`/`K` pan
(or right-drag orbit, middle-drag pan, wheel zoom). **Portable preset** saves
and loads `.lhr-lab` files (ignored by Git).

Headless scene-only captures and feature checks:

```sh
cargo run --locked -p lhr-app -- --synthetic --lab-scene courtyard --headless --capture /tmp/courtyard.png
cargo run --locked -p lhr-app -- --synthetic --lab-scene lights --lab-preset /tmp/mist.lhr-lab --headless --capture /tmp/mist.png
cargo test --workspace --locked --features lhr-app/engine-lab
cargo clippy --workspace --all-targets --locked --features lhr-app/engine-lab -- -D warnings
cargo test -p lhr-render --locked -- --ignored --test-threads=1
```
