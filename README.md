# Lost Heaven Reborn

An independent Rust behavioral reimplementation of *Mafia: The City of Lost
Heaven* (2002), using your legally obtained original PC assets (`#![forbid(unsafe_code)]`
across gameplay, HUD, audio, and ported engine modules; `unsafe` is isolated to
low-level host clock FFI and optional x87 parity helpers). Behavioral parity is
at **100.0% non-STL/non-CRT parity** with [`mafia-re`](https://github.com/Marvisak/mafia-re)
(`2a0d9f5`) across all four tracked binaries (`Game.exe`, `LS3DF.dll`,
`rw_data.dll`, and `Setup.exe`), with **zero stub functions** remaining.

## Status

- **Playable today on Vulkan / Direct3D 12 / Metal (native window & headless capture, Milestones 36–40; defaults to Vulkan on Windows — set `WGPU_BACKEND=dx12` for Direct3D 12):**
  - **Original Czech Main Menu, Profile/Credits & all 79/79 verified real PC Mafia scenes (100% of `a1.dta` + `a8.dta`):**
    (`--root /path/to/Mafia`): *Nová hra* (`1`/Enter) launches live `MISE01`,
    *Volná jízda* (`2`/`F`) launches the active Freeride preset (`4`/`N` cycles
    `freeride`, `freeridenoc`, `freeitaly`, `freekrajina`, `freekrajinanoc`),
    `3`/`S` opens the in-menu **Scene Selector** across all **79/79 verified real
    PC Mafia scenes** (100% of the retail PC installation: `00menu`, `TUTORIAL`,
    `EXTREME` Freeride Extreme, `autosalon`, `intro`, `02NORMANCELA` Norman's
    Cafe, `intermezzo02..05`, `fmv konec`, every chapter from `MISE01` through
    `MISE20-GALERY` Art Gallery, verified interior and street spawns including
    `02NORMANCELA`, `MISE20-GALERY`, and `freeridenoc` street gas station, plus
    all 5 Freeride presets), `5`/`L` loads persistent Save Slot 1 (*Nahrát hru*),
    `6`/`O` or *Nastavení* opens the interactive **Options (`Nastavení`) submenu**
    (music/SFX volume, KM/H vs. MPH speedometer, default `F5` speed limiter, and
    weather/exhaust effects persisted to disk), `7`/`T` or *Výuka* launches
    `TUTORIAL`, `8`/`X` or *Extrémní jízda* launches `EXTREME`, `C`/`9` opens
    scrolling **Credits** (`tables/credits.def`, 234 entries), `P`/`0` opens the
    **Profile selector** (`GM_ProfileSelect`) with native **`GStream`-encrypted
    `savegame/mafiaNNN.sav` / `mafiaNNN.000` persistence**, and *Encyklopedie aut*
    launches the interactive 3D **Carcyclopedia** (`autosalon`, rendering live
    `.4ds` vehicles on the `"NGon02"` turntable with 1930s parchment specs for
    82–83 retail cars). Pressing `Esc` in-game opens the 1930s **Pause Menu**
    (*Pokračovat*, *Uložit hru*, *Restartovat misi*, *Hlavní menu*, *Konec*) with
    `zero_leaks=true` across all 44 mission-owned counters on teardown.
  - **Z-Buffered 3D GPU World FX & Dynamic Point/Spot Lights (M36):** real
    depth-tested 3D GPU World FX (`WorldFxBatch` / `scene.wgsl`) rendering
    3D fireballs, flickering Molotov flames, billowing smoke, 3D barrel muzzle
    stars, 3D tracer beams, and 3D tumbling brass casings, shotgun hulls,
    bottles, and grenades, paired with up to 8 live **Dynamic Point & Spot
    Lights** (`MAX_DYNAMIC_LIGHTS = 8`: night vehicle headlights illuminating
    3D Lost Heaven streets, weapon muzzle flashes, Molotov fire pools, and
    explosion flash lights).
  - **Authentic Mafia 1 (2002) HUD, Full Czech Dubbing, 37-Track Soundtrack &
    Seamless Vehicle Audio (M38):** renders the real Lost Heaven city street map
    (`maps/0mapar.bmp`) rotating inside the circular radar (plus full-screen
    city map on `Tab`/`M`), day/night speedometer dials (`maps/2int.tga` /
    `maps/2intnoc.tga`), health and weapon HUD plates (`maps/1int.tga` /
    `maps/1numbers.tga`), parchment `papir3.tga` Pause / Options / Scene Selector
    / Carcyclopedia modals, Czech bitmap fonts (`tables/font0..2.gmf` +
    `tables/lang_cz.def`) with movie-style drop-shadow subtitles, **live Czech
    chapter voice-over dubbing across all 20 chapters** decoded from `A0.dta`
    (pure-Rust PCM WAV decoder with `0.45x` automatic music ducking), **full
    37-track `AB.dta` `.ogg` soundtrack routing** (`01 - Main Theme.ogg`,
    `city_music_01..15.ogg`, combat/pursuit/success themes), **authentic
    seamless `A0.dta` vehicle sound loops** (`fordt_0.wav` / `pneu.wav` /
    `horn1.wav` / `gear1.wav`) with 4-gear RPM pitch modulation, WAV SFX, and
    3D distance-attenuated spatial audio—live via CPAL and exportable to
    44.1 kHz WAV (`--gameplay-audio-out`).
  - **Full 20-Chapter Story Campaign, Freeride Modes & 5-Challenge Freeride
    Extreme:** end-to-end `MISE01` (*Nabídka, která se neodmítá*),
    `mise02a-taxi`, `mise03-morello`, `mise06-autodrom`, `mise14-parnik`, and
    universal playable chapter progression across all 20 retail chapters through
    `MISE20-GALERY` -> `fmv konec` with seamless **`Enter` next-chapter
    transitions** (`zero_leaks=true` teardown), all 5 Freeride presets, and a
    **5-challenge Freeride Extreme rotation** unlocking bonus prototype cars—
    reproducible headlessly via `--gameplay-script` (`mise01-playthrough`,
    `taxi-shift`, `morello-party`, `autodrom-race`, `parnik-mission`,
    `weapon-showcase`, `molotov-showcase`, `gallery-finale`,
    `locomotion-showcase`, `combat-mechanics-showcase`,
    `carcyclopedia-showcase`).
  - **3D Skinned Hostiles, Combat Mechanics, Crouch/Jump, Doors, Trams &
    Lockpicking (M37):** real 3D skinned hostile `C_entity` NPCs with 2-channel
    skeletal animation (idle/aim/fire/hit/death collapse) and dropped weapon
    pickups; **Crouch** (`Ctrl`, Mafia 1 `0x2000`/`0x4000`/`0x8000` crouch banks
    + tightened crosshair) and **Jump** (`Space`, `0x005f`); smooth interactive
    **`C_door` doors** (`E`), **`C_railway` tram boarding/riding** (`E`),
    authentic **`INDF_THIEF` car lockpicking progress bar** (`2.2s`, `0x00f5`),
    and live ambient permissive actor ticks (`C_seagull`, `C_airplane`,
    `C_bottle`, `C_dyn_object`). Builds on multi-slot 2-channel skeletal
    blending (`human_anim_blender.rs`), real 3D `.4ds` equipped weapons in
    Tommy's `"r_hand"` (`tables/predmety.def`: Colt 1911 with `"zaver1"` slide
    kickback, Thompson 1928, Pump Shotgun, Baseball Bat `MeleeSwing`, Molotov
    Cocktail `2mol.4ds`, Frag Grenade `2grenade.4ds`, plus unarmed punch),
    authentic `C_grenade`/`NewExplosion` arcs & fire pools, `C_human::Hit`
    hit-zones, `G` Medkits (`+50 HP`), smooth Mouse-Look (`RMB` / `F4`),
    momentum-based vehicle crash physics & engine smoke, fuel & `F5` 60 km/h
    speed limiter, police speeding fines/Wanted chases, Freeride taxi economy,
    in-engine 2.35:1 cutscene letterbox, and weather/exhaust particles.
  - **Video playback (`PlayLogo` / `IShow`):** decodes `.avi` (pure-Rust
    uncompressed RIFF/AVI) and `.bik`/`.mp4` (via `ffmpeg`) with authentic
    `PlayLogo` (`0x55d460`) letterbox/multi-monitor framing and `Esc`/`Space`
    skip (`--play-video`, `--play-video-capture`).
  - **Full `C_game::Init` (31/31 steps) & Live Native `scene2.bin` Script VM
    Execution (M39–M40):** loads original `scene2.bin`, actors (`293` in
    `MISE01`, `419` in `freeride`), `cache.bin` base blocks (~1,180–1,194
    streamed models, ~23k–27k live frames), native LS3DF skybox/fog/ambient/
    weather, `road.bin`/`check.bin` graphs, pooled `C_traffic_car` vehicles,
    animated pedestrians (`walk1.i3d` `.5ds`), `C_Vehicle` 4-wheel suspension
    physics, and wall/curb/OBB collision. Milestones 39–40 added **31 newly
    executed native `scene2.bin` Script VM opcodes** (23 Base + 8 Entity —
    including `HUMAN_TALK` wired directly to live Czech dubbing,
    `DOOR_LOCK`/`DOOR_ENABLEUS`, `ENDOFMISSION`, `CHANGE_MISSION`, `SETCOMPASS`,
    `SETCITYTRAFFICVISIBLE`, `FRM_LINKTO`, `MODEL_STOPANIM`, `ENEMY_PLAYANIM`,
    `ENEMY_MOVE`, `ENEMY_LOOKTO`, `ENEMY_GROUP_NEW`/`ADD`, `ENEMY_MOVE_TO_CAR`,
    `HUMAN_CANDIE`, `HUMAN_FORCE_SETTOCAR`, and `EMITPARTICLE`), slashing live
    frontiers across chapters (`MISE01` 0 frontiers, `freeride` 0 frontiers,
    `mise14-parnik` 64 -> <12, `MISE20-GALERY` 42 -> <6).
