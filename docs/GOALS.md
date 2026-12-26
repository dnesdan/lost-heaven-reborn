# Reconstruction goals

This document distinguishes **achieved standalone playable engine milestones**
from **ongoing long-term 100% native `Game.exe` / `LS3DF.dll` script and
runtime parity goals**. Both tracks share the same unified runtime spine over
the user's legally obtained original PC Mafia assets.

## Playable standalone Rust engine milestones (Achieved — Milestones 36–43)

- **One shared interactive runtime across all 79/79 retail PC scenes:** runs
  the Czech Main Menu (`00menu`), Scene Selector (79 scenes + `"championship"`),
  Options (`Nastavení`), Pause Menu, scrolling Credits (`tables/credits.def`,
  234 entries), Profile selector (`GM_ProfileSelect`), primary
  `GStream`-encrypted binary mid-mission actor-state saves
  (`savegame/mafiaNNN.NNN` + `savegame/mafiaNNN.sav` profiles), and all
  **79/79 retail PC Mafia scenes** (100% of `a1.dta` + `a8.dta`, including
  verified interior spawns `02NORMANCELA`, `MISE20-GALERY`, and `freeridenoc`)
  on Vulkan / Direct3D 12 (`WGPU_BACKEND=dx12`) / Metal with `zero_leaks=true`
  on teardown.
- **Playable 20-chapter campaign, Freeride, All 19/19 Freeride Extreme
  Challenges, 3-Race Racing Championship & Carcyclopedia:** end-to-end playable
  `MISE01` through `MISE20-GALERY` -> `fmv konec` with seamless `Enter`
  next-chapter transitions, all 5 Freeride presets (`freeride`, `freeridenoc`,
  `freeitaly`, `freekrajina`, `freekrajinanoc`) with taxi economy and 3-tier
  police pursuits, all **19/19** authentic retail Czech Freeride Extreme
  challenges (`EXTREME`) unlocking all 19 bonus prototypes (`Crazy Horse`,
  `Black Dragon 4WD`, `Manta Prototype`, `Flower Power`, `HotRod`, …,
  `Mutagen FWD`), the playable 3-race **Lost Heaven Grand Prix Racing
  Championship** (`racing_championship.rs`, selectable via Main Menu *Závodní
  šampionát* / `G` or Scene Selector `"championship"` — 3 rounds incl. reverse
  circuit & 5-lap finale, 3 difficulties, 4 car classes, authentic `10/8/7/5`
  standings, lap records & podium), and interactive 3D Carcyclopedia (`autosalon`
  on the `"NGon02"` turntable for 82–83 retail vehicles).
- **3D GPU World FX & Dynamic Lights (M36):** Z-buffered 3D GPU World FX
  (`WorldFxBatch` / `scene.wgsl`: fireballs, flickering Molotov flames, smoke,
  3D muzzle stars, 3D tracers, tumbling casings/hulls/bottles/grenades) and
  Dynamic Point & Spot Lights (`MAX_DYNAMIC_LIGHTS = 8`: vehicle headlights,
  muzzle flashes, Molotov pools, explosion flashes).
- **3D Skinned Hostiles & Full Gameplay Mechanics (M37):** real 3D skinned
  hostile `C_entity` NPCs with 2-channel skeletal animation (idle/aim/fire/hit/
  death collapse) and dropped weapon pickups, Crouch (`Ctrl`, Mafia 1
  `0x2000`/`0x4000`/`0x8000` crouch banks + tightened crosshair), Jump
  (`Space`, `0x005f`), interactive `C_door` doors (`E`), `C_railway` tram
  boarding/riding (`E`), authentic `INDF_THIEF` car lockpicking (`2.2s`,
  `0x00f5`), live ambient actor ticks (`C_seagull`, `C_airplane`, `C_bottle`,
  `C_dyn_object`), 6 equipped 3D `.4ds` weapons + `C_grenade`/`NewExplosion`
  throwables, `C_human::Hit` hit-zones, and `G` Medkits.
- **Full Czech Audio, Soundtrack & HUD Presentation (M38):** live Czech chapter
  voice-over dubbing across all 20 chapters from `A0.dta` (pure-Rust PCM WAV
  decoder + `0.45x` music ducking), full 37-track `AB.dta` `.ogg` soundtrack
  routing, authentic seamless `A0.dta` vehicle sound loops (`fordt_0.wav` /
  `pneu.wav` / `horn1.wav` / `gear1.wav`) with 4-gear RPM pitch modulation,
  3D spatial audio, authentic Mafia 1 HUD/radar/speedometer/Czech bitmap fonts,
  and `PlayLogo` `.avi`/`.bik` video playback.
