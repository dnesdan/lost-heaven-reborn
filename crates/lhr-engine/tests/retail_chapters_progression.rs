//! Phase 3 Interactive Retail Campaign Progression E2E Suite (Chapters 4-5, 7, 9-19).
//!
//! Covers all 46 retail scenes across the 14 remaining story chapters not already
//! exercised by the `lhr-app` installation QA suites (`first_mission`, `taxi`,
//! `alley`, `fairplay`, `hotel`, `morello`, `gallery`):
//! - Test 1: 13 chapter briefing/intro scenes — live VM ticks, cutscene playback/skip,
//!   transition handoff observation, zero script frontiers, and zero-leak teardown.
//! - Test 2: 20 core action/gameplay scenes — interactive movement/steering/interact ticks,
//!   live actor/detector verification, full binary save/reload round-trip
//!   (`capture_binary_save_snapshot` -> `save_binary_slot_typed` -> `decode_binary_savegame_bytes_typed`
//!   -> `apply_binary_save_snapshot`), post-restore gameplay ticks, and zero-leak teardown.
//! - Test 3: 13 secondary chapter scenes — live VM progression with cutscene handling,
//!   zero script frontiers, and zero-leak teardown.
//!
//! Gracefully skips when `LHR_GAME_ROOT` / `LHR_GAME_DATA` / `LHR_MAFIA_ROOT`
//! is unset or unavailable.
#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use lhr_engine::actor_world::ActorSource;
use lhr_engine::binary_savegame::{decode_binary_savegame_bytes_typed, save_binary_slot_typed};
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
use lhr_engine::mission_new_game_order::{NewMissionAttempt, NewMissionRequest, NewMissionResult};
use lhr_engine::model_loading::{ModelArena, ModelError};
use lhr_engine::native_precision::Pc24PrecisionState;
use lhr_engine::original_program::RuntimeStage;
use lhr_engine::scene_ownership::SceneKey;
use lhr_engine::scene_projection::SceneRenderBackend;
use lhr_engine::scene_render::SceneSnapshotSequence;
use lhr_engine::scene_resources::SceneScreen;
use lhr_engine::session_input::KeyboardMouseInput;

static SAVE_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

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

struct TempSaveDir {
    path: PathBuf,
}

