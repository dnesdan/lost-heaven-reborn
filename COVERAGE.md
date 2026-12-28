# Reconstruction coverage

## Reading the numbers

The [generated dashboard](README.md#rewrite-progress) counts functions from
the public ledger and [rewrite overlay](docs/rewrite-overlay.json). Its
reference is [mafia-re](https://github.com/Marvisak/mafia-re) at `2a0d9f5`
(upstream parity re-verified with 0 new upstream commits).
An entry documents a bounded Rust implementation and its evidence. It
does not measure campaign completion, percentage of instructions executed
in a real session, visual accuracy or coverage of every caller.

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

The 17 scenes in these chapters read objectives and scene requests from the
installation's `scene2.bin` programs, and 17 additional high-impact native
opcodes (`207`, `208`, `233`, `299`, `343`, `348`, `360`, `376`, `0x1013`,
`0x1019`, `0x101c`, `0x101d`, `0x1021`, `0x1022`, `0x1023`, `0x1035`, `0x103f`)
extend native VM execution across MISE04–MISE19. Other chapters still have host
progression. A route can encounter an unsupported instruction in a branch
outside these tests. The original executable has not been run as a
side-by-side oracle for these routes.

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
| Assets and animation | Archive and loose-file loading, scene models, skeletal clips with repeated-time 5DS sampling, rifle stance (`0x0800`), dialogue and recordings | More derived actor formats, scale and morph tracks, animation event timing |
| Movement and combat | Static and dynamic collision (`VECT_SET`/`COLL_TESTLINE`), door/office waypoint pathing, live actor targets, full 15-weapon `predmety.def` arsenal with Mosin-Nagant scope zoom (`sqrt`-free reticle overlay), ammunition, hits, synchronous `CAR_EXPLOSION` with occupant death, and native script events (`CARLIGHT` 193–197, `EMITPARTICLE`/`STOPPARTICLE`, plus 17 MISE04–MISE19 opcodes) | Full tactical AI, rigid-body contacts, exact weapon timing and item physics |
| Vehicles and police | Driving, optional manual transmission (`X`/`PageUp`, `V`/`PageDown`, `gear1.wav` SFX, redline cap, Reverse `-1`), installed Autodrom circuit racing with 3D rivals, active 3D police vehicle pursuit, officers leaving cars, vehicle damage/destruction (preserved across saves), fire, Gas Station refueling, Salieri's Garage (25 cars + 19 Extreme prototypes with real 3D `.4ds` vehicle spawning and zero-leak teardown), Yellow Pete's Gunshop, and `GasStation`/`Garage`/`Gunshop` radar & full-map blips | Traffic lane changes, complete officer coordination and part physics |
| Graphics | wgpu scene rendering (`#![forbid(unsafe_code)]` on `lhr-assets` & `lhr-render`), animated `00menu` 3D office camera, material effects, projected contact shadows and lights, opt-in 1-pass `Depth32Float` directional sun shadow map (`ShadowMapConfig`, `vs_shadow`, 2×2 PCF via `textureSampleCompareLevel`, bit-identical when disabled), opt-in half-res planar mirror/water reflections with `C_tshift` water UV scrolling and dynamic median water plane detection (`detected_water_plane_y`), depth-biased ground-projected `HeadlightCone` / scorch `Decal` / `TestLineV` LOS-occluded `I3D_lensflare` WorldFX (kinds 8–10), `I3DLIGHT_LAYEREDFOG` height fog, 12-item Czech Options menu (`LHR_OPTIONS_V2`: MSAA 4×, anisotropic filtering 1×/4×/16×, draw distance, `mouse_sensitivity`, `invert_mouse_y`, `manual_transmission`), responsive 1080p/1440p/4K/ultrawide HUD scaling with 4K rasterization optimization (`1x1` empty HUD texture + `>1080p` cap), and streaming `ffmpeg` RGBA8 FMV video (`StreamingVideoPlayer`, no 600-frame cap) | Multi-light/cascaded dynamic shadow parity and pixel-level comparisons with the original renderer |
| Input and audio | Keyboard and mouse (`mouse_sensitivity`, `invert_mouse_y`), menu and camera input, speech, full-length OGG music (`MAX_MUSIC_SECONDS = 300.0`), per-weapon gunshot WAV pool with pitch differentiation, `Reload` & `CarCrash` (`c1_1.wav`/`c2_1.wav`) SFX, CPAL 44.1 kHz stereo FMV audio (`VideoAudioPlayer`, `InteractiveVideoPlayback`), constant-power 3D stereo audio panning (`stereo_pan_gains` & `SpatialAudioSources`) and 14-track city radio (`N`/`B`) | Hardware controllers and platform-specific interactive audio verification |
| Saves | 7-item Czech Pause menu (`Načíst hru` 3-slot picker + `Nastavení`), backwards-compatible Rust binary saves with v3 extensions (`GAR1`/`ARS1`/`AMO1`/`VMS1`, capturing `item_ammo[15]`, `medkit_used`, `parnik_phase` and live Entity/Detector/Global VM `pc`/`elapsed`/`command_time`/`continuation`/`floats`), `LHR_SAVE_V2`, vehicle damage/destruction persistence, garage/inventory chapter transitions, and `LHR_OPTIONS_V2` | Arbitrary original `Game.exe` mid-mission VM snapshots and complete restore equivalence |

Earlier runs recorded scene starts across 79 scenes, Linux Vulkan captures
and macOS Metal rendering. Those observations concern earlier revisions.
An automated synthetic and opt-in retail E2E smoke harness
([e2e_smoke_harness.rs](crates/lhr-engine/tests/e2e_smoke_harness.rs))
exercises core runtime flows across synthetic and installed data.
On Windows, a separate DX12 window test supplies key events to the same
handler as interactive play and captures frames with F12. The test checks
the mission outcome and tracked owners after restart and shutdown. It
does not measure manual input quality, hardware audio or untracked memory.

[Acceptance criteria](docs/GOALS.md) · [Runtime boundaries](docs/architecture/rust-compatibility-boundaries.md)
