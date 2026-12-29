# Reconstruction coverage

## Reading the numbers

The [generated dashboard](README.md#rewrite-progress) counts functions from
the public ledger and [rewrite overlay](docs/rewrite-overlay.json). Its
reference is [mafia-re](https://github.com/Marvisak/mafia-re) at `2a0d9f5`
(upstream parity re-verified with 0 new upstream commits).
Keep **source-ported function parity** distinct from **live-wired runtime
execution**: an entry documents a bounded Rust implementation and its unit or
differential evidence, not whether every caller reaches it during live play,
campaign completion, visual accuracy, or percentage of instructions executed
in a real session.

The [October 2026 ledger](docs/PROGRESS.md) remains frozen. It recorded
311 accepted scoped entries and 114 reviewed contracts. Its strict system
gate was 0/12. Whole-function coverage for that historical measure is
unknown. Keep that measure separate from the current engine.

## Campaign checks

These are opt-in checks on a local PC installation. They use the live Rust
gameplay host and inspect script, actor, vehicle and close state. A direct
scene start, a skipped recording or placement near a detector shortens some
routes. Each test states its starting conditions. See the [commands](docs/RUNNING.md#campaign-checks-with-local-game-data)
and [test sources](crates/lhr-engine/src/live_gameplay_host/campaign_tests.rs).

| Chapter | Paths exercised | Test boundary |
| --- | --- | --- |
| 1 | Escape the pursuit, deliver the passengers and enter the taxi scene. Abandon the car, read the reason and retry | Steering and pedals, both with and without skipping the three recordings. A separate Windows test checks the map, failure and retry in a real window |
| 2 | Drive all five fares and enter the alley. Escape the alley or fail under gunfire and at both wrong turns | Taxi and alley have separate tests. The alley run starts on foot |
| 3 | Learn the vehicle, obtain equipment, damage the three parked cars, return to the bar and request the next chapter | Tests place the player near some city triggers |
| 6 | Reach Fairplay, win after saving and reloading, lose, retry, return the Phaeton and continue to chapter 7. A guard or an officer can catch the player picking the lock | City and race checks are separate. City tests position the player for some interactions. A test driver sends steering and pedal input to the five-lap race |
| 8 | Carry health and inventory through the hotel and church, treat wounds, fight reinforcements, return through the city and request the next interlude. Staying behind tests the bomb failure | Interior encounters use checkpoint setups. Door motion and collision both precede entry |
| 20 | Leave the apartment, visit the gunsmith, enter the gallery, fight the guards, recover ammunition, trigger both final encounters and follow the ending through the credits | The entrance and walking route use gameplay inputs. The later test places the player at detectors and firing positions, skips intermediate recordings and plays the ending in full |

All **20/20 story chapters (63/63 story scenes + 4 retail intermezzos)** are
now graduated to native `scene2.bin` VM ownership: M59 added 23 top
cross-chapter opcodes (`31`, `104`, `116`, `123`, `128`, `131`, `148`, `170`,
`178`, `191`, `206`, `224`, `235`, `249`, `256`, `323`, `324`, `385`,
`0x100d`, `0x1025`, `0x1030`, `0x1036`, `0x1037`), real `ENEMY_GETSTATE` &
`TestLineV` `ENEMY_WATCH`, 10 un-stubbed no-ops (`WEATHER_*`,
`CAR_UNBREAKABLE`, `CAR_REPAIR`, tactical entity orders), live `AiGroups`, and
`217 CONSOLE_ADDTEXT`; M62 added the final 39 setpiece/chapter/mode opcodes
(airplanes, wagons/railways, crates/trucks, steamboat/bridge, actor dup/del,
remote cross-script registers, NPC kill events, `CTRL_READ*`,
`TAXIDRIVER_ENABLE`, `PUMPER_CANWORK`, `CAR_INWATER`, `FRAMEISTELEPHONE`).
Installed-data campaign tests above currently verify Chapters 1, 2, 3, 6, 8,
and 20 end-to-end, while synthetic VM/setpiece test suites (`m59_tests.rs`,
`m62_tests.rs`) cover the newly graduated opcodes and chapters. A continuous
retail route outside those tested chapters can still encounter edge cases, and
the original executable has not been run as a side-by-side oracle for these
routes.

In the first mission the opening recording runs the light program. The
last recording changes visibility on the live traffic owners. The tested
installation has no matching scene or difference program for four names
in the intro (`KourCig1`, `KourCig1jiskry`, `KourVydech` and `StrelbaOn`).
Playback reports these missing callbacks and continues.

The ending check follows the recording clock, camera, program events,
captions, credits and mixed audio until the mission terminates. The tested
installation lacks `sounds/33000005.wav`. The test distinguishes a missing
file from a silent mix. It does not check physical speaker output.

## Remaining boundaries

| Area | Available in the Rust host | Further evidence or work needed |
| --- | --- | --- |
| Assets and animation | Archive and loose-file loading with cached `Arc<Installation>`, scene models, skeletal clips with repeated-time 5DS sampling, rifle stance (`0x0800`), 12 directional death animations, `.rep` Cutscenes 2.0 (car lerp/SLERP + `CAR_REC_TYPE_PART`, camera `SetFrameSector`, `S_cutscene_sound` 3D WAVs, textured overlays, `S_cutscene_morph` facial morphs, gaze targets, deterministic `BTreeMap`), and deterministic binary parser fuzzing (`crates/lhr-assets/tests/parser_fuzz.rs`) | More derived actor formats, full scale track parity, and exact animation event timing |
| Movement and combat | Static and dynamic collision (`VECT_SET`/`COLL_TESTLINE`), door/office waypoint pathing, live actor targets with true 3D ray-capsule vertical aiming on `CombatTarget`s, weapon-ID-dispatched cooldown/recoil/damage/ballistic spread & shotgun pellets across the 15-weapon `predmety.def` arsenal + Mosin-Nagant scope (`Z`), tactical cover/reload/LOS hostile AI, live `AiGroups` & deterministic `BTreeMap` in `ai_entity_core.rs`, melee blocking (`B`/RMB) & heavy charge + LOS-checked melee, `MAT_WATER_DEATH` drowning & `Do_Jump` ledge vaulting, pedestrian panic/fleeing, synchronous `CAR_EXPLOSION` with occupant death, and all 20/20 story chapters (63 scenes + 4 intermezzos) on native `scene2.bin` VM | Installed-data playthrough verification of Chapters 4–5/7/9–19, rigid-body contact parity, and item physics |
| Vehicles and police | 6-DOF vehicle physics (`step_vehicle_drive_6dof`: slope gravity, airborne freefall + hard landing, 2D lateral drift/surface grip, rollover + `R` recovery), `car_fuel <= 0` engine stall, dynamic tram & raised drawbridge OBB collisions + mass-weighted PIT/T-bone impulses, animated car boarding/exiting + door obstruction fallback + carjacking, player police siren (`K`), turn signals (`,`/`.`), extended `C_DropOut` parts, optional manual transmission (`X`/`V`), drawbridge traffic yielding, Autodrom circuit racing with 3D rivals, witness-gated 3-tier police (tickets, hit-and-run, pursuits, `C_irenka` roadblock spike strips), damage/destruction persistence, Gas Station refueling + `C_pumper`, proximity-checked drivable `ActorVtable::Car` garage spawning (`F6`), Gunshop (`F7`), Lucas Bertone Workshop, and 8-district Freeride taxi | Traffic lane changes, complete multi-unit officer coordination, and exact original tire/suspension curve comparisons |
| Graphics | wgpu scene rendering (`#![forbid(unsafe_code)]` on `lhr-assets` & `lhr-render`), animated `00menu` office camera with 60 FPS `WaitUntil` pacing, smooth GPU vertex normals (`set_mesh_normals`) + world inverse-transpose, opt-in directional + hemispheric dynamic mesh lighting (`dynamic_mesh_lighting`), no-Z-write `Blend`/`Additive`, CPU alpha-aware box-filter mipmaps making `4×`/`16×` anisotropic filtering effective, Shadow Map 2.0 (`ColorKey` `fs_shadow_cutout`, forward frustum shift, light-space texel snapping, bounding-sphere culling, lightmap shadow attenuation), opt-in half-res planar reflections with `C_tshift` water UV scrolling & zero-alloc water detection, 3D persistent world decals (skidmarks, bullet holes, ground blood) + roof-occluded rain (`is_camera_under_roof`), `TestLineV` LOS-occluded `I3D_lensflare`, `I3DLIGHT_LAYEREDFOG` height fog, persistent GPU pass buffers, `O(draws)` visibility sets, hoisted `managed_colors`/`managed_uv2`, fixed retail HUD slicing (`1int.tga`/`0textura.tga`/`2int*.tga` MPH dials + analog RPM/Fuel needles + speed-limiter lamp + dedicated `2int.tga` 50×50 Compass dial) + reusable HUD dirty-skip buffer + golden-pixel HUD regression test, 18-item Czech Options (`DisplayMode`, `ResolutionPreset`, `VSync`, `sun_shadows`, `planar_reflections`, `KeyBindings`), Profile CRUD UI, and skippable in-window FMV playback (`357 PLAY_AVI_INTRO`, `--play-intro-logos`, `--play-video`) | Multi-light/cascaded dynamic shadow parity and pixel-level comparisons with the original renderer |
| Input and audio | Keyboard and mouse (`mouse_sensitivity`, `invert_mouse_y`) with remappable `KeyBindings` (13 `BindableAction`s), pure-Rust `lewton` (`=0.10.2`) Ogg Vorbis decoding for all 37 retail music tracks (zero `ffmpeg` dependency for music; `ffmpeg` optional only for compressed `.bik`/`.avi` FMVs) + non-blocking `AsyncMusicTrackLoader`, low-RAM background streaming FMV audio (~1.06 MiB peak) with audio-clock A/V sync, per-vehicle `C_Vehicle_sounds` banks + real `A0.dta` traffic/tram/police/explosion WAVs replacing sine synths, surface-material-aware footsteps (`FootstepSurface`), 4-channel 3D spatial voice-overs & 4-channel concurrent lip-sync (`ActiveSpeechPool`), `runtime_audio` Doppler, 4-point Catmull-Rom resampling, opt-in occlusion LPF/Schroeder reverb, soft limiter, and 14-track city radio (`N`/`B`) | Hardware controllers and platform-specific interactive audio verification (macOS/Linux) |
| Saves | 7-item Czech Pause menu & Main Menu multi-slot + autosave metadata browser (slot 0 autosave + manual slots 1–5, delete, automatic cross-mission scene reload), encrypted binary saves (`GAR1`/`ARS1`/`AMO1`/`VMS1`/`VMS2`/`WRL1`, capturing full VM `gosub_stack` + name-keyed actor/frame regs and doors/entities/detectors/broken glass/objectives/timer/unbreakable cars to unlock mid-mission VM save/load on native chapters), disk `AUTOSAVEGAME`/`AUTOSAVEGAMEFULL` -> `mafiaNNN.000`, `LHR_SAVE_V2`, cross-platform save directories (Windows `%LOCALAPPDATA%`, macOS `$HOME/Library/Application Support`, Linux `$XDG_DATA_HOME`/`$HOME/.local/share`), Profile create/rename/delete UI, and 18-item `LHR_OPTIONS_V2` | Arbitrary original `Game.exe` mid-mission VM snapshots and complete binary cross-restore equivalence |

Earlier runs recorded scene starts across 79 scenes, Linux Vulkan captures
and macOS Metal rendering. Those observations concern earlier revisions.
Automated synthetic and opt-in retail E2E smoke tests
([e2e_smoke_harness.rs](crates/lhr-engine/tests/e2e_smoke_harness.rs)),
deterministic binary parser fuzz suites
([parser_fuzz.rs](crates/lhr-assets/tests/parser_fuzz.rs),
[parser_fuzz_and_perf.rs](crates/lhr-engine/tests/parser_fuzz_and_perf.rs)), a
120-tick headless physics/AI/HUD benchmark, and a golden-pixel HUD regression
test run with zero production `.unwrap()`s in `main.rs` and
`live_gameplay_host.rs`.
On Windows, a separate DX12 window test supplies key events to the same
handler as interactive play and captures frames with F12. The test checks
the mission outcome and tracked owners after restart and shutdown. It
does not measure manual input quality, hardware audio or untracked memory.

[Acceptance criteria](docs/GOALS.md) · [Runtime boundaries](docs/architecture/rust-compatibility-boundaries.md)