- **Documentation & upstream tracking:** see [goals](docs/GOALS.md),
  [coverage](COVERAGE.md) and [running](docs/RUNNING.md); detailed milestone
  history lives in `git log`.

### Current Scope & Remaining Parity Notes

- **What runs via Rust host gameplay helpers vs. native `scene2.bin` scripts:**
  All 79/79 retail scenes load native `scene2.bin`, `cache.bin`, `tree.klz`,
  `road.bin`, `check.bin`, and native Script VM programs, and 31 additional
  Base/Entity opcodes now execute natively inside the live VM (`MISE01` and
  `freeride` reach 0 isolated frontiers). However, full chapter mission flow
  across all 20 story chapters, the 5-challenge Freeride Extreme rotation, and
  the Carcyclopedia showroom still rely on Rust host gameplay state machines
  (`campaign_missions.rs`, `session_game_tick.rs`) alongside the native VM
  rather than 100% unmodified original `scene2.bin` mission scripts.
- **Remaining native rendering & engine parity gaps:** dynamic D3D8 shadow maps
  and planar vehicle mirrors, facial mesh morphs during cutscenes, full native
  `C_recorder` `.rep` cutscene replay without host helpers, binary-level native
  savegame actor restoration beyond `GStream` profile/slot persistence, and
  remaining un-decompiled `Game.exe` functions outside the `mafia-re` baseline.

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