- **Live Native `scene2.bin` Script VM Execution & Native `.rep` Cutscenes
  (M39–M41):** `C_game::Init` (31/31 steps) plus **+40 newly executed native
  Script VM opcodes** (31 Base/Entity in M39–M40 — including `HUMAN_TALK` wired
  directly to live Czech dubbing, `DOOR_LOCK`/`DOOR_ENABLEUS`, `ENDOFMISSION`,
  `CHANGE_MISSION`, `SETCOMPASS`, `SETCITYTRAFFICVISIBLE`, `FRM_LINKTO`,
  `MODEL_STOPANIM`, `ENEMY_*`, `HUMAN_CANDIE`, `HUMAN_FORCE_SETTOCAR`,
  `EMITPARTICLE` — plus **+9 `REC*` / `DIALOG_*` opcodes** in M41: `RECCLEAR`,
  `RECADDACTOR`, `RECLOAD`, `RECLOADFULL`, `RECWAITFOREND`, `RECUNLOAD`,
  `DIALOG_BEGIN`, `DIALOG_END`, `DIALOG_CAMSWITCH` with over-the-shoulder dialog
  camera framing), slashing live frontiers (`MISE01` 0 frontiers, `freeride` 0
  frontiers, `mise14-parnik` 64 -> <12, `MISE20-GALERY` 42 -> <6), paired with
  live `session_cutscene_host.rs` + `CutsceneRecorder` `.rep` playback from
  `A7.dta` (`records/*.rep`: Hermite camera splines, actor frame transforms,
  `.5ds` animations, `dabing` Czech voice-overs, Czech subtitles, full-screen
  fade overlays, and `Esc` skip with `zero_leaks=true`).
- **3D Projected Shadows, Car Deformation, Punctured Tires, Glass Shattering,
  Facial Lip-Sync & Mirror/Fresnel Reflections (M42):** Z-buffered 3D projected
  ground contact shadows (`WorldFxKind::Shadow`) under player car, traffic cars,
  trams, Tommy, pedestrians, and 3D hostile NPCs; real 3D vehicle body vertex
  deformation on crashes (`LoadedVisualResources` -> `SceneGpuSync` live GPU
  vertex updates, restored verbatim on retry/teardown), punctured tires (droop,
  camber wobble, steering pull, 55% speed cap, rim-grinding sparks), and 3D
  glass shattering (hiding intact car/scene windows + tumbling 3D
  `WorldFxKind::GlassShard` shards + `A0.dta` glass-shatter WAV SFX); live
  `DabingOwner` (`tables/dat/*.dat`) facial morph / jaw lip-sync synchronized
  with Czech voice-overs (`ModelArena::set_morph_weight`); and `MIRR` mirror
  meshes + chrome/env Fresnel reflections (`set_mesh_reflection` in
  `lhr-render`).
- **Full 3-Tier Police, All 19 Extreme Challenges, Racing Championship &
  Primary Binary Mid-Mission Saves (M43):** full 3-tier `C_shvestky` police
  system (`police_pursuit.rs`: Tier 1 *Pokuta* `$20`/6 s, Tier 2 *Zatčení*
  siren pursuit + `"ZATČENÍ..."` -> `"ZATČEN"` bust screen with `R` retry,
  Tier 3 *Střelba & Zátarasy* armed `Policeman` shooters + 3D police cruiser
  roadblocks on the road network with zero-leak teardown); all **19/19**
  authentic retail Czech Freeride Extreme challenges & bonus prototype unlocks;
  playable 3-race **Lost Heaven Grand Prix Racing Championship**
  (`racing_championship.rs`); and primary encrypted binary mid-mission
  actor-state saves (`binary_savegame.rs` -> `savegame/mafiaNNN.NNN` using
  `GStream` + `SaveGameFileHead` `"GvaS"` + `SaveGameInfo` + `SaveGameGameHead`
  + `SaveGameActorHead` records for player, 6 weapon slots, car, enemies,
  Extreme, police, and championship, loaded directly on *Nahrát hru* without
  needing `.lhrsave`).

## Long-term 100% native `Game.exe` script/runtime parity goals (Ongoing)

While the standalone Rust engine is playable end-to-end today, strict 100%
native behavioral equivalence with retail `Game.exe` / `LS3DF.dll` remains an
active engineering goal:

1. **100% native-script-only `scene2.bin` campaign execution without Rust
   helpers:** retire the Rust host gameplay helpers (`campaign_missions.rs`,
   `session_game_tick.rs` campaign/Extreme/Championship/Carcyclopedia loops) as
   every remaining `scene2.bin` chapter opcode executes purely natively (on top
   of the +40 live VM opcodes and live `A7.dta` `.rep` cutscene playback already
   running).
