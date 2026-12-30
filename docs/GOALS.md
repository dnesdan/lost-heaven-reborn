# Reconstruction goals

The engine should let a player start from the main menu, play the original
missions and return to the menu using their own PC installation. The same
mission, actor, script, scene, audio and input owners should drive both the
interactive application and the tests.

## Acceptance criteria

| Area | What to exercise | What still needs separate evidence |
| --- | --- | --- |
| First mission | New game, escape the pursuers, deliver the passengers, enter the next scene, fail and retry | Full interactive runs across supported platforms |
| Story | Read the installed `scene2.bin` programs across all `65/65` catalogued scenes (all 20/20 chapters / 63 story scenes + `TUTORIAL` & `EXTREME`) and the retail 4-chapter intermezzo chain with 100% retail `MISE01`–`MISE20` VM opcodes (`328/328` + `199 CAR_SETPROJECTOR`) and all `27/27` `C_mission::CreateActor` classes (70/70 retail `A1.dta` scenes compile/boot/teardown verified), execute `.rep` Cutscenes 2.0 and in-window FMVs (`357 PLAY_AVI_INTRO`), carry the player and vehicles across scenes, respect locks, choices, failures, autosaves, and mid-mission VM saves | Continuous installed-data interactive playthrough verification across Chapters 4–5, 7, and 9–19 |
| Freeride | Choose a preset, drive with live `C_Vehicle` 4-wheel raycast suspension + native drivetrain/clutch/gearbox/Ackermann + pre-Lock vertex deformation (typed `vehicle_layout` views) and 6-DOF vehicle physics (slopes, drift, fuel stall, 2-stage cracked glass, tram/drawbridge OBB collisions, siren/turn signals, optional manual transmission), native `WebPath` + `clusters.seg` (`AiSegCorner`) tactical AI, traffic and witness-gated 3-tier police (with spike strips), city services (gas stations + `C_pumper`, proximity-checked drivable `ActorVtable::Car` garage spawning, gunshop, Bertone Workshop, 8-district taxi) and radio, exit, restart and close | Original menu ownership, all setup flags, and remaining native actor `GameInit` paths |
| Racing | Start on the installed Autodrom grid, run timed laps with 3D opponents, verify win and loss, continue the story or the championship | Full driver and vehicle simulation equivalence |
| Presentation | Inspect GPU Architecture 3.0 (`MAX_DYNAMIC_LIGHTS = 64` storage buffer, static GPU mesh residency pool with 300-frame hysteresis + VB/IB revision tracking, GPU skeletal skinning + skinned shadow pass, batched GPU 2D HUD `HudSpriteBatch` with circular radar clip & retail bitmap font atlas), Visual 3.0 (up to 8 world-space `SceneProjector`s with `maps/9projector.bmp` + `FrameKind::Projector`, arbitrary-plane Householder planar reflections incl. vertical mirrors like `autosalon/zrcadlo.4ds` + horizontal water, real 4DS `env_texture` `maps/env2.bmp` + `ENVMODE_*`/`ENVBLEND_*`, static `effects.bin` textured animated particles & `FrameKind::Emitor` billboards, per-sector `FogMode::{Linear, Exp, Exp2}` + `VISF_NO_FOG`, 2-stage cracked glass, smooth-normal dynamic lighting, mipmaps + anisotropic filtering, Shadow Map 2.0, 3D persistent decals + roof-occluded rain, LOS-occluded lensflares, height fog), native `.mnu`-anchored GPU UI widgets (`RetailMenuCatalog` + `*b"pupu"` fix for all 95 `.mnu` files), pure-Rust `lewton` OGG music + PCM WAV streaming + uncompressed RIFF/AVI decoding via `VideoDecoderBackend` (optional `ffmpeg` only for compressed `.bik`/`.avi` FMVs), per-vehicle/`A0.dta` SFX, surface-aware footsteps, 4-channel 3D spatial speech & lip-sync, and `runtime_audio` DSP | Multi-light/cascaded shadow parity and pixel/audio comparisons across hardware |
| Persistence | Save, close, delete, and reload via the multi-slot + autosave metadata browser (including cross-mission scene reload) with `VMS2`+`WRL1` mid-mission VM/world state, disk `AUTOSAVEGAME` (`mafiaNNN.000`), car damage/destruction, garage/arsenal/ammo (`GAR1`/`ARS1`/`AMO1`), 19-row Options & 21-row Controls with interactive keyboard/mouse rebinding for 19 `BindableAction`s + conflict swap (`LHR_OPTIONS_V2`), typed `SaveGameError`, and Profile CRUD intact across Windows/macOS/Linux | Arbitrary mid-mission snapshots produced by the original `Game.exe` executable |
| Lifecycle | Repeat scene changes, retry, return to menu and quit with balanced owner counts across the 9-crate acyclic workspace (`#![forbid(unsafe_code)]` on 7 crates incl. `lhr-engine`), typed error enums (`SaveGameError`, `CarSimError`, `ActorInitError`, `MissionSessionError`, `VideoDecodeError`), cached `Arc<Installation>`, 60 FPS menu pacing, and zero production `.unwrap()`s in `lhr-app`'s `main.rs`/`live_gameplay_host.rs` | Long sessions and failure injection outside the tested paths |

