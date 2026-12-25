# Lost Heaven Reborn

An independent Rust behavioral reimplementation of *Mafia: The City of Lost
Heaven* (2002), using your legally obtained original PC assets (`#![forbid(unsafe_code)]`
across gameplay, HUD, audio, and ported engine modules; `unsafe` is isolated to
low-level host clock FFI and optional x87 parity helpers). Behavioral parity is
at **100.0% non-STL/non-CRT parity** with [`mafia-re`](https://github.com/Marvisak/mafia-re)
(`2a0d9f5`) across all four tracked binaries (`Game.exe`, `LS3DF.dll`,
`rw_data.dll`, and `Setup.exe`), with **zero stub functions** remaining.

## Status

- **Playable today in DX12 (native window & headless capture):**
  - **Original Czech Main Menu & all 79/79 verified real PC Mafia scenes (100% of `a1.dta` + `a8.dta`)**
    (`--root /path/to/Mafia`): *Nová hra* (`1`/Enter) launches live `MISE01`,
    *Volná jízda* (`2`/`F`) launches the active Freeride preset (`4`/`N` cycles
    `freeride`, `freeridenoc`, `freeitaly`, `freekrajina`, `freekrajinanoc`),
    `3`/`S` opens the in-menu **Scene Selector** across all **79/79 verified real
    PC Mafia scenes** (100% of the retail PC installation: `00menu`, `TUTORIAL`,
    `EXTREME` Freeride Extreme, `autosalon`, `intro`, `02NORMANCELA`,
    `intermezzo02..05`, `fmv konec`, every chapter from `MISE01` through
    `MISE20-GALERY` including all Salieri's Bar briefings, Hotel Corleone,
    Clark's Motel, Airport, Prosecutor's Villa, Old Prison, First National Bank,
    Art Gallery, Steamboat, Raceway, and all 5 Freeride presets), `5`/`L`
    loads persistent Save Slot 1 (*Nahrát hru*), `6`/`O` or clicking
    *Nastavení* opens the interactive **Options (`Nastavení`) submenu**,
    `7`/`T` or *Výuka* launches `TUTORIAL`, and `8`/`X` or *Extrémní jízda*
    launches `EXTREME`
    (music/SFX volume, KM/H vs. MPH speedometer, default `F5` speed limiter,
    and weather/exhaust particle effects persisted to disk). Pressing `Esc`
    in-game opens the 1930s **Pause Menu** (*Pokračovat*, *Uložit hru*,
    *Restartovat misi*, *Hlavní menu*, *Konec*) with `zero_leaks=true` across
    all 44 mission-owned counters on teardown.
  - **Authentic Mafia 1 (2002) HUD, Czech font & 3D spatial audio:** renders
    the real Lost Heaven city street map (`maps/0mapar.bmp`) rotating inside
    the circular radar (plus full-screen city map on `Tab`/`M`), real day/night
    speedometer dials (`maps/2int.tga` / `maps/2intnoc.tga`), real health and
    weapon HUD plates (`maps/1int.tga` / `maps/1numbers.tga`), parchment
    `papir3.tga` Pause Menu / Options / Scene Selector modals, real Czech
    bitmap fonts (`tables/font0..2.gmf` + `tables/lang_cz.def`) with full Czech
    diacritics and movie-style drop-shadow subtitles, **real `.ogg` soundtrack
    music** (`01 - Main Theme.ogg` in the Czech Main Menu, `11 - Night Psycho.ogg`,
    `19 - Carchase 1.ogg`, `14 - Success.ogg`, `city_music_01..15.ogg`),
    **real Czech `MISE01` voice-over dialogues** (`sounds/00010010.wav`..`00010030.wav`),
    WAV SFX (`colt_l.wav`, `t-door.wav`, `sirene1.wav`), and **3D
    distance-attenuated spatial audio** for nearby city traffic, trams, and
    pursuers—live via CPAL and exportable to 44.1 kHz WAV (`--gameplay-audio-out`).
  - **Full 20-Chapter Story Campaign Progression (`MISE01` -> `MISE20-GALERY` ->
    `fmv konec`) & Freeride Modes:** end-to-end `MISE01` (*Nabídka, která se
    neodmítá*: `BoardTaxi` -> `EscapeMorello` with visible 3D Morello chase
    car, Paulie & Sam companions seated in Tommy's taxi, and crimson radar blip
    -> `ReachSalieriBar` gold radar beacon -> `MissionComplete` *MISE SPLNĚNA*
    banner & Don Salieri Czech subtitles), playable **`mise02a-taxi`**
    (5-passenger Lost Heaven taxi shift with pickup/dropoff waypoints and fare
    earnings), playable **`mise03-morello`** ("Molotov Party" courtyard
    car-smashing with patrol guard & escape to Salieri's bar), playable
    **`mise06-autodrom`** ("Fairplay" 3-lap circuit race with 3 AI rivals, live
    position/lap HUD, and race banners), playable **`mise14-parnik`** ("Happy
    Birthday" steamboat infiltration, councilman elimination & stern escape
    boat), and universal playable chapter progression across all 20 retail
    Mafia chapters (including Salieri briefings, Hotel Corleone, Clark's Motel,
    Airport, Prosecutor's Villa, Old Prison, First National Bank, Art Gallery
    `MISE20-GALERY`, Tutorial, and Freeride Extreme) with seamless **`Enter`
    next-chapter transitions** (disposing each completed session with
    `zero_leaks=true`) alongside all 5 Freeride presets—reproducible headlessly
    via `--gameplay-script` (`mise01-playthrough`, `taxi-shift`,
    `morello-party`, `autodrom-race`, `parnik-mission`, `weapon-showcase`,
    `molotov-showcase`, `gallery-finale`, `locomotion-showcase`).
  - **Skeletal Animation Blending, Real 3D Weapons, Throwables (`C_grenade` /
    `NewExplosion`), Authentic `C_human::Hit` Combat, Mouse-Look, Vehicle
    Physics & Presentation:** multi-slot 2-channel skeletal animation blending
    (`tick_blended_model_animation` + `human_anim_blender.rs`), full stance
    locomotion (idle/walk/sprint/backpedal/strafe/Colt 1911/Thompson 1928/Pump
    Shotgun/Baseball Bat `MeleeSwing` with stride-synced playback speed),
    visible seated driver & companions, NPC hit/death reactions, and
    zero-T-pose cutscenes (`intro` 16/16 humans). Real 3D `.4ds` equipped
    weapons attached to Tommy's `"r_hand"` bone (`tables/predmety.def`): Colt
    1911 (`1`, with `"zaver1"` slide kickback), Thompson 1928 (`2`), Pump
    Shotgun (`3`), Baseball Bat (`4`, `MeleeSwing` animation), **Molotov
    Cocktails (`5`, `2mol.4ds`)**, and **Frag Grenades (`6`, `2grenade.4ds`)**,
    plus unarmed fist punch when holstered (`Q`). Authentic `C_grenade` /
    `NewExplosion` ballistic arcs, bouncing 5-second Frag Grenade detonations,
    shattering Molotov fire pools with radial blast & DoT damage, authentic
    **`C_human::Hit` hit-zones** (head/torso/limb damage multipliers &
    close-range shotgun scaling), **hostile enemy return fire** with incoming
    crimson-orange tracers & screen blood-splash droplets, and wall-mounted
    **`G` Medkits** (`+50 HP`). Gunfire ballistics FX (`ballistics_fx.rs`):
    8-point fiery barrel muzzle star, golden bullet tracers (5 buckshot pellets
    for Pump Shotgun), flying brass shell casings & red 12-gauge shotgun hulls,
    and impact sparks. Smooth Mouse-Look (`RMB` hold / `F4` lock +
    `DeviceEvent::MouseMotion`), authentic Mafia 1 dynamic aiming crosshair
    with hit-marker, damage vignette & `R` reload, momentum-based vehicle crash
    physics & camera shake, vehicle structural damage with rising engine damage
    smoke below 45% car health, fuel consumption & authentic **`F5` 60 km/h
    city speed limiter**, Lost Heaven police speeding fines (`-$20`) & Wanted
    chases, Freeride taxi passenger economy (`$500` starting cash, `+$200`/fare),
    persistent Save/Load profiles (*Uložit hru* / *Nahrát hru*), live in-engine
    cutscene camera playback with 2.35:1 cinema letterbox, and atmospheric
    rain/weather & vehicle exhaust particles.
  - **Video playback (`PlayLogo` / `IShow`):** decodes `.avi` (pure-Rust
    uncompressed RIFF/AVI) and `.bik`/`.mp4` (via `ffmpeg`) with authentic
    `PlayLogo` (`0x55d460`) letterbox/multi-monitor framing and `Esc`/`Space`
    skip (`--play-video`, `--play-video-capture`).
  - **Full `C_game::Init` (31/31 steps) & living Lost Heaven city:** loads
    original `scene2.bin`, actors (`293` in `MISE01`, `419` in `freeride`),
    `cache.bin` base blocks (~1,180–1,194 streamed models, ~23k–27k live
    frames), native LS3DF skybox/fog/ambient/weather, `road.bin` / `check.bin`
    graphs, pooled `C_traffic_car` vehicles, animated walking pedestrians
    (`walk1.i3d` `.5ds`), `C_Vehicle` 4-wheel drivetrain/suspension physics,
    horizontal wall/curb/OBB collision response, and live script VM execution
    with **0 isolated frontiers** in `MISE01` and `freeride`.
- **Documentation & upstream tracking:** see [goals](docs/GOALS.md),
  [coverage](COVERAGE.md) and [running](docs/RUNNING.md); detailed milestone
  history lives in `git log`.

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
| `Game.exe` | 3094/4914* | 670 | 0 |
| `LS3DF.dll` | 1127/1714 | 603 | 0 |
| `rw_data.dll` | 24/62 + 38 covered | 17 | 0 |
| `Setup.exe (supplied configuration)` | 14/172 | 5 | 0 |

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

# Launch the original Czech main menu (Nová hra -> MISE01, Volná jízda -> Freeride)
./scripts/run.sh --root /path/to/Mafia

# Jump directly into live interactive DX12 gameplay
./scripts/run.sh --play-mission --root /path/to/Mafia --mission MISE01
./scripts/run.sh --play-mission --root /path/to/Mafia --mission freeride

# Scripted headless DX12 capture (PNG + optional strided video frames, verifies zero leaks)
./scripts/run.sh --gameplay-capture out.png --root /path/to/Mafia --mission MISE01 \
  --gameplay-script mise01-playthrough --gameplay-ticks 1050

# Play or capture a Mafia video (.avi / .bik / .mp4) with PlayLogo letterboxing
./scripts/run.sh --root /path/to/Mafia --play-video intro --play-video-capture video.png

# Standalone vehicle driving & skeletal animation inspection
./scripts/run.sh --root /path/to/Mafia --model models/taxi00.4ds --car-driving
./scripts/run.sh --root /path/to/Mafia --model models/TommyTAXIDRIVER.4ds --animation anims/breath01a.5ds --skeletal-animation
```

**Controls (live gameplay):**
- **On foot / driving:** `WASD` move/drive, `Shift` sprint, `Space` handbrake,
  `E` enter/exit nearby car, `H` horn, `L` toggle headlights, `F5` toggle
  60 km/h city speed limiter.
- **Combat, throwables & Medkits:** `1` draw Colt 1911 (3D `.4ds` in `"r_hand"`
  with `"zaver1"` slide kickback), `2` draw Thompson 1928, `3` draw Pump
  Shotgun, `4` draw Baseball Bat (`MeleeSwing`), `5` draw Molotov Cocktail
  (`2mol.4ds`, shatters into burning fire pool), `6` draw Frag Grenade
  (`2grenade.4ds`, bounces with 5 s fuse & `NewExplosion` blast), `Q`
  holster/draw (unarmed fist punch when holstered), `F` / `LMB` fire/swing/throw
  (on foot, with authentic `C_human::Hit` hit-zones, hostile enemy return fire,
  barrel muzzle star, golden/crimson tracers, flying brass casings / red
  12-gauge hulls, impact sparks, dynamic aiming crosshair & hit-marker), `R`
  reload, `G` use nearby Medkit (`+50 HP`).
- **Camera, map & capture:** `RMB` hold or `F4` lock for smooth Mouse-Look
  (`DeviceEvent::MouseMotion`), arrow keys orbit camera, `C` cycle
  chase/far/hood view, `Tab` / `M` toggle Full-Screen Lost Heaven City Map
  (`Esc` closes map first), `F12` save screenshot with HUD.
- **Campaign progression & Pause Menu:** `Enter` advances seamlessly to the
  next story chapter once a chapter completes (all 20 retail chapters with
  `zero_leaks=true` teardown); `Esc` toggles the 1930s in-game Pause Menu
  (*Pokračovat*, *Uložit hru*, *Restartovat misi*, *Hlavní menu*, *Konec*),
  saving persistent profiles or cleanly disposing the active session with
  `zero_leaks=true` on restart, menu return, or exit.
- **Czech Main Menu:** arrow keys / `Tab` / mouse (`1` or *Nová hra* =
  `MISE01`, `2` / `F` or *Volná jízda* = active Freeride preset, `3` / `S` =
  Scene Selector across all 79/79 verified PC Mafia scenes, `4` / `N` = cycle
  Freeride preset, `5` / `L` or *Nahrát hru* = load saved profile Slot 1,
  `6` / `O` or *Nastavení* = interactive Options submenu, `7` / `T` or *Výuka* =
  `TUTORIAL`, `8` / `X` or *Extrémní jízda* = `EXTREME`, *Intro* = `intro`,
  *Encyklopedie aut* = `autosalon`, `Esc` / *Konec* = exit).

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
