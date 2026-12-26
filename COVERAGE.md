# Reconstruction coverage

Two distinct, non-combinable measures track this project:

1. **Frozen REA instruction-verification ledger (`docs/progress.json`, October 2026):**
   **311 accepted scoped entries / 114 reviewed contracts. Strict full-system
   gate: 0/12. Whole-function coverage: N/A.** This ledger is frozen in
   `docs/progress.json` for historical traceability and is never retroactively
   rewritten; no whole-function acceptance credit is inferred from static
   pseudocode or intake alone.
2. **Live standalone Rust engine & `mafia-re` rewrite parity (Milestones 36–43):**
   **100.0% non-STL/non-CRT parity with `mafia-re` (`2a0d9f5`)** across
   `Game.exe` (3,094/4,914\*), `LS3DF.dll` (1,127/1,714), `rw_data.dll`
   (24/62 + 38 construction-covered), and `Setup.exe` (14/172) with **0 stubs**
   (see the generated dashboard in [README.md](README.md)). On retail PC Mafia
   assets, the live Vulkan / Direct3D 12 (`WGPU_BACKEND=dx12`) engine loads and runs **all 79/79 scenes (100% of
   `a1.dta` + `a8.dta`) with `zero_leaks=true`** on teardown, including the
   playable 20-chapter campaign, all 5 Freeride presets, all **19/19** authentic
   retail Czech Freeride Extreme challenges, the 3-race **Lost Heaven Grand Prix
   Racing Championship**, 3-tier `C_shvestky` police, 3D Carcyclopedia
   (`autosalon`), Czech dubbing & 37-track `.ogg` soundtrack, Z-buffered 3D GPU
   World FX, projected 3D shadows, 3D car body deformation, punctured tires, 3D
   glass shattering, `DabingOwner` facial lip-sync, `MIRR`/chrome Fresnel
   reflections, dynamic lights, 3D skinned hostiles, native `A7.dta` `.rep`
   in-engine cutscenes (`session_cutscene_host.rs`), primary `GStream`-encrypted
   binary mid-mission actor-state saves (`savegame/mafiaNNN.NNN`), and **+40
   newly executed live `scene2.bin` Script VM opcodes** (31 Base/Entity + 9
   `REC*`/`DIALOG_*`).

The [progress history](docs/PROGRESS.md) preserves the frozen October 2026
scoped-port ledger; [goals](docs/GOALS.md) distinguishes achieved standalone
playable milestones from ongoing 100% native `Game.exe` script/runtime parity.