## Script ownership

The campaign catalogue identifies the scenes whose original programs decide
progression. A scripted scene must not receive a host objective, a timed win,
an Enter shortcut, a substitute dialogue or a fabricated successful command.
Report a missing operation at its instruction. Preserve earlier effects and
leave enough information to reproduce the interruption.

All **65/65 catalogued scenes** (all 20/20 story chapters / 63 story scenes +
`TUTORIAL` & `EXTREME`) plus the retail 4-chapter intermezzo chain are
graduated to native `scene2.bin` VM ownership (M59 + M62 + M63), backed by
**100% retail `MISE01`–`MISE20` VM opcodes (`328/328` + `199 CAR_SETPROJECTOR`)**
and all **27/27 `C_mission::CreateActor` classes**, so the original scripts
select objectives, events, and scene transitions throughout the story.
`crates/lhr-engine/tests/retail_all_chapters_m63.rs` verifies all **70/70
retail `A1.dta` scenes** (`3,606` scripts, `95,612` instructions, 0 unsupported
opcodes, `zero_leaks=true`), while installed-data interactive campaign tests
currently verify Chapters 1, 2, 3, 6, 8, and 20 end-to-end. Host systems still
supply parts of driving, movement, ballistics, and race simulation; keep
*source-ported* function parity distinct from *live-wired* runtime integration.

## Evidence

- Public tests use synthetic assets and deterministic inputs, including
  deterministic binary parser fuzz suites
  (`crates/lhr-assets/tests/parser_fuzz.rs`,
  `crates/lhr-engine/tests/parser_fuzz_and_perf.rs`), a 120-tick headless
  benchmark, and a golden-pixel HUD regression test. Installed-data tests
  (including the synthetic + opt-in retail E2E smoke harness in
  `crates/lhr-engine/tests/e2e_smoke_harness.rs` and the 70-scene retail
  `A1.dta` harness in `crates/lhr-engine/tests/retail_all_chapters_m63.rs`)
  keep files, saves, captures and traces out of Git.
- Record where a test starts, whether it moves the player for setup, which
  recordings it skips, which checks actually ran and what state survived.
- Evaluate the Rust application, the original runtime, the reference source
  and the frozen instruction ledger independently. A PS2 symbol can support
  a name. The PC behavior needs its own evidence.
- Check every change against [the runtime boundaries](architecture/rust-compatibility-boundaries.md).
  Include independent review and fresh tests of the repaired revision.

[Coverage](../COVERAGE.md) · [Running the engine](RUNNING.md) ·
[Historical ledger](PROGRESS.md)