2. **Complete native `FreerideSetup` / `GM_FreeRide` & `ActorsGameInit` startup
   without diagnostic adapters:** close the remaining strict-probe native
   boundaries (native `GM_FreeRide` menu/profile ownership, `flags & 0x100`
   roof-off, and unowned strict-probe actor classes in `--freeride-start-probe`
   without diagnostic selection adapters).
3. **Hardware planar mirror render-to-texture & dynamic shadow maps:** advance
   beyond the current 3D projected contact shadows (`WorldFxKind::Shadow`),
   `MIRR`/chrome Fresnel reflections, and `DabingOwner` facial lip-sync to
   hardware planar mirror render-to-texture passes, dynamic D3D8 shadow maps,
   and full D3D8 lightmap/blending parity.
4. **Retail `Game.exe` binary savegame cross-compatibility:** extend the
   primary `GStream`-encrypted binary mid-mission actor-state save codec
   (`binary_savegame.rs`, `savegame/mafiaNNN.NNN`) to load and restore
   arbitrary retail `Game.exe` mid-mission VM/script snapshots verbatim.
5. **Remaining un-decompiled `Game.exe` coverage & cross-platform verification:**
   continue closing remaining `Game.exe` functions beyond the 100.0% `mafia-re`
   (`2a0d9f5`) parity baseline and verify interactive input and hardware audio
   on macOS and Linux alongside Windows (Vulkan by default; Direct3D 12 via
   `WGPU_BACKEND=dx12`).

## Campaign & parity gates

| Gate | Standalone Rust engine (Today) | Strict 100% native `Game.exe` parity (Ongoing) |
| --- | --- | --- |
| Original startup | **Achieved** — Czech Main Menu launches `MISE01`, all 79/79 retail scenes, Freeride, Extreme, Racing Championship, Tutorial, and Carcyclopedia with `C_game::Init` (31/31 steps) and `zero_leaks=true`. | **Open** — strict `--freeride-start-probe` still needs native `GM_FreeRide` ownership and roof-off without diagnostic adapters. |
| Playable control | **Achieved** — on-foot movement, Crouch, Jump, Mouse-Look, 6 3D weapons + throwables, 4-wheel `C_Vehicle` driving/3D crash deformation/punctured tires/glass shattering/fuel/`F5`, 3-tier police, doors, trams, and lockpicking. | **Open** — joystick/force-feedback hardware bindings and exact native camera collision spring curve. |
| Mission progression | **Achieved** — playable 20-chapter campaign (`MISE01` -> `MISE20-GALERY` -> `fmv konec`), 5 Freeride presets, all 19/19 Freeride Extreme challenges, and 3-race Racing Championship; `MISE01` & `freeride` at 0 VM frontiers; live `.rep` cutscenes (`A7.dta`) & +40 VM opcodes. | **Open** — retire Rust host campaign helpers once all chapter `scene2.bin` opcodes execute 100% native-script-only. |
| Presentation needed for play | **Achieved** — Z-buffered 3D GPU World FX, 3D projected shadows, 3D car deformation & glass shattering, `DabingOwner` facial lip-sync, `MIRR`/chrome Fresnel reflections, 8 Dynamic Point/Spot Lights, 2-channel skeletal blending, authentic HUD/radar/Czech fonts, 20-chapter Czech dubbing, 37-track `.ogg` soundtrack, seamless vehicle loops, live `.rep` cutscenes, and `PlayLogo` video. | **Open** — hardware planar mirror render-to-texture, dynamic D3D8 shadow maps, and DirectSound EAX curves. |
| Repeatability | **Achieved** — Pause Menu restart, scene switching, chapter transitions, primary encrypted binary mid-mission actor-state saves (`savegame/mafiaNNN.NNN`), and scripted Vulkan / Direct3D 12 (`WGPU_BACKEND=dx12`) captures (`--gameplay-script`) verify `zero_leaks=true` across all 61 mission counters. | **Open** — binary cross-compatibility with arbitrary retail `Game.exe` mid-mission VM/script snapshots and macOS/Linux interactive audio verification. |
| Standalone execution | **Achieved** — runs solely from legally obtained retail PC assets; `Game.exe` and reverse-engineering tools are never runtime inputs. | **Achieved** — maintained as a strict invariant across all milestones. |

PC REA instruction receipts, PS2 linker symbols, and `mafia-re` (`2a0d9f5`)
supply bounded behavioral evidence without bundling original code or assets.
[coverage](../COVERAGE.md) · [progress](PROGRESS.md).
