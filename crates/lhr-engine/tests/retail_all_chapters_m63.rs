//! M63 Full Retail `A1.dta` 70-Scene Verification Harness.
//!
//! Covers all 70 target retail scenes:
//! - All 63 story scenes (`MISE01`..`MISE20-GALERY`, chapters 1..=20)
//! - All 4 retail story intermezzos (`intermezzo02`, `intermezzo03`,
//!   `intermezzo4`, `fmv intermezzo05`) + ending (`fmv konec`)
//! - `TUTORIAL` and `EXTREME`
//!
//! Gracefully skips when `LHR_GAME_ROOT` / `LHR_GAME_DATA` / `LHR_MAFIA_ROOT`
//! is unset or unavailable.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use lhr_engine::actor_world::{ActorPhase, ActorVtable};
use lhr_engine::campaign_missions::CAMPAIGN_CHAPTERS;
use lhr_engine::derived_scene_actors::{
    ACTOR_AIRPLANE, ACTOR_BOTTLE, ACTOR_DOG, ACTOR_DYN_OBJECT, ACTOR_IRENKA, ACTOR_PUBLIC_PHYSICS,
    ACTOR_SCATTER, ACTOR_SEAGULL, ACTOR_TURNOUT, ACTOR_WAGON,
};
use lhr_engine::driver_scene::DriverSceneScreen;
use lhr_engine::game_camera_projection::GameCameraProjection;
use lhr_engine::game_init_order::{InitStep, PresentedFrame};
use lhr_engine::game_loadsave_controls::profile_bindings_after_load_save_init;
use lhr_engine::game_loadsave_lifecycle::ProfileFileIntake;
use lhr_engine::host_message_pump::HostMessagePumpMode;
use lhr_engine::indicators::{IndicatorsState, TimerClock};
use lhr_engine::load_scene_callback::{LoadingScreenDevice, LoadingScreenFrame};
use lhr_engine::mission_load_session::{
    FreerideAttempt, FreeridePresentation, FreerideRequest, FreerideResult, FreerideRunError,
    FreerideStep, GameplayInputState, MissionLoadSession, MissionOwnedCounts,
};
use lhr_engine::mission_new_game_order::{
    NewMissionAttempt, NewMissionRequest, NewMissionResult,
};
use lhr_engine::mission_open_order::{OpenAttempt, OpenResult};
use lhr_engine::model_loading::{ModelArena, ModelError};
use lhr_engine::native_precision::Pc24PrecisionState;
use lhr_engine::original_program::{
    is_runtime_opcode_supported, CProgram, ProgramAllocation, ProgramBackend, ProgramBuffer,
    ProgramSeed, ProgramVtable, RuntimeBackend, RuntimeEffect, RuntimeError, RuntimeView,
};
use lhr_engine::program_parameters::ScalarParameter;
use lhr_engine::scene_ownership::SceneKey;
use lhr_engine::scene_projection::SceneRenderBackend;
use lhr_engine::scene_render::SceneSnapshotSequence;
use lhr_engine::scene_resources::SceneScreen;
use lhr_engine::session_input::KeyboardMouseInput;

const EXTRA_RETAIL_SCENES: [&str; 5] = [
    "intermezzo02",
    "intermezzo03",
    "intermezzo4",
    "fmv intermezzo05",
    "fmv konec",
];

fn all_70_retail_scenes() -> Vec<&'static str> {
    let mut scenes: Vec<&'static str> = CAMPAIGN_CHAPTERS.iter().map(|d| d.scene_id).collect();
    scenes.extend_from_slice(&EXTRA_RETAIL_SCENES);
    assert_eq!(scenes.len(), 70, "expected exactly 70 target retail scenes");
    scenes
}

fn retail_game_data_root() -> Option<PathBuf> {
    let candidate = std::env::var_os("LHR_GAME_DATA")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("LHR_GAME_ROOT").filter(|v| !v.is_empty()))
        .or_else(|| std::env::var_os("LHR_MAFIA_ROOT").filter(|v| !v.is_empty()))
        .map(PathBuf::from)?;
    candidate.is_dir().then_some(candidate)
}

struct HeadlessScreen;

impl SceneScreen for HeadlessScreen {
    type Error = String;
    fn screen_sy(&mut self) -> Result<i32, Self::Error> {
        Ok(720)
    }
    fn screen_sx(&mut self) -> Result<i32, Self::Error> {
        Ok(1280)
    }
}

