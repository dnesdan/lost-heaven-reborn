# Reconstruction goals

This document distinguishes **achieved standalone playable engine milestones**
from **ongoing long-term 100% native `Game.exe` / `LS3DF.dll` script and
runtime parity goals**. Both tracks share the same unified runtime spine over
the user's legally obtained original PC Mafia assets.

## Playable standalone Rust engine milestones (Achieved — Milestones 36–40)

- **One shared interactive runtime across all 79/79 retail PC scenes:** runs
  the Czech Main Menu (`00menu`), Scene Selector, Options (`Nastavení`), Pause
  Menu, scrolling Credits (`tables/credits.def`, 234 entries), Profile selector
  (`GM_ProfileSelect`), native `GStream`-encrypted `savegame/mafiaNNN.sav` /
  `mafiaNNN.000` persistence, and all **79/79 retail PC Mafia scenes** (100% of
  `a1.dta` + `a8.dta`, including verified interior spawns `02NORMANCELA`,
  `MISE20-GALERY`, and `freeridenoc`) on Vulkan / Direct3D 12
  (`WGPU_BACKEND=dx12`) / Metal with `zero_leaks=true` on
  teardown.
- **Playable 20-chapter campaign, Freeride, Freeride Extreme & Carcyclopedia:**
  end-to-end playable `MISE01` through `MISE20-GALERY` -> `fmv konec` with
  seamless `Enter` next-chapter transitions, all 5 Freeride presets (`freeride`,
  `freeridenoc`, `freeitaly`, `freekrajina`, `freekrajinanoc`) with taxi
  economy and police chases, 5-challenge Freeride Extreme rotation unlocking
  bonus prototypes, and interactive 3D Carcyclopedia (`autosalon` on the
  `"NGon02"` turntable for 82–83 retail vehicles).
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
- **Live Native `scene2.bin` Script VM Execution (M39–M40):** `C_game::Init`
  (31/31 steps) plus **31 newly executed native Script VM opcodes** (23 Base +
  8 Entity, including `HUMAN_TALK` wired directly to live Czech dubbing,
  `DOOR_LOCK`/`DOOR_ENABLEUS`, `ENDOFMISSION`, `CHANGE_MISSION`, `SETCOMPASS`,
  `SETCITYTRAFFICVISIBLE`, `FRM_LINKTO`, `MODEL_STOPANIM`, `ENEMY_*`,
  `HUMAN_CANDIE`, `HUMAN_FORCE_SETTOCAR`, `EMITPARTICLE`), slashing live
  frontiers (`MISE01` 0 frontiers, `freeride` 0 frontiers, `mise14-parnik`
  64 -> <12, `MISE20-GALERY` 42 -> <6).

## Long-term 100% native `Game.exe` script/runtime parity goals (Ongoing)

While the standalone Rust engine is playable end-to-end today, strict 100%
native behavioral equivalence with retail `Game.exe` / `LS3DF.dll` remains an
active engineering goal:

1. **100% native `scene2.bin` mission script & `.rep` cutscene execution:**
   retire the Rust host campaign state machines (`campaign_missions.rs`,
   Freeride Extreme & Carcyclopedia host loops) as every remaining `scene2.bin`
   opcode and `C_recorder` `.rep` difference/camera track executes natively
   without host helpers.
2. **Complete native `FreerideSetup` / `GM_FreeRide` & `ActorsGameInit` startup
   without diagnostic adapters:** close the remaining strict-probe native
   boundaries (native `GM_FreeRide` menu/profile ownership, `flags & 0x100`
   roof-off, and unowned strict-probe actor classes in `--freeride-start-probe`
   without diagnostic selection adapters).
3. **Full native visual & material parity:** implement dynamic D3D8 shadow maps,
   planar vehicle mirrors, environment-map reflections, and facial mesh morphs
   for cutscenes.
4. **Full binary-level native savegame actor restoration:** extend the current
   `GStream`-encrypted `savegame/mafiaNNN.sav` / `mafiaNNN.000` profile and slot
   persistence to restore arbitrary retail `Game.exe` mid-mission actor/script
   snapshots.
5. **Remaining un-decompiled `Game.exe` coverage & cross-platform verification:**
   continue closing remaining `Game.exe` functions beyond the 100.0% `mafia-re`
   (`2a0d9f5`) parity baseline and verify interactive input and hardware audio
   on macOS and Linux alongside Windows (Vulkan by default; Direct3D 12 via
   `WGPU_BACKEND=dx12`).

## Campaign & parity gates

| Gate | Standalone Rust engine (Today) | Strict 100% native `Game.exe` parity (Ongoing) |
| --- | --- | --- |
| Original startup | **Achieved** — Czech Main Menu launches `MISE01`, all 79/79 retail scenes, Freeride, Extreme, Tutorial, and Carcyclopedia with `C_game::Init` (31/31 steps) and `zero_leaks=true`. | **Open** — strict `--freeride-start-probe` still needs native `GM_FreeRide` ownership and roof-off without diagnostic adapters. |
| Playable control | **Achieved** — on-foot movement, Crouch, Jump, Mouse-Look, 6 3D weapons + throwables, 4-wheel `C_Vehicle` driving/damage/fuel/`F5`, doors, trams, and lockpicking. | **Open** — joystick/force-feedback hardware bindings and exact native camera collision spring curve. |
| Mission progression | **Achieved** — playable 20-chapter campaign (`MISE01` -> `MISE20-GALERY` -> `fmv konec`), 5 Freeride presets, and 5-challenge Freeride Extreme; `MISE01` & `freeride` at 0 VM frontiers. | **Open** — retire Rust host campaign helpers once all chapter `scene2.bin` opcodes and `C_recorder` `.rep` cutscenes run 100% natively. |
| Presentation needed for play | **Achieved** — Z-buffered 3D GPU World FX, 8 Dynamic Point/Spot Lights, 2-channel skeletal blending, authentic HUD/radar/Czech fonts, 20-chapter Czech dubbing, 37-track `.ogg` soundtrack, seamless vehicle loops, and `PlayLogo` video. | **Open** — dynamic D3D8 shadow maps, planar mirrors, facial mesh morphs, and DirectSound EAX curves. |
| Repeatability | **Achieved** — Pause Menu restart, scene switching, chapter transitions, and scripted Vulkan / Direct3D 12 (`WGPU_BACKEND=dx12`) captures (`--gameplay-script`) verify `zero_leaks=true` across all 44 mission counters. | **Open** — full binary-level retail `Game.exe` mid-mission savegame actor restoration and macOS/Linux interactive audio verification. |
| Standalone execution | **Achieved** — runs solely from legally obtained retail PC assets; `Game.exe` and reverse-engineering tools are never runtime inputs. | **Achieved** — maintained as a strict invariant across all milestones. |

PC REA instruction receipts, PS2 linker symbols, and `mafia-re` (`2a0d9f5`)
supply bounded behavioral evidence without bundling original code or assets.
[coverage](../COVERAGE.md) · [progress](PROGRESS.md).
