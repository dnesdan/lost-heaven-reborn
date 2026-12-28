# Reconstruction goals

The engine should let a player start from the main menu, play the original
missions and return to the menu using their own PC installation. The same
mission, actor, script, scene, audio and input owners should drive both the
interactive application and the tests.

## Acceptance criteria

| Area | What to exercise | What still needs separate evidence |
| --- | --- | --- |
| First mission | New game, escape the pursuers, deliver the passengers, enter the next scene, fail and retry | Full interactive runs across supported platforms |
| Story | Read the installed programs, carry the player and vehicles across scenes, respect locks, choices, failures and saves | All branches in a continuous campaign |
| Freeride | Choose a preset, enter a vehicle (with optional manual transmission), drive with traffic and active 3D police pursuit, use city services (gas stations, 3D `.4ds` garage spawning, gunshop, radar/map blips) and radio, exit, restart and close | Original menu ownership, all setup flags and remaining actor classes |
| Racing | Start on the installed Autodrom grid, run timed laps with 3D opponents, verify win and loss, continue the story or the championship | Full driver and vehicle simulation equivalence |
| Presentation | Inspect animation, lighting, opt-in directional sun shadow maps, opt-in planar reflections with water UV scrolling and dynamic water plane detection, LOS-occluded lensflares, WorldFX projectors, height fog, animated `00menu` office camera, 4K/ultrawide HUD scaling, streaming FMV video + stereo audio, full-length music, per-weapon/crash SFX, 3D stereo panning and timing during play | Multi-light/cascaded shadow parity and pixel/audio comparisons across hardware |
| Persistence | Save, close and reload (including via the 3-slot pause menu picker) with nearby actors, player, car damage/destruction, garage/arsenal/ammo/VM state (`GAR1`/`ARS1`/`AMO1`/`VMS1`), 12-item options (`LHR_OPTIONS_V2`) and progression intact | Arbitrary mid-mission snapshots produced by the original executable |
| Lifecycle | Repeat scene changes, retry, return to menu and quit with balanced owner counts | Long sessions and failure injection outside the tested paths |

## Script ownership

The campaign catalogue identifies the scenes whose original programs decide
progression. A scripted scene must not receive a host objective, a timed win,
an Enter shortcut, a substitute dialogue or a fabricated successful command.
Report a missing operation at its instruction. Preserve earlier effects and
leave enough information to reproduce the interruption.

Chapters 1, 2, 3, 6, 8 and 20 are the current focus. They cover vehicle
pursuit, taxi jobs, escape on foot, a garage and weapon lesson, vehicle
damage, racing, shops, combat and multiple interior transitions. The script
selects the result and destination. Host systems still provide parts of
driving, movement, ballistics and race simulation. Remaining chapters use
the previous progression helpers until the live dependencies are available.

## Evidence

- Public tests use synthetic assets and deterministic inputs. Installed-data
  tests (including the synthetic + opt-in retail E2E smoke harness in
  `crates/lhr-engine/tests/e2e_smoke_harness.rs`) keep files, saves, captures
  and traces out of Git.
- Record where a test starts, whether it moves the player for setup, which
  recordings it skips, which checks actually ran and what state survived.
- Evaluate the Rust application, the original runtime, the reference source
  and the frozen instruction ledger independently. A PS2 symbol can support
  a name. The PC behavior needs its own evidence.
- Check every change against [the runtime boundaries](architecture/rust-compatibility-boundaries.md).
  Include independent review and fresh tests of the repaired revision.

[Coverage](../COVERAGE.md) · [Running the engine](RUNNING.md) ·
[Historical ledger](PROGRESS.md)