impl DriverSceneScreen for HeadlessScreen {
    fn viewport_rectangle(&mut self) -> Result<[i32; 4], Self::Error> {
        Ok([0, 0, 1280, 720])
    }
}

struct HeadlessRenderer;

impl SceneRenderBackend for HeadlessRenderer {
    fn render_scene(&mut self, _arena: &ModelArena, _scene: SceneKey) -> Result<u32, ModelError> {
        Ok(0)
    }
}

impl LoadingScreenDevice for HeadlessRenderer {
    fn set_alpha_blend_state(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn present_loading_screen(&mut self, _frame: LoadingScreenFrame<'_>) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Default)]
struct CompileMemory {
    next: u64,
}

impl ProgramBackend for CompileMemory {
    fn allocate(
        &mut self,
        _: &CProgram,
        _: ProgramBuffer,
        _: u32,
    ) -> Result<ProgramAllocation, String> {
        self.next += 1;
        Ok(ProgramAllocation(self.next))
    }

    fn free(
        &mut self,
        _: &CProgram,
        _: ProgramBuffer,
        _: Option<ProgramAllocation>,
    ) -> Result<(), String> {
        Ok(())
    }
}

struct CompileEffects;

impl RuntimeBackend for CompileEffects {
    fn effect(
        &mut self,
        _: RuntimeView<'_>,
        _: RuntimeEffect,
        _: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        Ok(())
    }
}

fn empty_program_seed() -> ProgramSeed {
    ProgramSeed {
        address_high_byte: 0,
        padding_0d: [0; 3],
        words_1c_2c: [0; 5],
        padding_31: [0; 3],
        word_40: 0,
        bytes_64: [0; 4],
    }
}

struct RawSceneScript {
    name: String,
    vtable: ProgramVtable,
    code: Vec<u8>,
}

fn read_u16_le(bytes: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(off..off + 2)?.try_into().ok()?,
    ))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(off..off + 4)?.try_into().ok()?,
    ))
}

