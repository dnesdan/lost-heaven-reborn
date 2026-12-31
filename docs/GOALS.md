# Reconstruction goals

The engine should let a player launch from the main menu, play through the
original missions using their own PC installation, and return cleanly to the
menu. The same mission, actor, script, scene, audio, and input owners should
drive both interactive play and automated tests.

## Acceptance criteria

| Area | What to exercise | What still needs separate evidence |
| --- | --- | --- |
| First mission | Start a new game, escape the pursuers, deliver the passengers, transition to Chapter 2, and verify failure and retry. | Interactive runs across all supported platforms. |
| Story | Execute original `scene2.bin` scripts, `.rep` cutscenes, and in-window FMVs across all 20 chapters, intermezzos, Training, and Extreme, carrying player state and vehicles across scenes. | Full multi-minute objective playthroughs for Chapters 4–5, 7, and 9–19 (all 46/46 scenes pass interactive progression + save/reload E2E). |
| Freeride | Choose a preset, drive with traffic, trams, drawbridges, police pursuits, city services, and radio, then exit, restart, and close cleanly. | Native menu ownership, all setup flags, and remaining native actor init paths. |
| Racing | Start on the installed Autodrom grid, run timed laps against 3D rivals, verify win/loss handling, and continue the story or championship. | Side-by-side driver and vehicle physics comparison with the original. |
| Presentation | Render scenes, characters, HUD, menus, shadows, reflections, weather, and audio/video cleanly across Vulkan, Direct3D 12, and Metal without leaks. | Multi-light shadow parity and pixel/audio comparisons across hardware; external `ffmpeg` dependency for compressed FMVs. |
| Persistence | Save, load, delete, and cross-mission reload via the slot/autosave browser while preserving VM state, world state, vehicles, options, keybindings, and profiles, plus retail `Game.exe` `.sav` profile (1,052B) and `.000`–`.599` slot codec. | Full binary cross-loading of arbitrary retail `Game.exe` mid-mission actor/VM heap dumps. |
| Lifecycle | Repeat scene transitions, retries, menu returns, and shutdown with balanced owner counts and zero leaks. | Long play sessions and fault injection outside tested paths. |

## Script ownership

In story scenes, the original `scene2.bin` scripts decide objectives, events,
failures, and transitions. A scripted scene must never receive a fabricated
host objective, timed win, or Enter skip. Unsupported operations must fail at
the reached instruction while preserving prior state for diagnosis.

Keep **source-ported parity** (reviewed ports and standalone contracts)
distinct from **live-wired runtime execution**; host subsystems still supply
parts of driving, movement, combat, and racing. See [Coverage](../COVERAGE.md)
for current chapter, Freeride, and scene test status.

## Evidence

- Public tests run on synthetic assets with deterministic inputs (smoke tests,
  binary parser fuzzing, headless benchmarks, and HUD pixel checks). Local
  retail tests keep game data, saves, and captures out of Git.
- Every retail test records its starting conditions, any setup positioning or
  skipped recordings, what was checked, and what state survived.
- Evaluate the Rust runtime, original executable, reference decompilation, and
  historical ledger independently.
- Check changes against [runtime boundaries](architecture/rust-compatibility-boundaries.md).

[Coverage](../COVERAGE.md) · [Running the engine](RUNNING.md) ·
[Historical ledger](PROGRESS.md)