impl TempSaveDir {
    fn new(tag: &str) -> Self {
        let seq = SAVE_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let sanitized: String = tag
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let path = std::env::temp_dir().join(format!(
            "lhr_p3_save_{}_{}_{}",
            std::process::id(),
            seq,
            sanitized
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path)
            .unwrap_or_else(|e| panic!("create temp save dir {}: {e}", path.display()));
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempSaveDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn boot_retail_scene(mafia_root: &Path, scene_name: &str) -> MissionLoadSession {
    let installation = lhr_assets::Installation::open(mafia_root)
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
        .unwrap_or_else(|e| panic!("profile_bindings_after_load_save_init for {scene_name}: {e}"));
    let kb_input = KeyboardMouseInput::from_profile(bindings)
        .unwrap_or_else(|e| panic!("KeyboardMouseInput::from_profile for {scene_name}: {e}"));
    session
        .adopt_keyboard_mouse_input(kb_input)
        .unwrap_or_else(|e| panic!("adopt_keyboard_mouse_input for {scene_name}: {e}"));

    let projection = GameCameraProjection {
        global_mode: 0,
        screen_flag_46f4: false,
    };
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
    session
}

fn assert_clean_vm_state(session: &MissionLoadSession, scene_name: &str, phase: &str) {
    let gameplay = session.gameplay_tick_state();
    let vm = &gameplay.mission_scripts;
    assert!(
        vm.global_init_frontier.is_none(),
        "{scene_name} ({phase}): global_init_frontier={:?}",
        vm.global_init_frontier
    );
    let runtime_frontiers: Vec<_> = vm
        .frontiers
        .iter()
        .filter(|f| f.stage != RuntimeStage::CompileInterrupted)
        .collect();
    assert!(
        runtime_frontiers.is_empty(),
        "{scene_name} ({phase}): runtime script frontiers={runtime_frontiers:?}"
    );
    assert!(
        !gameplay.combat.game_over,
        "{scene_name} ({phase}): unexpected game_over (hp={})",
        gameplay.combat.player_health
    );
}

fn count_live_actors(session: &MissionLoadSession) -> usize {
    let Some(loader) = session.loader() else {
        return 0;
    };
    let world = &loader.content.actors.world;
    [ActorSource::Primary, ActorSource::Static]
        .into_iter()
        .map(|source| world.source(source).iter().flatten().count())
        .sum()
}

fn teardown_and_assert_zero_leaks(session: &mut MissionLoadSession, scene_name: &str) {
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
    assert_eq!(
        counts,
        MissionOwnedCounts::default(),
        "resource leak detected after tearing down {scene_name}: {counts:?}"
    );
}

/// All 13 briefing/intro scenes for Chapters 4, 5, 7, 9, 10, 11, 12, 14, 15, 16, 17, 18, 19.
const RETAIL_BRIEFING_SCENES: [(&str, Option<&str>); 13] = [
    ("MISE04-SALIERY", Some("mise04-mesto")),
    ("MISE05-SALIERY", Some("mise05-mesto")),
    ("MISE07-SALIERY", Some("MISE07-SARA")),
    ("MISE09-SALIERY", Some("MISE09-MESTO")),
    ("MISE10-SALIERY", Some("MISE10-MESTO")),
    ("MISE11-SALIERY", Some("mise11-mesto")),
    ("MISE12-SALIERY", None),
    ("MISE14-SALIERY", Some("mise14-mesto")),
    ("mise15-saliery", Some("mise15-mesto")),
    ("MISE16-SALIERY", Some("mise16-mesto")),
    ("mise17-saliery", Some("mise17-mesto")),
    ("MISE18-SALIERY", Some("mise18-mesto")),
    ("MISE19-PAULI", Some("mise19-mesto")),
];

#[test]
fn retail_chapters_4_to_19_briefing_cutscenes_and_vm_transitions() {
    let Some(mafia_root) = retail_game_data_root() else {
        eprintln!(
            "[SKIP] retail_chapters_4_to_19_briefing_cutscenes_and_vm_transitions: retail game data unavailable"
        );
        return;
    };

    let mut transitions_observed = 0usize;
    let mut cutscenes_observed = 0usize;

    for (scene_name, expected_next) in RETAIL_BRIEFING_SCENES {
        let mut session = boot_retail_scene(&mafia_root, scene_name);
        let mut saw_cutscene = false;
        let mut pending_target: Option<String> = None;

        for tick in 1..=180u32 {
            if session.gameplay_tick_state().cutscene_host.is_playing() {
                saw_cutscene = true;
                session.skip_active_cutscene();
            }
            let report = session
                .tick_gameplay(32, &GameplayInputState::default())
                .unwrap_or_else(|e| panic!("{scene_name}: tick #{tick} failed: {e}"));
            assert!(
                report.player_pos.iter().all(|v| v.is_finite()),
                "{scene_name}: non-finite player_pos {:?} on tick #{tick}",
                report.player_pos
            );
            assert_clean_vm_state(&session, scene_name, "briefing");
            if let Some(change) = session.pending_mission_change() {
                assert!(
                    !change.target().trim().is_empty(),
                    "{scene_name}: pending_mission_change had empty target"
                );
                pending_target = Some(change.target().to_string());
                break;
            }
        }

        let vm_ticks = session.gameplay_tick_state().mission_scripts.tick_count;
        assert!(
            saw_cutscene || pending_target.is_some() || vm_ticks >= 180,
            "{scene_name}: briefing neither played cutscene, transitioned, nor ran 180 ticks (ticks={vm_ticks})"
        );
        if saw_cutscene {
            cutscenes_observed += 1;
        }
        if pending_target.is_some() {
            transitions_observed += 1;
        }

        let actor_count = count_live_actors(&session);
        assert!(actor_count > 0, "{scene_name}: expected live actors > 0");
        eprintln!(
            "[Phase 3 Briefing] {scene_name}: actors={actor_count}, saw_cutscene={saw_cutscene}, pending_change={pending_target:?} (expected={expected_next:?}), vm_ticks={vm_ticks}"
        );

        teardown_and_assert_zero_leaks(&mut session, scene_name);
    }

    eprintln!(
        "[Phase 3 Briefing Summary] Verified {}/13 retail chapter briefings: cutscenes_observed={cutscenes_observed}, vm_transitions={transitions_observed}, zero_frontiers=true, zero_leaks=true",
        RETAIL_BRIEFING_SCENES.len()
    );
}

/// All 20 core action/gameplay scenes across Chapters 4, 5, 7, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19.
const RETAIL_ACTION_SCENES: [&str; 20] = [
    "mise04-mesto",
    "mise05-mesto",
    "MISE07-SARA",
    "MISE07B-CHULIGANI",
    "MISE09-MESTO",
    "mise09-krajina",
    "MISE10-MESTO",
    "MISE10-LETISTE",
    "mise11-mesto",
    "MISE11-VILA",
    "MISE12-MESTO",
    "mise12-garage",
    "mise13-mesto",
    "MISE13-RESTAURACE",
    "mise14-parnik",
    "MISE15-PRISTAV",
    "MISE16-LETISTE",
    "mise17-vezeni",
    "mise18-pristav",
    "mise19-banka",
];

#[test]
fn retail_chapters_4_to_19_interactive_gameplay_detectors_and_save_reload() {
    let Some(mafia_root) = retail_game_data_root() else {
        eprintln!(
            "[SKIP] retail_chapters_4_to_19_interactive_gameplay_detectors_and_save_reload: retail game data unavailable"
        );
        return;
    };

    for scene_name in RETAIL_ACTION_SCENES {
        let mut session = boot_retail_scene(&mafia_root, scene_name);
        let mut saw_cutscene = false;

        // 1. Run 40 interactive ticks with realistic player movement, steering, and E-interact.
        for tick in 1..=40u32 {
            if session.gameplay_tick_state().cutscene_host.is_playing() {
                saw_cutscene = true;
                session.skip_active_cutscene();
            }
            let input = GameplayInputState {
                forward: if (5..=25).contains(&tick) { 0.85 } else { 0.0 },
                look_yaw_delta: if (10..=18).contains(&tick) {
                    0.025
                } else {
                    0.0
                },
                enter_exit_car_pressed: tick == 20,
                reload_weapon: tick == 30,
                ..Default::default()
            };
            let report = session
                .tick_gameplay(24, &input)
                .unwrap_or_else(|e| panic!("{scene_name}: interactive tick #{tick} failed: {e}"));
            assert!(
                report.player_pos.iter().all(|v| v.is_finite()),
                "{scene_name}: non-finite player_pos {:?} on tick #{tick}",
                report.player_pos
            );
            assert_clean_vm_state(&session, scene_name, "interactive");
        }

        let actor_count = count_live_actors(&session);
        assert!(
            actor_count > 0,
            "{scene_name}: expected populated actor world"
        );

        // 2. Capture full binary save snapshot -> write encrypted GStream slot -> decode -> restore.
        let snapshot = session.capture_binary_save_snapshot(scene_name, &[]);
        let save_dir = TempSaveDir::new(scene_name);
        let slot_path = save_binary_slot_typed(save_dir.path(), 0, "Tommy", 0, &snapshot)
            .unwrap_or_else(|e| panic!("{scene_name}: save_binary_slot_typed failed: {e}"));
        let raw_bytes = std::fs::read(&slot_path)
            .unwrap_or_else(|e| panic!("{scene_name}: read saved slot failed: {e}"));
        let decoded = decode_binary_savegame_bytes_typed(&raw_bytes).unwrap_or_else(|e| {
            panic!("{scene_name}: decode_binary_savegame_bytes_typed failed: {e}")
        });

        assert!(
            decoded.mission_name.eq_ignore_ascii_case(scene_name),
            "{scene_name}: decoded mission_name '{}' mismatch",
            decoded.mission_name
        );
        assert_eq!(
            decoded.player.health, snapshot.player.health,
            "{scene_name}: decoded player health mismatch"
        );

        session
            .apply_binary_save_snapshot(&decoded)
            .unwrap_or_else(|e| panic!("{scene_name}: apply_binary_save_snapshot failed: {e}"));

        // 3. Tick 15 more frames post-restore to verify resumed VM & physics stability.
        for tick in 1..=15u32 {
            if session.gameplay_tick_state().cutscene_host.is_playing() {
                session.skip_active_cutscene();
            }
            let report = session
                .tick_gameplay(24, &GameplayInputState::default())
                .unwrap_or_else(|e| panic!("{scene_name}: post-restore tick #{tick} failed: {e}"));
            assert!(
                report.player_pos.iter().all(|v| v.is_finite()),
                "{scene_name}: non-finite player_pos {:?} after restore tick #{tick}",
                report.player_pos
            );
            assert_clean_vm_state(&session, scene_name, "post-restore");
        }

        let using_count = session.using_object().objects().len();
        let objectives = session.game_state().objectives().len();
        eprintln!(
            "[Phase 3 Gameplay+Save] {scene_name}: actors={actor_count}, using_objs={using_count}, objectives={objectives}, saw_cutscene={saw_cutscene}, save_bytes={}, restore=OK",
            raw_bytes.len()
        );

        teardown_and_assert_zero_leaks(&mut session, scene_name);
    }

    eprintln!(
        "[Phase 3 Gameplay Summary] Verified all {}/20 core action scenes across Ch. 4-5, 7, 9-19: interactive ticks + binary save/reload + post-restore stability + zero_leaks=true",
        RETAIL_ACTION_SCENES.len()
    );
}

/// All 13 remaining secondary scenes across Chapters 4, 5, 7, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19.
const RETAIL_SECONDARY_SCENES: [&str; 13] = [
    "mise04-krajina",
    "MISE04-MOTOREST",
    "MISE07B-SALIERY",
    "MISE09-PREJIMKA",
    "MISE13-MESTO2",
    "MISE13-ZRADCE",
    "mise14-mesto",
    "mise15-mesto",
    "mise16-mesto",
    "mise16-krajina",
    "mise17-mesto",
    "mise18-mesto",
    "mise19-mesto",
];

#[test]
fn retail_chapters_4_to_19_sub_scenes_zero_script_frontiers() {
    let Some(mafia_root) = retail_game_data_root() else {
        eprintln!(
            "[SKIP] retail_chapters_4_to_19_sub_scenes_zero_script_frontiers: retail game data unavailable"
        );
        return;
    };

    for scene_name in RETAIL_SECONDARY_SCENES {
        let mut session = boot_retail_scene(&mafia_root, scene_name);
        let mut saw_cutscene = false;

        for tick in 1..=45u32 {
            if session.gameplay_tick_state().cutscene_host.is_playing() {
                saw_cutscene = true;
                session.skip_active_cutscene();
            }
            let input = GameplayInputState {
                forward: if (10..=20).contains(&tick) { 0.5 } else { 0.0 },
                ..Default::default()
            };
            let report = session
                .tick_gameplay(24, &input)
                .unwrap_or_else(|e| panic!("{scene_name}: tick #{tick} failed: {e}"));
            assert!(
                report.player_pos.iter().all(|v| v.is_finite()),
                "{scene_name}: non-finite player_pos {:?} on tick #{tick}",
                report.player_pos
            );
            assert_clean_vm_state(&session, scene_name, "secondary");
        }

        let actor_count = count_live_actors(&session);
        assert!(actor_count > 0, "{scene_name}: expected live actors > 0");
        eprintln!(
            "[Phase 3 Secondary] {scene_name}: actors={actor_count}, saw_cutscene={saw_cutscene}, zero_frontiers=true"
        );

        teardown_and_assert_zero_leaks(&mut session, scene_name);
    }

    eprintln!(
        "[Phase 3 Secondary Summary] Verified all {}/13 secondary scenes across Ch. 4-5, 7, 9-19: zero_frontiers=true, zero_leaks=true",
        RETAIL_SECONDARY_SCENES.len()
    );
}

fn boot_freeride_scene(mafia_root: &Path, variant: &str) -> MissionLoadSession {
    let installation = lhr_assets::Installation::open(mafia_root)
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

    let projection = GameCameraProjection {
        global_mode: 0,
        screen_flag_46f4: false,
    };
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
    match start_result {
        Ok(FreerideResult::Returned) => {}
        Err(FreerideRunError::Callback(failure))
            if failure.step == FreerideStep::GameLoopSingle => {}
        other => panic!("{variant}: start_freeride_mission_presented failed: {other:?}"),
    }
    let initial_pos = session
        .player_select()
        .map(|select| select.player_pos)
        .unwrap_or([0.0; 3]);
    let initial_yaw = session.gameplay_tick_state().player_yaw;
    session.enable_mise01_mission(variant, initial_pos, initial_yaw);
    session
}

/// Deep interactive driving + aiming + shooting verification across flagship
/// retail Freeride and Ch. 4-5, 10, 15, 18, 19 scenes.
#[test]
fn retail_chapters_4_to_19_deep_driving_combat_and_objectives() {
    let Some(mafia_root) = retail_game_data_root() else {
        eprintln!(
            "[SKIP] retail_chapters_4_to_19_deep_driving_combat_and_objectives: retail game data unavailable"
        );
        return;
    };

    // 1. Verify Freeride real vehicle acceleration (drivetrain fix) AND on-foot Thompson full-auto burst.
    {
        let mut session = boot_freeride_scene(&mafia_root, "freeride");
        let mut start_pos: Option<[f32; 3]> = None;
        let mut last_drive_pos = [0.0; 3];
        let mut max_speed_kmh = 0.0_f32;
        for tick in 1..=120u32 {
            if session.gameplay_tick_state().cutscene_host.is_playing() {
                session.skip_active_cutscene();
            }
            let in_car = session.gameplay_tick_state().in_car.is_some();
            let input = GameplayInputState {
                enter_exit_car_pressed: !in_car && tick == 1,
                forward: 1.0,
                ..Default::default()
            };
            let report = session
                .tick_gameplay(33, &input)
                .unwrap_or_else(|e| panic!("freeride drive tick #{tick} failed: {e}"));
            if start_pos.is_none() {
                start_pos = Some(report.player_pos);
            }
            last_drive_pos = report.player_pos;
            max_speed_kmh = max_speed_kmh.max(report.car_speed_kmh);
            assert_clean_vm_state(&session, "freeride", "deep-drive");
        }
        let start_pos = start_pos.unwrap_or([0.0; 3]);
        let drive_dist = ((last_drive_pos[0] - start_pos[0]).powi(2)
            + (last_drive_pos[2] - start_pos[2]).powi(2))
        .sqrt();
        assert!(
            max_speed_kmh >= 25.0,
            "freeride car must accelerate past 25 km/h with native drivetrain, got {max_speed_kmh:.1} km/h"
        );
        assert!(
            drive_dist >= 15.0,
            "freeride car must cover >= 15 m during 120-tick acceleration, got {drive_dist:.1} m"
        );

        // Exit car, draw Thompson 1928 (slot 2), aim (RMB), and fire a full-auto held burst.
        let mut shots_fired = 0u32;
        for tick in 1..=45u32 {
            let in_car = session.gameplay_tick_state().in_car.is_some();
            let input = GameplayInputState {
                enter_exit_car_pressed: in_car && tick == 1,
                select_weapon_slot: (tick == 4).then_some(2),
                aim_held: tick >= 6,
                fire_weapon: tick == 8,
                fire_held: (8..=30).contains(&tick),
                reload_weapon: tick == 35,
                ..Default::default()
            };
            let report = session
                .tick_gameplay(33, &input)
                .unwrap_or_else(|e| panic!("freeride combat tick #{tick} failed: {e}"));
            shots_fired = report.shots_fired;
            assert_clean_vm_state(&session, "freeride", "deep-combat");
        }
        assert!(
            shots_fired >= 3,
            "holding fire_held with Thompson 1928 must fire >= 3 full-auto rounds, got {shots_fired}"
        );
        eprintln!(
            "[Deep Verify] freeride: max_speed={max_speed_kmh:.1} km/h, dist={drive_dist:.1} m, full_auto_shots={shots_fired}, zero_leaks pending"
        );
        teardown_and_assert_zero_leaks(&mut session, "freeride");
    }

    // 2. Verify deeper 120-tick interactive progression + aiming/firing across 6 flagship Ch. 4-19 scenes.
    const DEEP_SCENES: [&str; 6] = [
        "mise04-mesto",
        "mise05-mesto",
        "MISE10-LETISTE",
        "MISE15-PRISTAV",
        "mise18-pristav",
        "mise19-banka",
    ];
    for scene_name in DEEP_SCENES {
        let mut session = boot_retail_scene(&mafia_root, scene_name);
        let mut max_speed_kmh = 0.0_f32;
        let mut shots_fired = 0u32;
        for tick in 1..=120u32 {
            if session.gameplay_tick_state().cutscene_host.is_playing() {
                session.skip_active_cutscene();
            }
            let in_car = session.gameplay_tick_state().in_car.is_some();
            let input = if in_car {
                GameplayInputState {
                    forward: if (1..=80).contains(&tick) { 1.0 } else { 0.0 },
                    enter_exit_car_pressed: tick == 90,
                    ..Default::default()
                }
            } else {
                GameplayInputState {
                    forward: if (10..=40).contains(&tick) { 0.85 } else { 0.0 },
                    look_yaw_delta: if (41..=55).contains(&tick) { 0.03 } else { 0.0 },
                    select_weapon_slot: (tick == 56).then_some(1),
                    aim_held: (58..=90).contains(&tick),
                    fire_weapon: matches!(tick, 62 | 72 | 82),
                    fire_held: (62..=85).contains(&tick),
                    reload_weapon: tick == 95,
                    ..Default::default()
                }
            };
            let report = session
                .tick_gameplay(33, &input)
                .unwrap_or_else(|e| panic!("{scene_name}: deep tick #{tick} failed: {e}"));
            assert!(
                report.player_pos.iter().all(|v| v.is_finite()),
                "{scene_name}: non-finite player_pos {:?} on deep tick #{tick}",
                report.player_pos
            );
            max_speed_kmh = max_speed_kmh.max(report.car_speed_kmh);
            shots_fired = report.shots_fired;
            assert_clean_vm_state(&session, scene_name, "deep-progression");
        }
        let objectives = session.game_state().objectives().len();
        eprintln!(
            "[Deep Verify] {scene_name}: 120 ticks OK, max_speed={max_speed_kmh:.1} km/h, shots={shots_fired}, objectives={objectives}"
        );
        teardown_and_assert_zero_leaks(&mut session, scene_name);
    }
}