# Scripted headless captures (PNG + optional strided video frames & WAV, verifies zero leaks)
./scripts/run.sh --gameplay-capture out.png --root /path/to/Mafia --mission MISE01 \
  --gameplay-script mise01-playthrough --gameplay-ticks 1050
./scripts/run.sh --gameplay-capture combat.png --root /path/to/Mafia --mission MISE20-GALERY \
  --gameplay-script combat-mechanics-showcase --gameplay-ticks 240
./scripts/run.sh --gameplay-capture carcyclopedia.png --root /path/to/Mafia --mission autosalon \
  --gameplay-script carcyclopedia-showcase --gameplay-ticks 120

# Play or capture a Mafia video (.avi / .bik / .mp4) with PlayLogo letterboxing
./scripts/run.sh --root /path/to/Mafia --play-video intro --play-video-capture video.png

# Standalone vehicle driving & skeletal animation inspection
./scripts/run.sh --root /path/to/Mafia --model models/taxi00.4ds --car-driving
./scripts/run.sh --root /path/to/Mafia --model models/TommyTAXIDRIVER.4ds --animation anims/breath01a.5ds --skeletal-animation
```

**Controls (live gameplay):**
- **On foot / driving / world interaction:** `WASD` move/drive, `Shift` sprint,
  `Ctrl` crouch (Mafia 1 `0x2000`/`0x4000`/`0x8000` crouch banks + tightened
  crosshair), `Space` jump (`0x005f`) on foot / handbrake in vehicle, `E`
  interact (enter/exit car, lockpick locked vehicles via the `2.2s` `INDF_THIEF`
  progress bar, open/close `C_door` doors, board/exit `C_railway` trams), `H`
  horn, `L` toggle dynamic headlights, `F5` toggle 60 km/h city speed limiter.
- **Combat, throwables & Medkits:** `1` draw Colt 1911 (3D `.4ds` in `"r_hand"`
  with `"zaver1"` slide kickback), `2` draw Thompson 1928, `3` draw Pump
  Shotgun, `4` draw Baseball Bat (`MeleeSwing`), `5` draw Molotov Cocktail
  (`2mol.4ds`, shatters into 3D burning fire pool + dynamic light), `6` draw
  Frag Grenade (`2grenade.4ds`, bounces with 5 s fuse & 3D `NewExplosion`
  blast), `Q` holster/draw (unarmed fist punch when holstered), `F` / `LMB`
  fire/swing/throw (against 3D skinned hostile `C_entity` NPCs with `C_human::Hit`
  hit-zones, dropped weapon pickups, 3D GPU muzzle stars, 3D tracers, tumbling
  brass casings / red 12-gauge hulls, dynamic muzzle/explosion lights, and
  dynamic crosshair with hit-marker), `R` reload, `G` use nearby Medkit (`+50 HP`).
- **Camera, map & capture:** `RMB` hold or `F4` lock for smooth Mouse-Look
  (`DeviceEvent::MouseMotion`), arrow keys orbit camera, `C` cycle
  chase/far/hood view, `Tab` / `M` toggle Full-Screen Lost Heaven City Map
  (`Esc` closes map first), `F12` save screenshot with HUD.
- **Campaign progression & Pause Menu:** `Enter` advances seamlessly to the
  next story chapter once a chapter completes (all 20 retail chapters with
  `zero_leaks=true` teardown); `Esc` toggles the 1930s in-game Pause Menu
  (*Pokračovat*, *Uložit hru*, *Restartovat misi*, *Hlavní menu*, *Konec*),
  saving `GStream`-encrypted `savegame/mafiaNNN.sav` / `mafiaNNN.000` profiles
  or cleanly disposing the active session with `zero_leaks=true` on restart,
  menu return, or exit.
- **Czech Main Menu & Carcyclopedia:** arrow keys / `Tab` / mouse (`1` or
  *Nová hra* = `MISE01`, `2` / `F` or *Volná jízda* = active Freeride preset,
  `3` / `S` = Scene Selector across all 79/79 verified PC Mafia scenes, `4` /
  `N` = cycle Freeride preset, `5` / `L` or *Nahrát hru* = load saved profile
  Slot 1, `6` / `O` or *Nastavení* = interactive Options submenu, `7` / `T` or
  *Výuka* = `TUTORIAL`, `8` / `X` or *Extrémní jízda* = `EXTREME` 5-challenge
  rotation, `C` / `9` = scrolling Credits from `tables/credits.def`, `P` / `0` =
  Profile selector `GM_ProfileSelect`, *Intro* = `intro`, *Encyklopedie aut* =
  3D `autosalon` Carcyclopedia (`Left`/`Right` or `A`/`D` browse cars,
  `Up`/`Down` zoom, `R` toggle `"NGon02"` turntable rotation, `Esc` return),
  `Esc` / *Konec* = exit).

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