| Subsystem | Source evidence | Live Rust implementation (Milestones 36–43) | Validation | Remaining native parity gaps |
| --- | --- | --- | --- | --- |
| Assets / world | PC REA archive/model contracts; pinned `mafia-re` (`2a0d9f5`) | Full DTA/loose `rw_data` reader (`A0`–`AB.dta` incl. `A7.dta` `records/*.rep`), `scene2.bin`, `cache.bin`, `tree.klz`, `road.bin`/`check.bin`, `tables/*.def`, and `C_game::Init` (31/31 steps) | All **79/79 retail PC scenes** load & dispose with `zero_leaks=true`; verified interior spawns (`02NORMANCELA`, `MISE20-GALERY`, `freeridenoc`) | Remaining edge-case derived actor `LoadData` branches and un-decompiled `Game.exe` loader helpers |
| Rendering / materials | PC REA scene/material contracts; `LS3DF.dll` parity | Native wgpu renderer (Vulkan, Direct3D 12 via `WGPU_BACKEND=dx12`, Metal), LS3DF skybox/fog/ambient/weather, animated materials, Z-buffered 3D GPU World FX (`WorldFxBatch`/`scene.wgsl`), Z-buffered 3D projected contact shadows (`WorldFxKind::Shadow`), 3D glass shattering (`WorldFxKind::GlassShard`), live GPU vehicle vertex deformation (`LoadedVisualResources` -> `SceneGpuSync`), `MIRR` mirror meshes + chrome/env Fresnel reflections (`set_mesh_reflection` in `lhr-render`), and Dynamic Point/Spot Lights (`MAX_DYNAMIC_LIGHTS = 8`) | Native Windows Vulkan / Direct3D 12 (`WGPU_BACKEND=dx12`) interactive & headless captures across all 79 scenes; Linux Vulkan & macOS Metal (Apple Silicon) captures | Hardware planar mirror render-to-texture, dynamic D3D8 shadow maps, and full D3D8 lightmap/blending parity |
| Animation | PC instructions; PS2 naming; `LS3DF.dll` parity | Model-owned `.5ds` controller, 2-channel skeletal blending (`human_anim_blender.rs`), full stance locomotion + crouch (`0x2000`/`0x4000`/`0x8000`) + jump (`0x005f`), 3D `"r_hand"` weapons, `.rep`-driven `.5ds` cutscene tracks, and live `DabingOwner` (`tables/dat/*.dat`) facial morph / jaw lip-sync (`ModelArena::set_morph_weight`) | Original producer/Tick instruction contracts (345 / 264 words); live GPU captures of Tommy, companions, and 3D skinned hostiles | Scale tracks, full native `C_animations_machine_de_luxe` event parity, and arbitrary morph tracks beyond voice lip-sync |
| Collision / physics | PC instruction/numeric contracts; `Game.exe` collision | `tree.klz` ray/sphere/OBB/curb collision (`TestLineV`, `DynamicCells`), `C_grenade`/`NewExplosion` ballistics, momentum-based vehicle crash/deformation physics, punctured-tire handling, and 3D window glass shattering | Numeric/instruction regressions + live Vulkan / Direct3D 12 (`WGPU_BACKEND=dx12`) driving, combat, police, and explosion showcases | Full rigid-body contact solver and complete `C_PhThing` breakable physics parity |
| Vehicles | PC REA ctor/Init/data/dtor; PS2 layout; `mafia-re` parity | `C_Vehicle` 4-wheel drivetrain/suspension, real 3D body vertex deformation on crashes (restored verbatim on retry/teardown), punctured tires (droop, camber wobble, steering pull, 55% speed cap, rim-grinding sparks), 3D car window shattering + `A0.dta` SFX, engine smoke, fuel & `F5` speed limiter, `INDF_THIEF` (`2.2s`, `0x00f5`) lockpicking, seamless `A0.dta` 4-gear RPM loops, all 19/19 Freeride Extreme prototype unlocks, 3-race Racing Championship (`racing_championship.rs`, 4 car classes), and 3D Carcyclopedia (`autosalon`, 82–83 cars) | 17,248 original tail words; live Vulkan / Direct3D 12 (`WGPU_BACKEND=dx12`) driving, `autodrom-race`, `championship-showcase`, `taxi-shift`, and `carcyclopedia-showcase` | Full native `C_car` wheel-detachment physics and roof-off (`flags & 0x100`) handling |
| Characters / combat | PC Human/Player/Entity instructions; `mafia-re` parity | 3D skinned hostile `C_entity` NPCs & Tier 3 armed `Policeman` shooters (idle/aim/fire/hit/death collapse), dropped weapon pickups, 6 equipped `.4ds` weapons + unarmed, `C_human::Hit` hit-zones, `G` Medkits, Crouch/Jump, interactive `C_door` doors, and `C_railway` trams | 3,492 original projected words; live `weapon-showcase`, `molotov-showcase`, `gallery-finale`, `combat-mechanics-showcase`, and `police-showcase` | Full native `C_entity` tactical AI state machine driven purely by unmodified `scene2.bin` scripts |
| Traffic / pedestrians | PC tables & `C_traffic_car`/`C_traffic_generator` ports | Pooled `C_traffic_car` vehicles, animated walking pedestrians (`walk1.i3d` `.5ds`), Z-buffered 3D projected shadows, 3-tier `C_shvestky` police pursuits & roadblocks, and live ambient permissive actor ticks (`C_seagull`, `C_airplane`, `C_bottle`, `C_dyn_object`) | Live Vulkan / Direct3D 12 (`WGPU_BACKEND=dx12`) city traffic, tram, pedestrian, and `police-showcase` runs in `MISE01` and all 5 Freeride presets | Full native traffic lane-change/semaphore AI and `C_bridge` steamship runtime coupling |
| AI / navigation / police | PC loader contracts; PS2 symbols; `check.bin`/`road.bin` | Live 13,857-node `check.bin` navigation & `road.bin` networks, full 3-tier `C_shvestky` police system (`police_pursuit.rs`: Tier 1 *Pokuta* `$20`/6 s, Tier 2 *Zatčení* `"ZATČENÍ..."` -> `"ZATČEN"` bust + `R` retry, Tier 3 *Střelba & Zátarasy* armed `Policeman` shooters + 3D roadblocks with zero-leak teardown), 3-race Racing Championship rivals (`racing_championship.rs`, 3 difficulties, `10/8/7/5` standings), and hostile NPC combat loops | Original `MISE01` graph intake (13,857 nodes / 67,260 links) + live Vulkan / Direct3D 12 (`WGPU_BACKEND=dx12`) `police-showcase`, `championship-showcase`, race, and combat playthroughs | Full native script-driven `C_police_manager` and squad pathfinding without Rust host helpers |
| Scripts / cutscenes | PC REA `CProgram` & `C_recorder`; 398 base + 121 entity opcodes decoded | Live owned Script VM executing **+40 newly wired native opcodes** (31 Base/Entity in M39–M40 + 9 `REC*`/`DIALOG_*` in M41: `RECCLEAR`, `RECADDACTOR`, `RECLOAD`, `RECLOADFULL`, `RECWAITFOREND`, `RECUNLOAD`, `DIALOG_BEGIN`, `DIALOG_END`, `DIALOG_CAMSWITCH` with over-the-shoulder dialog framing); live `session_cutscene_host.rs` + `CutsceneRecorder` `.rep` playback from `A7.dta` (`records/*.rep`: Hermite camera splines, actor transforms, `.5ds` animations, `dabing` voice-overs, Czech subtitles, fade overlays, `Esc` skip, `zero_leaks=true`); `PlayLogo` `.avi`/`.bik` video; 2.35:1 cinema letterbox | `MISE01` 0 frontiers, `freeride` 0 frontiers, `mise14-parnik` 64 -> <12, `MISE20-GALERY` 42 -> <6; live `.rep` cutscene & chapter tests | Full native-script-only campaign execution across all 20 chapters without Rust host helpers and remaining unexecuted `scene2.bin` opcodes |
| Cameras / input | PC key-mask/camera contracts | Smooth Mouse-Look (`RMB`/`F4`), chase/far/hood/interior/cutscene/over-the-shoulder dialog cameras, full keyboard/mouse controls (`WASD`, `Ctrl`, `Space`, `E`, `1`–`6`, `Tab`/`M`, `F5`, `G`, `R`, `Esc`) | Live Windows Vulkan / Direct3D 12 (`WGPU_BACKEND=dx12`) interactive play & deterministic `--gameplay-script` sequences | Joystick/force-feedback hardware binding and exact native camera collision spring curve |
| Audio / UI / localization | PC menu/audio contracts; `tables/lang_cz.def`, `font0..2.gmf`, `credits.def` | Czech Main Menu (incl. *Závodní šampionát* / `G`), Scene Selector (79 scenes + `"championship"`), Options, Pause Menu, `"ZATČEN"` bust screen, Championship standings & podium, scrolling `Credits` (234 entries), `GM_ProfileSelect`, authentic HUD/radar/speedometer, live Czech dubbing across all 20 chapters (`A0.dta` + `0.45x` ducking), full 37-track `AB.dta` `.ogg` soundtrack, seamless `A0.dta` vehicle loops, glass-shatter WAV SFX, and 3D spatial CPAL/WAV audio | Live Windows Vulkan / Direct3D 12 (`WGPU_BACKEND=dx12`) audio/UI runs + `--gameplay-audio-out` 44.1 kHz WAV export across chapters | Native DirectSound 3D EAX curves, full native `GM_FreeRide` UI class ownership, and macOS/Linux interactive audio verification |
| Save / load | PC `GStream` & save-order contracts | Primary encrypted binary mid-mission actor-state saves (`binary_savegame.rs` -> `savegame/mafiaNNN.NNN` using `GStream` + `SaveGameFileHead` `"GvaS"` + `SaveGameInfo` + `SaveGameGameHead` + `SaveGameActorHead` records for player, 6 weapon slots, car, enemies, Extreme, police, and championship, loaded directly on *Nahrát hru* without `.lhrsave`), plus `savegame/mafiaNNN.sav` profiles in `GM_ProfileSelect` | Round-trip encrypted binary mid-mission save/load & profile selection tests with `zero_leaks=true` reloads | Binary cross-compatibility with arbitrary retail `Game.exe` mid-mission VM/script runtime snapshots |

### Platform & Verification Notes

- **Verified platforms:** Native **Windows** (defaults to Vulkan; Direct3D 12 via `WGPU_BACKEND=dx12`) is verified for live
  interactive gameplay, audio, UI, and headless captures across all 79/79
  scenes. **Linux Vulkan** (including software Vulkan) is verified for tests
  and headless/windowed captures. **macOS Metal (Apple Silicon)** is verified
  for native builds and Metal scene/skeletal rendering (`2026-11-03`), while
  macOS interactive input and audio remain unverified.
- **Measure independence:** Static pseudocode retention, frozen REA scoped
  entries, `mafia-re` rewrite parity counts, live playable milestones, and
  strict native `Game.exe` runtime parity remain independent measures and are
  never combined into a single completion percentage.