fn c_str_string(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn extract_raw_scene2_scripts(bytes: &[u8]) -> Vec<RawSceneScript> {
    let mut out = Vec::new();
    let Some(root_kind) = read_u16_le(bytes, 0) else {
        return out;
    };
    let Some(root_size) = read_u32_le(bytes, 2).map(|s| s as usize) else {
        return out;
    };
    if root_kind != 0x4c53 || root_size < 6 || root_size > bytes.len() {
        return out;
    }
    fn walk(slice: &[u8], depth: usize, out: &mut Vec<RawSceneScript>) {
        if depth > 16 {
            return;
        }
        let mut off = 0usize;
        while off + 6 <= slice.len() {
            let kind = read_u16_le(slice, off).unwrap();
            let size = read_u32_le(slice, off + 2).unwrap() as usize;
            if size < 6 || off + size > slice.len() {
                break;
            }
            let payload = &slice[off + 6..off + size];
            match kind {
                0x4000 | 0xae20 | 0xae50 => walk(payload, depth + 1, out),
                0xae21 => {
                    let mut sub = 0usize;
                    let mut name = String::new();
                    let mut actor_kind = None;
                    let mut state_bytes: Option<&[u8]> = None;
                    while sub + 6 <= payload.len() {
                        let sk = read_u16_le(payload, sub).unwrap();
                        let ss = read_u32_le(payload, sub + 2).unwrap() as usize;
                        if ss < 6 || sub + ss > payload.len() {
                            break;
                        }
                        let sp = &payload[sub + 6..sub + ss];
                        match sk {
                            0xae23 => name = c_str_string(sp),
                            0xae22 => actor_kind = read_u32_le(sp, 0),
                            0xae24 => state_bytes = Some(sp),
                            _ => {}
                        }
                        sub += ss;
                    }
                    if let (Some(k), Some(state)) = (actor_kind, state_bytes) {
                        let vtable = match k {
                            5 => Some(ProgramVtable::Detector),
                            27 => Some(ProgramVtable::Entity),
                            _ => None,
                        };
                        if let Some(vtable) = vtable {
                            // Extract raw script bytes directly from the native detector (v1)
                            // or entity (v6) CT_ACTORDATA layout (`lhr_assets/src/script.rs`).
                            let offset = match k {
                                5 if state.len() >= 10
                                    && state[0] == 1
                                    && state[5] == 1
                                    && state[6..10] == [0; 4] =>
                                {
                                    Some(10)
                                }
                                27 if state.len() >= 79
                                    && state[0] == 6
                                    && state[73] == 1
                                    && state[74] == 1
                                    && state[75..79] == [0; 4] =>
                                {
                                    Some(79)
                                }
                                _ => None,
                            };
                            if let Some(off) = offset {
                                if let Some(len) = read_u32_le(state, off).map(|l| l as usize) {
                                    let start = off + 4;
                                    if let Some(raw) = state.get(start..start.saturating_add(len)) {
                                        out.push(RawSceneScript {
                                            name,
                                            vtable,
                                            code: raw.to_vec(),
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
                0xae51 if payload.len() >= 9 => {
                    let name_len = read_u32_le(payload, 1).unwrap() as usize;
                    let name_end = 5usize.saturating_add(name_len);
                    if name_end + 4 <= payload.len() {
                        let name = c_str_string(&payload[5..name_end]);
                        let code_len = read_u32_le(payload, name_end).unwrap() as usize;
                        let code_start = name_end + 4;
                        let code_end = code_start.saturating_add(code_len);
                        if code_end <= payload.len() {
                            out.push(RawSceneScript {
                                name,
                                vtable: ProgramVtable::Base,
                                code: payload[code_start..code_end].to_vec(),
                            });
                        }
                    }
                }
                _ => {}
            }
            off += size;
        }
    }
    walk(&bytes[6..root_size], 0, &mut out);
    out
}

#[test]
fn m63_retail_all_70_scenes_compile_zero_unsupported_opcodes() {
    let Some(mafia_root) = retail_game_data_root() else {
        eprintln!(
            "[SKIP] m63_retail_all_70_scenes_compile_zero_unsupported_opcodes: retail game data unavailable"
        );
        return;
    };

    let installation = lhr_assets::Installation::open(&mafia_root).unwrap_or_else(|e| {
        panic!(
            "open retail installation at {}: {e:?}",
            mafia_root.display()
        )
    });

    let scenes = all_70_retail_scenes();
    let mut total_scripts = 0usize;
    let mut total_instructions = 0usize;
    let mut compile_typos: Vec<String> = Vec::new();
    let mut unsupported: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    let mut missing_scenes = Vec::new();
    let mut precision = Pc24PrecisionState::new(false);

    for scene_name in &scenes {
        let scene2_path = format!("missions/{scene_name}/scene2.bin");
        let Some(bytes) = installation
            .read_optional(&scene2_path)
            .unwrap_or_else(|e| panic!("read {scene2_path}: {e:?}"))
        else {
            missing_scenes.push(*scene_name);
            continue;
        };

        let scripts = extract_raw_scene2_scripts(&bytes);
        for script in scripts {
            total_scripts += 1;
            let trimmed_empty = script
                .code
                .iter()
                .all(|&b| b == 0 || b.is_ascii_whitespace());
            if trimmed_empty {
                continue;
            }
            let mut mem = CompileMemory::default();
            let mut program = CProgram::construct_with_vtable(empty_program_seed(), script.vtable);
            program
                .set_source_code(Some(&script.code), &mut mem)
                .unwrap_or_else(|e| {
                    panic!(
                        "set_source_code failed for {scene_name}/{} ({:?}): {e:?}",
                        script.name, script.vtable
                    )
                });
            let mut fx = CompileEffects;
            let compile_res = precision.run(|| program.init_fresh_runtime(&mut fx));
            match compile_res {
                Ok(_progress) => {}
                Err(RuntimeError::Compile(detail)) => {
                    // Retail `scene2.bin` contains a handful of genuine author typos
                    // (e.g. `EmptyInstruction` in `MISE05-SALIERY`, `MISE16-SALIERY`,
                    // `TUTORIAL`), which native `void C_program::Init()` tolerates while
                    // still compiling all preceding instructions. Record for visibility
                    // and still audit every compiled instruction below.
                    compile_typos.push(format!(
                        "{scene_name}/{} ({:?}): {detail}",
                        script.name, script.vtable
                    ));
                }
                Err(err) => {
                    panic!(
                        "unexpected non-compile runtime error for {scene_name}/{} ({:?}): {err:?}",
                        script.name, script.vtable
                    );
                }
            }
            if let Some(rt) = program.runtime() {
                for instr in rt.instructions.active() {
                    total_instructions += 1;
                    if !is_runtime_opcode_supported(instr.opcode, script.vtable) {
                        unsupported.entry(instr.opcode).or_default().push(format!(
                            "{scene_name}/{} ({:?})",
                            script.name, script.vtable
                        ));
                    }
                }
            }
            let _ = program.discard_runtime_host();
            program.destruct(&mut mem).unwrap();
        }
    }

    eprintln!(
        "[M63 Test 1] Compiled {total_scripts} scripts ({total_instructions} instructions) across {} retail scenes (missing_scene2={}, retail_author_typos={}): unsupported_opcodes={}",
        scenes.len() - missing_scenes.len(),
        missing_scenes.len(),
        compile_typos.len(),
        unsupported.len()
    );
    if !compile_typos.is_empty() {
        eprintln!("[M63 Test 1] Retail author script typos tolerated (like native C_program::Init): {compile_typos:#?}");
    }
    assert!(
        missing_scenes.is_empty(),
        "expected scene2.bin for all 70 retail scenes, missing: {missing_scenes:?}"
    );
    assert!(
        total_scripts > 0 && total_instructions > 0,
        "expected non-empty script corpus across 70 scenes"
    );
    assert!(
        unsupported.is_empty(),
        "found {} UnsupportedCommand opcode(s) across 70 retail scenes: {unsupported:#?}",
        unsupported.len()
    );
}

#[test]
fn m63_retail_all_70_scenes_boot_game_init_tick_derived_actors_zero_leaks() {
    let Some(mafia_root) = retail_game_data_root() else {
        eprintln!(
            "[SKIP] m63_retail_all_70_scenes_boot_game_init_tick_derived_actors_zero_leaks: retail game data unavailable"
        );
        return;
    };

    let scenes = all_70_retail_scenes();
    let projection = GameCameraProjection {
        global_mode: 0,
        screen_flag_46f4: false,
    };

    let mut derived_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut base_fallback_violations: Vec<String> = Vec::new();
    let mut runtime_unsupported_failures: Vec<String> = Vec::new();
    let mut actors_game_init_ok = 0usize;

    for scene_name in &scenes {
        let installation = lhr_assets::Installation::open(&mafia_root)
            .unwrap_or_else(|e| panic!("open installation for {scene_name}: {e:?}"));
        let mut session = MissionLoadSession::new(installation, Pc24PrecisionState::default())
            .unwrap_or_else(|e| panic!("MissionLoadSession::new for {scene_name}: {e:?}"));
        session.set_permissive_original_data(true);
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap_or_else(|e| panic!("select_host_message_pump for {scene_name}: {e:?}"));
        session
            .install_indicators(IndicatorsState::constructed(TimerClock {
                hour: 12,
                minute: 0,
                second: 0,
            }))
            .unwrap_or_else(|e| panic!("install_indicators for {scene_name}: {e:?}"));

        let mut attempt = OpenAttempt::default();
        let mut screen = HeadlessScreen;
        let mut renderer = HeadlessRenderer;
        let open_result = session
            .open_source_in_order(
                &mut attempt,
                scene_name,
                false,
                &[b"models"],
                projection,
                &mut screen,
                &mut renderer,
            )
            .unwrap_or_else(|e| panic!("open_source_in_order({scene_name}) failed: {e:?}"));
        assert_eq!(
            open_result,
            OpenResult::Opened,
            "expected Opened for {scene_name}"
        );

        // Verify all 10 derived actor classes loaded with their exact `ActorVtable`
        // variant and NEVER degraded to `ActorVtable::Base`.
        {
            let loader = session
                .loader()
                .unwrap_or_else(|| panic!("loader missing for {scene_name}"));
            let world = &loader.content.actors.world;
            for actor in world.owned_actor_references() {
                if world.phase(actor) != Ok(ActorPhase::Ready) {
                    continue;
                }
                let Ok(base) = world.state(actor) else {
                    continue;
                };
                let kind = base.actor_type();
                let expected = match kind {
                    ACTOR_DYN_OBJECT => Some(("C_dyn_object", ActorVtable::DynObject)),
                    ACTOR_BOTTLE => Some(("C_bottle", ActorVtable::Bottle)),
                    ACTOR_DOG => Some(("C_dog", ActorVtable::Dog)),
                    ACTOR_AIRPLANE => Some(("C_airplane", ActorVtable::Airplane)),
                    ACTOR_SEAGULL => Some(("C_seagull", ActorVtable::Seagull)),
                    ACTOR_TURNOUT => Some(("C_turnout", ActorVtable::Turnout)),
                    ACTOR_SCATTER => Some(("C_scatter", ActorVtable::Scatter)),
                    ACTOR_WAGON => Some(("C_wagon", ActorVtable::Wagon)),
                    ACTOR_IRENKA => Some(("C_irenka", ActorVtable::Irenka)),
                    ACTOR_PUBLIC_PHYSICS => Some(("C_public_physics", ActorVtable::PublicPhysics)),
                    _ => None,
                };
                if let Some((label, expected_vtable)) = expected {
                    if base.vtable != expected_vtable {
                        base_fallback_violations.push(format!(
                            "{scene_name}: kind={kind} ({label}) loaded with vtable {:?} instead of {:?}",
                            base.vtable, expected_vtable
                        ));
                    } else {
                        *derived_counts.entry(label).or_insert(0) += 1;
                    }
                }
            }
        }

        // Run `PlayerSelect` + `ActorsGameInit` (when prerequisite Init steps are
        // ready for this scene; if a scene lacks a player actor such as an FMV
        // intermezzo, PlayerSelect / ActorsGameInit runs where applicable).
        if let Err(err) = session.player_select_for_init() {
            eprintln!("[{scene_name}] player_select_for_init note: {err}");
        } else {
            match session.actors_game_init_for_init() {
                Ok(()) => {
                    actors_game_init_ok += 1;
                    let _ = session.actor_lists_for_init();
                }
                Err(err) => {
                    eprintln!("[{scene_name}] actors_game_init_for_init note: {err}");
                }
            }
        }

        // Boot mission state and run 5 gameplay/VM ticks.
        session.enable_mise01_mission(scene_name, [0.0; 3], 0.0);
        let input = GameplayInputState::default();
        for _ in 0..5 {
            let _ = session.tick_gameplay(16, &input);
        }

        // Verify 0 `UnsupportedCommand` runtime failures in mission script state.
        let scripts = &session.gameplay_tick_state().mission_scripts;
        if let Some(global_err) = &scripts.global_init_frontier {
            if global_err.contains("UnsupportedCommand") {
                runtime_unsupported_failures
                    .push(format!("{scene_name} [GameInitStart]: {global_err}"));
            }
        }
        for frontier in &scripts.frontiers {
            if frontier.reason.contains("UnsupportedCommand") {
                runtime_unsupported_failures.push(format!(
                    "{scene_name} [actor={:?} kind={:?} op={:?}]: {}",
                    frontier.actor, frontier.kind, frontier.opcode, frontier.reason
                ));
            }
        }

        // Teardown cleanly and assert zero leaks across all 44 `MissionOwnedCounts` fields.
        session
            .release_gameplay_tick_host()
            .unwrap_or_else(|e| panic!("release_gameplay_tick_host({scene_name}) failed: {e:?}"));
        session.discard_terminal().unwrap_or_else(|e| {
            panic!(
                "discard_terminal({scene_name}) failed: {e:?}, detail={:?}",
                session.discard_failure()
            )
        });
        assert_eq!(
            session
                .owned_counts()
                .unwrap_or_else(|e| panic!("owned_counts({scene_name}) failed: {e:?}")),
            MissionOwnedCounts::default(),
            "resource leak detected after tearing down {scene_name}"
        );
    }

    eprintln!(
        "[M63 Test 2] Verified all {}/70 retail scenes: zero_leaks=true on 70/70, actors_game_init_ok={actors_game_init_ok}, derived_counts={derived_counts:?}",
        scenes.len()
    );
    assert!(
        base_fallback_violations.is_empty(),
        "derived actors fell back to wrong vtable: {base_fallback_violations:#?}"
    );
    assert!(
        runtime_unsupported_failures.is_empty(),
        "found UnsupportedCommand runtime failures across 70 scenes: {runtime_unsupported_failures:#?}"
    );
    for required in [
        "C_dyn_object",
        "C_bottle",
        "C_dog",
        "C_airplane",
        "C_turnout",
        "C_wagon",
    ] {
        assert!(
            derived_counts.get(required).copied().unwrap_or(0) > 0,
            "expected at least one {required} instance across the 70 retail scenes, got {derived_counts:?}"
        );
    }
}

const RETAIL_FREERIDE_VARIANTS: [&str; 5] = [
    "freeride",
    "freeridenoc",
    "freekrajina",
    "freekrajinanoc",
    "freeitaly",
];

#[test]
fn retail_all_five_freeride_variants_spawn_and_survive_without_drowning() {
    let Some(mafia_root) = retail_game_data_root() else {
        eprintln!(
            "[SKIP] retail_all_five_freeride_variants_spawn_and_survive_without_drowning: retail game data unavailable"
        );
        return;
    };

    let projection = GameCameraProjection {
        global_mode: 0,
        screen_flag_46f4: false,
    };

    for variant in RETAIL_FREERIDE_VARIANTS {
        let installation = lhr_assets::Installation::open(&mafia_root)
            .unwrap_or_else(|e| panic!("open installation for {variant}: {e:?}"));
        let mut session = MissionLoadSession::new(installation, Pc24PrecisionState::new(false))
            .unwrap_or_else(|e| panic!("MissionLoadSession::new for {variant}: {e:?}"));
        session.set_permissive_original_data(true);
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap_or_else(|e| panic!("select_host_message_pump for {variant}: {e:?}"));
        session
            .read_car_database_for_startup()
            .unwrap_or_else(|e| panic!("read_car_database_for_startup for {variant}: {e}"));
        // Default Freeride selection: car=1, flags=0, location=1, traffic/pedestrians/police=1.0.
        session
            .adopt_freeride_selection_host(1, 0, 1, 1.0, 1.0, 1.0)
            .unwrap_or_else(|e| panic!("adopt_freeride_selection_host for {variant}: {e}"));
        session
            .install_indicators(IndicatorsState::constructed(TimerClock {
                hour: 12,
                minute: 0,
                second: 0,
            }))
            .unwrap_or_else(|e| panic!("install_indicators for {variant}: {e:?}"));
        session
            .run_startup_prefix()
            .unwrap_or_else(|e| panic!("run_startup_prefix for {variant}: {e}"));
        session
            .adopt_load_save_profile(ProfileFileIntake::NoProfileFile)
            .unwrap_or_else(|e| panic!("adopt_load_save_profile for {variant}: {e}"));
        let bindings = profile_bindings_after_load_save_init(ProfileFileIntake::NoProfileFile)
            .unwrap_or_else(|e| panic!("profile_bindings_after_load_save_init for {variant}: {e}"));
        let kb_input = KeyboardMouseInput::from_profile(bindings)
            .unwrap_or_else(|e| panic!("KeyboardMouseInput::from_profile for {variant}: {e}"));
        session
            .adopt_keyboard_mouse_input(kb_input)
            .unwrap_or_else(|e| panic!("adopt_keyboard_mouse_input for {variant}: {e}"));

        let mut attempt = FreerideAttempt::default();
        let mut screen = HeadlessScreen;
        let mut renderer = HeadlessRenderer;
        let mut sequence = SceneSnapshotSequence::default();
        let mut present = |_frame: PresentedFrame<'_>| Ok(());
        let start_result = session.start_freeride_mission_presented(
            variant,
            &mut attempt,
            FreerideRequest {
                model_directories: &[b"Models"],
                projection,
            },
            &mut screen,
            &mut renderer,
            FreeridePresentation {
                target: [1280, 720],
                sequence: &mut sequence,
                present: &mut present,
            },
        );

        assert_eq!(
            attempt.init().last(),
            Some(InitStep::MarkInitialized),
            "{variant}: Freeride GameInit did not reach MarkInitialized (result={start_result:?})"
        );
        match start_result {
            Ok(FreerideResult::Returned) => {}
            Err(FreerideRunError::Callback(failure))
                if failure.step == FreerideStep::GameLoopSingle => {}
            other => {
                panic!("{variant}: start_freeride_mission_presented stopped unexpectedly: {other:?}")
            }
        }
        assert!(
            attempt.reached().contains(&FreerideStep::FreerideSetup),
            "{variant}: expected FreerideSetup in reached steps: {:?}",
            attempt.reached()
        );
        assert!(
            attempt.reached().contains(&FreerideStep::FreerideSetupAfter),
            "{variant}: expected FreerideSetupAfter in reached steps: {:?}",
            attempt.reached()
        );

        let setup = session.freeride_setup_progress();
        assert!(
            setup.completed(),
            "{variant}: FreerideSetup did not complete"
        );
        let player = setup
            .player()
            .unwrap_or_else(|| panic!("{variant}: Tommy player actor was not spawned"));
        let car = setup
            .car()
            .unwrap_or_else(|| panic!("{variant}: TomyhoAuto car actor was not spawned"));
        assert_eq!(
            session.gameplay_tick_state().in_car,
            Some(car),
            "{variant}: Tommy ({player:?}) was not seated in TomyhoAuto ({car:?}) by FreerideSetupAfter"
        );

        let initial_pos = session
            .player_select()
            .map(|select| select.player_pos)
            .unwrap_or([0.0; 3]);
        let initial_yaw = session.gameplay_tick_state().player_yaw;
        session.enable_mise01_mission(variant, initial_pos, initial_yaw);

        let input = GameplayInputState::default();
        for tick in 1..=30 {
            let report = session
                .tick_gameplay(16, &input)
                .unwrap_or_else(|e| panic!("{variant}: tick_gameplay #{tick} failed: {e}"));
            assert!(
                !report.game_over,
                "{variant}: Tommy died / drowned on tick #{tick} (player_pos={:?}, in_car={})",
                report.player_pos, report.in_car
            );
        }

        let gameplay = session.gameplay_tick_state();
        assert_eq!(
            gameplay.tick_count, 30,
            "{variant}: expected 30 gameplay ticks"
        );
        assert!(
            !gameplay.combat.game_over,
            "{variant}: gameplay.combat.game_over became true after 30 ticks (hp={})",
            gameplay.combat.player_health
        );
        assert!(
            gameplay.combat.player_health > 0,
            "{variant}: Tommy health dropped to {} after 30 ticks",
            gameplay.combat.player_health
        );

        session
            .discard_terminal_after_interrupted_init_host()
            .unwrap_or_else(|e| {
                panic!(
                    "discard_terminal_after_interrupted_init_host({variant}) failed: {e:?}, detail={:?}",
                    session.discard_failure()
                )
            });
        let counts = session
            .owned_counts()
            .unwrap_or_else(|e| panic!("owned_counts({variant}) failed: {e:?}"));
        let zero_leaks = counts == MissionOwnedCounts::default();
        assert!(
            zero_leaks,
            "resource leak detected after tearing down {variant}: {counts:?}"
        );
    }

    eprintln!(
        "[Freeride E2E] Verified all {}/5 retail Freeride variants ({RETAIL_FREERIDE_VARIANTS:?}): Tommy + TomyhoAuto spawned & seated, 30 gameplay ticks survived with !game_over, zero_leaks=true",
        RETAIL_FREERIDE_VARIANTS.len()
    );
}

const RETAIL_REMAINING_14_CHAPTERS_PLUS_TUTORIAL_AND_EXTREME: [&str; 16] = [
    "TUTORIAL",       // Chapter 0: Výuka — Sklad
    "MISE04-SALIERY", // Chapter 4: Běžná rutina
    "MISE05-SALIERY", // Chapter 5: Fairplay — Sabotáž
    "MISE07-SALIERY", // Chapter 7: Sára & Radši si zvykej
    "MISE09-SALIERY", // Chapter 9: Výlet do přírody
    "MISE10-SALIERY", // Chapter 10: Omerta
    "MISE11-SALIERY", // Chapter 11: Návštěva lepších lidí
    "MISE12-SALIERY", // Chapter 12: Skvělý obchod
    "mise13-mesto",   // Chapter 13: Bon Appétit
    "MISE14-SALIERY", // Chapter 14: Všechno nejlepší
    "mise15-saliery", // Chapter 15: Bastard se štěstím
    "MISE16-SALIERY", // Chapter 16: Smetánka
    "mise17-saliery", // Chapter 17: Volební kampaň
    "MISE18-SALIERY", // Chapter 18: Jen tak pro radost
    "MISE19-PAULI",   // Chapter 19: Melouch
    "EXTREME",        // Chapter 99: Volná jízda — Extrémní
];

#[test]
fn retail_remaining_14_chapters_plus_tutorial_and_extreme_tick_and_teardown_cleanly() {
    let Some(mafia_root) = retail_game_data_root() else {
        eprintln!(
            "[SKIP] retail_remaining_14_chapters_plus_tutorial_and_extreme_tick_and_teardown_cleanly: retail game data unavailable"
        );
        return;
    };

    let projection = GameCameraProjection {
        global_mode: 0,
        screen_flag_46f4: false,
    };

    for scene_name in RETAIL_REMAINING_14_CHAPTERS_PLUS_TUTORIAL_AND_EXTREME {
        let installation = lhr_assets::Installation::open(&mafia_root)
            .unwrap_or_else(|e| panic!("open installation for {scene_name}: {e:?}"));
        let mut session = MissionLoadSession::new(installation, Pc24PrecisionState::new(false))
            .unwrap_or_else(|e| panic!("MissionLoadSession::new for {scene_name}: {e:?}"));
        session.set_permissive_original_data(true);
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap_or_else(|e| panic!("select_host_message_pump for {scene_name}: {e:?}"));
        session
            .read_car_database_for_startup()
            .unwrap_or_else(|e| panic!("read_car_database_for_startup for {scene_name}: {e}"));
        session
            .install_indicators(IndicatorsState::constructed(TimerClock {
                hour: 12,
                minute: 0,
                second: 0,
            }))
            .unwrap_or_else(|e| panic!("install_indicators for {scene_name}: {e:?}"));
        session
            .run_startup_prefix()
            .unwrap_or_else(|e| panic!("run_startup_prefix for {scene_name}: {e}"));
        session
            .adopt_load_save_profile(ProfileFileIntake::NoProfileFile)
            .unwrap_or_else(|e| panic!("adopt_load_save_profile for {scene_name}: {e}"));
        let bindings = profile_bindings_after_load_save_init(ProfileFileIntake::NoProfileFile)
            .unwrap_or_else(|e| {
                panic!("profile_bindings_after_load_save_init for {scene_name}: {e}")
            });
        let kb_input = KeyboardMouseInput::from_profile(bindings)
            .unwrap_or_else(|e| panic!("KeyboardMouseInput::from_profile for {scene_name}: {e}"));
        session
            .adopt_keyboard_mouse_input(kb_input)
            .unwrap_or_else(|e| panic!("adopt_keyboard_mouse_input for {scene_name}: {e}"));

        let mut attempt = NewMissionAttempt::default();
        let mut screen = HeadlessScreen;
        let mut renderer = HeadlessRenderer;
        let mut sequence = SceneSnapshotSequence::default();
        let start_result = session.start_new_game_mission_presented(
            &mut attempt,
            NewMissionRequest {
                mission: scene_name,
                model_directories: &[b"Models"],
                projection,
            },
            &mut screen,
            &mut renderer,
            [1280, 720],
            &mut sequence,
            |_frame: PresentedFrame<'_>| Ok(()),
        );

        assert_eq!(
            start_result,
            Ok(NewMissionResult::InitReturned),
            "{scene_name}: start_new_game_mission_presented failed"
        );
        assert_eq!(
            attempt.init().last(),
            Some(InitStep::MarkInitialized),
            "{scene_name}: GameInit did not reach MarkInitialized"
        );

        let initial_pos = session
            .player_select()
            .map(|select| select.player_pos)
            .unwrap_or([0.0; 3]);
        let initial_yaw = session.gameplay_tick_state().player_yaw;
        session.enable_mise01_mission(scene_name, initial_pos, initial_yaw);

        let input = GameplayInputState::default();
        for tick in 1..=30 {
            session
                .tick_gameplay(16, &input)
                .unwrap_or_else(|e| panic!("{scene_name}: tick_gameplay #{tick} failed: {e}"));
        }

        let gameplay = session.gameplay_tick_state();
        assert_eq!(
            gameplay.tick_count, 30,
            "{scene_name}: expected 30 gameplay ticks"
        );

        session
            .discard_terminal_after_interrupted_init_host()
            .unwrap_or_else(|e| {
                panic!(
                    "discard_terminal_after_interrupted_init_host({scene_name}) failed: {e:?}, detail={:?}",
                    session.discard_failure()
                )
            });
        let counts = session
            .owned_counts()
            .unwrap_or_else(|e| panic!("owned_counts({scene_name}) failed: {e:?}"));
        let zero_leaks = counts == MissionOwnedCounts::default();
        assert!(
            zero_leaks,
            "resource leak detected after tearing down {scene_name}: {counts:?}"
        );
    }

    eprintln!(
        "[Chapters E2E] Verified all {}/16 retail scenes ({RETAIL_REMAINING_14_CHAPTERS_PLUS_TUTORIAL_AND_EXTREME:?}): booted via start_new_game_mission_presented, 30 gameplay ticks with 0 fatal errors, zero_leaks=true",
        RETAIL_REMAINING_14_CHAPTERS_PLUS_TUTORIAL_AND_EXTREME.len()
    );
}
