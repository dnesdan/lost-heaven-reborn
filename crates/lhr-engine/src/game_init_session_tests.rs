//! Production `Init` prefix over live session owners with fake backends.
//! Pins native order, unavailable-dependency prefixes and the preserved
//! scalar prefix; actor `GameInit` runs over lists of detectors and boxes
//! only, and scripts and rendering never run.
use super::*;
use crate::game_init_car_tables::{CarTablesOperation, CarTablesOutcome, GameInitCarTablesState};
use crate::mission_load_session::MissionLoadSession;
use crate::native_precision::Pc24PrecisionState;

struct Fixture(std::path::PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "lhr-game-init-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir_all(path.join("missions/mise01")).unwrap();
        Self(path)
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        let path = self.0.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, bytes).unwrap();
    }

    fn session(&self) -> MissionLoadSession {
        let installation = lhr_assets::Installation::open(&self.0).unwrap();
        let mut session =
            MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
        // Open's loading screen reads mafiaIndicators.GetLanguage.
        session
            .install_indicators(crate::indicators::IndicatorsState::constructed(
                crate::indicators::TimerClock {
                    hour: 9,
                    minute: 0,
                    second: 0,
                },
            ))
            .unwrap();
        session
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
    [
        kind.to_le_bytes().as_slice(),
        &u32::try_from(payload.len() + 6).unwrap().to_le_bytes(),
        payload,
    ]
    .concat()
}

fn scene2(body: &[u8]) -> Vec<u8> {
    chunk(0x4c53, &[chunk(1, &[5, 0, 1, 0]), body.to_vec()].concat())
}

fn cache_bytes() -> Vec<u8> {
    fn text(value: &str) -> Vec<u8> {
        [
            (value.len() as u32).to_le_bytes().as_slice(),
            value.as_bytes(),
        ]
        .concat()
    }
    let mut body = text("car.i3d");
    for value in [1f32, 2., 3., 1., 0., 0., 0., 1., 2., 1.] {
        body.extend(value.to_le_bytes());
    }
    body.extend(7u32.to_le_bytes());
    for value in [2f32, 3., 4.] {
        body.extend(value.to_le_bytes());
    }
    let mut part = text("district");
    part.extend([0; 19 * 4]);
    part.extend(chunk(2000, &body));
    let mut root = 1u32.to_le_bytes().to_vec();
    root.extend(chunk(1000, &part));
    chunk(500, &root)
}

fn open_mise01(session: &mut MissionLoadSession) {
    use crate::mission_open_order::{OpenAttempt, OpenResult};
    session.set_open_mission_name("mise01").unwrap();
    session.set_open_configured_volume(0.75).unwrap();
    assert_eq!(OpenAttempt::default().run(session), Ok(OpenResult::Opened));
}

#[test]
fn init_stops_at_first_unowned_step_with_live_prefix_preserved() {
    let fixture = Fixture::new();
    fixture.write("missions/mise01/scene.4ds", &[]);
    fixture.write("missions/mise01/scene2.bin", &scene2(&[]));
    fixture.write("missions/mise01/cache.bin", &cache_bytes());
    let mut session = fixture.session();
    open_mise01(&mut session);
    // The ordered Open probe is not yet a native Scene constructor. Init must
    // stop on the missing live owner after the first two scalar stores.
    assert_eq!(session.scene().unwrap(), None);
    assert_eq!(session.audio().master_gain().unwrap(), 1.0);
    let mut attempt = InitAttempt::default();
    let error = attempt.run(&mut session).unwrap_err();
    match &error {
        InitRunError::Callback(failure) => {
            assert_eq!(failure.step, InitStep::ResetMissionState);
            assert!(
                failure.error.to_string().starts_with("ResetMissionState:"),
                "{}",
                failure.error
            );
        }
        other => panic!("unexpected error: {other:?}"),
    }
    assert_eq!(attempt.last(), Some(InitStep::ResetMissionState));
    // Native stores before the first unowned Scene read are retained. Weather
    // and later sound/AI/UI work must not be silently fabricated.
    assert_eq!(session.game_init_reset_observation(), (false, 0, None, 0),);
    assert_eq!(session.audio().master_gain().unwrap(), 1.0);
    assert_eq!(
        session.reset_game_mission_state_for_init(),
        Err("mission state reset already entered".into())
    );
    assert_eq!(session.game_init_reset_observation().2, None);
    // Unowned steps never ran: police/traffic stay at cleared-statics
    // defaults (17.0/28.0/valid-scream arrive only with their owners).
    assert!(!session.police_init().active());
    assert_eq!(session.police_init().speed_limit(), 0.0);
    assert_eq!(session.police_init().speed_limit_arrest(), 0.0);
    assert!(!session.traffic_flags().taxi_driver_enabled());
    assert!(!session.traffic_flags().player_in_taxi());
    assert!(!session.traffic_flags().valid_scream());
    // The police shift begin after the stopped span never ran: AIManager
    // keeps its constructor state (zero scalars, GAME 0x538760).
    assert_eq!(
        session.ai_manager(),
        &crate::ai_manager::AiManager::default()
    );
    assert!(session.base_cache().is_open());
    assert_eq!(session.read_base_blocks_for_init(), Ok(true));
    let visited = attempt.last().unwrap();
    assert_eq!(visited, InitStep::ResetMissionState);
    assert_eq!(attempt.run(&mut session), Err(InitRunError::AlreadyEntered));
}

#[test]
fn guard_without_open_prefix_reports_its_step() {
    let fixture = Fixture::new();
    let mut session = fixture.session();
    let mut attempt = InitAttempt::default();
    let error = attempt.run(&mut session).unwrap_err();
    match &error {
        InitRunError::Callback(failure) => {
            assert_eq!(failure.step, InitStep::GuardNotInitialized);
            assert!(
                failure
                    .error
                    .to_string()
                    .starts_with("GuardNotInitialized:"),
                "{}",
                failure.error
            );
        }
        other => panic!("unexpected error: {other:?}"),
    }
    assert_eq!(attempt.last(), Some(InitStep::GuardNotInitialized));
}

#[test]
fn police_begin_shift_requires_the_open_prefix_and_keeps_the_manager() {
    let fixture = Fixture::new();
    let mut session = fixture.session();
    session.ai_manager_mut().groups.stage(Vec::new(), 77, 2);
    assert_eq!(
        session.police_begin_shift_for_init(),
        Err("game init requires completed open prefix".into())
    );
    assert_eq!(session.ai_manager().groups.unlock_time(), 77);
    assert_eq!(session.ai_manager().police.unknown_24(), 0);

    fixture.write("missions/mise01/scene.4ds", &[]);
    fixture.write("missions/mise01/scene2.bin", &scene2(&[]));
    fixture.write("missions/mise01/cache.bin", &cache_bytes());
    let mut session = fixture.session();
    open_mise01(&mut session);
    assert_eq!(session.execute(InitStep::PoliceBeginShift), Ok(()));
    assert_eq!(session.ai_manager().groups.unlock_time(), u32::MAX);
    assert_eq!(session.ai_manager().police.unknown_24(), 0x0fff_ffff);
    // The standalone Open driver passes no progress argument, so no loading
    // screen exists and `_show_progress_` is the native no-op.
    assert_eq!(session.load_save_progress().progress, None);
    assert_eq!(session.execute(InitStep::PlayerNavi), Ok(()));
    // Open's inline ResetIntern set intern_load (+0x363c) and cleared
    // intern_loaded; the gate reads it and enters the sector rebuild.
    assert!(session.game_state().intern_load());
    assert!(!session.game_state().intern_loaded());
    {
        use crate::game_housekeeping::SectorLightBackend;
        let stale = crate::frame_transform::FrameKey(u32::MAX - 1);
        let sectors = session.vehicle_sectors_mut();
        sectors.add_sector_for_projector_lights(stale);
        sectors.add_sector_for_sounds(stale);
    }
    // This probe Open built no native Scene: both erases ran, then the
    // primary-sector read stops the walk with nothing registered.
    let error = session.execute(InitStep::VehicleSectors).unwrap_err();
    assert_eq!(
        error.0,
        "VehicleSectors: Init cbEnumSectors: no mission Scene for the primary sector"
    );
    assert!(session.vehicle_sectors().light_sectors().is_empty());
    assert!(session.vehicle_sectors().sound_sectors().is_empty());
}

fn seed_player_statics(session: &mut MissionLoadSession) {
    use crate::script_scheduler::FrameReferenceId;
    let statics = session.player_statics_mut();
    statics.set_player_navi_point(Some(FrameReferenceId::from_existing(5)));
    statics.set_can_car_damage(true);
}

#[test]
fn player_navi_without_a_loading_screen_clears_the_player_statics() {
    let fixture = Fixture::new();
    let mut session = fixture.session();
    seed_player_statics(&mut session);
    let seeded = session.player_statics();
    // Before the Open prefix the step stops before any store.
    assert_eq!(
        session.player_navi_for_init(),
        Err("game init requires completed open prefix".into())
    );
    assert_eq!(session.player_statics(), seeded);

    fixture.write("missions/mise01/scene.4ds", &[]);
    fixture.write("missions/mise01/scene2.bin", &scene2(&[]));
    fixture.write("missions/mise01/cache.bin", &cache_bytes());
    let mut session = fixture.session();
    open_mise01(&mut session);
    seed_player_statics(&mut session);
    assert_eq!(session.execute(InitStep::PlayerNavi), Ok(()));
    // SetPlayerNaviPoint(NULL) at 0x5a09c1, then `can_car_damage = false`.
    assert_eq!(session.player_statics().navi_frame(), None);
    assert!(!session.player_statics().can_car_damage());
    assert_eq!(session.load_save_progress().progress, None);
}

#[test]
fn unpresented_player_navi_with_a_loading_screen_stops_at_its_present() {
    use crate::game_loadsave_lifecycle::LoadProgressScreen;
    let fixture = Fixture::new();
    fixture.write("missions/mise01/scene.4ds", &[]);
    fixture.write("missions/mise01/scene2.bin", &scene2(&[]));
    fixture.write("missions/mise01/cache.bin", &cache_bytes());
    let mut session = fixture.session();
    open_mise01(&mut session);
    let screen = LoadProgressScreen::for_mission_open();
    let original_menu = screen.menu_identity_for_test();
    session.load_save_progress_mut().progress = Some(screen);
    seed_player_statics(&mut session);
    let seeded = session.player_statics();
    let error = session.execute(InitStep::PlayerNavi).unwrap_err();
    // SetProgressGameInit(0.0) runs (an uncreated screen has no bar, the
    // native SetFloat no-op); Present needs the host presentation the
    // unpresented Init has not.
    assert!(
        error.0.starts_with(
            "PlayerNavi: Init _show_progress_(0.0): GM_LoadProgress::Present (GAME 0x5e3d40) needs host presentation"
        ),
        "{error}"
    );
    // The later stores are not reached and the screen stays live.
    assert_eq!(session.player_statics(), seeded);
    let screen = session.load_save_progress().progress.as_ref().unwrap();
    assert_eq!(screen.menu_identity_for_test(), original_menu);
    assert_eq!(screen.title, 0);
    assert_eq!(
        screen.mission_part,
        crate::game_loadsave_lifecycle::MISSION_OPEN_PROGRESS_PART
    );
    assert_eq!(screen.mission_name, None);
    assert!(!screen.uses_native_components().unwrap());
    assert_eq!(
        screen.menu_base_for_test(),
        (None, crate::menu_native_drawing::MENUF_DRAW_PARENT)
    );
    screen
        .with_components_for_test(|menu| {
            assert_eq!(menu, &crate::menu::MenuStack::new());
            Ok(())
        })
        .unwrap();
}

#[test]
fn restart_repeats_prefix_and_unowned_stop() {
    let fixture = Fixture::new();
    fixture.write("missions/mise01/scene.4ds", &[]);
    fixture.write("missions/mise01/scene2.bin", &scene2(&[]));
    fixture.write("missions/mise01/cache.bin", &cache_bytes());
    for _ in 0..2 {
        let mut session = fixture.session();
        open_mise01(&mut session);
        let mut attempt = InitAttempt::default();
        let error = attempt.run(&mut session).unwrap_err();
        assert!(matches!(
            error,
            InitRunError::Callback(InitFailure {
                step: InitStep::ResetMissionState,
                ..
            })
        ));
        assert!(!session.police_init().active());
        assert!(!session.traffic_flags().valid_scream());
    }
}

#[test]
fn mark_initialized_arms_the_guard_against_rerun() {
    let fixture = Fixture::new();
    fixture.write("missions/mise01/scene.4ds", &[]);
    fixture.write("missions/mise01/scene2.bin", &scene2(&[]));
    fixture.write("missions/mise01/cache.bin", &cache_bytes());
    let mut session = fixture.session();
    open_mise01(&mut session);
    session.mark_game_initialized_for_init().unwrap();
    // The guard now reports the already-initialized boundary.
    let err = session.guard_game_init_for_init().unwrap_err();
    assert_eq!(err, "game already initialized");
    assert_eq!(
        session.reset_game_mission_state_for_init(),
        Err("game already initialized".into())
    );
}

fn segments_test_session(fixture: &Fixture) -> MissionLoadSession {
    fixture.write("missions/mise01/scene.4ds", &[]);
    fixture.write("missions/mise01/scene2.bin", &scene2(&[]));
    fixture.write("missions/mise01/cache.bin", &cache_bytes());
    let mut session = fixture.session();
    open_mise01(&mut session);
    session
}

fn segments_test_header(count: u32) -> Vec<u8> {
    let mut bytes = b"AISEG-V1.1-JIPO\0".to_vec();
    bytes.extend(count.to_le_bytes());
    bytes
}

fn segments_test_record(position: [u32; 3], indices: &[u32], data: [u8; 16]) -> Vec<u8> {
    let mut bytes = 4u32.to_le_bytes().to_vec();
    bytes.extend(0x9876_5432u32.to_le_bytes());
    for bits in position {
        bytes.extend(bits.to_le_bytes());
    }
    bytes.extend(u32::try_from(indices.len()).unwrap().to_le_bytes());
    for index in indices {
        bytes.extend(index.to_le_bytes());
    }
    bytes.extend(data);
    bytes
}

#[test]
fn segments_init_uses_the_live_ai_owner_and_terminal_cleanup_clears_it() {
    use crate::game_ai_segments::SegmentsLoadState;
    let fixture = Fixture::new();
    let position = [0x8000_0000, 0x7fc0_1234, 0x3f80_0000];
    let indices = [0, u32::MAX, 7];
    let data = [0xa5; 16];
    let mut bytes = segments_test_header(1);
    bytes.extend(segments_test_record(position, &indices, data));
    fixture.write("missions/mise01/clusters.seg", &bytes);
    let mut session = segments_test_session(&fixture);
    assert_eq!(
        session.ai_manager().segments.state(),
        SegmentsLoadState::Cleared
    );
    assert_eq!(session.segments_load_for_init(), Ok(true));
    let owner = &session.ai_manager().segments;
    assert_eq!(owner.state(), SegmentsLoadState::Loaded);
    assert_eq!(owner.declared_segment_count(), Some(1));
    assert_eq!(owner.num_segments(), 1);
    let segment = owner.get_segment(0).unwrap();
    assert_eq!(segment.flags(), 4);
    assert_eq!(segment.unknown_word(), Some(0x9876_5432));
    assert_eq!(segment.position_bits(), Some(position));
    assert_eq!(segment.indices(), indices);
    assert_eq!(segment.data().unwrap().bytes(), data);
    let counts = session.owned_counts().unwrap();
    assert_eq!(counts.ai_segment_clusters, 1);
    assert_eq!(counts.ai_segments, 1);
    assert_eq!(counts.ai_pending_segments, 0);
    session.ai_manager_mut().game_init_police_begin_shift();
    assert_eq!(
        session
            .ai_manager()
            .segments
            .get_segment(0)
            .unwrap()
            .indices(),
        indices
    );
    session.discard_terminal().unwrap();
    assert_eq!(
        session.ai_manager().segments.state(),
        SegmentsLoadState::Cleared
    );
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn segments_rejected_header_is_false_but_not_an_init_error() {
    use crate::game_ai_segments::SegmentsLoadState;
    let fixture = Fixture::new();
    fixture.write("missions/mise01/clusters.seg", &[0x5a; 16]);
    let mut session = segments_test_session(&fixture);
    assert_eq!(session.segments_load_for_init(), Ok(false));
    assert_eq!(
        session.ai_manager().segments.state(),
        SegmentsLoadState::RejectedHeader
    );
    assert_eq!(session.owned_counts().unwrap().ai_segment_clusters, 1);
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());

    let mut session = segments_test_session(&fixture);
    assert_eq!(session.execute(InitStep::SegmentsLoad), Ok(()));
    assert_eq!(
        session.ai_manager().segments.state(),
        SegmentsLoadState::RejectedHeader
    );
    assert!(session
        .execute(InitStep::CarTables)
        .unwrap_err()
        .0
        .starts_with("CarTables:"));
    session.discard_terminal().unwrap();
}

#[test]
fn segments_missing_file_preserves_initialized_cluster_and_refuses_replay() {
    use crate::game_ai_segments::SegmentsLoadState;
    let fixture = Fixture::new();
    let mut session = segments_test_session(&fixture);
    assert_eq!(session.segments_load_for_init(), Ok(false));
    assert_eq!(
        session.ai_manager().segments.state(),
        SegmentsLoadState::MissingSource
    );
    let counts = session.owned_counts().unwrap();
    assert_eq!(
        (
            counts.ai_segment_clusters,
            counts.ai_segments,
            counts.ai_pending_segments
        ),
        (1, 0, 0)
    );
    fixture.write("missions/mise01/clusters.seg", &segments_test_header(0));
    assert_eq!(
        session.segments_load_for_init(),
        Err("AIManager.segments.Load already entered; no replay".into())
    );
    assert_eq!(session.owned_counts().unwrap(), counts);
    assert_eq!(
        session.ai_manager().segments.state(),
        SegmentsLoadState::MissingSource
    );
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn segments_short_record_keeps_installed_and_pending_prefix_until_cleanup() {
    use crate::game_ai_segments::{SegmentsLoadStage, SegmentsLoadState};
    let fixture = Fixture::new();
    let mut bytes = segments_test_header(2);
    bytes.extend(segments_test_record([1, 2, 3], &[4, 9], [0x17; 16]));
    bytes.extend(4u32.to_le_bytes());
    bytes.extend(0xabcd_1234u32.to_le_bytes());
    bytes.extend(0x9988_7766u32.to_le_bytes());
    fixture.write("missions/mise01/clusters.seg", &bytes);
    let mut session = segments_test_session(&fixture);
    let error = session.execute(InitStep::SegmentsLoad).unwrap_err();
    assert!(
        error
            .0
            .contains("ShortNativeRead { requested: 12, received: 4 }"),
        "{error}"
    );
    let owner = &session.ai_manager().segments;
    assert_eq!(
        owner.state(),
        SegmentsLoadState::Interrupted(SegmentsLoadStage::Position { segment: 1 })
    );
    assert_eq!(owner.declared_segment_count(), Some(2));
    assert_eq!(owner.get_segment(0).unwrap().indices(), [4, 9]);
    assert_eq!(
        owner.pending_segment().unwrap().unknown_word(),
        Some(0xabcd_1234)
    );
    assert_eq!(owner.pending_segment().unwrap().position_bits(), None);
    let counts = session.owned_counts().unwrap();
    assert_eq!(
        (
            counts.ai_segment_clusters,
            counts.ai_segments,
            counts.ai_pending_segments
        ),
        (1, 1, 1)
    );
    session.discard_terminal().unwrap();
    assert_eq!(
        session.ai_manager().segments.state(),
        SegmentsLoadState::Cleared
    );
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn segments_completed_load_is_not_replaced_by_another_init_attempt() {
    let fixture = Fixture::new();
    let mut bytes = segments_test_header(1);
    bytes.extend(segments_test_record([5, 6, 7], &[11], [0x29; 16]));
    fixture.write("missions/mise01/clusters.seg", &bytes);
    let mut session = segments_test_session(&fixture);
    assert_eq!(session.execute(InitStep::SegmentsLoad), Ok(()));
    let counts = session.owned_counts().unwrap();
    fixture.write("missions/mise01/clusters.seg", &segments_test_header(0));
    assert!(session
        .execute(InitStep::SegmentsLoad)
        .unwrap_err()
        .0
        .contains("already entered; no replay"));
    assert_eq!(
        session
            .ai_manager()
            .segments
            .get_segment(0)
            .unwrap()
            .indices(),
        [11]
    );
    assert_eq!(session.owned_counts().unwrap(), counts);
    session.discard_terminal().unwrap();
}

#[test]
fn segments_admission_failure_does_not_consume_the_load_attempt() {
    let fixture = Fixture::new();
    fixture.write("missions/mise01/clusters.seg", &segments_test_header(0));
    let mut session = fixture.session();
    assert_eq!(
        session.segments_load_for_init(),
        Err("game init requires completed open prefix".into())
    );
    assert!(session.ai_manager().segments.clusters().is_empty());
    fixture.write("missions/mise01/scene.4ds", &[]);
    fixture.write("missions/mise01/scene2.bin", &scene2(&[]));
    fixture.write("missions/mise01/cache.bin", &cache_bytes());
    open_mise01(&mut session);
    assert_eq!(session.segments_load_for_init(), Ok(true));
    session.discard_terminal().unwrap();
    let progress = *session.discard_progress();
    assert!(session.segments_load_for_init().is_err());
    assert!(session.ai_manager().segments.clusters().is_empty());
    assert_eq!(session.discard_progress(), &progress);
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

struct CarTablesTestDevice;

impl crate::scene_projection::SceneRenderBackend for CarTablesTestDevice {
    fn render_scene(
        &mut self,
        arena: &crate::model_loading::ModelArena,
        scene: crate::scene_ownership::SceneKey,
    ) -> Result<u32, crate::model_loading::ModelError> {
        assert_eq!(arena.scene_active_camera(scene).unwrap(), None);
        Ok(crate::scene_projection::NOT_INITIALIZED)
    }
}

impl crate::load_scene_callback::LoadingScreenDevice for CarTablesTestDevice {
    fn set_alpha_blend_state(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn present_loading_screen(
        &mut self,
        _: crate::load_scene_callback::LoadingScreenFrame<'_>,
    ) -> Result<(), String> {
        Ok(())
    }
}

fn open_mise01_for_car_tables(fixture: &Fixture, session: &mut MissionLoadSession) {
    open_mise01_for_car_tables_in(fixture, session, &[]);
}

/// [`open_mise01_for_car_tables`] with model cache directories.
fn open_mise01_for_car_tables_in(
    fixture: &Fixture,
    session: &mut MissionLoadSession,
    model_directories: &[&[u8]],
) {
    use crate::game_camera_projection::GameCameraProjection;
    use crate::host_scene_adapters::InspectionScreen;
    use crate::mission_open_order::{OpenAttempt, OpenResult};

    let mut world = b"4DS\0".to_vec();
    world.extend(29u16.to_le_bytes());
    world.extend([0; 8]);
    world.extend(0u16.to_le_bytes());
    world.extend(0u16.to_le_bytes());
    world.push(0);
    fixture.write("missions/mise01/scene.4ds", &world);
    fixture.write("missions/mise01/scene2.bin", &scene2(&[]));
    assert_eq!(
        session.open_source_in_order(
            &mut OpenAttempt::default(),
            "mise01",
            false,
            model_directories,
            GameCameraProjection {
                global_mode: 0,
                screen_flag_46f4: false,
            },
            &mut InspectionScreen {
                size: [800, 600],
                viewport: [0, 0, 800, 600],
            },
            &mut CarTablesTestDevice,
        ),
        Ok(OpenResult::Opened),
        "{:?}",
        session.failure()
    );
    assert!(session.game_state().intern_load());
    assert_car_table_allocations(session, 0);
}

fn assert_car_table_allocations(session: &MissionLoadSession, expected: usize) {
    let counts = session.owned_counts().unwrap();
    assert_eq!(counts.mission_car_heap_allocations, expected);
    assert_eq!(counts.mission_car_table_allocations, expected);
}

fn assert_car_tables(
    session: &MissionLoadSession,
    state: GameInitCarTablesState,
    loader_returns: [Option<bool>; 3],
) {
    assert_eq!(session.init_car_tables().state(), state);
    assert_eq!(session.init_car_tables().loader_returns(), loader_returns);
}

fn assert_car_tables_no_replay(
    session: &mut MissionLoadSession,
    state: GameInitCarTablesState,
    loader_returns: [Option<bool>; 3],
) {
    let counts = session.owned_counts().unwrap();
    let error = session.execute(InitStep::CarTables).unwrap_err();
    assert!(error.0.starts_with("CarTables:"), "{error}");
    assert!(error.0.contains("no replay"), "{error}");
    assert_car_tables(session, state, loader_returns);
    assert_eq!(session.owned_counts().unwrap(), counts);
}

const EMPTY_TYRE_FILE: [u8; 8] = [1, 0, 0, 0, 0, 0, 0, 0];

fn prepare_startup_indicators(fixture: &Fixture, session: &mut MissionLoadSession) {
    fixture.write("tables/version.txt", b"en");
    let mut language = vec![0; 56 + 256 * 2];
    language[..4].copy_from_slice(b"Lang");
    language[4..6].copy_from_slice(b"en");
    fixture.write("tables/lang_en.def", &language);
    session.select_loading_menu_startup_language().unwrap();
    session.create_loading_indicator_assets().unwrap();
}

#[test]
fn startup_definition_intake_refuses_an_already_consumed_navigation_step() {
    let fixture = Fixture::new();
    let mut session = fixture.session();
    prepare_startup_indicators(&fixture, &mut session);
    session.load_navigation_for_open("mise01").unwrap();
    assert!(session
        .read_definition_tables_for_startup()
        .unwrap_err()
        .contains("SessionNotFresh"));
    session.discard_terminal().unwrap();
}

#[test]
fn standalone_open_without_a_scene_cannot_return_to_startup_definitions() {
    use crate::mission_open_order::{OpenAttempt, OpenStep};

    let fixture = Fixture::new();
    let mut session = fixture.session();
    prepare_startup_indicators(&fixture, &mut session);
    session.set_open_mission_name("mise01").unwrap();
    let mut attempt = OpenAttempt::default();
    assert!(attempt.run(&mut session).is_err());
    assert_eq!(attempt.last(), Some(OpenStep::OpenWorld));
    assert!(session.game_state().intern_load());
    assert!(session
        .read_definition_tables_for_startup()
        .unwrap_err()
        .contains("SessionNotFresh"));
    session.discard_terminal().unwrap();
}

#[test]
fn car_tables_use_definitions_retained_before_open_and_load_their_particle_count() {
    use crate::game_definition_tables::DefinitionKind;

    for missing in [None, Some(DefinitionKind::Voices)] {
        let fixture = Fixture::new();
        fixture.write("missions/mise01/clusters.seg", &segments_test_header(0));
        for kind in DefinitionKind::ORDER {
            if Some(kind) != missing {
                fixture.write(kind.path(), &vec![0; kind.stride() + 1]);
            }
        }
        let mut session = fixture.session();
        let early = session.read_definition_tables_for_startup().unwrap_err();
        assert!(early.contains("indicator asset prefix"), "{early}");
        assert_eq!(
            session.startup_definition_count(DefinitionKind::Particles),
            None
        );
        prepare_startup_indicators(&fixture, &mut session);
        assert_eq!(
            session.read_definition_tables_for_startup(),
            Ok(missing.is_none())
        );
        fixture.write(
            DefinitionKind::Materials.path(),
            &vec![0; 257 * DefinitionKind::Materials.stride()],
        );
        fixture.write(DefinitionKind::Particles.path(), &[]);
        assert_eq!(
            session.startup_definition_count(DefinitionKind::Particles),
            Some(1)
        );
        assert!(session
            .read_definition_tables_for_startup()
            .unwrap_err()
            .contains("no replay"));
        open_mise01_for_car_tables(&fixture, &mut session);
        session.segments_load_for_init().unwrap();
        // The retained single record names no model: its cache Open fails,
        // both frames are released and SetParticles publishes one record
        // without an emitter.
        let live = session.owned_counts().unwrap().live_frames;
        assert_eq!(session.execute(InitStep::CarTables), Ok(()));
        let state = GameInitCarTablesState::Complete(CarTablesOutcome::Loaded {
            tyres: false,
            materials: true,
            particles: true,
        });
        let returns = [Some(false), Some(true), Some(true)];
        assert_car_tables(&session, state, returns);
        assert_car_table_allocations(&session, 4);
        assert_eq!(session.owned_counts().unwrap().live_frames, live);
        assert_car_tables_no_replay(&mut session, state, returns);
        session.discard_terminal().unwrap();
        assert_eq!(session.owned_counts().unwrap(), Default::default());
    }
}

#[test]
fn returned_zero_particle_count_completes_car_tables_without_reopening_definitions() {
    use crate::game_definition_tables::DefinitionKind;

    for missing in [
        None,
        Some(DefinitionKind::Particles),
        Some(DefinitionKind::Materials),
    ] {
        let fixture = Fixture::new();
        fixture.write("missions/mise01/clusters.seg", &segments_test_header(0));
        for kind in DefinitionKind::ORDER {
            if Some(kind) != missing {
                let size = if kind == DefinitionKind::Particles {
                    kind.stride() - 1
                } else {
                    kind.stride()
                };
                fixture.write(kind.path(), &vec![0x55; size]);
            }
        }
        let mut session = fixture.session();
        prepare_startup_indicators(&fixture, &mut session);
        assert_eq!(
            session.read_definition_tables_for_startup(),
            Ok(missing.is_none())
        );
        fixture.write(
            DefinitionKind::Particles.path(),
            &vec![0; DefinitionKind::Particles.stride()],
        );
        open_mise01_for_car_tables(&fixture, &mut session);
        assert_eq!(session.segments_load_for_init(), Ok(true));
        assert_eq!(
            session.startup_definition_count(DefinitionKind::Particles),
            Some(0)
        );
        assert_eq!(session.execute(InitStep::CarTables), Ok(()));
        let state = GameInitCarTablesState::Complete(CarTablesOutcome::Loaded {
            tyres: false,
            materials: true,
            particles: true,
        });
        let returns = [Some(false), Some(true), Some(true)];
        assert_car_tables(&session, state, returns);
        assert_car_table_allocations(
            &session,
            if missing == Some(DefinitionKind::Materials) {
                3
            } else {
                4
            },
        );
        assert_car_tables_no_replay(&mut session, state, returns);
        // No wheel animation in the fixture: both Creates return NULL, each
        // after LoadAnimation's one empty ProcessWinMessages drain.
        session
            .select_host_message_pump(crate::host_message_pump::HostMessagePumpMode::NoWindow)
            .unwrap();
        assert_eq!(session.execute(InitStep::HydrantsAndWheels), Ok(()));
        assert_eq!(session.host_message_pump().counts().empty_drains, 2);
        assert_eq!(session.anim_cache_len(), 0);
        // PhysicsClear (which stores anim_preload = true) did not run here,
        // so the gate reads the process-start false: clears and progress.
        assert_eq!(session.execute(InitStep::ShadowModels), Ok(()));
        assert_eq!(session.shadow_models_gate(), Some(false));
        session.discard_terminal().unwrap();
        assert_eq!(session.owned_counts().unwrap(), Default::default());
    }
}

#[test]
fn interrupted_startup_definitions_are_not_admitted_to_car_tables() {
    use crate::game_definition_tables::DefinitionKind;

    let fixture = Fixture::new();
    fixture.write("missions/mise01/clusters.seg", &segments_test_header(0));
    for kind in [DefinitionKind::Items, DefinitionKind::Materials] {
        fixture.write(kind.path(), &vec![0; kind.stride()]);
    }
    std::fs::create_dir(fixture.0.join(DefinitionKind::Particles.path())).unwrap();
    let mut session = fixture.session();
    prepare_startup_indicators(&fixture, &mut session);
    assert!(session.read_definition_tables_for_startup().is_err());
    assert_eq!(
        session.startup_definition_count(DefinitionKind::Particles),
        None
    );
    assert!(session
        .read_definition_tables_for_startup()
        .unwrap_err()
        .contains("no replay"));
    open_mise01_for_car_tables(&fixture, &mut session);
    session.segments_load_for_init().unwrap();
    assert_car_tables_stops_after_tyres(&mut session, false);
}

#[test]
fn car_tables_cannot_start_until_segments_returns() {
    use crate::game_ai_segments::{SegmentsLoadStage, SegmentsLoadState};

    let fixture = Fixture::new();
    fixture.write("tables/tyres.bin", &EMPTY_TYRE_FILE);
    let mut session = fixture.session();
    let counts = session.owned_counts().unwrap();
    let error = session.execute(InitStep::CarTables).unwrap_err();
    assert!(error.0.starts_with("CarTables:"), "{error}");
    assert!(error.0.contains("completed open prefix"), "{error}");
    assert_car_tables(&session, GameInitCarTablesState::Ready, [None; 3]);
    assert_eq!(session.owned_counts().unwrap(), counts);

    prepare_startup_indicators(&fixture, &mut session);
    assert_eq!(session.read_definition_tables_for_startup(), Ok(false));
    open_mise01_for_car_tables(&fixture, &mut session);
    let counts = session.owned_counts().unwrap();
    let error = session.car_tables_for_init().unwrap_err();
    assert!(error.contains("SegmentsLoad"), "{error}");
    assert_car_tables(&session, GameInitCarTablesState::Ready, [None; 3]);
    assert_eq!(session.owned_counts().unwrap(), counts);

    std::fs::create_dir(fixture.0.join("missions/mise01/clusters.seg")).unwrap();
    let error = session.execute(InitStep::SegmentsLoad).unwrap_err();
    assert!(error.0.starts_with("SegmentsLoad:"), "{error}");
    assert!(error.0.contains("failure: Io(Asset("), "{error}");
    assert_eq!(
        session.ai_manager().segments.state(),
        SegmentsLoadState::Interrupted(SegmentsLoadStage::Open)
    );
    let counts = session.owned_counts().unwrap();
    let error = session.execute(InitStep::CarTables).unwrap_err();
    assert!(error.0.starts_with("CarTables:"), "{error}");
    assert!(error.0.contains("SegmentsLoad"), "{error}");
    assert_car_tables(&session, GameInitCarTablesState::Ready, [None; 3]);
    assert_eq!(session.owned_counts().unwrap(), counts);
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

fn assert_car_tables_stops_after_tyres(session: &mut MissionLoadSession, tyres: bool) {
    let error = session.execute(InitStep::CarTables).unwrap_err();
    assert!(error.0.starts_with("CarTables: LoadMaterials:"), "{error}");
    let state = GameInitCarTablesState::Interrupted(CarTablesOperation::LoadMaterials);
    let returns = [Some(tyres), None, None];
    assert_car_tables(session, state, returns);
    assert_car_table_allocations(session, 1);
    assert_car_tables_no_replay(session, state, returns);
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn car_tables_reaches_materials_after_missing_tyres_returns_false() {
    use crate::game_ai_segments::SegmentsLoadState;

    let fixture = Fixture::new();
    fixture.write("missions/mise01/clusters.seg", &segments_test_header(0));
    let mut session = fixture.session();
    open_mise01_for_car_tables(&fixture, &mut session);
    assert_eq!(session.segments_load_for_init(), Ok(true));
    assert_eq!(
        session.ai_manager().segments.state(),
        SegmentsLoadState::Loaded
    );
    assert_car_tables_stops_after_tyres(&mut session, false);
}

#[test]
fn car_tables_reaches_materials_with_empty_tyres_after_rejected_segments_header() {
    use crate::game_ai_segments::SegmentsLoadState;

    let fixture = Fixture::new();
    fixture.write("missions/mise01/clusters.seg", &[0x5a; 16]);
    fixture.write("tables/tyres.bin", &EMPTY_TYRE_FILE);
    let mut session = fixture.session();
    open_mise01_for_car_tables(&fixture, &mut session);
    assert_eq!(session.execute(InitStep::SegmentsLoad), Ok(()));
    assert_eq!(
        session.ai_manager().segments.state(),
        SegmentsLoadState::RejectedHeader
    );
    assert_car_tables_stops_after_tyres(&mut session, true);
}

#[test]
fn car_tables_truncated_tyres_keep_reached_allocations_without_a_return() {
    let fixture = Fixture::new();
    fixture.write("missions/mise01/clusters.seg", &segments_test_header(0));
    let mut tyres = Vec::new();
    for word in [1u32, 1, 0] {
        tyres.extend(word.to_le_bytes());
    }
    tyres.extend([0; 32]);
    for word in [0u32, 1, 0, 72] {
        tyres.extend(word.to_le_bytes());
    }
    tyres.extend([0xaa, 0xbb]);
    fixture.write("tables/tyres.bin", &tyres);
    let mut session = fixture.session();
    open_mise01_for_car_tables(&fixture, &mut session);
    assert_eq!(session.execute(InitStep::SegmentsLoad), Ok(()));
    let error = session.execute(InitStep::CarTables).unwrap_err();
    assert!(error.0.starts_with("CarTables: LoadTyres:"), "{error}");
    assert!(
        error
            .0
            .contains("ShortRead { field: Payload, expected: 72, actual: 2 }"),
        "{error}"
    );
    let state = GameInitCarTablesState::Interrupted(CarTablesOperation::LoadTyres);
    assert_car_tables(&session, state, [None; 3]);
    assert_car_table_allocations(&session, 3);

    fixture.write("tables/tyres.bin", &EMPTY_TYRE_FILE);
    assert_car_tables_no_replay(&mut session, state, [None; 3]);
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn car_tables_skips_with_intern_load_clear_after_segments_returns() {
    let fixture = Fixture::new();
    fixture.write("missions/mise01/scene2.bin", &scene2(&[]));
    fixture.write("missions/mise01/clusters.seg", &segments_test_header(0));
    let mut session = fixture.session();
    session.set_open_mission_name("mise01").unwrap();
    assert!(session.open_bin_probe_for_open("mise01").unwrap());
    session.mark_open_mission_opened().unwrap();
    assert!(!session.game_state().intern_load());

    assert_eq!(session.segments_load_for_init(), Ok(true));
    let counts = session.owned_counts().unwrap();
    assert_eq!(session.car_tables_for_init(), Ok(CarTablesOutcome::Skipped));
    let state = GameInitCarTablesState::Complete(CarTablesOutcome::Skipped);
    assert_car_tables(&session, state, [None; 3]);
    assert_car_table_allocations(&session, 0);
    assert_eq!(session.owned_counts().unwrap(), counts);
    assert_car_tables_no_replay(&mut session, state, [None; 3]);
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

fn five_ds(end_time: u16) -> Vec<u8> {
    // One frame `volant` with an empty rotation track.
    let mut payload = Vec::new();
    payload.extend(1u16.to_le_bytes());
    payload.extend(end_time.to_le_bytes());
    payload.extend(12u32.to_le_bytes());
    payload.extend(20u32.to_le_bytes());
    payload.extend(b"volant\0\0");
    payload.extend([4, 0, 0, 0, 0, 0, 0, 0]);
    let mut out = b"5DS\0".to_vec();
    out.extend(20u16.to_le_bytes());
    out.extend([0; 8]);
    out.extend((payload.len() as i32).to_le_bytes());
    out.extend(payload);
    out
}

/// [`session_after_car_tables_without_pump`] hosted without a window: the
/// headless probe's empty `ProcessWinMessages` drains.
fn session_after_car_tables(fixture: &Fixture) -> MissionLoadSession {
    session_after_car_tables_in(fixture, &[])
}

/// [`session_after_car_tables`] with model cache directories.
fn session_after_car_tables_in(
    fixture: &Fixture,
    model_directories: &[&[u8]],
) -> MissionLoadSession {
    use crate::host_message_pump::HostMessagePumpMode;
    let mut session = session_after_car_tables_without_pump_in(fixture, model_directories);
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();
    session
}

/// A session whose `Init` has returned from `CarTables`, the steps before
/// it run in order, with no host message-pump mode selected.
fn session_after_car_tables_without_pump(fixture: &Fixture) -> MissionLoadSession {
    session_after_car_tables_without_pump_in(fixture, &[])
}

fn session_after_car_tables_without_pump_in(
    fixture: &Fixture,
    model_directories: &[&[u8]],
) -> MissionLoadSession {
    use crate::game_definition_tables::DefinitionKind;
    fixture.write("missions/mise01/clusters.seg", &segments_test_header(0));
    for kind in DefinitionKind::ORDER {
        // No complete particle record: LoadParticles needs no model.
        let size = if kind == DefinitionKind::Particles {
            kind.stride() - 1
        } else {
            kind.stride()
        };
        fixture.write(kind.path(), &vec![0x55; size]);
    }
    let mut session = fixture.session();
    prepare_startup_indicators(fixture, &mut session);
    assert_eq!(session.read_definition_tables_for_startup(), Ok(true));
    open_mise01_for_car_tables_in(fixture, &mut session, model_directories);
    assert_eq!(session.segments_load_for_init(), Ok(true));
    assert_eq!(session.execute(InitStep::CarTables), Ok(()));
    // PhysicsClear's `anim_preload = true`, which this shortened order skips.
    session.game_inline_mut().set_anim_preload(true);
    session
}

#[test]
fn hydrants_and_wheels_reads_both_wheel_times_through_the_anim_cache() {
    let fixture = Fixture::new();
    fixture.write("anims/AutoRidicVolant.5ds", &five_ds(10));
    fixture.write("anims/FormuleVolant.5ds", &five_ds(7));
    let mut session = session_after_car_tables(&fixture);
    assert_eq!(session.game_state().wheel_anim_time(), 0.0);
    assert_eq!(session.execute(InitStep::HydrantsAndWheels), Ok(()));
    // (float)GetEndTime(): end_time * 40 ms.
    assert_eq!(session.game_state().wheel_anim_time(), 400.0);
    assert_eq!(session.game_state().wheel_anim_time_formula(), 280.0);
    // Init released its references; the cache keeps both sets.
    assert_eq!(session.anim_cache_len(), 2);
    assert_eq!(session.owned_counts().unwrap().animation_sets, 2);
    // One LoadAnimation per wheel (one Anims\ directory, each a miss), each
    // with its one ProcessWinMessages: two empty drains without a window.
    assert_eq!(
        session.host_message_pump().counts(),
        crate::host_message_pump::HostMessagePumpCounts {
            empty_drains: 2,
            not_pumped_one_shot_window: 0
        }
    );
    assert!(session.game_lists().driver_men.is_empty());
    assert!(session.using_object().objects().is_empty());
    // The gate is set and no `.6ds` is installed: all 43 AddShadowModel
    // calls push a shadow whose Open reported I3DERR_NOFILE.
    assert_eq!(session.execute(InitStep::ShadowModels), Ok(()));
    assert_eq!(session.shadow_models_gate(), Some(true));
    let (shadow_temp, results) = session.shadow_models();
    assert_eq!(shadow_temp.len(), 43);
    assert!(results.iter().all(|&word| word == 0x8000_0001));
    let counts = session.owned_counts().unwrap();
    assert_eq!((counts.shadow_models, counts.shadow_visuals), (43, 43));
    // Terminal disposal destructs the anim cache, deleting both sets, and
    // DoneIntern's release frees every shadow frame and visual.
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn shadow_models_open_installed_6ds_files_and_disposal_releases_them() {
    use crate::frame_transform::FrameKey;
    let fixture = Fixture::new();
    fixture.write(
        "models/ShadowManHIGH.6ds",
        &crate::shadow_def_store::tests::six_ds(),
    );
    fixture.write(
        "models/alfaS.6ds",
        &crate::shadow_def_store::tests::six_ds(),
    );
    // Short files failing their header checks: FILECORRUPTED after the id,
    // BADVERSION after the version, each still pushed.
    fixture.write("models/ShadowGirlHIGH.6ds", b"7DS\0\x02\0");
    fixture.write("models/ShadowMan.6ds", b"6DS\0\x03\0\x01");
    let mut session = session_after_car_tables(&fixture);
    assert_eq!(session.execute(InitStep::HydrantsAndWheels), Ok(()));
    let frames_before = session.owned_counts().unwrap().live_frames;
    assert_eq!(session.execute(InitStep::ShadowModels), Ok(()));
    let (shadow_temp, results) = session.shadow_models();
    let names: Vec<&[u8]> = shadow_temp
        .iter()
        .map(|entry| entry.name.as_deref().unwrap())
        .collect();
    let expected: Vec<&[u8]> = crate::game_housekeeping::INIT_SHADOW_MODELS
        .iter()
        .map(|(_, name)| name.strip_prefix("models\\").unwrap().as_bytes())
        .collect();
    assert_eq!(names, expected);
    assert_eq!(results[0], 0);
    assert_eq!(results[1], 0x8000_000a);
    assert_eq!(results[2], 0x8000_0013);
    assert_eq!(results[4], 0);
    assert_eq!(results.iter().filter(|&&word| word == 0).count(), 2);
    assert_eq!(
        results.iter().filter(|&&word| word == 0x8000_0001).count(),
        39
    );
    let models: Vec<FrameKey> = shadow_temp.iter().map(|entry| entry.model).collect();
    let arena = session.arena();
    let loaded = arena.shadow_def_of(models[0]).unwrap().unwrap();
    assert_eq!(loaded.parts[0].name, b"door");
    assert_eq!(loaded.verts.len(), 2);
    // A missing file leaves Open's empty definition.
    let missing = arena.shadow_def_of(models[1]).unwrap().unwrap();
    assert!(missing.verts.is_empty() && missing.parts.is_empty());
    // AddShadowModel links the shadows nowhere.
    assert!(models
        .iter()
        .all(|&model| arena.links(model).unwrap().parent.is_none()));
    assert_eq!(
        session.owned_counts().unwrap().live_frames,
        frames_before + 43
    );
    // The step runs once: a second entry would push the 43 again.
    let error = session.execute(InitStep::ShadowModels).unwrap_err();
    assert!(error.0.contains("already entered; no replay"), "{error}");
    assert_eq!(session.shadow_models().0.len(), 43);
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn hydrants_and_wheels_without_a_pump_mode_refuses_before_any_effect() {
    use crate::game_housekeeping::HydrantEntry;
    use crate::host_message_pump::HostMessagePumpMode;
    let fixture = Fixture::new();
    fixture.write("anims/AutoRidicVolant.5ds", &five_ds(10));
    let mut session = session_after_car_tables_without_pump(&fixture);
    let hydrant = HydrantEntry {
        particle: 4,
        frame: None,
    };
    session.game_lists_mut().hydrants.push(hydrant);
    let error = session.execute(InitStep::HydrantsAndWheels).unwrap_err();
    assert!(
        error
            .0
            .contains("IGraph::ProcessWinMessages (LS3DF 0x1006ca40): no host message pump mode"),
        "{error}"
    );
    // Refused before DelAllHydrants and the anim cache: nothing ran.
    assert_eq!(session.game_lists().hydrants, vec![hydrant]);
    assert_eq!(session.anim_cache_len(), 0);
    assert_eq!(session.host_message_pump().counts(), Default::default());
    // The step was not consumed: with a mode selected it runs once.
    session.game_lists_mut().hydrants.clear();
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();
    assert_eq!(session.execute(InitStep::HydrantsAndWheels), Ok(()));
    assert_eq!(session.game_state().wheel_anim_time(), 400.0);
    let error = session.execute(InitStep::HydrantsAndWheels).unwrap_err();
    assert!(error.0.contains("already entered; no replay"), "{error}");
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn hydrants_and_wheels_clears_dabing_lists_and_resets_wheel_times() {
    use crate::game_housekeeping::DriverManEntry;
    use crate::using_object::UsingObjects;
    // No wheel animation: both Creates return NULL, so only the reset
    // stores can bring the seeded times back to 0.
    let fixture = Fixture::new();
    let mut session = session_after_car_tables(&fixture);
    session.dabing_mut().attach_data(3, vec![7, 8]).unwrap();
    session.game_lists_mut().driver_men.push(DriverManEntry {
        model: 5,
        car: 6,
        anim: 1,
        formula: true,
    });
    *session.using_object_mut() = UsingObjects::with_entries(Vec::new(), vec![2000, 2001]);
    session.game_inline_mut().set_wheel_anim_time(120);
    session.game_inline_mut().set_wheel_anim_time_formula(160);
    assert_eq!(session.game_state().wheel_anim_time(), 120.0);
    assert_eq!(session.execute(InitStep::HydrantsAndWheels), Ok(()));
    // DabingInit.
    assert_eq!(session.dabing().channel(3).unwrap().data_words, None);
    // ClearInvalidItems and the driver_men erase.
    assert!(session.using_object().invalid_items().is_empty());
    assert!(session.game_lists().driver_men.is_empty());
    // Both wheel times stored 0 before the Creates.
    assert_eq!(session.game_state().wheel_anim_time(), 0.0);
    assert_eq!(session.game_state().wheel_anim_time_formula(), 0.0);
    assert_eq!(session.anim_cache_len(), 0);
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn shadow_models_with_the_gate_clear_empties_the_shadow_items() {
    use crate::game_housekeeping::ShadowItem;
    let fixture = Fixture::new();
    let mut session = session_after_car_tables(&fixture);
    assert_eq!(session.execute(InitStep::HydrantsAndWheels), Ok(()));
    // NOANIMPRELOAD's store.
    session.game_inline_mut().set_anim_preload(false);
    let lists = session.game_lists_mut();
    lists.shadow_items.push(ShadowItem { dist: 1.0 });
    lists.car_shadow_items.push(ShadowItem { dist: 2.0 });
    // No loading screen: `_show_progress_(0.1f)` skips its gate.
    assert_eq!(session.execute(InitStep::ShadowModels), Ok(()));
    assert_eq!(session.shadow_models_gate(), Some(false));
    assert!(session.game_lists().shadow_items.is_empty());
    assert!(session.game_lists().car_shadow_items.is_empty());
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn a_shadow_model_host_fault_keeps_the_created_frame_for_disposal() {
    let fixture = Fixture::new();
    let mut truncated = crate::shadow_def_store::tests::six_ds();
    truncated.truncate(truncated.len() - 3);
    fixture.write("models/ShadowManHIGH.6ds", &truncated);
    let mut session = session_after_car_tables(&fixture);
    assert_eq!(session.execute(InitStep::HydrantsAndWheels), Ok(()));
    let error = session.execute(InitStep::ShadowModels).unwrap_err();
    assert!(
        error.0.starts_with(
            "ShadowModels: C_game::AddShadowModel(models\\ShadowManHIGH.i3d): I3D_shadow::Open"
        ) && error.0.contains("short read"),
        "{error}"
    );
    // Stopped inside the first call: nothing listed, its frame still live.
    assert!(session.shadow_models().0.is_empty());
    let counts = session.owned_counts().unwrap();
    assert_eq!((counts.shadow_models, counts.shadow_visuals), (0, 1));
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn unpresented_shadow_models_with_a_loading_screen_stops_at_present_after_the_clears() {
    use crate::game_housekeeping::ShadowItem;
    use crate::game_loadsave_lifecycle::LoadProgressScreen;
    let fixture = Fixture::new();
    let mut session = session_after_car_tables(&fixture);
    assert_eq!(session.execute(InitStep::HydrantsAndWheels), Ok(()));
    session.game_inline_mut().set_anim_preload(false);
    session
        .game_lists_mut()
        .shadow_items
        .push(ShadowItem { dist: 1.0 });
    session.load_save_progress_mut().progress = Some(LoadProgressScreen::for_mission_open());
    let error = session.execute(InitStep::ShadowModels).unwrap_err();
    assert!(
        error.0.starts_with(
            "ShadowModels: Init _show_progress_(0.1): GM_LoadProgress::Present (GAME 0x5e3d40) needs host presentation"
        ),
        "{error}"
    );
    // Native order: the clears precede the progress mark.
    assert!(session.game_lists().shadow_items.is_empty());
    session.load_save_progress_mut().progress = None;
    session.discard_terminal().unwrap();
}

#[test]
fn listed_hydrants_and_using_objects_stop_init_with_their_lists_kept() {
    use crate::game_housekeeping::HydrantEntry;
    use crate::script_scheduler::FrameReferenceId;
    use crate::using_object::{UsingObjectEntry, UsingObjectId, UsingObjects, USINGF_FRAME};
    let fixture = Fixture::new();
    fixture.write("anims/AutoRidicVolant.5ds", &five_ds(10));
    let mut session = session_after_car_tables(&fixture);
    let hydrant = HydrantEntry {
        particle: 4,
        frame: None,
    };
    session.game_lists_mut().hydrants.push(hydrant);
    let error = session.execute(InitStep::HydrantsAndWheels).unwrap_err();
    assert!(
        error
            .0
            .contains("C_effects::DestroyParticle(4) has no session owner"),
        "{error}"
    );
    assert_eq!(session.game_lists().hydrants, vec![hydrant]);
    assert_eq!(session.anim_cache_len(), 0);
    session.discard_terminal().unwrap();

    let fixture = Fixture::new();
    fixture.write("anims/AutoRidicVolant.5ds", &five_ds(10));
    let mut session = session_after_car_tables(&fixture);
    let entries = vec![UsingObjectEntry {
        object: UsingObjectId::Allocated(1),
        flags: USINGF_FRAME,
        frame: Some(FrameReferenceId::from_existing(9)),
    }];
    *session.using_object_mut() = UsingObjects::with_entries(entries.clone(), vec![2000]);
    let error = session.execute(InitStep::HydrantsAndWheels).unwrap_err();
    assert!(error.0.contains("C_game::InvalidateFrame"), "{error}");
    assert_eq!(session.using_object().objects(), &entries[..]);
    // ClearInvalidItems and the wheel times are not reached.
    assert_eq!(session.using_object().invalid_items(), &[2000]);
    assert_eq!(session.anim_cache_len(), 0);
    // The partial stop is never replayed.
    let error = session.execute(InitStep::HydrantsAndWheels).unwrap_err();
    assert!(error.0.contains("already entered; no replay"), "{error}");
    assert_eq!(session.using_object().objects(), &entries[..]);
    // A listed object is an owner disposal counts; the staged entry names no
    // real object or frame, so the test drops it before disposal.
    *session.using_object_mut() = UsingObjects::default();
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

/// A session whose `Init` has returned from `ShadowModels`.
fn session_after_shadow_models(fixture: &Fixture) -> MissionLoadSession {
    session_after_shadow_models_in(fixture, &[])
}

fn session_after_shadow_models_in(
    fixture: &Fixture,
    model_directories: &[&[u8]],
) -> MissionLoadSession {
    let mut session = session_after_car_tables_in(fixture, model_directories);
    assert_eq!(session.execute(InitStep::HydrantsAndWheels), Ok(()));
    assert_eq!(session.execute(InitStep::ShadowModels), Ok(()));
    session
}

/// A dummy frame at `pos` looking along `dir`, owned by the actor (its
/// destructor releases it).
fn give_actor_frame(
    session: &mut MissionLoadSession,
    actor: crate::script_scheduler::ActorReferenceId,
    pos: [f32; 3],
    dir: [f32; 3],
) -> crate::frame_transform::FrameKey {
    let (content, arena) = session.content_and_arena_mut_for_test();
    let key = arena.create_dummy_frame().unwrap();
    arena.set_frame_position(key, pos).unwrap();
    arena.set_frame_direction(key, dir, 0.0).unwrap();
    let state = content.actors.world.base_state_mut_for_test(actor);
    state.frame = Some(arena.lookup_reference(key));
    state.release_frame = 1;
    key
}

fn active_camera(session: &MissionLoadSession) -> Option<crate::frame_camera::CameraKey> {
    let scene = session.scene().unwrap().unwrap();
    session.arena().scene_active_camera(scene).unwrap()
}

#[test]
fn player_select_runs_the_span_over_the_mission_actors() {
    use crate::actor_world::ActorSource;
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    let camera = active_camera(&session).expect("Open leaves an active camera");
    let (content, _) = session.content_and_arena_mut_for_test();
    let first = content.create_mission_actor_for_test(2);
    let car_a = content.create_mission_actor_for_test(4);
    let door = content.create_mission_actor_for_test(6);
    let second = content.create_mission_actor_for_test(2);
    let car_b = content.create_mission_actor_for_test(4);
    let cutscene = content.create_mission_actor_for_test(2);
    content.actors.world.base_state_mut_for_test(cutscene).flags |= 0x10;
    content
        .actors
        .world
        .door_mut_for_test(door)
        .stage_links_for_test(0x45, 7, 9);
    give_actor_frame(&mut session, first, [1.0, 2.0, 3.0], [1.0, 0.0, 0.0]);
    // A non-axis direction whose row 2 the binary's square order
    // (y*y + z*z) + x*x normalizes one ulp away from the source order.
    let frame = give_actor_frame(
        &mut session,
        second,
        [0.25, -1.0, 0.25],
        [0.75, -0.5, 0.9375],
    );
    // A translated, rotated parent tells GetWorldPos (player_pos) from
    // GetPos, and GetDir from GetWorldDir (the camera block).
    let (_, arena) = session.content_and_arena_mut_for_test();
    let parent = arena.create_dummy_frame().unwrap();
    arena.set_frame_position(parent, [100.0, 0.0, 0.0]).unwrap();
    arena
        .set_frame_direction(parent, [1.0, 0.0, 1.0], 0.0)
        .unwrap();
    arena.graph.link_to(frame, Some(parent)).unwrap();
    give_actor_frame(&mut session, cutscene, [50.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline_mut().set_act_state_changed(true);
    session.game_inline_mut().set_player_speed(3.5);
    let (_, arena) = session.content_and_arena_mut_for_test();
    assert_ne!(
        arena.frame_local_direction(camera.frame()).unwrap(),
        [1.0, 0.0, 0.0]
    );
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));

    // The last player without ACTF_CUTSCENE.
    let state = session.game_state();
    assert_eq!(state.get_player(), Some(second));
    assert_eq!(state.camera_human(), Some(second));
    assert_eq!(state.player_speed(), 0.0);
    assert!(!state.act_state_changed());
    // GetWorldPos through the rotated parent: about [100 + 0.5/sqrt2, -1,
    // 0].
    let player_pos = state.player_pos();
    assert_eq!(
        player_pos.map(f32::to_bits),
        [1120449796, 3212836864, 3003121664]
    );
    // RadarAddCar from the last car to the first, opaque white.
    let rows = session.indicators().unwrap().radar_cars();
    assert_eq!(
        rows.iter()
            .map(|row| (row.car, row.color))
            .collect::<Vec<_>>(),
        vec![(car_b, 0xffff_ffff), (car_a, 0xffff_ffff)]
    );
    // The camera behind the player: his local pos - (dir + dir), y + 2,
    // facing his direction.
    // GetDir normalizes the player's row 2 as (y*y + z*z) + x*x to
    // [1058251139, 3200571225, 1060669925]; the source order would give
    // [1058251138, 3200571223, 1060669924] and move x and z of the camera
    // position ([3211215620, 1071803308, 3214445028]).
    // `dir + dir` is subtracted from GetPos (not GetWorldPos) and 2.0 added
    // to y alone.
    let (_, arena) = session.content_and_arena_mut_for_test();
    assert_eq!(
        arena
            .frame_local_position(camera.frame())
            .unwrap()
            .map(f32::to_bits),
        [3211215622, 1071803308, 3214445029]
    );
    // SetDir(GetDir, 0): the camera faces the player's local direction (its
    // own row 2 read back through SetDir's quaternion), not his world
    // direction (about [0.917, -0.384, 0.102] under the rotated parent).
    assert_eq!(
        arena
            .frame_local_direction(camera.frame())
            .unwrap()
            .map(f32::to_bits),
        [1058251137, 3200571226, 1060669925]
    );
    // C_don_ocas: a base actor of type 0x13, globally registered, in no
    // mission list.
    let don_ocas = session.game_state().don_ocas().expect("new C_don_ocas");
    let world = &session.loader().unwrap().content.actors.world;
    assert_eq!(world.state(don_ocas).unwrap().actor_type(), 0x13);
    assert!(world.is_global_actor(Some(don_ocas)));
    assert!(!world.source(ActorSource::Primary).contains(&Some(don_ocas)));
    // ResetLinks.
    let door_state = world.door(door).unwrap();
    assert_eq!(door_state.door_flags(), 0);
    assert!(door_state.links_null());
    // The pedestrian statics: visible, nothing to forget.
    assert!(session.traffic_generator().tick().all_visible());
    let report = session.player_select().unwrap();
    assert_eq!(
        report.player_candidates,
        vec![(first, false), (second, false), (cutscene, true)]
    );
    assert!(report.traffic_visibility_changed);
    assert_eq!(report.doors_reset, vec![door]);
    // The step runs once.
    let error = session.execute(InitStep::PlayerSelect).unwrap_err();
    assert!(error.0.contains("already entered; no replay"), "{error}");
    let error = session.execute(InitStep::ActorsGameInit).unwrap_err();
    assert!(error.0.starts_with("ActorsGameInit:"), "{error}");
    // The test's parent frame goes before disposal; the actors' frames
    // go with their actors.
    let (_, arena) = session.content_and_arena_mut_for_test();
    arena.graph.link_to(frame, None).unwrap();
    arena.release(parent).unwrap();
    // Terminal disposal deletes the don_ocas with the mission actors and
    // clears the game's slots naming them.
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
    assert_eq!(session.game_state().don_ocas(), None);
    assert_eq!(session.game_state().get_player(), None);
    assert_eq!(session.game_state().camera_human(), None);
    assert_eq!(session.indicators().unwrap().radar_car_count(), 0);
}

#[test]
fn player_select_without_a_player_reads_the_camera_position() {
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    let camera = active_camera(&session).expect("Open leaves an active camera");
    // A translated parent tells the camera's GetWorldPos from its GetPos.
    let (_, arena) = session.content_and_arena_mut_for_test();
    arena
        .set_frame_position(camera.frame(), [5.0, 6.0, 7.0])
        .unwrap();
    let home = arena.graph.frame_parent_key(camera.frame()).unwrap();
    let parent = arena.create_dummy_frame().unwrap();
    arena.set_frame_position(parent, [-40.0, 3.0, 0.5]).unwrap();
    arena.graph.link_to(camera.frame(), Some(parent)).unwrap();
    assert_eq!(
        arena.frame_local_position(camera.frame()).unwrap(),
        [5.0, 6.0, 7.0]
    );
    let before = arena.frame_world_position(camera.frame()).unwrap();
    assert_eq!(before, [-35.0, 9.0, 7.5]);
    let (content, _) = session.content_and_arena_mut_for_test();
    // Only a cutscene's player: no player.
    let cutscene = content.create_mission_actor_for_test(2);
    content.actors.world.base_state_mut_for_test(cutscene).flags |= 0x10;
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    let state = session.game_state();
    assert_eq!(state.get_player(), None);
    assert_eq!(state.camera_human(), None);
    assert_eq!(state.player_pos(), before);
    assert_eq!(session.player_select().unwrap().camera_behind, None);
    // The test's parent goes before disposal.
    let (_, arena) = session.content_and_arena_mut_for_test();
    arena.graph.link_to(camera.frame(), home).unwrap();
    arena.release(parent).unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn player_select_refuses_a_frameless_player_before_any_effect() {
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    assert!(active_camera(&session).is_some());
    let (content, _) = session.content_and_arena_mut_for_test();
    let player = content.create_mission_actor_for_test(2);
    content.create_mission_actor_for_test(4);
    let camera = active_camera(&session).unwrap();
    let (_, arena) = session.content_and_arena_mut_for_test();
    let camera_pose = (
        arena.frame_local_position(camera.frame()).unwrap(),
        arena.frame_local_direction(camera.frame()).unwrap(),
    );
    let stale = crate::script_scheduler::ActorReferenceId::from_existing(77);
    let state = session.game_inline_mut();
    state.set_player(Some(stale));
    state.set_player_pos([1.0, 2.0, 3.0]);
    state.set_player_speed(3.5);
    state.set_act_state_changed(true);
    let error = session.execute(InitStep::PlayerSelect).unwrap_err();
    assert!(error.0.contains("NULL dereference"), "{error}");
    // Nothing ran: the game's stores, the radar, the camera, don_ocas and
    // the traffic visibility are as they were.
    let state = session.game_state();
    assert_eq!(state.get_player(), Some(stale));
    assert_eq!(state.player_pos(), [1.0, 2.0, 3.0]);
    assert_eq!(state.player_speed(), 3.5);
    assert!(state.act_state_changed());
    let (_, arena) = session.content_and_arena_mut_for_test();
    assert_eq!(
        (
            arena.frame_local_position(camera.frame()).unwrap(),
            arena.frame_local_direction(camera.frame()).unwrap(),
        ),
        camera_pose
    );
    assert_eq!(session.indicators().unwrap().radar_car_count(), 0);
    assert_eq!(session.game_state().don_ocas(), None);
    assert!(!session.traffic_generator().tick().all_visible());
    // The step was not consumed: with the frame owned it runs once.
    give_actor_frame(&mut session, player, [0.0; 3], [0.0, 0.0, 1.0]);
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    assert_eq!(session.game_state().get_player(), Some(player));
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

/// The observable state `PlayerSelect` writes, to show a refusal left it.
fn player_select_effects_snapshot(
    session: &mut MissionLoadSession,
    camera: crate::frame_camera::CameraKey,
) -> impl PartialEq + std::fmt::Debug {
    let state = session.game_state();
    let game = (
        state.get_player(),
        state.camera_human(),
        state.player_pos(),
        state.player_speed(),
        state.act_state_changed(),
        state.don_ocas(),
    );
    let radar = session.indicators().unwrap().radar_car_count();
    let visible = session.traffic_generator().tick().all_visible();
    let (content, arena) = session.content_and_arena_mut_for_test();
    let actors = content
        .actors
        .world
        .source(crate::actor_world::ActorSource::Primary)
        .len();
    let pose = (
        arena.frame_local_position(camera.frame()).unwrap(),
        arena.frame_local_direction(camera.frame()).unwrap(),
    );
    (
        game,
        radar,
        visible,
        actors,
        pose,
        session.owned_counts().unwrap(),
    )
}

#[test]
fn player_select_refuses_a_door_not_ready_or_stopped_content_before_any_effect() {
    use crate::actor_world::ActorPhase;
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    let camera = active_camera(&session).unwrap();
    let (content, _) = session.content_and_arena_mut_for_test();
    let player = content.create_mission_actor_for_test(2);
    let car = content.create_mission_actor_for_test(4);
    let door = content.create_mission_actor_for_test(6);
    content
        .actors
        .world
        .door_mut_for_test(door)
        .stage_links_for_test(0x45, 7, 9);
    give_actor_frame(&mut session, player, [1.0, 2.0, 3.0], [0.0, 0.0, 1.0]);
    let stale = crate::script_scheduler::ActorReferenceId::from_existing(77);
    session.game_inline_mut().set_player(Some(stale));
    session.game_inline_mut().set_player_speed(3.5);
    session.game_inline_mut().set_act_state_changed(true);
    let before = player_select_effects_snapshot(&mut session, camera);

    // A door that is not ready (here: mid-load).
    let (content, _) = session.content_and_arena_mut_for_test();
    content
        .actors
        .world
        .set_phase_for_test(door, ActorPhase::Loading);
    let error = session.execute(InitStep::PlayerSelect).unwrap_err();
    assert!(
        error.0.contains("ACTOR_DOOR 2 is not ready (Loading)"),
        "{error}"
    );
    assert_eq!(player_select_effects_snapshot(&mut session, camera), before);
    let world = &session.loader().unwrap().content.actors.world;
    assert!(!world.door(door).unwrap().links_null());

    // Content that stopped (no new C_don_ocas).
    let (content, _) = session.content_and_arena_mut_for_test();
    content
        .actors
        .world
        .set_phase_for_test(door, ActorPhase::Ready);
    content.set_stopped_for_test(true);
    let error = session.execute(InitStep::PlayerSelect).unwrap_err();
    assert!(
        error.0.contains("mission content is stopped or terminal"),
        "{error}"
    );
    assert_eq!(player_select_effects_snapshot(&mut session, camera), before);

    // Neither refusal consumed the step.
    let (content, _) = session.content_and_arena_mut_for_test();
    content.set_stopped_for_test(false);
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    assert_eq!(session.game_state().get_player(), Some(player));
    assert_eq!(session.player_select().unwrap().radar_cars, vec![car]);
    assert_eq!(session.player_select().unwrap().doors_reset, vec![door]);
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn player_select_stopped_partway_keeps_its_effects_and_disposal_clears_them() {
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    let camera = active_camera(&session).unwrap();
    let (content, _) = session.content_and_arena_mut_for_test();
    let player = content.create_mission_actor_for_test(2);
    let car = content.create_mission_actor_for_test(4);
    let door = content.create_mission_actor_for_test(6);
    content
        .actors
        .world
        .door_mut_for_test(door)
        .stage_links_for_test(0x45, 7, 9);
    give_actor_frame(&mut session, player, [1.0, 2.0, 3.0], [0.0, 0.0, 1.0]);
    session.game_inline_mut().set_act_state_changed(true);
    // A listed pedestrian animation machine: ClearElements has no owner to
    // delete it and stops, after don_ocas, SetVisible and the
    // act_state_changed store, before the doors.
    session
        .traffic_generator_mut_for_test()
        .stage_anims_for_test(1);
    let actors_before = session.owned_counts().unwrap().mission_actors;
    let error = session.execute(InitStep::PlayerSelect).unwrap_err();
    assert!(error.0.contains("ClearElements (GAME 0x44fd50)"), "{error}");
    // The earlier effects stay.
    let state = session.game_state();
    assert_eq!(state.get_player(), Some(player));
    assert_eq!(state.camera_human(), Some(player));
    assert!(!state.act_state_changed());
    let don_ocas = state.don_ocas().expect("new C_don_ocas before the stop");
    assert_eq!(session.indicators().unwrap().radar_cars()[0].car, car);
    assert!(session.traffic_generator().tick().all_visible());
    assert_eq!(session.traffic_generator().anim_count(), 1);
    assert_eq!(
        session.owned_counts().unwrap().mission_actors,
        actors_before + 1
    );
    let (_, arena) = session.content_and_arena_mut_for_test();
    assert_eq!(
        arena.frame_local_position(camera.frame()).unwrap(),
        [1.0, 4.0, 1.0]
    );
    // The doors were not reached; no report for a step that stopped.
    let world = &session.loader().unwrap().content.actors.world;
    assert!(!world.door(door).unwrap().links_null());
    assert!(world.state(don_ocas).is_ok());
    assert_eq!(session.player_select(), None);
    // The partial stop is never replayed.
    let error = session.execute(InitStep::PlayerSelect).unwrap_err();
    assert!(error.0.contains("already entered; no replay"), "{error}");
    assert_eq!(session.game_state().don_ocas(), Some(don_ocas));
    assert_eq!(
        session.owned_counts().unwrap().mission_actors,
        actors_before + 1
    );
    // Terminal disposal deletes the don_ocas once with the mission actors
    // (a second delete of the dead actor would fail disposal) and clears
    // the game's slots and the radar.
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
    assert_eq!(session.game_state().don_ocas(), None);
    assert_eq!(session.game_state().get_player(), None);
    assert_eq!(session.game_state().camera_human(), None);
    assert_eq!(session.indicators().unwrap().radar_car_count(), 0);
}

fn stage_track_slots(session: &mut MissionLoadSession) {
    use crate::game_housekeeping::GameScratchSlot;
    use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};
    session.game_inline_mut().track_slots_mut().stage_for_test(
        FrameReferenceId::from_existing(3),
        GameScratchSlot {
            frame: Some(FrameReferenceId::from_existing(4)),
            car: Some(ActorReferenceId::from_existing(5)),
            car_frame: None,
            hits: 2,
        },
    );
}

fn track_slots_staged(session: &MissionLoadSession) -> bool {
    let slots = session.game_state().track_slots();
    slots.holes()[99].is_some() && slots.scratches()[0].hits == 2
}

fn track_slots_clear(session: &MissionLoadSession) -> bool {
    let slots = session.game_state().track_slots();
    slots.holes().iter().all(Option::is_none)
        && slots
            .scratches()
            .iter()
            .all(|slot| *slot == crate::game_housekeeping::GameScratchSlot::default())
}

fn detector_runtime_started(
    session: &MissionLoadSession,
    actor: crate::script_scheduler::ActorReferenceId,
) -> bool {
    let world = &session.loader().unwrap().content.actors.world;
    world
        .detector(actor)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .is_some()
}

/// The actors' `GameInit` with `present` counting the `Present`s.
fn presented_actors_game_init(session: &mut MissionLoadSession) -> (Result<(), String>, usize) {
    let mut presents = 0;
    let result = session.actors_game_init_for_init_presented(&mut |_| {
        presents += 1;
        Ok(())
    });
    (result, presents)
}

#[test]
fn actors_game_init_refuses_unowned_classes_with_no_effect_and_stays_rerunnable() {
    use crate::game_loadsave_lifecycle::LoadProgressScreen;
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    let (content, _) = session.content_and_arena_mut_for_test();
    let detector = content.create_mission_actor_for_test(5);
    content.create_mission_actor_for_test(6);
    let opaque = content.create_mission_actor_for_test(5);
    content.actors.world.base_state_mut_for_test(opaque).vtable =
        crate::actor_world::ActorVtable::Opaque(0xdead);
    content.create_mission_actor_for_test(6);
    let last = content.create_mission_actor_for_test(5);
    let frame = give_actor_frame(&mut session, detector, [1.0, 2.0, 3.0], [0.0, 0.0, 1.0]);
    // Before PlayerSelect the step refuses first.
    let error = session.execute(InitStep::ActorsGameInit).unwrap_err();
    assert_eq!(
        error.0,
        "ActorsGameInit: ActorsGameInit requires the completed PlayerSelect span"
    );
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    stage_track_slots(&mut session);
    assert!(session.game_state().intern_load());
    let (content, _) = session.content_and_arena_mut_for_test();
    content.actors.world.base_state_mut_for_test(last).state_1c = 1;
    let detector_state = content.actors.world.state(detector).unwrap().act_state();
    session.load_save_progress_mut().progress = Some(LoadProgressScreen::for_mission_open());
    // The unowned class is named first; the owned actors the preflight
    // would refuse too (these doors have no frame) follow.
    let expected = "unowned GameInit for vtable 0xdead (first at actor 2); unowned vtable 0xdead\u{d7}1@2; owned C_detector\u{d7}2@0, C_door\u{d7}2@1; owned actors that would refuse too: mission actor 1: C_door: no frame (natively dereferenced) | mission actor 3: C_door: no frame (natively dereferenced)";
    let error = session.execute(InitStep::ActorsGameInit).unwrap_err();
    assert_eq!(error.0, format!("ActorsGameInit: {expected}"));
    // No effect: the intern_load clears, the act states, the flag, the
    // programs, the frame's actor slot and the presents are untouched, and
    // the step can run again with the identical answer.
    for _ in 0..2 {
        let (result, presents) = presented_actors_game_init(&mut session);
        assert_eq!(result, Err(expected.to_string()));
        assert_eq!(presents, 0);
        assert!(track_slots_staged(&session));
        assert!(!session.game_state().act_state_changed());
        let world = &session.loader().unwrap().content.actors.world;
        assert_eq!(world.state(detector).unwrap().act_state(), detector_state);
        assert_eq!(world.state(last).unwrap().act_state(), 1);
        assert_eq!(world.state(detector).unwrap().saved_placement, None);
        assert!(!detector_runtime_started(&session, detector));
        assert!(!detector_runtime_started(&session, last));
        assert_eq!(
            session.arena().user_data(frame).unwrap(),
            crate::actor_frames::FrameUserData::Null
        );
        assert_eq!(session.actors_game_init(), None);
    }
    session.load_save_progress_mut().progress = None;
    let (content, _) = session.content_and_arena_mut_for_test();
    content.actors.world.base_state_mut_for_test(opaque).vtable =
        crate::actor_world::ActorVtable::Detector;
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn actors_game_init_refuses_an_owned_actor_car_with_no_effect() {
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    let (content, _) = session.content_and_arena_mut_for_test();
    let first = content.create_mission_actor_for_test(5);
    let car = content.create_mission_actor_for_test(5);
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    stage_track_slots(&mut session);
    // An owned non-car class whose type word is ACTOR_CAR would reach
    // CalmVehicle after its GameInit; the host check refuses first.
    let (content, _) = session.content_and_arena_mut_for_test();
    content.actors.world.base_state_mut_for_test(car).word_10 = 4;
    let first_state = content.actors.world.state(first).unwrap().act_state();
    let expected = "mission actor 1 has ACTOR_CAR type word but no C_car storage for CalmVehicle";
    for _ in 0..2 {
        let (result, presents) = presented_actors_game_init(&mut session);
        assert_eq!(result, Err(expected.to_string()));
        assert_eq!(presents, 0);
        assert!(track_slots_staged(&session));
        assert!(!session.game_state().act_state_changed());
        let world = &session.loader().unwrap().content.actors.world;
        assert_eq!(world.state(first).unwrap().act_state(), first_state);
        assert_eq!(world.state(first).unwrap().saved_placement, None);
        assert!(!detector_runtime_started(&session, first));
        assert_eq!(session.actors_game_init(), None);
    }
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn actors_game_init_refuses_a_kept_active_list_it_cannot_take_back() {
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    let (content, _) = session.content_and_arena_mut_for_test();
    let detector = content.create_mission_actor_for_test(5);
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    // An empty list answers false with no effect.
    assert_eq!(
        session.kept_active_actors().is_active_actor(detector),
        Ok(false)
    );
    session
        .kept_active_actors_mut_for_test()
        .push_for_test(detector);
    stage_track_slots(&mut session);
    let expected = "ActorsGameInit: C_mission kept-active list (+0xbc) holds 1 actors; FrmActBuff_IsActiveActor's take-back (Rebirth, car Reset/SetFuel) is not ported";
    for _ in 0..2 {
        let error = session.execute(InitStep::ActorsGameInit).unwrap_err();
        assert_eq!(error.0, expected);
        assert!(track_slots_staged(&session));
        assert!(!detector_runtime_started(&session, detector));
        assert_eq!(session.actors_game_init(), None);
    }
    assert!(session
        .kept_active_actors()
        .is_active_actor(detector)
        .is_err());
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

/// A session after `PlayerSelect` whose mission actors are `count`
/// detectors, the first with a frame and a one-instruction program, the
/// latches of every detector staged.
fn session_with_detectors(
    fixture: &Fixture,
    count: usize,
) -> (
    MissionLoadSession,
    Vec<crate::script_scheduler::ActorReferenceId>,
    crate::frame_transform::FrameKey,
) {
    let mut session = session_after_shadow_models(fixture);
    let (content, _) = session.content_and_arena_mut_for_test();
    let detectors: Vec<_> = (0..count)
        .map(|_| content.create_mission_actor_for_test(5))
        .collect();
    content.set_detector_source_for_test(detectors[0], b"detector_setsignal -1, 1");
    let frame = give_actor_frame(
        &mut session,
        detectors[0],
        [0.25, -1.0, 0.25],
        [-1063.0 / 1024.0, -2392.0 / 1024.0, -3807.0 / 1024.0],
    );
    // Under the primary sector, as a scene2 detector frame is.
    let scene = session.scene().unwrap().unwrap();
    let (_, arena) = session.content_and_arena_mut_for_test();
    let primary = arena.scene_primary_sector(scene).unwrap().frame();
    arena.graph.link_to(frame, Some(primary)).unwrap();
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    let (content, _) = session.content_and_arena_mut_for_test();
    let world = &mut content.actors.world;
    for &detector in &detectors {
        world.base_state_mut_for_test(detector).state_1c = 1;
        world.base_state_mut_for_test(detector).dead = true;
        let state = world.detector_mut_for_test(detector);
        state.signal = true;
        state.wait_for_use = true;
        state.wait_for_hit = true;
        state.dyn_colls = true;
        state.collisions.colls = 0x1000;
        state.collisions.num_colls = 3;
    }
    stage_track_slots(&mut session);
    (session, detectors, frame)
}

/// `_show_progress_` fractions in binary32 outside `native_precision`:
/// `fild i; fmul step; fadd .1f` each rounded under PC24.
fn expected_progress(count: usize) -> (f32, usize, Vec<f32>) {
    let step = 0.6f32 / count as f32;
    let every = if count > 20 { count / 20 } else { count };
    let fractions = (0..count)
        .filter(|index| (index + 1) % every == 0)
        .map(|index| index as f32 * step + 0.1f32)
        .collect();
    (step, every, fractions)
}

/// Terminal disposal after the detectors' compiled runtimes, which the
/// mission discard refuses to drop implicitly, are discarded by the host.
fn discard_with_program_runtimes(session: &mut MissionLoadSession) {
    assert_eq!(
        session.discard_terminal(),
        Err(crate::mission_load_session::MissionDiscardCallError::ProgramRuntimeRetained)
    );
    session
        .discard_terminal_after_interrupted_init_host()
        .unwrap();
}

#[test]
fn actors_game_init_runs_a_detector_only_list_in_native_order() {
    use crate::game_loadsave_lifecycle::LoadProgressScreen;
    let fixture = Fixture::new();
    let (mut session, detectors, frame) = session_with_detectors(&fixture, 25);
    assert!(session.game_state().intern_load());
    session.load_save_progress_mut().progress = Some(LoadProgressScreen::for_mission_open());
    let (result, presents) = presented_actors_game_init(&mut session);
    assert_eq!(result, Ok(()));
    // 25 actors: `every` is 25 / 20 = 1, so every actor presents (no cap
    // at 20 presents).
    assert_eq!(presents, 25);
    let report = session.actors_game_init().unwrap().clone();
    let (step, every, fractions) = expected_progress(25);
    assert_eq!((report.actors, report.every), (25, every));
    assert_eq!(every, 1);
    assert_eq!(report.step.to_bits(), step.to_bits());
    assert_eq!(report.step.to_bits(), 1019517862);
    assert_eq!(
        report
            .progress
            .iter()
            .map(|value| value.to_bits())
            .collect::<Vec<_>>(),
        fractions
            .iter()
            .map(|value| value.to_bits())
            .collect::<Vec<_>>()
    );
    assert_eq!(report.progress[0].to_bits(), 1036831949);
    assert_eq!(report.progress[24].to_bits(), 1059917398);
    assert!(report.track_slots_cleared);
    assert!(track_slots_clear(&session));
    assert_eq!(
        report.census,
        vec![crate::mission_load_session::ActorClassCensus {
            class: "C_detector".into(),
            count: 25,
            first: 0,
            owned: true,
            blocked_on: None,
        }]
    );
    assert_eq!(
        report.game_inits,
        detectors
            .iter()
            .map(|&actor| (actor, "C_detector".to_string()))
            .collect::<Vec<_>>()
    );
    // GameInit stores act_state directly: no game flag.
    assert!(!session.game_state().act_state_changed());
    let arena = session.arena();
    let world = &session.loader().unwrap().content.actors.world;
    for (index, &detector) in detectors.iter().enumerate() {
        let state = world.state(detector).unwrap();
        assert_eq!(state.act_state(), crate::actor_world::ACTSTATE_ACTIVE);
        assert!(!state.dead && state.alive && !state.rendered);
        let latches = world.detector(detector).unwrap();
        assert!(!latches.signal && !latches.wait_for_use);
        assert!(!latches.wait_for_hit && !latches.dyn_colls);
        assert_eq!(latches.collisions, Default::default());
        let program = latches.program().unwrap();
        assert!(program.runtime().is_some());
        assert_eq!(program.owner(), Some(detector));
        // not_saved: only the sourceless programs have no instruction.
        assert_eq!(state.is_unknown65(), index != 0, "detector {index}");
        if index != 0 {
            assert_eq!(state.pos(), [0.0, 0.0, 0.0]);
            assert_eq!(state.dir(), [0.0, 0.0, 1.0]);
            assert_eq!(state.saved_placement, None);
        }
    }
    // The framed detector: its frame's new actor slot, the saved
    // placement, GetPos and the inlined GetDir.
    let state = world.state(detectors[0]).unwrap();
    assert!(state.frame_actor_set());
    let crate::actor_frames::FrameUserData::ActorRecord(record) = arena.user_data(frame).unwrap()
    else {
        panic!("GameInit gives the frame an actor slot");
    };
    assert_eq!(arena.actor_data_record(record), Ok(Some(detectors[0])));
    let frame_state = *arena.state(frame).unwrap();
    let saved = state.saved_placement.unwrap();
    assert_eq!(saved.on, frame_state.flags & 1 != 0);
    assert_eq!(
        saved.pos.map(f32::to_bits),
        [0.25f32, -1.0, 0.25].map(f32::to_bits)
    );
    let scene = session.scene().unwrap().unwrap();
    let primary = arena.scene_primary_sector(scene).unwrap().frame();
    assert_eq!(saved.parent, Some(arena.lookup_reference(primary)));
    assert_eq!(state.pos().map(f32::to_bits), saved.pos.map(f32::to_bits));
    assert_eq!(
        saved.rot.wxyz.map(f32::to_bits),
        [0x3e05_de11, 0xbd15_68fa, 0x3f74_4ca3, 0xbe88_54f2]
    );
    // SetDir left row 2 within 1e-8 of unit length (summed z*z + x*x then
    // y*y, stored as binary32), so the inlined GetDir keeps it bit for bit.
    let row: [f32; 3] = frame_state.local.elements[8..11].try_into().unwrap();
    let pinned = [0xbe6b_9b21, 0xbf04_8ad0, 0xbf52_f2c2];
    assert_eq!(row.map(f32::to_bits), pinned);
    assert_eq!(state.dir().map(f32::to_bits), pinned);
    // The step runs once.
    let error = session.execute(InitStep::ActorsGameInit).unwrap_err();
    assert!(error.0.contains("already entered; no replay"), "{error}");
    session.load_save_progress_mut().progress = None;
    discard_with_program_runtimes(&mut session);
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn actors_game_init_progress_cadence_follows_the_list_size() {
    use crate::game_loadsave_lifecycle::LoadProgressScreen;
    for (count, step_bits, presents, first, last) in [
        // Up to 20 actors `every` is the size: one present, at the last.
        (20, None, 1, None, None),
        // 45 actors: every second actor (count reset at 2).
        (45, Some(1012560910), 22, Some(1038621519), Some(1059872659)),
    ] {
        let fixture = Fixture::new();
        let (mut session, _, _) = session_with_detectors(&fixture, count);
        session.load_save_progress_mut().progress = Some(LoadProgressScreen::for_mission_open());
        let (result, presented) = presented_actors_game_init(&mut session);
        assert_eq!(result, Ok(()));
        assert_eq!(presented, presents);
        let report = session.actors_game_init().unwrap();
        let (step, every, fractions) = expected_progress(count);
        assert_eq!(report.every, every);
        assert_eq!(report.step.to_bits(), step.to_bits());
        assert_eq!(
            report
                .progress
                .iter()
                .map(|value| value.to_bits())
                .collect::<Vec<_>>(),
            fractions
                .iter()
                .map(|value| value.to_bits())
                .collect::<Vec<_>>()
        );
        assert_eq!(report.progress.len(), presents);
        if let Some(bits) = step_bits {
            assert_eq!(report.step.to_bits(), bits);
        }
        if let (Some(first), Some(last)) = (first, last) {
            assert_eq!(report.progress[0].to_bits(), first);
            assert_eq!(report.progress[presents - 1].to_bits(), last);
        }
        session.load_save_progress_mut().progress = None;
        discard_with_program_runtimes(&mut session);
        assert_eq!(session.owned_counts().unwrap(), Default::default());
    }
}

#[test]
fn unpresented_actors_game_init_stops_at_its_first_present_and_keeps_its_effects() {
    use crate::game_loadsave_lifecycle::LoadProgressScreen;
    let fixture = Fixture::new();
    let (mut session, detectors, _) = session_with_detectors(&fixture, 25);
    session.load_save_progress_mut().progress = Some(LoadProgressScreen::for_mission_open());
    let error = session.execute(InitStep::ActorsGameInit).unwrap_err();
    assert!(
        error.0.starts_with(
            "ActorsGameInit: Init _show_progress_(0.1): GM_LoadProgress::Present (GAME 0x5e3d40) needs host presentation"
        ),
        "{error}"
    );
    // The clears and the first actor's GameInit stay; the second is not
    // reached.
    assert!(track_slots_clear(&session));
    let report = session.actors_game_init().unwrap();
    assert_eq!(report.game_inits.len(), 1);
    assert_eq!(report.progress.len(), 1);
    assert!(detector_runtime_started(&session, detectors[0]));
    assert!(!detector_runtime_started(&session, detectors[1]));
    // The host detector-program pass leaves the unreached programs to
    // C_detector::GameInit.
    struct NoBeep;
    impl crate::mission_content_loading::MissionProgramDiagnostic for NoBeep {
        fn message_beep(
            &mut self,
            _: &mut crate::actor_world::ActorWorld,
            _: &mut crate::model_loading::ModelArena,
            _: crate::original_program::RuntimeView<'_>,
            _: &mut Option<crate::script_scheduler::ActorReferenceId>,
            _: &mut crate::script_scheduler::FrameReferenceId,
            _: i32,
        ) -> Result<(), crate::script_lookup::LookupError> {
            unreachable!("no program runs")
        }
    }
    let locales = crate::mission_content_loading::ProgramWorldLocales {
        game_default_c_locale: true,
        ls3df_default_c_locale: true,
    };
    assert_eq!(
        session.initialize_owned_detector_programs(&mut NoBeep, locales),
        Err(crate::mission_load_session::SessionActorProgramError::OwnedByActorsGameInit)
    );
    assert!(!detector_runtime_started(&session, detectors[1]));
    let error = session.execute(InitStep::ActorsGameInit).unwrap_err();
    assert!(error.0.contains("already entered; no replay"), "{error}");
    session.load_save_progress_mut().progress = None;
    discard_with_program_runtimes(&mut session);
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn a_later_init_stop_after_actors_game_init_still_disposes_to_zero_owners() {
    let fixture = Fixture::new();
    let (mut session, detectors, _) = session_with_detectors(&fixture, 3);
    assert_eq!(session.execute(InitStep::ActorsGameInit), Ok(()));
    assert!(session.actors_game_init().unwrap().completed);
    // ActorLists now executes and populates the typed actor lists; compiled
    // detector runtimes stay retained until host disposal releases them.
    assert_eq!(session.execute(InitStep::ActorLists), Ok(()));
    assert_eq!(
        session.discard_terminal(),
        Err(crate::mission_load_session::MissionDiscardCallError::ProgramRuntimeRetained)
    );
    let release = session
        .discard_terminal_after_interrupted_init_host()
        .unwrap();
    let mut released = release
        .actor_runtimes
        .iter()
        .map(|discard| discard.actor)
        .collect::<Vec<_>>();
    released.reverse();
    assert_eq!(released, detectors);
    assert!(release.global_runtimes.is_empty());
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

/// A frame made by `create` at `pos`, owned by `actor`. A projector stands
/// for a visual: the arena can release it without loaded resources.
fn give_actor_frame_of(
    session: &mut MissionLoadSession,
    actor: crate::script_scheduler::ActorReferenceId,
    create: impl FnOnce(&mut crate::model_loading::ModelArena) -> crate::frame_transform::FrameKey,
    pos: [f32; 3],
) -> crate::frame_transform::FrameKey {
    let (content, arena) = session.content_and_arena_mut_for_test();
    let key = create(arena);
    arena.set_frame_position(key, pos).unwrap();
    let state = content.actors.world.base_state_mut_for_test(actor);
    state.frame = Some(arena.lookup_reference(key));
    state.release_frame = 1;
    key
}

/// Takes a test-made sector out of the scene ring and releases it, after
/// unlinking the actor frames placed in it; mission disposal releases only
/// the sectors the scene load made.
fn release_test_sector(
    arena: &mut crate::model_loading::ModelArena,
    sector: crate::scene_ownership::SectorKey,
    children: &[crate::frame_transform::FrameKey],
) {
    for &child in children {
        arena.graph.link_to(child, None).unwrap();
    }
    arena.sector_add_to_scene_ring(sector, None).unwrap();
    arena.release(sector.frame()).unwrap();
}

#[test]
fn actors_game_init_places_detector_frames_as_scene2_ones() {
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    let scene = session.scene().unwrap().unwrap();
    let (content, arena) = session.content_and_arena_mut_for_test();
    let primary = arena.scene_primary_sector(scene).unwrap().frame();
    let second = crate::scene_lightness::loaded_sector_fixture(arena, scene, [10.0, 0.0, 0.0]);
    let moved = content.create_mission_actor_for_test(5);
    let model = content.create_mission_actor_for_test(5);
    let mesh = content.create_mission_actor_for_test(5);
    // In the primary sector, at a position inside the second one.
    let moved_frame = give_actor_frame(&mut session, moved, [10.25, 0.5, -0.25], [0.0, 0.0, 1.0]);
    // A model under a dummy under the primary sector.
    let model_frame = give_actor_frame_of(
        &mut session,
        model,
        |arena| arena.create_model().unwrap().root(),
        [0.5, 0.0, 0.0],
    );
    // A visual with projector and shadow bits set.
    let mesh_frame = give_actor_frame_of(
        &mut session,
        mesh,
        |arena| arena.create_projector().unwrap(),
        [0.0, 0.0, 0.0],
    );
    let (_, arena) = session.content_and_arena_mut_for_test();
    let holder = arena.create_dummy_frame().unwrap();
    arena.set_frame_position(holder, [1.0, 2.0, 3.0]).unwrap();
    arena.graph.link_to(holder, Some(primary)).unwrap();
    arena.graph.link_to(model_frame, Some(holder)).unwrap();
    arena.graph.link_to(moved_frame, Some(primary)).unwrap();
    arena.graph.link_to(mesh_frame, Some(primary)).unwrap();
    arena
        .graph
        .set_visual_projector_mode(mesh_frame, 2)
        .unwrap();
    arena.graph.set_visual_shadow_mode(mesh_frame, 2).unwrap();
    let model_world = arena.frame_world_position(model_frame).unwrap();
    assert_eq!(model_world, [1.5, 2.0, 3.0]);
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    assert_eq!(session.execute(InitStep::ActorsGameInit), Ok(()));
    let (content, arena) = session.content_and_arena_mut_for_test();
    let world = &content.actors.world;
    // SetFrameSectorPos at the world position relinks into the second
    // sector; the saved parent is the one before.
    assert_eq!(
        arena.links(moved_frame).unwrap().parent,
        Some(second.frame())
    );
    assert_eq!(
        world.state(moved).unwrap().saved_placement.unwrap().parent,
        Some(arena.lookup_reference(primary))
    );
    // The model joins the first sector above it, keeping its world
    // position; GetPos then reads the relinked local position.
    assert_eq!(arena.links(model_frame).unwrap().parent, Some(primary));
    assert_eq!(
        arena.frame_world_position(model_frame).unwrap(),
        model_world
    );
    assert_eq!(world.state(model).unwrap().pos(), model_world);
    assert_eq!(
        world.state(model).unwrap().saved_placement.unwrap().parent,
        Some(arena.lookup_reference(holder))
    );
    // DebustizeFrame clears the projector bits; detectors get no
    // NoShadowFrame.
    assert_eq!(
        arena.state(mesh_frame).unwrap().visual_flags & 0x6600,
        0x0600
    );
    arena.release(holder).unwrap();
    release_test_sector(arena, second, &[moved_frame]);
    discard_with_program_runtimes(&mut session);
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn base_game_init_follows_the_actor_type_arms() {
    use crate::actor_frames::FrameUserData;
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    let scene = session.scene().unwrap().unwrap();
    let (content, arena) = session.content_and_arena_mut_for_test();
    let primary = arena.scene_primary_sector(scene).unwrap().frame();
    let second = crate::scene_lightness::loaded_sector_fixture(arena, scene, [10.0, 0.0, 0.0]);
    let parked = content.create_mission_actor_for_test(4);
    let sunk = content.create_mission_actor_for_test(4);
    let low = content.create_mission_actor_for_test(4);
    let high = content.create_mission_actor_for_test(4);
    let loose = content.create_mission_actor_for_test(4);
    let plain = content.create_mission_actor_for_test(1);
    let shot = content.create_mission_actor_for_test(1);
    let held = content.create_mission_actor_for_test(1);
    let other = content.create_mission_actor_for_test(1);
    content.actors.world.base_state_mut_for_test(shot).word_10 = 0x21;
    content.actors.world.base_state_mut_for_test(held).word_10 = 6;
    assert_eq!(content.actors.world.state(plain).unwrap().actor_type(), 1);
    // A car under a non-sector parent; a car with no parent.
    let parked_frame = give_actor_frame(&mut session, parked, [10.0, 0.1, 0.0], [0.0, 0.0, 1.0]);
    let sunk_frame = give_actor_frame(&mut session, sunk, [10.0, -1.5, 0.0], [0.0, 0.0, 1.0]);
    let low_frame = give_actor_frame(&mut session, low, [10.0, -2.24, 0.0], [0.0, 0.0, 1.0]);
    let high_frame = give_actor_frame(&mut session, high, [10.0, -0.26, 0.0], [0.0, 0.0, 1.0]);
    let loose_frame = give_actor_frame(&mut session, loose, [10.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    // A plain actor's visual with a visual child, all bits set.
    let plain_frame = give_actor_frame_of(
        &mut session,
        plain,
        |arena| arena.create_projector().unwrap(),
        [0.0; 3],
    );
    // A shot in the primary sector at a position inside the second.
    let shot_frame = give_actor_frame(&mut session, shot, [10.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    // A frame whose slot already holds another actor.
    let held_frame = give_actor_frame(&mut session, held, [0.0; 3], [1.0, 0.0, 0.0]);
    let (_, arena) = session.content_and_arena_mut_for_test();
    let stand = arena.create_dummy_frame().unwrap();
    arena.set_frame_position(stand, [0.0, 0.25, 0.0]).unwrap();
    arena.graph.link_to(parked_frame, Some(stand)).unwrap();
    arena.graph.link_to(sunk_frame, Some(stand)).unwrap();
    arena.graph.link_to(low_frame, Some(stand)).unwrap();
    arena.graph.link_to(high_frame, Some(stand)).unwrap();
    let child = arena.create_projector().unwrap();
    arena.graph.link_to(child, Some(plain_frame)).unwrap();
    for key in [plain_frame, child] {
        arena.graph.set_visual_projector_mode(key, 2).unwrap();
        arena.graph.set_visual_shadow_mode(key, 2).unwrap();
    }
    arena.graph.link_to(shot_frame, Some(primary)).unwrap();
    let slot = arena.create_actor_data_record(Some(other)).unwrap();
    arena
        .set_user_data(held_frame, FrameUserData::ActorRecord(slot))
        .unwrap();
    let rotation = arena.graph.frame_rotation(held_frame).unwrap();

    let (content, arena) = session.content_and_arena_mut_for_test();
    let world = &mut content.actors.world;
    for actor in [parked, sunk, low, high, loose, plain, shot, held] {
        world.base_game_init(arena, scene, actor).unwrap();
    }
    // The car arm: LinkTo(primary sector, I3DLINK_UPDMATRIX) keeping the
    // world position (the stand lifts both by 0.25), then
    // SetFrameSectorPos at y + 1.0f; the saved parent is read after it.
    // The second sector's hull spans y -1..1: y = 0.35 raised to 1.35 stays
    // in the primary sector, y = -1.25 raised to -0.25 enters the second
    // one. The placed arm then runs at the unraised position and moves both
    // again.
    assert_eq!(
        world.state(parked).unwrap().saved_placement.unwrap().parent,
        Some(arena.lookup_reference(primary))
    );
    assert_eq!(
        arena.links(parked_frame).unwrap().parent,
        Some(second.frame())
    );
    assert_eq!(
        world.state(sunk).unwrap().saved_placement.unwrap().parent,
        Some(arena.lookup_reference(second.frame()))
    );
    assert_eq!(arena.links(sunk_frame).unwrap().parent, Some(primary));
    // The raise is 1.0 within 0.01: world y = -1.99 enters the second
    // sector only with a raise of at least 0.99, y = -0.01 only with one of
    // at most 1.01.
    for (car, frame, after) in [
        (low, low_frame, primary),
        (high, high_frame, second.frame()),
    ] {
        assert_eq!(
            world.state(car).unwrap().saved_placement.unwrap().parent,
            Some(arena.lookup_reference(second.frame()))
        );
        assert_eq!(arena.links(frame).unwrap().parent, Some(after));
    }
    // SetFrameSectorPos only picks the sector: the saved local position is
    // the unraised world one in the second sector's space.
    assert_eq!(
        world.state(sunk).unwrap().saved_placement.unwrap().pos,
        [0.0, -1.25, 0.0]
    );
    // No parent: the car arm and the sector arm are skipped.
    assert_eq!(arena.links(loose_frame).unwrap().parent, None);
    assert_eq!(
        world.state(loose).unwrap().saved_placement.unwrap().parent,
        None
    );
    // ACTOR_ACTOR: not_saved, DebustizeFrame and NoShadowFrame over the
    // subtree, no sector placement.
    assert!(world.state(plain).unwrap().is_unknown65());
    for key in [plain_frame, child] {
        assert_eq!(arena.state(key).unwrap().visual_flags & 0x6600, 0);
    }
    // ACTOR_ACTOR_SHOT: no SetFrameSectorPos, no not_saved.
    assert_eq!(arena.links(shot_frame).unwrap().parent, Some(primary));
    assert!(!world.state(shot).unwrap().is_unknown65());
    // A slot already holding an actor: frame_actor_set stays false and the
    // slot keeps its actor.
    assert!(!world.state(held).unwrap().frame_actor_set());
    assert_eq!(
        arena.user_data(held_frame).unwrap(),
        FrameUserData::ActorRecord(slot)
    );
    assert_eq!(arena.actor_data_record(slot), Ok(Some(other)));
    let saved = world.state(held).unwrap().saved_placement.unwrap();
    assert_eq!(
        saved.rot.wxyz.map(f32::to_bits),
        rotation.wxyz.map(f32::to_bits)
    );
    assert!(saved.on);
    arena.release(stand).unwrap();
    arena.release(child).unwrap();
    release_test_sector(arena, second, &[parked_frame, high_frame]);
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

/// `C_box_new::Init`'s tail and `LoadData` (variant 0) as the scene2 load
/// runs them, over a dummy frame at `pos` looking along `dir` under `parent`
/// whose hierarchy box is `bbox`, owned by the box (its destructor releases
/// it).
fn give_box_frame(
    session: &mut MissionLoadSession,
    actor: crate::script_scheduler::ActorReferenceId,
    parent: crate::frame_transform::FrameKey,
    (pos, dir): ([f32; 3], [f32; 3]),
    bbox: [[f32; 3]; 2],
    data: (u8, [f32; 5]),
) -> crate::frame_transform::FrameKey {
    let (content, arena) = session.content_and_arena_mut_for_test();
    let key = arena.create_dummy_frame().unwrap();
    arena.set_frame_position(key, pos).unwrap();
    arena.set_frame_direction(key, dir, 0.0).unwrap();
    arena.graph.link_to(key, Some(parent)).unwrap();
    arena.set_hr_bounds_for_test(key, bbox);
    let world = &mut content.actors.world;
    let state = world.base_state_mut_for_test(actor);
    state.frame = Some(arena.lookup_reference(key));
    state.release_frame = 1;
    world.ph_thing_init(arena, actor).unwrap();
    world
        .init_box_volume(actor, crate::box_new_actor::box_init_volume(bbox))
        .unwrap();
    let mut payload = vec![0u8, data.0];
    for value in data.1 {
        payload.extend(value.to_le_bytes());
    }
    let mut reader = crate::human_actor::ActorDataReader::new(&payload);
    assert_eq!(world.load_box_new_data(actor, &mut reader), Ok(22));
    key
}

fn box_test_grid() -> crate::game_collision::DynamicCollisionGrid {
    crate::game_collision::DynamicCollisionGrid {
        min_x: -100.0,
        min_z: -100.0,
        cell_size_x: 10.0,
        cell_size_z: 10.0,
        width: 20,
        height: 20,
    }
}

#[test]
fn actors_game_init_runs_boxes_and_detectors_and_disposal_empties_the_grid() {
    use crate::actor_world::{ACTSTATE_INACTIVE, ACTSTATE_NONE};
    use crate::game_collision::DynamicCollisionMatrix;
    use crate::ph_thing_state::{
        BoxInertiaArm, PhThingSound, SphereRadiusArm, PHTHING_BOX, PHTHING_WHEEL,
    };
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    session
        .collision_mut_for_test()
        .install_dynamic_grid_for_test(box_test_grid());
    let (content, _) = session.content_and_arena_mut_for_test();
    let first = content.create_mission_actor_for_test(35);
    let detector = content.create_mission_actor_for_test(5);
    let wheel = content.create_mission_actor_for_test(35);
    let carrier = content.create_mission_actor_for_test(5);
    let nested = content.create_mission_actor_for_test(35);
    let scene = session.scene().unwrap().unwrap();
    let primary = session.arena().scene_primary_sector(scene).unwrap().frame();
    let bbox = [[-0.5, 0.0, -0.25], [0.5, 0.8, 0.25]];
    // The first box looks along +x (its x axis turns to -z) and its box is
    // off its origin on every axis with all six corner coordinates
    // distinct, so its centre goes through the rotation and its points tell
    // the axes apart.
    let first_bbox = [[0.0, -0.25, -0.5], [1.0, 0.75, 0.25]];
    let first_frame = give_box_frame(
        &mut session,
        first,
        primary,
        ([10.0, 1.0, 20.0], [1.0, 0.0, 0.0]),
        first_bbox,
        (1, [1.0, 1.0, 20.0, 0.5, 0.01]),
    );
    give_box_frame(
        &mut session,
        wheel,
        primary,
        ([-35.0, 0.0, 45.0], [0.0, 0.0, 1.0]),
        bbox,
        (0, [0.4, 0.2, 15.0, 0.5, 0.01]),
    );
    // The nested box's frame is under the carrier detector's frame, so its
    // local position (5, 0, 5) is not its world one (55, 0, -25).
    let carrier_frame =
        give_actor_frame(&mut session, carrier, [50.0, 0.0, -30.0], [0.0, 0.0, 1.0]);
    let (_, arena) = session.content_and_arena_mut_for_test();
    arena.graph.link_to(carrier_frame, Some(primary)).unwrap();
    give_box_frame(
        &mut session,
        nested,
        carrier_frame,
        ([5.0, 0.0, 5.0], [0.0, 0.0, 1.0]),
        bbox,
        (1, [1.0, 1.0, 20.0, 0.5, 0.01]),
    );
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    // The wheel starts in ACTSTATE_NONE: InitWheel's SetActState leaves it,
    // C_actor::GameInit stores ACTIVE, the tail's SetActState stores
    // INACTIVE. A tail run before the base would leave it ACTIVE.
    let (content, _) = session.content_and_arena_mut_for_test();
    let world = &mut content.actors.world;
    world.base_state_mut_for_test(wheel).state_1c = ACTSTATE_NONE;
    world.base_state_mut_for_test(nested).state_1c = ACTSTATE_INACTIVE;
    assert_eq!(session.collision().dynamic_entry_count(), 0);
    let (result, _) = presented_actors_game_init(&mut session);
    assert_eq!(result, Ok(()));
    let report = session.actors_game_init().unwrap().clone();
    let matrix = {
        let (_, arena) = session.content_and_arena_mut_for_test();
        arena.world_matrix(first_frame).unwrap()
    };
    let census = |class: &str, count, first| crate::mission_load_session::ActorClassCensus {
        class: class.into(),
        count,
        first,
        owned: true,
        blocked_on: None,
    };
    assert_eq!(
        report.census,
        vec![census("C_box_new", 3, 0), census("C_detector", 2, 1)]
    );
    assert_eq!(
        report
            .game_inits
            .iter()
            .map(|(actor, _)| *actor)
            .collect::<Vec<_>>(),
        vec![first, detector, wheel, carrier, nested]
    );
    let arms: Vec<_> = report
        .box_inits
        .iter()
        .map(|(actor, chosen)| (*actor, chosen.inertia, chosen.sphere))
        .collect();
    assert_eq!(
        arms,
        vec![
            (first, Some(BoxInertiaArm::Cubic), SphereRadiusArm::Sqrt),
            (wheel, None, SphereRadiusArm::Sqrt),
            (nested, Some(BoxInertiaArm::Cubic), SphereRadiusArm::Sqrt)
        ]
    );
    // The boxes' SetActState raised the game flag.
    assert!(session.game_state().act_state_changed());
    let collision = session.collision();
    assert_eq!(collision.dynamic_entry_count(), 3);
    let arena = session.arena();
    let world = &session.loader().unwrap().content.actors.world;
    let cell_of = |actor| {
        let cell = collision
            .dynamic_cell(&world.box_new(actor).unwrap().thing.coll)
            .unwrap();
        (cell.x, cell.y)
    };
    assert_eq!(cell_of(first), (11, 12));
    assert_eq!(cell_of(wheel), (6, 14));
    // The world position places the nested box, not the local one, which
    // C_actor::GameInit's GetPos left in `pos` before the matrices.
    assert_eq!(cell_of(nested), (15, 7));
    // Every object went into its own new cell: none was freed or queued.
    assert_eq!(collision.dynamic_cell_lists(), (0, 0));
    // The sphere radii from the larger corner: sqrt(1.625) for the first
    // box's (1, .75, .25), sqrt(.9525) for the others' (.5, .8, .25).
    for (actor, pos, thing_type, bbox, radius) in [
        (
            first,
            [10.0, 1.0, 20.0],
            PHTHING_BOX,
            first_bbox,
            0x3fa3_2b2b,
        ),
        (wheel, [-35.0, 0.0, 45.0], PHTHING_WHEEL, bbox, 0x3f79_d896),
        (nested, [55.0, 0.0, -25.0], PHTHING_BOX, bbox, 0x3f79_d896),
    ] {
        let state = world.state(actor).unwrap();
        assert_eq!(state.act_state(), ACTSTATE_INACTIVE, "{actor:?}");
        assert_eq!(state.pos(), pos);
        let bx = world.box_new(actor).unwrap();
        let thing = &bx.thing;
        assert_eq!(thing.thing_type, thing_type);
        assert_eq!(bx.hit, 0);
        assert_eq!(thing.gravity_force[1], -bx.weight * 10.0);
        assert_eq!(thing.coll.sphere_pos, pos);
        assert_eq!(thing.coll.bbox, bbox);
        assert_eq!(thing.coll.sphere_radius.to_bits(), radius, "{actor:?}");
        let frame = world.state(actor).unwrap().frame;
        assert!(frame.is_some());
        assert_eq!(thing.coll.frame, frame);
        assert_eq!(
            thing.coll.matrix,
            Some(DynamicCollisionMatrix::PhThingMatrix(actor))
        );
        assert_eq!(
            thing.coll.inv_matrix,
            Some(DynamicCollisionMatrix::PhThingInvMatrix(actor))
        );
        assert_eq!(thing.coll.owner, Some(actor));
        assert_eq!(thing.coll.kind, crate::game_collision::DYNCOLL_OBB);
        assert_eq!(thing.coll.flags, crate::game_collision::DYNCOLLF_PHTHING);
        assert_eq!(thing.rest_pos, pos);
        assert_eq!(thing.rest_limit.to_bits(), 0x3f19_999a);
        assert_eq!((thing.time_scale, thing.wake_resets_rest), (1.0, 1));
        let PhThingSound::Frame(sound) = thing.sound else {
            panic!("GameInit creates the hit sound's frame");
        };
        let sound = crate::frame_transform::FrameKey(sound.identity());
        assert_eq!(arena.links(sound).unwrap().parent, Some(primary));
        assert_eq!(arena.frame_local_position(sound).unwrap(), [0.0; 3]);
    }
    // The rotated box: its matrices are the frame's world matrix, its
    // inverse and both without the translation, its axes the rows, and its
    // centre its box's middle (0.5, 0.25, -0.125) through the matrix.
    let thing = &world.box_new(first).unwrap().thing;
    let row = |r: usize| -> [f32; 3] { matrix.elements[4 * r..4 * r + 3].try_into().unwrap() };
    assert_eq!(
        thing.matrix.elements.map(f32::to_bits),
        matrix.elements.map(f32::to_bits)
    );
    assert_eq!(
        thing.inv_matrix.elements.map(f32::to_bits),
        matrix.inverse().unwrap().0.elements.map(f32::to_bits)
    );
    assert_eq!(thing.rot_matrix.elements[12..15], [0.0; 3]);
    assert_eq!(thing.inv_rot_matrix.elements[12..15], [0.0; 3]);
    assert_eq!(thing.dir_x.map(f32::to_bits), row(0).map(f32::to_bits));
    assert_eq!(thing.dir_y.map(f32::to_bits), row(1).map(f32::to_bits));
    assert_eq!(
        world.state(first).unwrap().dir().map(f32::to_bits),
        row(2).map(f32::to_bits)
    );
    assert!((row(0)[2] + 1.0).abs() < 1e-6 && (row(2)[0] - 1.0).abs() < 1e-6);
    // The matrix is a rotation, not symmetric: the inverse is its
    // transpose, so the stored inverse differs from the matrix.
    assert_ne!(
        thing.matrix.elements.map(f32::to_bits),
        thing.inv_matrix.elements.map(f32::to_bits)
    );
    assert_eq!(thing.center_offset, [0.5, 0.25, -0.125]);
    assert_eq!(
        thing.center.map(f32::to_bits),
        matrix
            .transform_point([0.5, 0.25, -0.125])
            .map(f32::to_bits)
    );
    // The fourteen points: the eight corners, then the six face centres
    // (the z faces, the y faces, the x faces).
    let ([x0, y0, z0], [x1, y1, z1]) = (first_bbox[0], first_bbox[1]);
    let (mx, my, mz) = (0.5, 0.25, -0.125);
    assert_eq!(
        thing.box_points,
        [
            [x0, y0, z0],
            [x0, y0, z1],
            [x1, y0, z1],
            [x1, y0, z0],
            [x1, y1, z1],
            [x0, y1, z0],
            [x0, y1, z1],
            [x1, y1, z0],
            [mx, my, z0],
            [mx, my, z1],
            [mx, y0, mz],
            [mx, y1, mz],
            [x0, my, mz],
            [x1, my, mz],
        ]
    );
    for (axis, expected) in [9.875f32, 1.25, 19.5].into_iter().enumerate() {
        assert!(
            (thing.center[axis] - expected).abs() < 1e-5,
            "{:?}",
            thing.center
        );
    }
    assert_eq!(thing.inv_inertia.map(f32::to_bits), [0x3e24_6032; 3]);
    assert_eq!(
        world
            .box_new(wheel)
            .unwrap()
            .thing
            .inv_inertia
            .map(f32::to_bits),
        [0x3f55_5555; 3]
    );
    let counts = session.owned_counts().unwrap();
    assert_eq!(counts.collision_dynamic_objects, 3);
    assert_eq!(counts.driver_sound_frames, 3);
    discard_with_program_runtimes(&mut session);
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn actors_game_init_refuses_a_frameless_box_with_no_effect() {
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    session
        .collision_mut_for_test()
        .install_dynamic_grid_for_test(box_test_grid());
    let (content, _) = session.content_and_arena_mut_for_test();
    let detector = content.create_mission_actor_for_test(5);
    let frameless = content.create_mission_actor_for_test(35);
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    let before = session
        .loader()
        .unwrap()
        .content
        .actors
        .world
        .box_new(frameless)
        .unwrap()
        .clone();
    let expected = "mission actor 1: C_PhThing: no frame (natively dereferenced)";
    for _ in 0..2 {
        let (result, presents) = presented_actors_game_init(&mut session);
        assert_eq!(result, Err(expected.to_string()));
        assert_eq!(presents, 0);
        assert!(!session.game_state().act_state_changed());
        assert!(!detector_runtime_started(&session, detector));
        let world = &session.loader().unwrap().content.actors.world;
        assert_eq!(world.box_new(frameless).unwrap(), &before);
        assert_eq!(session.collision().dynamic_entry_count(), 0);
        assert_eq!(session.actors_game_init(), None);
    }
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn a_box_stopped_at_its_sound_frame_keeps_its_grid_entry_until_the_host_release() {
    use crate::ph_thing_state::PhThingSound;
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    let (content, _) = session.content_and_arena_mut_for_test();
    let actor = content.create_mission_actor_for_test(35);
    let scene = session.scene().unwrap().unwrap();
    let primary = session.arena().scene_primary_sector(scene).unwrap().frame();
    give_box_frame(
        &mut session,
        actor,
        primary,
        ([10.0, 1.0, 20.0], [0.0, 0.0, 1.0]),
        [[-0.5, 0.0, -0.25], [0.5, 0.8, 0.25]],
        (1, [1.0, 1.0, 20.0, 0.5, 0.01]),
    );
    let mut collision = crate::game_collision::GameCollision::default();
    collision.install_dynamic_grid_for_test(box_test_grid());
    let (content, arena) = session.content_and_arena_mut_for_test();
    let world = &mut content.actors.world;
    world.base_state_mut_for_test(actor).state_1c = crate::actor_world::ACTSTATE_ACTIVE;
    // Non-zero bytes in every member the stop must not reach, so an
    // unwritten member is told apart from one GameInit cleared or set.
    {
        let thing = &mut world.box_new_mut_for_test(actor).thing;
        thing.sound = PhThingSound::Unwritten(0xa5a5_a5a5);
        thing.contact_materials = [0x5a; crate::ph_thing_state::PHTHING_BOX_POINTS];
        thing.hit_index = 7;
        thing.hit_impulse = 3.5;
        thing.hit_sound_time = 9;
        thing.time_scale = 0.25;
        thing.wake_resets_rest = 0xa5;
        world.box_new_mut_for_test(actor).hit = 0x5a;
    }
    let seeded = world.box_new(actor).unwrap().thing.clone();
    let mut changed = false;
    let error = world
        .box_new_game_init(
            arena,
            scene,
            actor,
            &mut collision,
            &mut |_| Err("sound driver refused".into()),
            &mut changed,
        )
        .unwrap_err();
    assert!(error.contains("CreateFrame(FRAME_SOUND)"), "{error}");
    // The effects before the stop stay: InitBox's SetActState, the grid
    // entry; no sound frame and no tail SetActState.
    assert!(changed);
    assert_eq!(collision.dynamic_entry_count(), 1);
    let bx = world.box_new(actor).unwrap();
    assert!(bx.thing.coll.in_cell());
    // C_box_new::GameInit's `hit = 0` after C_PhThing::GameInit is not
    // reached either.
    assert_eq!(bx.hit, 0x5a);
    let thing = &bx.thing;
    assert_eq!(thing.sound, PhThingSound::Unwritten(0xa5a5_a5a5));
    assert_eq!(thing.contact_materials, seeded.contact_materials);
    assert_eq!(
        (
            thing.hit_index,
            thing.hit_impulse,
            thing.hit_sound_time,
            thing.time_scale,
            thing.wake_resets_rest
        ),
        (
            seeded.hit_index,
            seeded.hit_impulse,
            seeded.hit_sound_time,
            seeded.time_scale,
            seeded.wake_resets_rest
        )
    );
    assert_eq!(
        world.state(actor).unwrap().act_state(),
        crate::actor_world::ACTSTATE_ACTIVE
    );
    // A second GameInit over it is refused with no effect.
    assert!(world.box_new_game_init_admission(arena, actor).is_err());
    assert_eq!(world.ph_things_holding_game_init_state(), vec![actor]);
    assert_eq!(
        world.release_ph_thing_game_init(arena, &mut collision, actor),
        Ok(true)
    );
    assert_eq!(collision.dynamic_entry_count(), 0);
    collision.game_done().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn a_box_listed_in_a_foreign_grid_stops_disposal_at_the_ph_thing_release() {
    use crate::mission_load_session::{
        MissionDiscardCallError, MissionDiscardCause, MissionDiscardFailure, MissionDiscardPhase,
    };
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    session
        .collision_mut_for_test()
        .install_dynamic_grid_for_test(box_test_grid());
    let (content, _) = session.content_and_arena_mut_for_test();
    let actor = content.create_mission_actor_for_test(35);
    let scene = session.scene().unwrap().unwrap();
    let primary = session.arena().scene_primary_sector(scene).unwrap().frame();
    give_box_frame(
        &mut session,
        actor,
        primary,
        ([10.0, 1.0, 20.0], [0.0, 0.0, 1.0]),
        [[-0.5, 0.0, -0.25], [0.5, 0.8, 0.25]],
        (1, [1.0, 1.0, 20.0, 0.5, 0.01]),
    );
    // The box's GameInit runs over another grid owner and stops at its
    // sound frame, so its object is listed in a grid the session does not
    // own.
    let mut foreign = crate::game_collision::GameCollision::default();
    foreign.install_dynamic_grid_for_test(box_test_grid());
    let (content, arena) = session.content_and_arena_mut_for_test();
    let world = &mut content.actors.world;
    let mut changed = false;
    world
        .box_new_game_init(
            arena,
            scene,
            actor,
            &mut foreign,
            &mut |_| Err("sound driver refused".into()),
            &mut changed,
        )
        .unwrap_err();
    assert_eq!(
        session.discard_terminal(),
        Err(MissionDiscardCallError::Stopped)
    );
    let Some(MissionDiscardFailure {
        phase: MissionDiscardPhase::PhThingRelease,
        cause: MissionDiscardCause::PhThingRelease(error),
    }) = session.discard_failure()
    else {
        panic!("{:?}", session.discard_failure());
    };
    assert!(error.starts_with("DynErase: ForeignCell"), "{error}");
    // The box and its foreign entry stay.
    assert_eq!(foreign.dynamic_entry_count(), 1);
    let world = &session.loader().unwrap().content.actors.world;
    assert_eq!(world.ph_things_holding_game_init_state(), vec![actor]);
}

#[test]
fn an_object_no_box_owns_stops_disposal_at_the_collision_game_done() {
    use crate::game_collision::{
        DynamicCollisionError, DynamicCollisionKey, DynamicCollisionObject,
    };
    use crate::mission_load_session::{
        MissionDiscardCallError, MissionDiscardCause, MissionDiscardFailure, MissionDiscardPhase,
    };
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    let (content, _) = session.content_and_arena_mut_for_test();
    let actor = content.create_mission_actor_for_test(5);
    let collision = session.collision_mut_for_test();
    collision.install_dynamic_grid_for_test(box_test_grid());
    let mut stray = DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor { actor, slot: 0 });
    collision.dyn_insert(&mut stray).unwrap();
    assert_eq!(
        session.discard_terminal(),
        Err(MissionDiscardCallError::Stopped)
    );
    assert!(matches!(
        session.discard_failure(),
        Some(MissionDiscardFailure {
            phase: MissionDiscardPhase::Collision,
            cause: MissionDiscardCause::Collision(DynamicCollisionError::ObjectsRemain(1)),
        })
    ));
    assert_eq!(session.collision().dynamic_entry_count(), 1);
    assert!(session.collision().dynamic_grid().is_some());
}

#[test]
fn the_box_census_reads_the_validated_bounds_and_counts_frameless_and_stale_boxes() {
    use crate::ph_thing_state::{BoxInertiaArm, SphereRadiusArm};
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    session
        .collision_mut_for_test()
        .install_dynamic_grid_for_test(box_test_grid());
    let (content, _) = session.content_and_arena_mut_for_test();
    let near = content.create_mission_actor_for_test(35);
    let far = content.create_mission_actor_for_test(35);
    content.create_mission_actor_for_test(35);
    let scene = session.scene().unwrap().unwrap();
    let primary = session.arena().scene_primary_sector(scene).unwrap().frame();
    let bbox = [[-0.5, 0.0, -0.25], [0.5, 0.8, 0.25]];
    give_box_frame(
        &mut session,
        near,
        primary,
        ([10.0, 1.0, 20.0], [0.0, 0.0, 1.0]),
        bbox,
        (1, [1.0, 1.0, 20.0, 0.5, 0.01]),
    );
    // Past the grid's last column: the unsigned clamp moves it there. Its
    // cached box is marked stale, so the census refreshes it from the
    // (empty) hierarchy, which keeps the constructor's inverted box.
    let far_frame = give_box_frame(
        &mut session,
        far,
        primary,
        ([500.0, 0.0, 20.0], [0.0, 0.0, 1.0]),
        bbox,
        (1, [1.0, 1.0, 20.0, 0.5, 0.01]),
    );
    let (_, arena) = session.content_and_arena_mut_for_test();
    arena.graph.projected_state_mut(far_frame).unwrap().flags &= !0x40;
    assert_eq!(session.actors_game_init(), None);
    let census = session.box_new_census().unwrap();
    // The frameless one has no LoadData, so its `is_box` stays 0 (a wheel).
    assert_eq!(
        (census.boxes, census.wheels, census.is_box_not_one),
        (2, 1, 0)
    );
    assert_eq!(
        (census.frameless, census.dead_frame, census.bounds_error),
        (1, 0, 0)
    );
    assert_eq!(census.stale_bounds, 1);
    assert_eq!((census.grid_cells, census.clamped_to_last_cell), (3, 1));
    assert_eq!(census.holding_game_init_state, 0);
    let (_, arena) = session.content_and_arena_mut_for_test();
    let refreshed = arena.hierarchy_bounds_snapshot(far_frame).unwrap().bbox;
    assert_ne!(refreshed, bbox);
    assert_eq!(
        census.inverted_bbox,
        usize::from(refreshed[0][0] > refreshed[1][0])
    );
    assert_eq!(census.inertia.iter().map(|(_, n)| n).sum::<usize>(), 2);
    assert!(census
        .inertia
        .iter()
        .any(|&(arm, n)| arm == BoxInertiaArm::Cubic && n >= 1));
    assert_eq!(census.sphere.iter().map(|(_, n)| n).sum::<usize>(), 2);
    assert!(census
        .sphere
        .iter()
        .any(|&(arm, n)| arm == SphereRadiusArm::Sqrt && n >= 1));
    // A second census finds the refreshed box valid.
    assert_eq!(session.box_new_census().unwrap().stale_bounds, 0);
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

/// A door's frame: a dummy at `pos` under `parent` whose hierarchy volume
/// comes from a child leaf frame holding `bbox` (so `GetHRBoundVolume`
/// recomputes it natively after the links change), the actor's frame, and
/// its user data holding the actor as the mission load publishes it.
fn give_door_frame(
    session: &mut MissionLoadSession,
    actor: crate::script_scheduler::ActorReferenceId,
    parent: crate::frame_transform::FrameKey,
    pos: [f32; 3],
    bbox: [[f32; 3]; 2],
    leaves: &mut Vec<crate::frame_transform::FrameKey>,
) -> crate::frame_transform::FrameKey {
    use crate::actor_frames::FrameUserData;
    let (content, arena) = session.content_and_arena_mut_for_test();
    let key = arena.create_dummy_frame().unwrap();
    arena.set_frame_position(key, pos).unwrap();
    arena.graph.link_to(key, Some(parent)).unwrap();
    let leaf = arena.create_dummy_frame().unwrap();
    arena.graph.link_to(leaf, Some(key)).unwrap();
    arena.set_hr_bounds_for_test(leaf, bbox);
    leaves.push(leaf);
    let record = arena.create_actor_data_record(Some(actor)).unwrap();
    arena
        .set_user_data(key, FrameUserData::ActorRecord(record))
        .unwrap();
    let state = content.actors.world.base_state_mut_for_test(actor);
    state.frame = Some(arena.lookup_reference(key));
    state.release_frame = 1;
    key
}

#[test]
fn actors_game_init_runs_doors_with_their_master_and_disposal_releases_them() {
    use crate::actor_world::{
        DoorGameInitCall, DoorGameInitPath, ACTSTATE_ACTIVE, ACTSTATE_INACTIVE, ACTSTATE_NONE,
    };
    use crate::door_actor::{
        DoorLink, DoorMotionState, DOORF_IN_GAMEINIT, DOORF_LOCKED, DOORF_NO_COLL, DOORF_NO_USE,
        DOORF_SILENT, DOORF_USING,
    };
    use crate::game_collision::{DynamicCollisionMatrix, DYNCOLLF_BOX, DYNCOLL_OBB};
    use crate::using_object::{UsingObjectId, USING_ACTION_CLOSE_DOOR, USING_ACTION_OPEN_DOOR};
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    session
        .collision_mut_for_test()
        .install_dynamic_grid_for_test(box_test_grid());
    let (content, _) = session.content_and_arena_mut_for_test();
    // The slave comes first in the list, so its first call finds its master
    // not in its GameInit and returns after the prefix.
    let slave = content.create_mission_actor_for_test(6);
    let master = content.create_mission_actor_for_test(6);
    let open = content.create_mission_actor_for_test(6);
    let passive = content.create_mission_actor_for_test(6);
    let scene = session.scene().unwrap().unwrap();
    let primary = session.arena().scene_primary_sector(scene).unwrap().frame();
    // A leaf 0.9 wide along +x from its hinge, 2 high, 0.1 thick.
    let mut leaves = Vec::new();
    let leaf = [[-0.05, 0.0, -0.05], [0.9, 2.0, 0.05]];
    let master_frame = give_door_frame(
        &mut session,
        master,
        primary,
        [10.0, 0.0, 20.0],
        leaf,
        &mut leaves,
    );
    let slave_frame = give_door_frame(
        &mut session,
        slave,
        master_frame,
        [1.8, 0.0, 0.0],
        leaf,
        &mut leaves,
    );
    let open_frame = give_door_frame(
        &mut session,
        open,
        primary,
        [-30.0, 0.0, 40.0],
        leaf,
        &mut leaves,
    );
    give_door_frame(
        &mut session,
        passive,
        primary,
        [55.0, 0.0, -25.0],
        leaf,
        &mut leaves,
    );
    let (content, _) = session.content_and_arena_mut_for_test();
    let world = &mut content.actors.world;
    world.door_mut_for_test(open).open = 1;
    world.door_mut_for_test(passive).passive = 1;
    world.door_mut_for_test(passive).locked = 1;
    // Init's PlayerSelect runs ResetLinks on every door.
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    let (content, _) = session.content_and_arena_mut_for_test();
    let world = &mut content.actors.world;
    for door in [slave, master, open, passive] {
        world.base_state_mut_for_test(door).state_1c = ACTSTATE_NONE;
    }
    // The slave alone: its master is not in its GameInit, so it returns
    // before C_actor::GameInit, whose stores (ACTIVE, the saved
    // placement) are absent; only the prefix and the master link remain.
    assert_eq!(
        session.door_game_init_for_test(slave),
        Ok(vec![DoorGameInitCall {
            door: slave,
            path: DoorGameInitPath::DeferredToMaster,
            depth: 0
        }])
    );
    {
        let world = &session.loader().unwrap().content.actors.world;
        let state = world.state(slave).unwrap();
        assert_eq!(state.act_state(), ACTSTATE_NONE);
        assert!(state.saved_placement.is_none());
        let door = world.door(slave).unwrap();
        assert_eq!(door.master, DoorLink::Door(Some(master)));
        assert_eq!(door.lock_sound_time, 0);
        assert_eq!(door.flags, 0);
        assert!(!door.coll.in_cell());
        assert_eq!(session.collision().dynamic_entry_count(), 0);
    }
    let (result, _) = presented_actors_game_init(&mut session);
    assert_eq!(result, Ok(()));
    let report = session.actors_game_init().unwrap().clone();
    let matrix = {
        let (_, arena) = session.content_and_arena_mut_for_test();
        arena.world_matrix(open_frame).unwrap()
    };
    let call = |door, path, depth| DoorGameInitCall { door, path, depth };
    assert_eq!(
        report.door_inits,
        vec![
            call(slave, DoorGameInitPath::DeferredToMaster, 0),
            call(slave, DoorGameInitPath::Slave, 1),
            call(master, DoorGameInitPath::Full, 0),
            call(open, DoorGameInitPath::Full, 0),
            call(passive, DoorGameInitPath::Full, 0),
        ]
    );
    assert!(session.game_state().act_state_changed());
    let arena = session.arena();
    let world = &session.loader().unwrap().content.actors.world;
    for door in [slave, master, open, passive] {
        let state = world.state(door).unwrap();
        assert_eq!(state.act_state(), ACTSTATE_INACTIVE, "{door:?}");
        assert!(world.door(door).unwrap().flags & DOORF_IN_GAMEINIT != 0);
    }
    // Master and slave: linked both ways; the slave silent with no using
    // object, relinked from the master's frame to the master frame's parent.
    let m = world.door(master).unwrap();
    let s = world.door(slave).unwrap();
    assert_eq!(m.linked, DoorLink::Door(Some(slave)));
    assert_eq!(m.master, DoorLink::Door(None));
    assert_eq!(s.master, DoorLink::Door(Some(master)));
    assert_eq!(s.flags, DOORF_NO_USE | DOORF_SILENT | DOORF_IN_GAMEINIT);
    assert_eq!(arena.links(slave_frame).unwrap().parent, Some(primary));
    assert_eq!(m.flags, DOORF_USING | DOORF_IN_GAMEINIT);
    // The census after the step: the frame tree no longer shows the pair
    // (the slave's frame left the master's), the stored links do.
    {
        let census = session.door_census().unwrap();
        let slave_entry = census.iter().find(|entry| entry.actor == slave).unwrap();
        assert_eq!(slave_entry.parent_door, None);
        assert_eq!(slave_entry.master, Ok(Some(master)));
        assert!(slave_entry.game_init_done);
        let master_entry = census.iter().find(|entry| entry.actor == master).unwrap();
        assert_eq!(master_entry.child_door, None);
        assert_eq!(master_entry.linked, Ok(Some(slave)));
        assert_eq!(master_entry.motion_state, Ok(DoorMotionState::Closed));
    }
    let world = &session.loader().unwrap().content.actors.world;
    // The passive locked door: no collision, no using object.
    let p = world.door(passive).unwrap();
    assert_eq!(
        p.flags,
        DOORF_NO_COLL | DOORF_NO_USE | DOORF_LOCKED | DOORF_IN_GAMEINIT
    );
    assert!(!p.coll.in_cell());
    // The grid lists the three doors with collision, the using list the
    // two that offer an action, in GameInit order.
    assert_eq!(session.collision().dynamic_entry_count(), 3);
    assert_eq!(
        session
            .using_object()
            .objects()
            .iter()
            .map(|entry| entry.object)
            .collect::<Vec<_>>(),
        vec![UsingObjectId::Door(master), UsingObjectId::Door(open)]
    );
    let volumes: Vec<_> = [slave_frame, master_frame, open_frame]
        .into_iter()
        .map(|frame| {
            let (_, arena) = session.content_and_arena_mut_for_test();
            let volume = arena.hr_bound_volume(frame).unwrap();
            let world = arena.world_matrix(frame).unwrap();
            (volume, world.try_transform_point(volume.center).unwrap())
        })
        .collect();
    let world = &session.loader().unwrap().content.actors.world;
    let m = world.door(master).unwrap();
    for (door, (volume, center)) in [slave, master, open].into_iter().zip(volumes) {
        let d = world.door(door).unwrap();
        let frame = world.state(door).unwrap().frame.unwrap();
        assert!(d.coll.in_cell());
        assert_eq!(d.coll.kind, DYNCOLL_OBB);
        assert_eq!(d.coll.flags, DYNCOLLF_BOX);
        assert_eq!(d.coll.owner, Some(door));
        assert_eq!(d.coll.frame, Some(frame));
        assert_eq!(d.coll.bbox, leaf);
        assert_eq!(
            d.coll.matrix,
            Some(DynamicCollisionMatrix::FrameWorld(frame))
        );
        assert_eq!(
            d.coll.inv_matrix,
            Some(DynamicCollisionMatrix::DoorInvMatrix(door))
        );
        // Unit scale: the hierarchy sphere's radius, its centre carried by
        // the world matrix after the turn.
        assert_eq!(volume.bbox, leaf);
        assert_eq!(d.coll.sphere_radius, volume.radius);
        assert_eq!(d.coll.sphere_pos, center);
        // Wide in x, its min.x nearer the hinge: the normal is +z, and the
        // leaf's end 0.4 beyond max.x.
        assert_eq!(d.normal, [0.0, 0.0, 1.0]);
        assert_eq!(d.leaf_end, [0.9 + f32::from_bits(0x3ecc_cccd), 0.0, 0.0]);
    }
    // The closed master at angle 0: no turn, the sphere's centre moved by
    // the translation only; its using object between both leaves.
    assert_eq!(m.state, DoorMotionState::Closed as u32);
    assert_eq!(m.angle, 0.0);
    assert_eq!(m.coll.sphere_pos, [10.425, 1.0, 20.0]);
    assert_eq!(m.using_object.pos, [10.9, 0.0, 20.0]);
    // |edge| + .15 = 1.05 > .75.
    assert_eq!(
        m.using_object.radius_sq,
        crate::native_precision::add(0.9, f32::from_bits(0x3e19_999a))
    );
    assert_eq!(m.using_object.actor, Some(master));
    assert_eq!(m.using_object.item.id, 1);
    assert_eq!(m.using_object.item.ammo_loaded, USING_ACTION_OPEN_DOOR);
    assert_eq!(
        m.using_object.item.using_object,
        Some(UsingObjectId::Door(master))
    );
    // The open door: OPEN at max_angle, turned PI/2 about +y (its x axis
    // to +z, its z axis to -x), the sphere moved with it, and the close
    // action offered.
    let o = world.door(open).unwrap();
    assert_eq!(o.state, DoorMotionState::Open as u32);
    assert_eq!(o.angle.to_bits(), 0x3fc9_0fdb);
    assert_eq!(o.using_object.item.ammo_loaded, USING_ACTION_CLOSE_DOOR);
    assert!((matrix.elements[2] - 1.0).abs() < 1e-6, "{matrix:?}");
    assert!((matrix.elements[8] + 1.0).abs() < 1e-6, "{matrix:?}");
    for (axis, expected) in [-30.0f32, 1.0, 40.425].into_iter().enumerate() {
        assert!(
            (o.coll.sphere_pos[axis] - expected).abs() < 1e-5,
            "{:?}",
            o.coll.sphere_pos
        );
    }
    // The using object is placed before TurnFrame, through the unturned
    // matrix: edge * .5 along +x.
    for (axis, expected) in [-29.55f32, 0.0, 40.0].into_iter().enumerate() {
        assert!(
            (o.using_object.pos[axis] - expected).abs() < 1e-5,
            "{:?}",
            o.using_object.pos
        );
    }
    assert_eq!(
        o.inv_matrix.elements.map(f32::to_bits),
        matrix.inverse().unwrap().0.elements.map(f32::to_bits)
    );
    // SetState: a sound refuses once the game is initialized; before it the
    // gate fails silently. A locked door's OPENING returns with no change.
    assert!(session
        .door_set_state_for_test(master, DoorMotionState::Closing, None, true)
        .unwrap_err()
        .contains("Play3DSound"));
    {
        let world = &session.loader().unwrap().content.actors.world;
        for door in [master, slave] {
            assert_eq!(
                world.door(door).unwrap().state,
                DoorMotionState::Closed as u32
            );
            assert_eq!(world.state(door).unwrap().act_state(), ACTSTATE_INACTIVE);
        }
        assert_eq!(
            session.arena().links(master_frame).unwrap().parent,
            Some(primary)
        );
    }
    assert_eq!(
        session.door_set_state_for_test(passive, DoorMotionState::Opening, None, false),
        Ok(())
    );
    let world = &session.loader().unwrap().content.actors.world;
    assert_eq!(
        world.door(passive).unwrap().state,
        DoorMotionState::Closed as u32
    );
    assert_eq!(world.state(passive).unwrap().act_state(), ACTSTATE_INACTIVE);
    // OPENING sent to the slave goes to its master, which passes it back to
    // its linked slave; both are open_away and pick their side from the
    // notifying actor: the passive door at (55, 0, -25) stands on the side
    // of the +z normal (AngleTo 45 degrees), the open door at (-30, 0, 40)
    // behind it (more than PI/2). Both end OPENING and ACTIVE.
    let reverse_after = |session: &mut MissionLoadSession, notify| {
        assert_eq!(
            session.door_set_state_for_test(slave, DoorMotionState::Opening, Some(notify), false),
            Ok(())
        );
        let world = &session.loader().unwrap().content.actors.world;
        [master, slave].map(|door| {
            let d = world.door(door).unwrap();
            assert_eq!(d.state, DoorMotionState::Opening as u32);
            assert_eq!(world.state(door).unwrap().act_state(), ACTSTATE_ACTIVE);
            d.reverse
        })
    };
    assert_eq!(reverse_after(&mut session, passive), [0, 0]);
    assert_eq!(reverse_after(&mut session, open), [1, 1]);
    assert_eq!(reverse_after(&mut session, passive), [0, 0]);
    // CLOSING before the game is initialized: no sound, both CLOSING.
    assert_eq!(
        session.door_set_state_for_test(master, DoorMotionState::Closing, None, false),
        Ok(())
    );
    let world = &session.loader().unwrap().content.actors.world;
    for door in [master, slave] {
        assert_eq!(
            world.door(door).unwrap().state,
            DoorMotionState::Closing as u32
        );
    }
    let counts = session.owned_counts().unwrap();
    assert_eq!(counts.collision_dynamic_objects, 3);
    assert_eq!(counts.using_objects, 2);
    // The test-made leaf frames are the test's to release.
    let (_, arena) = session.content_and_arena_mut_for_test();
    for leaf in leaves {
        arena.graph.link_to(leaf, None).unwrap();
        arena.release(leaf).unwrap();
    }
    discard_with_program_runtimes_or_plain(&mut session);
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

/// A tilted frame: `give_door_frame` with the local rotation `rot`.
#[allow(clippy::too_many_arguments)]
fn give_tilted_door_frame(
    session: &mut MissionLoadSession,
    actor: crate::script_scheduler::ActorReferenceId,
    parent: crate::frame_transform::FrameKey,
    pos: [f32; 3],
    rot: crate::native_transform::SQuat,
    bbox: [[f32; 3]; 2],
    leaves: &mut Vec<crate::frame_transform::FrameKey>,
) -> crate::frame_transform::FrameKey {
    let key = give_door_frame(session, actor, parent, pos, bbox, leaves);
    let (_, arena) = session.content_and_arena_mut_for_test();
    arena.graph.assign_rotation(key, rot).unwrap();
    arena.update_frame(key).unwrap();
    key
}

/// Doors on tilted frames, across a second sector: a master under a plain
/// frame (its slave relinked there), an open reversed door in the omni
/// sector (the turn `rot * q` about the rotated reversed axis, compared in
/// bits), a door under a plain frame whose parent is a door (its placement
/// restored, kept off the sectors), a door placed into the second sector
/// by `SetFrameSectorPos`, and one whose `open_away` side moves it into or
/// out of that sector; then the sound gates once the game is initialized.
#[test]
fn actors_game_init_runs_tilted_doors_across_sectors_omni_and_restore() {
    use crate::actor_world::{DoorGameInitCall, DoorGameInitPath};
    use crate::door_actor::{DoorMotionState, DOORF_LOCKED, DOORF_REVERSE};
    use crate::native_transform::SQuat;
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    session
        .collision_mut_for_test()
        .install_dynamic_grid_for_test(box_test_grid());
    let scene = session.scene().unwrap().unwrap();
    let (content, arena) = session.content_and_arena_mut_for_test();
    let master = content.create_mission_actor_for_test(6);
    let slave = content.create_mission_actor_for_test(6);
    let omni_door = content.create_mission_actor_for_test(6);
    let hinge = content.create_mission_actor_for_test(6);
    let restored = content.create_mission_actor_for_test(6);
    let placed = content.create_mission_actor_for_test(6);
    let swing = content.create_mission_actor_for_test(6);
    let primary = arena.scene_primary_sector(scene).unwrap().frame();
    let omni = arena.scene_omni_sector(scene).unwrap().frame();
    // A second sector around (100, 0, 100).
    let second = arena.create_sector_frame().unwrap();
    arena
        .set_frame_bound_volume(second.frame(), [[90.0, -10.0, 90.0], [110.0, 10.0, 110.0]])
        .unwrap();
    arena.sector_add_to_scene_ring(second, Some(scene)).unwrap();
    // A plain frame between the primary sector and the master.
    let holder = arena.create_dummy_frame().unwrap();
    arena.set_frame_position(holder, [5.0, 0.0, 5.0]).unwrap();
    arena.graph.link_to(holder, Some(primary)).unwrap();
    let tilt = |pitch: f32, yaw: f32| {
        let pitch = SQuat::try_make_axis_angle([1.0, 0.0, 0.0], pitch).unwrap();
        let yaw = SQuat::try_make_axis_angle([0.0, 1.0, 0.0], yaw).unwrap();
        let mut q = yaw.compose(pitch);
        q.try_normalize().unwrap();
        q
    };
    let mut leaves = Vec::new();
    let leaf = [[-0.05, 0.0, -0.05], [0.9, 2.0, 0.05]];
    let master_frame = give_tilted_door_frame(
        &mut session,
        master,
        holder,
        [5.0, 0.0, 15.0],
        tilt(0.3, 0.5),
        leaf,
        &mut leaves,
    );
    let slave_frame = give_tilted_door_frame(
        &mut session,
        slave,
        master_frame,
        [1.8, 0.0, 0.0],
        tilt(-0.2, 0.0),
        leaf,
        &mut leaves,
    );
    let omni_frame = give_tilted_door_frame(
        &mut session,
        omni_door,
        primary,
        [-30.0, 0.0, 40.0],
        tilt(0.4, -0.7),
        leaf,
        &mut leaves,
    );
    let hinge_frame = give_door_frame(
        &mut session,
        hinge,
        primary,
        [55.0, 0.0, -25.0],
        leaf,
        &mut leaves,
    );
    let (_, arena) = session.content_and_arena_mut_for_test();
    let plain = arena.create_dummy_frame().unwrap();
    arena.set_frame_position(plain, [0.5, 0.0, 0.0]).unwrap();
    arena.graph.link_to(plain, Some(hinge_frame)).unwrap();
    let restored_frame = give_tilted_door_frame(
        &mut session,
        restored,
        plain,
        [0.2, 0.0, 0.3],
        tilt(0.25, 1.1),
        leaf,
        &mut leaves,
    );
    let placed_frame = give_door_frame(
        &mut session,
        placed,
        primary,
        [100.0, 0.0, 100.0],
        leaf,
        &mut leaves,
    );
    let swing_frame = give_door_frame(
        &mut session,
        swing,
        primary,
        [100.0, 0.0, 89.5],
        leaf,
        &mut leaves,
    );
    let (content, arena) = session.content_and_arena_mut_for_test();
    // The omni door's world matrix as GameInit's LinkTo(omni sector,
    // I3DLINK_UPDMATRIX) leaves it, from a twin frame given the same link.
    let twin = arena.create_dummy_frame().unwrap();
    arena.set_frame_position(twin, [-30.0, 0.0, 40.0]).unwrap();
    arena.graph.link_to(twin, Some(primary)).unwrap();
    arena.graph.assign_rotation(twin, tilt(0.4, -0.7)).unwrap();
    arena.update_frame(twin).unwrap();
    arena.link_frame(twin, Some(omni), 1).unwrap();
    let omni_world = arena.world_matrix(twin).unwrap();
    arena.graph.link_to(twin, None).unwrap();
    arena.release(twin).unwrap();
    let restored_local = arena.state(restored_frame).unwrap().local;
    let master_world = arena.world_matrix(master_frame).unwrap();
    let world = &mut content.actors.world;
    {
        let o = world.door_mut_for_test(omni_door);
        o.open = 1;
        o.in_omni_sector = 1;
        o.reverse = 1;
    }
    world.door_mut_for_test(hinge).locked = 1;
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    let (content, _) = session.content_and_arena_mut_for_test();
    for door in [master, slave, omni_door, hinge, restored, placed, swing] {
        content.actors.world.base_state_mut_for_test(door).state_1c =
            crate::actor_world::ACTSTATE_NONE;
    }
    let (result, _) = presented_actors_game_init(&mut session);
    assert_eq!(result, Ok(()));
    let report = session.actors_game_init().unwrap().clone();
    let call = |door, path, depth| DoorGameInitCall { door, path, depth };
    assert_eq!(
        report.door_inits,
        vec![
            call(slave, DoorGameInitPath::Slave, 1),
            call(master, DoorGameInitPath::Full, 0),
            call(slave, DoorGameInitPath::AlreadyDone, 0),
            call(omni_door, DoorGameInitPath::Full, 0),
            call(hinge, DoorGameInitPath::Full, 0),
            call(restored, DoorGameInitPath::Full, 0),
            call(placed, DoorGameInitPath::Full, 0),
            call(swing, DoorGameInitPath::Full, 0),
        ]
    );
    let (content, arena) = session.content_and_arena_mut_for_test();
    let world = &content.actors.world;
    let parent =
        |arena: &mut crate::model_loading::ModelArena, frame| arena.links(frame).unwrap().parent;
    // The slave went to the primary sector, then to its master frame's
    // parent (the plain frame) while the master was still there; the
    // master then went to the primary sector itself.
    assert_eq!(parent(arena, slave_frame), Some(holder));
    assert_eq!(parent(arena, master_frame), Some(primary));
    // The master's normal: the local +z rotated by its tilted world matrix.
    let m = world.door(master).unwrap();
    for lane in 0..3 {
        assert!(
            (m.normal[lane] - master_world.elements[8 + lane]).abs() < 1e-6,
            "{:?} {:?}",
            m.normal,
            master_world
        );
    }
    assert!(m.normal[1].abs() > 0.1, "the tilt reaches the normal");
    // The omni door: in the omni sector, reversed, turned by rot * q about
    // the reversed axis carried by its tilted world matrix.
    assert_eq!(parent(arena, omni_frame), Some(omni));
    let o = world.door(omni_door).unwrap();
    assert!(o.flags & DOORF_REVERSE != 0);
    assert_eq!(o.state, DoorMotionState::Open as u32);
    let axis = [
        -omni_world.elements[4],
        -omni_world.elements[5],
        -omni_world.elements[6],
    ];
    assert_eq!(
        o.rot.wxyz.map(f32::to_bits),
        SQuat::try_make_from_matrix(&omni_world)
            .unwrap()
            .wxyz
            .map(f32::to_bits)
    );
    let q = SQuat::try_make_axis_angle_reduced(axis, o.max_angle).unwrap();
    let mut expected = o.rot.compose(q);
    expected.try_normalize().unwrap();
    let mut swapped = q.compose(o.rot);
    swapped.try_normalize().unwrap();
    assert_ne!(
        expected.wxyz.map(f32::to_bits),
        swapped.wxyz.map(f32::to_bits),
        "the tilt makes the order matter"
    );
    assert_eq!(
        arena
            .graph
            .frame_rotation(omni_frame)
            .unwrap()
            .wxyz
            .map(f32::to_bits),
        expected.wxyz.map(f32::to_bits)
    );
    // The door under a plain frame whose parent is a door: its saved
    // placement restored under that frame, not moved to a sector.
    assert_eq!(parent(arena, restored_frame), Some(plain));
    assert_eq!(
        arena.state(restored_frame).unwrap().local.elements[12..15],
        restored_local.elements[12..15]
    );
    // SetFrameSectorPos put the door at (100, 0, 100) into the second
    // sector, the one at (100, 0, 89.5) stays in the primary one.
    assert_eq!(parent(arena, placed_frame), Some(second.frame()));
    assert_eq!(parent(arena, swing_frame), Some(primary));
    let h = world.door(hinge).unwrap();
    assert!(h.flags & DOORF_LOCKED != 0);
    assert_eq!(session.collision().dynamic_entry_count(), 7);
    assert_eq!(session.using_object().objects().len(), 6);
    // open_away: the hinge door (at -z) is in front of the swing door's +z
    // normal, so its OPENING keeps the side and SetFrameSectorPos one
    // normal ahead (z 90.5) moves it into the second sector; the placed
    // door (at +z) is behind, so the side flips and z 88.5 moves it back.
    for (notify, reverse, sector) in [
        (hinge, 0, second.frame()),
        (placed, 1, primary),
        (hinge, 0, second.frame()),
    ] {
        assert_eq!(
            session.door_set_state_for_test(swing, DoorMotionState::Opening, Some(notify), false),
            Ok(())
        );
        let (content, arena) = session.content_and_arena_mut_for_test();
        assert_eq!(content.actors.world.door(swing).unwrap().reverse, reverse);
        assert_eq!(parent(arena, swing_frame), Some(sector));
    }
    // Once the game is initialized, the open sound and the locked door's
    // lock sound would play: both refuse with no effect.
    let before = |session: &MissionLoadSession, door| {
        let world = &session.loader().unwrap().content.actors.world;
        (
            world.door(door).unwrap().state,
            world.state(door).unwrap().act_state(),
        )
    };
    for door in [swing, hinge] {
        let kept = before(&session, door);
        assert!(session
            .door_set_state_for_test(door, DoorMotionState::Opening, Some(master), true)
            .unwrap_err()
            .contains("Play3DSound"));
        assert_eq!(before(&session, door), kept);
    }
    // Before it, the locked door's OPENING returns with no change.
    let kept = before(&session, hinge);
    assert_eq!(
        session.door_set_state_for_test(hinge, DoorMotionState::Opening, None, false),
        Ok(())
    );
    assert_eq!(before(&session, hinge), kept);
    // The test-made frames are the test's to release: the door frames
    // below them go back to the primary sector first.
    let (_, arena) = session.content_and_arena_mut_for_test();
    for leaf in leaves {
        arena.graph.link_to(leaf, None).unwrap();
        arena.release(leaf).unwrap();
    }
    for frame in [slave_frame, restored_frame, placed_frame, swing_frame] {
        arena.graph.link_to(frame, Some(primary)).unwrap();
    }
    for frame in [holder, plain, second.frame()] {
        arena.graph.link_to(frame, None).unwrap();
        arena.release(frame).unwrap();
    }
    discard_with_program_runtimes_or_plain(&mut session);
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

/// An open slave's `SetState(OPENING, player, 1, 1)` goes to its master,
/// whose `GameInit` has not yet stored its `normal`. Without a player the
/// master only takes OPENING and ACTIVE, which its own `GameInit` then
/// overwrites; with one, `open_away` (the constructor default) would read
/// the master's unwritten `normal` (natively leftover allocation memory,
/// read and used), so the step's admission refuses before any effect. A
/// locked master returns before `open_away`, so its slave is admitted.
#[test]
fn an_open_slave_sets_its_master_opening_and_its_admission_refuses_the_unwritten_normal() {
    use crate::actor_world::{DoorGameInitCall, DoorGameInitPath, ACTSTATE_INACTIVE};
    use crate::door_actor::DoorMotionState;
    for (with_player, permissive) in [(false, false), (true, false), (true, true)] {
        let fixture = Fixture::new();
        let mut session = session_after_shadow_models(&fixture);
        session.set_permissive_original_data(permissive);
        session
            .collision_mut_for_test()
            .install_dynamic_grid_for_test(box_test_grid());
        let (content, _) = session.content_and_arena_mut_for_test();
        let master = content.create_mission_actor_for_test(6);
        let slave = content.create_mission_actor_for_test(6);
        let scene = session.scene().unwrap().unwrap();
        let primary = session.arena().scene_primary_sector(scene).unwrap().frame();
        let mut leaves = Vec::new();
        let leaf = [[-0.05, 0.0, -0.05], [0.9, 2.0, 0.05]];
        let master_frame = give_door_frame(
            &mut session,
            master,
            primary,
            [10.0, 0.0, 20.0],
            leaf,
            &mut leaves,
        );
        give_door_frame(
            &mut session,
            slave,
            master_frame,
            [1.8, 0.0, 0.0],
            leaf,
            &mut leaves,
        );
        let (content, _) = session.content_and_arena_mut_for_test();
        content.actors.world.door_mut_for_test(slave).open = 1;
        assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
        // A separate frame supplies a nonzero direction in permissive mode.
        session
            .game_inline_mut()
            .set_player(with_player.then_some(slave));
        if with_player && !permissive {
            let (result, _) = presented_actors_game_init(&mut session);
            assert!(result.unwrap_err().contains("open slave"));
            assert!(session.actors_game_init().is_none());
            let world = &session.loader().unwrap().content.actors.world;
            for door in [master, slave] {
                let d = world.door(door).unwrap();
                assert_eq!(d.flags, 0);
                assert!(!d.coll.in_cell());
                assert!(!d.normal_known);
            }
            assert_eq!(session.collision().dynamic_entry_count(), 0);
            assert!(session.using_object().objects().is_empty());
            let census = session.door_census().unwrap();
            assert!(census[1].refusal.as_deref().unwrap().contains("open slave"));
            let (content, _) = session.content_and_arena_mut_for_test();
            content.actors.world.door_mut_for_test(master).locked = 1;
            assert_eq!(session.door_census().unwrap()[1].refusal, None);
        }
        let result = session.door_game_init_for_test(master);
        let world = &session.loader().unwrap().content.actors.world;
        if with_player && !permissive {
            // The locked master: OPENING returns before open_away.
            assert!(result.is_ok(), "{result:?}");
            assert!(world.door(slave).unwrap().coll.in_cell());
        } else {
            assert_eq!(
                result,
                Ok(vec![
                    DoorGameInitCall {
                        door: slave,
                        path: DoorGameInitPath::Slave,
                        depth: 1
                    },
                    DoorGameInitCall {
                        door: master,
                        path: DoorGameInitPath::Full,
                        depth: 0
                    },
                ])
            );
            let s = world.door(slave).unwrap();
            assert_eq!(s.state, DoorMotionState::Open as u32);
            assert_eq!(s.angle.to_bits(), 0x3fc9_0fdb);
            assert!(s.normal_known && world.door(master).unwrap().normal_known);
            assert!(s.coll.in_cell() && world.door(master).unwrap().coll.in_cell());
            let m = world.door(master).unwrap();
            assert_eq!(m.state, DoorMotionState::Closed as u32);
            assert_eq!(m.angle, 0.0);
            assert_eq!(world.state(master).unwrap().act_state(), ACTSTATE_INACTIVE);
        }
        let (_, arena) = session.content_and_arena_mut_for_test();
        for leaf in leaves {
            arena.graph.link_to(leaf, None).unwrap();
            arena.release(leaf).unwrap();
        }
        discard_with_program_runtimes_or_plain(&mut session);
        assert_eq!(session.owned_counts().unwrap(), Default::default());
    }
}

/// Terminal disposal whether or not a detector left a program runtime.
fn discard_with_program_runtimes_or_plain(session: &mut MissionLoadSession) {
    match session.discard_terminal() {
        Ok(()) => {}
        Err(crate::mission_load_session::MissionDiscardCallError::ProgramRuntimeRetained) => {
            session
                .discard_terminal_after_interrupted_init_host()
                .unwrap();
        }
        Err(error) => panic!("{error:?}: {:?}", session.discard_failure()),
    }
}

/// A pedestrian model: dummies "neck", "back1" (with `back1` as its
/// property) and "base" under the model root.
fn pedestrian_4ds(back1: &[u8]) -> Vec<u8> {
    fn dummy(name: &[u8], property: &[u8]) -> Vec<u8> {
        let mut bytes = vec![6u8];
        bytes.extend(0u16.to_le_bytes());
        for value in [0f32, 0., 0., 1., 1., 1., 1., 0., 0., 0.] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.push(0);
        bytes.push(u8::try_from(name.len()).unwrap());
        bytes.extend(name);
        bytes.push(u8::try_from(property.len()).unwrap());
        bytes.extend(property);
        bytes.extend([0; 24]);
        bytes
    }
    let mut bytes = b"4DS\0".to_vec();
    bytes.extend(29u16.to_le_bytes());
    bytes.extend([0; 8]);
    bytes.extend(0u16.to_le_bytes());
    bytes.extend(3u16.to_le_bytes());
    bytes.extend(dummy(b"neck", b""));
    bytes.extend(dummy(b"back1", back1));
    bytes.extend(dummy(b"base", b""));
    bytes.push(0);
    bytes
}

/// `C_traffic_generator::LoadData` version 1: `max_dist` 100, then the
/// models with their counts.
fn traffic_generator_data(max_active: u32, models: &[(&[u8], u32)]) -> Vec<u8> {
    let mut bytes = 1u32.to_le_bytes().to_vec();
    bytes.push(1);
    for bits in [
        0x42c8_0000u32,
        0x42c8_0000,
        0x4248_0000,
        0x42b4_0000,
        0x4248_0000,
    ] {
        bytes.extend(bits.to_le_bytes());
    }
    bytes.extend(max_active.to_le_bytes());
    bytes.extend((models.len() as u32).to_le_bytes());
    for (name, _) in models {
        let mut record = [0xa5u8; 17];
        record[..name.len()].copy_from_slice(name);
        if name.len() < 17 {
            record[name.len()] = 0;
        }
        bytes.extend(record);
    }
    for (_, count) in models {
        bytes.extend(count.to_le_bytes());
    }
    bytes
}

/// The MSVC LCG of the game's CRT stream, written out independently.
fn msvc_rand(state: &mut u32) -> u32 {
    *state = state.wrapping_mul(214_013).wrapping_add(2_531_011);
    (*state >> 16) & 0x7fff
}

#[test]
fn actors_game_init_runs_traffic_generators_and_disposal_releases_their_pedestrians() {
    use crate::actor_world::ActorVtable;
    use crate::animation_controller::PoseId;
    use crate::game_collision::{DynamicCollisionMatrix, DYNCOLLF_HUMAN, DYNCOLL_OBB};
    use crate::using_object::{UsingObjectId, UsingObjectMatrix, USING_ACTION_TALK};
    let fixture = Fixture::new();
    fixture.write("models/walker.4ds", &pedestrian_4ds(b"baa095"));
    fixture.write("models/cop.4ds", &pedestrian_4ds(b"aaB100"));
    let mut session = session_after_shadow_models_in(&fixture, &[b"models"]);
    let (content, _) = session.content_and_arena_mut_for_test();
    let plain = content.create_mission_actor_for_test(1);
    let crowd = content.create_mission_actor_for_test(18);
    let empty = content.create_mission_actor_for_test(18);
    // A zero-count model's name is never read: no NUL within its record.
    let unterminated = [b'x'; 17];
    content.load_traffic_generator_for_test(
        crowd,
        &traffic_generator_data(
            5,
            &[(b"walker.i3d", 2), (&unterminated, 0), (b"cop.i3d", 1)],
        ),
    );
    content.load_traffic_generator_for_test(empty, &traffic_generator_data(10, &[]));
    assert_eq!(
        content.actors.world.state(crowd).unwrap().vtable,
        ActorVtable::TrafficGenerator
    );
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    stage_track_slots(&mut session);
    // The stream as `srand` left it is a host input; fix it for the test.
    session.game_inline_mut().seed_random(12345);
    let lives_before = session.arena().live_frame_count();
    let (result, _) = presented_actors_game_init(&mut session);
    assert_eq!(result, Ok(()), "{:?}", session.actors_game_init());
    let report = session.actors_game_init().unwrap().clone();
    assert_eq!(
        report
            .census
            .iter()
            .map(|entry| (entry.class.as_str(), entry.count, entry.owned))
            .collect::<Vec<_>>(),
        [("C_actor", 1, true), ("C_traffic_generator", 2, true)]
    );
    assert_eq!(
        report
            .game_inits
            .iter()
            .map(|(actor, _)| *actor)
            .collect::<Vec<_>>(),
        [plain, crowd, empty]
    );
    // The order: 30 swaps of an (a, b) pair drawn a first, from the seed.
    let mut stream = 12345u32;
    let mut expected_order = vec![0, 1, 2];
    for _ in 0..30 {
        let a = (msvc_rand(&mut stream) % 3) as usize;
        let b = (msvc_rand(&mut stream) % 3) as usize;
        expected_order.swap(a, b);
    }
    // A scratch replay of the LCG gives the same order.
    assert_eq!(expected_order, [2, 1, 0]);
    assert_eq!(session.game_state().random_state(), stream);
    // Pairing each b with the next a would leave the stream at the same
    // place with a different order for this seed.
    let mut wrong = 12345u32;
    let mut draws: Vec<u32> = (0..60).map(|_| msvc_rand(&mut wrong)).collect();
    draws.rotate_left(1);
    let mut misordered = vec![0, 1, 2];
    for pair in draws.chunks(2) {
        misordered.swap((pair[0] % 3) as usize, (pair[1] % 3) as usize);
    }
    assert_ne!(misordered, expected_order);
    let [crowd_init, empty_init] = &report.traffic_inits[..] else {
        panic!("{:?}", report.traffic_inits)
    };
    assert_eq!(crowd_init.order, expected_order);
    let slots: Vec<u32> = crowd_init
        .create_models
        .iter()
        .map(|call| call.element)
        .collect();
    assert_eq!(
        slots,
        expected_order.iter().map(|&i| i as u32).collect::<Vec<_>>()
    );
    assert_eq!(
        crowd_init
            .create_models
            .iter()
            .map(|call| (
                call.name.as_slice(),
                call.open_result,
                call.set_pose_result,
                call.created
            ))
            .collect::<Vec<_>>(),
        [
            (&b"walker.i3d"[..], Some(0), Some(0), true),
            (&b"walker.i3d"[..], Some(0), Some(0), true),
            (&b"cop.i3d"[..], Some(0), Some(0), true),
        ]
    );
    let cop = expected_order[2];
    assert_eq!(
        (
            crowd_init.max_active_loaded,
            crowd_init.max_active,
            crowd_init.police_counted,
            crowd_init.police_scaled,
            crowd_init.police_last,
            crowd_init.next_try
        ),
        (5, 3, 1, 1, cop, 2)
    );
    assert_eq!(
        (
            empty_init.order.len(),
            empty_init.max_active,
            empty_init.police_last,
            empty_init.next_try
        ),
        (0, 0, -1, -1)
    );
    let don_ocas = session.game_state().don_ocas();
    let tick = session.traffic_generator().tick();
    assert_eq!(
        (
            tick.t_scream(),
            tick.first_frame(),
            tick.try_do_rici(),
            tick.all_visible(),
            tick.taxi_timer(),
            tick.t_horn()
        ),
        (0, true, 2123, true, 0, 0)
    );
    let (content, arena) = session.content_and_arena_mut_for_test();
    let world = &content.actors.world;
    let generator = world.traffic_generator(crowd).unwrap();
    assert_eq!(generator.total_bits(), Some(3));
    let game_init = generator.game_init();
    assert_eq!(
        (
            game_init.active,
            game_init.max_active_orig,
            game_init.num_active,
            game_init.num_elements,
            game_init.next_try,
            game_init.police_last
        ),
        (Some(false), Some(5), Some(0), Some(3), Some(2), Some(cop))
    );
    assert!(world.traffic_generator(empty).unwrap().elements().is_none());
    let elements = generator.elements().unwrap();
    assert_eq!(elements.len(), 3);
    let mut necks = Vec::new();
    for (index, element) in elements.iter().enumerate() {
        let is_cop = index as i32 == cop;
        let model = element.frame().unwrap();
        let root = model.root();
        let reference = arena.lookup_reference(root);
        assert_eq!(element.generator(), Some(crowd));
        assert!(!element.active());
        assert_eq!(element.made_human(), Some(false));
        assert_eq!(element.max_dist(), Some(0x42c8_0000));
        // "baa095": 95 * 0.01f; "aaB100" upper-cased: kind 1, police.
        let (scale_bits, model_type) = if is_cop {
            (0x3f80_0000, [0, 0, 1])
        } else {
            (0x3f73_3333, [1, 0, 0])
        };
        assert_eq!(element.scale().map(f32::to_bits), Some(scale_bits));
        assert_eq!(element.model_type().stored(), Some(model_type));
        let state = arena.state(root).unwrap();
        assert_eq!(state.scale.map(f32::to_bits), [scale_bits; 3]);
        // FFTREE | WMAT_VALID | MAT_VALID | QUAT_VALID | ROT_VALID; ON,
        // UPDATE and the bound-volume bits clear (see the buffered test).
        assert_eq!(state.flags, 0x2000_003c, "{:#010x}", state.flags);
        assert_eq!(arena.frame_name_or_empty(root).unwrap(), b"p_traff_elem");
        let slot = crate::actor_world::get_frame_actor(arena, root)
            .unwrap()
            .unwrap();
        assert_eq!(arena.actor_data_record(slot).unwrap(), Some(crowd));
        // "base" is a dummy, not a SNGM/SMMR visual.
        assert_eq!(element.base(), Some(None));
        let neck = element.neck().unwrap();
        // CreatePose's reference and the neck interpolator's.
        assert_eq!(arena.poses.pose(neck).unwrap().refcount(), 2);
        assert_eq!(
            arena.poses.pose(neck).unwrap().scale().map(f32::to_bits),
            [0x3f80_0000; 3]
        );
        necks.push(neck);
        let coll = element.coll();
        assert_eq!(coll.kind, DYNCOLL_OBB);
        assert_eq!(coll.flags, DYNCOLLF_HUMAN);
        assert_eq!(coll.frame, Some(reference));
        assert_eq!(coll.owner, don_ocas);
        assert!(!coll.in_cell());
        assert_eq!(coll.sphere_pos.map(f32::to_bits), [0, 0.9f32.to_bits(), 0]);
        assert_eq!(
            coll.sphere_radius.to_bits(),
            (f32::from_bits(scale_bits) * 1.15f32).to_bits()
        );
        assert_eq!(
            coll.bbox.map(|v| v.map(f32::to_bits)),
            [
                [(-0.5f32).to_bits(), 0, (-0.5f32).to_bits()],
                [0.5f32.to_bits(), 0x3fe6_6666, 0.5f32.to_bits()]
            ]
        );
        assert_eq!(
            coll.matrix,
            Some(DynamicCollisionMatrix::FrameWorld(reference))
        );
        assert_eq!(
            coll.inv_matrix,
            Some(DynamicCollisionMatrix::TrafficElementInvMatrix {
                generator: crowd,
                element: index as u32
            })
        );
        let inverse = element.inv_matrix().unwrap().elements;
        let reciprocal = (1.0f32 / f32::from_bits(scale_bits)).to_bits();
        assert_eq!(
            [inverse[0], inverse[5], inverse[10]].map(f32::to_bits),
            [reciprocal; 3]
        );
        let using = element.using_object().unwrap();
        assert_eq!(using.pos, [0.0, 1.0, 0.0]);
        assert_eq!(using.radius_sq.to_bits(), 0x3f33_3333);
        assert_eq!(using.matrix, Some(UsingObjectMatrix::FrameWorld(reference)));
        assert_eq!(
            (using.flags, using.frame, using.actor),
            (0, Some(reference), don_ocas)
        );
        assert_eq!(
            (using.item.id, using.item.ammo_loaded),
            (1, USING_ACTION_TALK)
        );
        assert_eq!(
            using.item.using_object,
            Some(UsingObjectId::TrafficElement {
                generator: crowd,
                element: index as u32
            })
        );
    }
    assert_eq!(arena.poses.live_count(), 3);
    assert!(necks.iter().all(|neck| neck.0 != 0));
    assert!(necks.windows(2).all(|pair| pair[0] != pair[1]));
    assert_ne!(necks[0], PoseId(0));
    // Three pedestrian models, and two pristine cache copies.
    assert!(arena.live_frame_count() > lives_before);
    // The using objects are not listed, the collisions not inserted.
    assert!(session.owned_counts().unwrap().using_objects == 0);
    let counts = session.owned_counts().unwrap();
    assert_eq!((counts.traffic_elements, counts.poses), (3, 3));
    discard_with_program_runtimes_or_plain(&mut session);
    assert_eq!(
        session.owned_counts().unwrap(),
        crate::mission_load_session::MissionOwnedCounts::default()
    );
}

#[test]
fn unwritten_model_types_read_as_host_policy_zero_and_are_not_counted_as_police() {
    use crate::actor_world::{is_police_kind, unwritten_model_type_host_policy, ElementModelType};
    let fixture = Fixture::new();
    fixture.write("models/walker.4ds", &pedestrian_4ds(b"baa095"));
    fixture.write("models/short.4ds", &pedestrian_4ds(b"ab100"));
    fixture.write("models/cop.4ds", &pedestrian_4ds(b"aab100"));
    let mut session = session_after_shadow_models_in(&fixture, &[b"models"]);
    let (content, _) = session.content_and_arena_mut_for_test();
    let crowd = content.create_mission_actor_for_test(18);
    content.load_traffic_generator_for_test(
        crowd,
        &traffic_generator_data(4, &[(b"walker.i3d", 1), (b"short.i3d", 2), (b"cop.i3d", 1)]),
    );
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    stage_track_slots(&mut session);
    session.game_inline_mut().seed_random(7);
    // Admitted: an unwritten model_type is not a refusal.
    let census = session.traffic_generator_census().unwrap();
    assert_eq!(census[0].admission, Some(Ok(4)));
    assert_eq!(census[0].model_type_policy.len(), 1);
    let (name, count, why) = &census[0].model_type_policy[0];
    assert_eq!((name.as_slice(), *count), (&b"short.i3d"[..], 2));
    assert!(why.contains("\"ab100\" is 5 characters, not 6"), "{why}");
    let (result, _) = presented_actors_game_init(&mut session);
    assert_eq!(result, Ok(()), "{:?}", session.actors_game_init());
    let report = session.actors_game_init().unwrap().clone();
    let init = &report.traffic_inits[0];
    let slots_of = |name: &[u8]| -> Vec<u32> {
        init.create_models
            .iter()
            .filter(|call| call.name == name)
            .map(|call| call.element)
            .collect()
    };
    let (short, cop) = (slots_of(b"short.i3d"), slots_of(b"cop.i3d")[0]);
    assert_eq!(
        init.model_type_policy,
        short
            .iter()
            .map(|&slot| (slot, b"short.i3d".to_vec()))
            .collect::<Vec<_>>()
    );
    let (content, _) = session.content_and_arena_mut_for_test();
    let generator = content.actors.world.traffic_generator(crowd).unwrap();
    let elements = generator.elements().unwrap();
    for &slot in &short {
        let element = &elements[slot as usize];
        // The model loaded; only its kind bytes stay unwritten (scale 1.0).
        assert!(element.frame().is_some());
        assert_eq!(element.model_type(), ElementModelType::Unwritten);
        assert_eq!(element.model_type().read(), [0, 0, 0]);
        assert_eq!(element.scale().map(f32::to_bits), Some(0x3f80_0000));
    }
    assert_eq!(unwritten_model_type_host_policy(), [0, 0, 0]);
    assert!(!is_police_kind(unwritten_model_type_host_policy()[2]));
    // Policy 0 counts the one cop; a policy value of 1 or 3 would count
    // three, and the scan from 0 would stop at the lowest of those slots.
    assert_eq!((init.police_counted, init.police_scaled), (1, 1));
    assert_eq!(init.police_last, cop as i32);
    for value in [1u8, 3] {
        assert!(is_police_kind(value));
        let counted = elements
            .iter()
            .filter(|element| {
                is_police_kind(element.model_type().stored().unwrap_or([0, 0, value])[2])
            })
            .count();
        assert_eq!(counted, 3);
    }
    // With this seed an unwritten element sits below the cop, so a police
    // policy value would have moved `police_last` there.
    assert!(short.iter().any(|&slot| slot < cop), "{short:?} {cop}");
    discard_with_program_runtimes_or_plain(&mut session);
    assert_eq!(
        session.owned_counts().unwrap(),
        crate::mission_load_session::MissionOwnedCounts::default()
    );
}

#[test]
fn a_missing_pedestrian_model_refuses_traffic_game_init_before_the_cache_open() {
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models_in(&fixture, &[b"models"]);
    let (content, _) = session.content_and_arena_mut_for_test();
    let crowd = content.create_mission_actor_for_test(18);
    content
        .load_traffic_generator_for_test(crowd, &traffic_generator_data(2, &[(b"missing.i3d", 1)]));
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    stage_track_slots(&mut session);
    let random = session.game_state().random_state();
    let frames = session.arena().live_frame_count();
    let (result, presents) = presented_actors_game_init(&mut session);
    let error = result.unwrap_err();
    // The host loader has no native NOFILE word for an absent file: the
    // prediction stops, and the generator refuses before any effect.
    assert!(error.contains("models[0] \"missing.i3d\""), "{error}");
    assert!(
        error.contains("host stop in the Open prediction"),
        "{error}"
    );
    assert_eq!(presents, 0);
    assert!(session.actors_game_init().is_none());
    assert_eq!(session.game_state().random_state(), random);
    assert_eq!(session.arena().live_frame_count(), frames);
    assert!(!session
        .caches()
        .is_interrupted(crate::mission_resources::MissionCacheKind::Model));
    assert!(session
        .content_and_arena_mut_for_test()
        .0
        .actors
        .world
        .traffic_generator(crowd)
        .unwrap()
        .elements()
        .is_none());
    // The cache was never entered, so terminal disposal completes.
    discard_with_program_runtimes_or_plain(&mut session);
    assert!(session.discard_failure().is_none());
    assert_eq!(
        session.discard_progress().phase,
        crate::mission_load_session::MissionDiscardPhase::Complete
    );
    assert_eq!(
        session.owned_counts().unwrap(),
        crate::mission_load_session::MissionOwnedCounts::default()
    );
}

#[test]
fn a_pedestrian_model_without_a_back1_child_reads_host_policy_zero() {
    use crate::actor_world::ElementModelType;
    let fixture = Fixture::new();
    // The same model with its "back1" dummy named "back2": CreateModel
    // finds no back1 child and stores only the 1.0 scale.
    let mut unmarked = pedestrian_4ds(b"aab100");
    let at = unmarked
        .windows(6)
        .position(|window| window == b"\x05back1")
        .unwrap();
    unmarked[at + 5] = b'2';
    fixture.write("models/unmarked.4ds", &unmarked);
    let mut session = session_after_shadow_models_in(&fixture, &[b"models"]);
    let (content, _) = session.content_and_arena_mut_for_test();
    let crowd = content.create_mission_actor_for_test(18);
    content.load_traffic_generator_for_test(
        crowd,
        &traffic_generator_data(2, &[(b"unmarked.i3d", 2)]),
    );
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    stage_track_slots(&mut session);
    let census = session.traffic_generator_census().unwrap();
    assert_eq!(census[0].admission, Some(Ok(2)));
    let (_, count, why) = &census[0].model_type_policy[0];
    assert_eq!(*count, 2);
    assert!(why.contains("no \"back1\" child"), "{why}");
    let (result, _) = presented_actors_game_init(&mut session);
    assert_eq!(result, Ok(()), "{:?}", session.actors_game_init());
    let report = session.actors_game_init().unwrap().clone();
    let init = &report.traffic_inits[0];
    assert_eq!(init.model_type_policy.len(), 2);
    // The property would have been a police kind; without the child the
    // bytes are unwritten and read as 0: no police.
    assert_eq!((init.police_counted, init.police_last), (0, -1));
    let (content, _) = session.content_and_arena_mut_for_test();
    let generator = content.actors.world.traffic_generator(crowd).unwrap();
    for element in generator.elements().unwrap() {
        assert_eq!(element.model_type(), ElementModelType::Unwritten);
        assert_eq!(element.scale().map(f32::to_bits), Some(0x3f80_0000));
    }
    discard_with_program_runtimes_or_plain(&mut session);
    assert_eq!(
        session.owned_counts().unwrap(),
        crate::mission_load_session::MissionOwnedCounts::default()
    );
}

#[test]
fn a_native_open_failure_leaves_the_element_without_a_model_and_reads_host_policy_zero() {
    use crate::actor_world::ElementModelType;
    let fixture = Fixture::new();
    fixture.write("models/walker.4ds", &pedestrian_4ds(b"baa095"));
    let mut session = session_after_shadow_models_in(&fixture, &[b"models"]);
    let (content, _) = session.content_and_arena_mut_for_test();
    let crowd = content.create_mission_actor_for_test(18);
    // A name without an extension dot: the model loader answers with the
    // native word 0x80000007 in every directory, so Open fails natively.
    content.load_traffic_generator_for_test(
        crowd,
        &traffic_generator_data(2, &[(b"walker.i3d", 1), (b"nodot", 1)]),
    );
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    stage_track_slots(&mut session);
    let frames = session.arena().live_frame_count();
    let census = session.traffic_generator_census().unwrap();
    assert_eq!(census[0].admission, Some(Ok(2)));
    let (name, count, why) = &census[0].model_type_policy[0];
    assert_eq!((name.as_slice(), *count), (&b"nodot"[..], 1));
    assert!(why.contains("native word 0x80000007"), "{why}");
    let (result, _) = presented_actors_game_init(&mut session);
    assert_eq!(result, Ok(()), "{:?}", session.actors_game_init());
    let report = session.actors_game_init().unwrap().clone();
    let init = &report.traffic_inits[0];
    let call = init
        .create_models
        .iter()
        .find(|call| call.name == b"nodot")
        .unwrap();
    assert_eq!(call.open_result, Some(0x8000_0007u32 as i32));
    assert!(!call.created);
    assert_eq!(
        init.model_type_policy,
        vec![(call.element, b"nodot".to_vec())]
    );
    assert_eq!((init.police_counted, init.police_last), (0, -1));
    // The walker's model was made; the failed Open's frame was released.
    assert!(session.arena().live_frame_count() > frames);
    let (content, _) = session.content_and_arena_mut_for_test();
    let generator = content.actors.world.traffic_generator(crowd).unwrap();
    let element = &generator.elements().unwrap()[call.element as usize];
    assert_eq!(element.frame(), None);
    assert_eq!(element.model_type(), ElementModelType::Unwritten);
    assert_eq!(element.scale(), None);
    assert_eq!(element.neck(), None);
    assert_eq!(element.max_dist(), Some(0x42c8_0000));
    assert_eq!(element.made_human(), Some(false));
    assert!(!session
        .caches()
        .is_interrupted(crate::mission_resources::MissionCacheKind::Model));
    discard_with_program_runtimes_or_plain(&mut session);
    assert_eq!(
        session.owned_counts().unwrap(),
        crate::mission_load_session::MissionOwnedCounts::default()
    );
}

#[test]
fn a_back1_property_that_overruns_the_copy_buffer_refuses_traffic_game_init_before_any_effect() {
    let fixture = Fixture::new();
    fixture.write("models/walker.4ds", &pedestrian_4ds(b"baa095"));
    fixture.write("models/long.4ds", &pedestrian_4ds(&[b'a'; 64]));
    let mut session = session_after_shadow_models_in(&fixture, &[b"models"]);
    let (content, _) = session.content_and_arena_mut_for_test();
    let crowd = content.create_mission_actor_for_test(18);
    content.load_traffic_generator_for_test(
        crowd,
        &traffic_generator_data(2, &[(b"walker.i3d", 1), (b"long.i3d", 1)]),
    );
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    stage_track_slots(&mut session);
    session.game_inline_mut().seed_random(7);
    let frames = session.arena().live_frame_count();
    let (result, presents) = presented_actors_game_init(&mut session);
    let error = result.unwrap_err();
    assert!(error.contains("would stop in CreateModel"), "{error}");
    assert!(error.contains("models[1] \"long.i3d\""), "{error}");
    assert!(
        error.contains("overruns CreateModel's 0x40-byte strcpy buffer"),
        "{error}"
    );
    assert!(
        error.contains(&format!("generator actor {}", crowd.identity())),
        "{error}"
    );
    assert_eq!(presents, 0);
    assert!(session.actors_game_init().is_none());
    assert_eq!(session.game_state().random_state(), 7);
    assert_eq!(session.arena().live_frame_count(), frames);
    assert_eq!(session.arena().poses.live_count(), 0);
    assert!(session
        .content_and_arena_mut_for_test()
        .0
        .actors
        .world
        .traffic_generator(crowd)
        .unwrap()
        .elements()
        .is_none());
    // Still refused, still with no effect.
    assert!(presented_actors_game_init(&mut session).0.is_err());
    assert!(session.actors_game_init().is_none());
    discard_with_program_runtimes_or_plain(&mut session);
    assert_eq!(
        session.owned_counts().unwrap(),
        crate::mission_load_session::MissionOwnedCounts::default()
    );
}

#[test]
fn traffic_game_init_scales_by_its_ratios_and_keeps_the_police_it_scans_first() {
    let fixture = Fixture::new();
    fixture.write("models/walker.4ds", &pedestrian_4ds(b"baa095"));
    fixture.write("models/cop.4ds", &pedestrian_4ds(b"aab100"));
    let mut session = session_after_shadow_models_in(&fixture, &[b"models"]);
    let (content, _) = session.content_and_arena_mut_for_test();
    let crowd = content.create_mission_actor_for_test(18);
    content.load_traffic_generator_for_test(
        crowd,
        &traffic_generator_data(5, &[(b"walker.i3d", 1), (b"cop.i3d", 4)]),
    );
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    stage_track_slots(&mut session);
    // ratio_all 0.5: (int)(5 * .5f + .5f) = 3, below the 5 elements;
    // ratio_police 0.4f: (int)(4 * .4f + .5f) = 2 of the 4 police.
    *session.traffic_ratios_mut_for_test() = crate::traffic_generator::TrafficGeneratorRatios {
        all_bits: 0.5f32.to_bits(),
        police_bits: 0.4f32.to_bits(),
    };
    session.game_inline_mut().seed_random(424_242);
    let (result, _) = presented_actors_game_init(&mut session);
    assert_eq!(result, Ok(()), "{:?}", session.actors_game_init());
    // The order, replayed independently: 50 (a, b) swaps, a first.
    let mut stream = 424_242u32;
    let mut order = vec![0, 1, 2, 3, 4];
    for _ in 0..50 {
        let a = (msvc_rand(&mut stream) % 5) as usize;
        let b = (msvc_rand(&mut stream) % 5) as usize;
        order.swap(a, b);
    }
    // The walker takes elements[order[0]], the four police the rest.
    let mut police: Vec<i32> = order[1..].to_vec();
    police.sort_unstable();
    // Scanning up and keeping two stops at the second police element;
    // scanning down would stop at the third, never decrementing at the
    // fourth.
    let (up, down, undecremented) = (police[1], police[2], police[3]);
    assert_ne!(up, down);
    let report = session.actors_game_init().unwrap().clone();
    let init = &report.traffic_inits[0];
    assert_eq!(init.order, order);
    assert_eq!(
        (
            init.max_active_loaded,
            init.max_active,
            init.police_counted,
            init.police_scaled,
            init.police_last,
            init.next_try
        ),
        (5, 3, 4, 2, up, 3)
    );
    assert_ne!(init.police_last, undecremented);
    let (content, _) = session.content_and_arena_mut_for_test();
    let generator = content.actors.world.traffic_generator(crowd).unwrap();
    assert_eq!(generator.total_bits(), Some(3));
    let game_init = generator.game_init();
    assert_eq!(
        (
            game_init.max_active_orig,
            game_init.num_elements,
            game_init.next_try,
            game_init.police_last
        ),
        (Some(5), Some(5), Some(3), Some(up))
    );
    let kinds: Vec<u8> = generator
        .elements()
        .unwrap()
        .iter()
        .map(|element| element.model_type().read()[2])
        .collect();
    for (index, kind) in kinds.iter().enumerate() {
        assert_eq!(*kind == 1, police.contains(&(index as i32)), "{kinds:?}");
    }
    discard_with_program_runtimes_or_plain(&mut session);
    assert_eq!(
        session.owned_counts().unwrap(),
        crate::mission_load_session::MissionOwnedCounts::default()
    );
}

/// A pedestrian model as parsed data: a skinned singlemesh "base" (an SNGM
/// visual), its two joints, a dummy "neck" and a dummy "back1" with
/// `back1` as its property.
fn singlemesh_pedestrian(back1: &[u8]) -> std::sync::Arc<lhr_assets::Model> {
    let mut source = (*crate::model_loading::tests::skinned_source()).clone();
    source.frames[0].name = "base".into();
    source.frames[0].name_bytes = b"base".to_vec();
    for (name, property) in [(&b"neck"[..], &b""[..]), (b"back1", back1)] {
        let mut dummy = crate::model_loading::tests::frame(6, None, [0.0; 3]);
        dummy.name = String::from_utf8(name.to_vec()).unwrap();
        dummy.name_bytes = name.to_vec();
        dummy.properties = property.to_vec();
        source.frames.push(dummy);
    }
    std::sync::Arc::new(source)
}

#[test]
fn a_buffered_pedestrian_model_is_reused_where_it_stands() {
    use crate::mission_scene_loading::FrameActorBufferEntry;
    use crate::native_transform::SQuat;
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models_in(&fixture, &[b"models"]);
    let (content, arena) = session.content_and_arena_mut_for_test();
    let crowd = content.create_mission_actor_for_test(18);
    content.load_traffic_generator_for_test(
        crowd,
        &traffic_generator_data(1, &[(b"Buffered.I3D", 1)]),
    );
    // A model kept from an earlier mission, standing turned and away from
    // the origin; no file backs it.
    let model = arena.create_model().unwrap();
    arena
        .load_parsed_into_model(model, singlemesh_pedestrian(b"ddb080"))
        .unwrap();
    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    arena
        .load_plain_visual_resources(model, &installation)
        .unwrap();
    let root = model.root();
    let half = std::f32::consts::FRAC_1_SQRT_2;
    arena
        .graph
        .assign_rotation(
            root,
            SQuat {
                wxyz: [half, 0.0, half, 0.0],
            },
        )
        .unwrap();
    arena
        .graph
        .assign_position(root, [10.0, 2.0, -4.0])
        .unwrap();
    let base_frame = arena
        .model(model)
        .unwrap()
        .frames
        .iter()
        .copied()
        .find(|&frame| arena.frame_name_or_empty(frame).unwrap() == b"base")
        .unwrap();
    session
        .frame_actor_buffer_mut_for_test()
        .push(FrameActorBufferEntry {
            actor: None,
            frame: root,
            name: b"buffered.i3d".to_vec(),
            release_frame: false,
        });
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    stage_track_slots(&mut session);
    let (result, _) = presented_actors_game_init(&mut session);
    assert_eq!(result, Ok(()), "{:?}", session.actors_game_init());
    let report = session.actors_game_init().unwrap().clone();
    let call = &report.traffic_inits[0].create_models[0];
    assert!(call.from_buffer);
    assert_eq!(call.open_result, None);
    assert!(call.created);
    assert_eq!(session.owned_counts().unwrap().frame_actor_buffer, 0);
    let (content, arena) = session.content_and_arena_mut_for_test();
    let generator = content.actors.world.traffic_generator(crowd).unwrap();
    let element = &generator.elements().unwrap()[0];
    assert_eq!(element.frame(), Some(model));
    // The "base" child is a SNGM visual: stored.
    assert_eq!(
        element.base(),
        Some(Some(arena.lookup_reference(base_frame)))
    );
    // "DDB080": scale 80 * 0.01f (0x3f4ccccc; 80 / 100 would round to
    // 0x3f4ccccd), kind [3, 3, 1] (police).
    let scale = f32::from_bits(0x3f4c_cccc);
    assert_eq!(element.scale().map(f32::to_bits), Some(scale.to_bits()));
    assert_eq!(element.model_type().stored(), Some([3, 3, 1]));
    assert_eq!(report.traffic_inits[0].police_last, 0);
    // The full frame flags after SetName, SetOn(false), SetScale, Update
    // and GetWorldPos (mafia-re c894500 ls3df/I3D/I3d_common.h:265-294):
    // FFTREE 0x20000000 (named into the driver's fast-find tree), WMAT_VALID
    // 0x20, MAT_VALID 0x10, QUAT_VALID 0x8 (SetScale), ROT_VALID 0x4; ON
    // (SetOn(false)), UPDATE (Update) and the bound-volume bits clear.
    let flags = arena.state(root).unwrap().flags;
    assert_eq!(flags, 0x2000_003c, "{flags:#010x}");
    // The sphere stands 0.9 above the world position.
    let coll = element.coll();
    assert_eq!(
        coll.sphere_pos.map(f32::to_bits),
        [10.0f32, 2.0 + 0.9, -4.0].map(f32::to_bits)
    );
    assert_eq!(coll.sphere_radius.to_bits(), (scale * 1.15f32).to_bits());
    // The stored inverse undoes the world matrix, all sixteen entries.
    let world = arena.world_matrix(root).unwrap().elements;
    let inverse = element.inv_matrix().unwrap().elements;
    for row in 0..4 {
        for column in 0..4 {
            let product: f32 = (0..4)
                .map(|k| world[row * 4 + k] * inverse[k * 4 + column])
                .sum();
            let identity = if row == column { 1.0 } else { 0.0 };
            assert!(
                (product - identity).abs() < 1e-5,
                "({row}, {column}): {product} in {world:?} x {inverse:?}"
            );
        }
    }
    discard_with_program_runtimes_or_plain(&mut session);
    assert_eq!(
        session.owned_counts().unwrap(),
        crate::mission_load_session::MissionOwnedCounts::default()
    );
}

#[test]
fn traffic_game_init_admission_refuses_unreadable_generators_with_no_effect() {
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models_in(&fixture, &[b"models"]);
    let (content, _) = session.content_and_arena_mut_for_test();
    let crowd = content.create_mission_actor_for_test(18);
    // A counted model whose name has no NUL within its record.
    content.load_traffic_generator_for_test(crowd, &traffic_generator_data(2, &[(&[b'y'; 17], 1)]));
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    stage_track_slots(&mut session);
    let random = session.game_state().random_state();
    let frames = session.arena().live_frame_count();
    let (result, presents) = presented_actors_game_init(&mut session);
    let error = result.unwrap_err();
    assert!(error.contains("no NUL within its 17 bytes"), "{error}");
    assert_eq!(presents, 0);
    assert!(session.actors_game_init().is_none());
    assert_eq!(session.game_state().random_state(), random);
    assert_eq!(session.arena().live_frame_count(), frames);
    assert_eq!(session.arena().poses.live_count(), 0);
    discard_with_program_runtimes_or_plain(&mut session);
}

#[test]
fn a_recorded_pose_fault_shows_in_the_owner_counts_and_refuses_terminal_disposal() {
    use crate::animation_controller::{OwnerlessPoseWords, PoseBackend, PoseId};
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models_in(&fixture, &[b"models"]);
    assert_eq!(session.owned_counts().unwrap().pose_faults, 0);
    // A pose word found on a controller with no pose owner.
    let mut words = OwnerlessPoseWords::default();
    words.release_pose(PoseId(5));
    session
        .content_and_arena_mut_for_test()
        .1
        .poses
        .record_ownerless_words(words);
    assert_eq!(session.owned_counts().unwrap().pose_faults, 1);
    let result = match session.discard_terminal() {
        Err(crate::mission_load_session::MissionDiscardCallError::ProgramRuntimeRetained) => {
            session
                .discard_terminal_after_interrupted_init_host()
                .map(|_| ())
                .map_err(|error| format!("{error:?}"))
        }
        other => other.map_err(|error| format!("{error:?}")),
    };
    assert!(result.is_err());
    let failure = session.discard_failure().expect("a recorded refusal");
    assert!(
        matches!(
            failure.cause,
            crate::mission_load_session::MissionDiscardCause::PoseFaults {
                unknown: 0,
                ownerless: 1
            }
        ),
        "{failure:?}"
    );
    assert_ne!(
        session.discard_progress().phase,
        crate::mission_load_session::MissionDiscardPhase::Complete
    );
}

#[test]
fn actors_game_init_refuses_pumper_missing_web_with_no_effect_and_census_reports_details() {
    use crate::actor_world::PumperHose;
    use crate::animation_blending::TrackLoadPrediction;
    let fixture = Fixture::new();
    let mut session = session_after_shadow_models(&fixture);
    let scene = session.scene().unwrap().unwrap();
    let (content, _) = session.content_and_arena_mut_for_test();
    let pumper = content.create_mission_actor_for_test(25);
    let detector = content.create_mission_actor_for_test(5);
    let frame = give_actor_frame(&mut session, pumper, [1.0, 0.0, 2.0], [0.0, 0.0, 1.0]);
    give_actor_frame(&mut session, detector, [3.0, 0.0, 4.0], [0.0, 0.0, 1.0]);
    // A bone under the attendant and a hose of the wrong type in the scene.
    let (_, arena) = session.content_and_arena_mut_for_test();
    let hand = arena.create_dummy_frame().unwrap();
    arena.set_frame_name(hand, Some(b"r_hand")).unwrap();
    arena.graph.link_to(hand, Some(frame)).unwrap();
    let primary = arena.scene_primary_sector(scene).unwrap().frame();
    let hose = arena.create_dummy_frame().unwrap();
    arena.set_frame_name(hose, Some(b"_pumpa_hadice0")).unwrap();
    arena.graph.link_to(hose, Some(primary)).unwrap();
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));
    stage_track_slots(&mut session);
    session.game_inline_mut().seed_random(4242);
    let random = session.game_state().random_state();
    let counts = session.owned_counts().unwrap();
    for _ in 0..2 {
        let (result, presents) = presented_actors_game_init(&mut session);
        let err = result.unwrap_err();
        assert!(err.contains("mission actor 0:"), "{err}");
        assert_eq!(presents, 0);
        // No CRT draw, no dynamic collision, no frame, not entered.
        assert_eq!(session.game_state().random_state(), random);
        assert_eq!(session.owned_counts().unwrap(), counts);
        assert!(track_slots_staged(&session));
        assert!(!detector_runtime_started(&session, detector));
        let world = &session.loader().unwrap().content.actors.world;
        let state = world.pumper(pumper).unwrap();
        assert!(!state.holds_game_init_state());
        // Session installed _anim_index_, so C_pumper::C_pumper resolved ANIM_BREATH01A -> 0.
        assert_eq!((state.anim, state.next_anim), (0, 0));
        assert_eq!(session.actors_game_init(), None);
    }
    let census = session.pumper_census().unwrap();
    assert_eq!(census.entries.len(), 1);
    let entry = &census.entries[0];
    assert_eq!(entry.actor, pumper);
    assert_eq!(
        (entry.id, entry.home_node_id, entry.pump_node_id),
        (0, 666, 667)
    );
    assert_eq!(entry.dabing_id, 0x497cc);
    assert_eq!(entry.sound_ids, [30, 0x79, 0x7a, 0x7b, 0x7c, 0x7d]);
    assert_eq!(entry.scene_cigarettes, [false; 4]);
    assert_eq!(entry.bones, [true, false, false, false]);
    assert_eq!(
        entry.hose,
        Some(PumperHose::NotModel(
            crate::frame_transform::FrameKind::Dummy
        ))
    );
    assert!(!entry.pump_frame && !entry.camera_frame && !entry.pumpa_pumpa);
    assert_eq!(entry.ground_prediction, None);
    assert_eq!(census.anims.len(), 3);
    assert_eq!(census.anims[0].as_ref().unwrap().name, b"pumpar hadice.i3d");
    assert_eq!(census.anims[0].as_ref().unwrap().index, 575);
    assert_eq!(census.anims[1].as_ref().unwrap().name, b"breath01a.i3d");
    assert_eq!(census.anims[1].as_ref().unwrap().index, 0);
    assert_eq!(census.anims[2].as_ref().unwrap().name, b"pumpar.i3d");
    assert_eq!(census.anims[2].as_ref().unwrap().index, 574);
    assert_eq!(
        census.anims[2].as_ref().unwrap().pump_notes,
        Some((0, 0, 1000))
    );
    // The fixture loads no web: GameInit would read nodes[-1].
    assert!(entry.home_node.is_err());
    assert!(entry.refusal.as_deref().unwrap().contains("nodes[-1]"));
    assert_eq!(census.tracks.len(), 3);
    for (_, prediction) in &census.tracks {
        assert!(matches!(
            prediction,
            Ok(TrackLoadPrediction::Fails { why: "no file" })
        ));
    }
    assert_eq!(census.models.len(), 2);
    let (_, arena) = session.content_and_arena_mut_for_test();
    for key in [hand, hose] {
        arena.graph.link_to(key, None).unwrap();
        arena.release(key).unwrap();
    }
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn pumper_census_covers_model_hose_absent_hose_loaded_web_non_zero_id_and_refusals() {
    use crate::actor_world::{PumperHomeNode, PumperHose};
    let make_node = |id: u16, pos: [f32; 3], conns: u8| {
        let mut bytes = [0u8; 30];
        for (slot, value) in pos.into_iter().enumerate() {
            bytes[slot * 4..slot * 4 + 4].copy_from_slice(&value.to_bits().to_le_bytes());
        }
        bytes[0xe..0x10].copy_from_slice(&id.to_le_bytes());
        bytes[0x1d] = conns;
        bytes
    };
    let make_conn = |target: u16| {
        let mut bytes = [0u8; 8];
        bytes[0..2].copy_from_slice(&target.to_le_bytes());
        bytes
    };
    // Node 0: id 670 -> conn 0 to node 1; Node 1: id 671, 0 conns; Node 2: id 672 -> OOB conn 99.
    let mut check_bin = 0x01ab_cedfu32.to_le_bytes().to_vec();
    check_bin.extend_from_slice(&3u32.to_le_bytes());
    check_bin.extend_from_slice(&make_node(670, [1.0, 2.0, 3.0], 1));
    check_bin.extend_from_slice(&make_node(671, [4.0, 5.0, 6.0], 0));
    check_bin.extend_from_slice(&make_node(672, [7.0, 8.0, 9.0], 1));
    check_bin.extend_from_slice(&make_conn(1));
    check_bin.extend_from_slice(&make_conn(99));

    let fixture = Fixture::new();
    fixture.write("missions/mise01/check.bin", &check_bin);
    let mut session = session_after_shadow_models(&fixture);
    let scene = session.scene().unwrap().unwrap();
    let (content, _) = session.content_and_arena_mut_for_test();
    let p_model_hose = content.create_mission_actor_for_test(25);
    let p_zero_conns = content.create_mission_actor_for_test(25);
    let p_oob_conn = content.create_mission_actor_for_test(25);
    let p_miss_and_frameless = content.create_mission_actor_for_test(25);
    let load_pumper = |world: &mut crate::actor_world::ActorWorld,
                       actor: crate::script_scheduler::ActorReferenceId,
                       home_id: i32,
                       pump_id: i32,
                       id: i32| {
        let mut payload = vec![1u8];
        for word in [home_id, pump_id, 301004, id] {
            payload.extend_from_slice(&word.to_le_bytes());
        }
        let mut reader = crate::human_actor::ActorDataReader::new(&payload);
        world.load_pumper_data(actor, &mut reader).unwrap();
    };
    // 0x1_029e truncates to u16 670 (native movw).
    load_pumper(&mut content.actors.world, p_model_hose, 0x1_029e, 671, 2);
    load_pumper(&mut content.actors.world, p_zero_conns, 671, 670, 3);
    load_pumper(&mut content.actors.world, p_oob_conn, 672, 670, 4);
    load_pumper(&mut content.actors.world, p_miss_and_frameless, 999, 670, 5);

    let give_model_frame = |session: &mut MissionLoadSession,
                            actor: crate::script_scheduler::ActorReferenceId,
                            pos: [f32; 3]| {
        let (content, arena) = session.content_and_arena_mut_for_test();
        let key = arena.create_model().unwrap().0;
        arena.set_frame_position(key, pos).unwrap();
        let state = content.actors.world.base_state_mut_for_test(actor);
        state.frame = Some(arena.lookup_reference(key));
        state.release_frame = 1;
        key
    };
    let frame2 = give_model_frame(&mut session, p_model_hose, [1.0, 0.0, 0.0]);
    let _frame3 = give_model_frame(&mut session, p_zero_conns, [2.0, 0.0, 0.0]);
    // Dummy frame on p_oob_conn also exercises the census non-Model frame refusal!
    let _frame4 = give_actor_frame(&mut session, p_oob_conn, [3.0, 0.0, 0.0], [0.0, 0.0, 1.0]);

    let (_, arena) = session.content_and_arena_mut_for_test();
    let primary = arena.scene_primary_sector(scene).unwrap().frame();
    let mut owned_frames = Vec::new();
    for name in [
        b"_pumpa_cigaro2".as_slice(),
        b"_pumpa_cigaro_box2",
        b"_pumpa_xcigaro2",
        b"_pumpa_xcigaro_box2",
    ] {
        let child = arena.create_dummy_frame().unwrap();
        arena.set_frame_name(child, Some(name)).unwrap();
        arena.graph.link_to(child, Some(frame2)).unwrap();
        owned_frames.push(child);
    }
    let hose_model = arena.create_model().unwrap().0;
    arena
        .set_frame_name(hose_model, Some(b"_pumpa_hadice2"))
        .unwrap();
    arena.graph.link_to(hose_model, Some(primary)).unwrap();
    owned_frames.push(hose_model);
    for name in [b"_pumpa2".as_slice(), b"_pumpa_camera2", b"_pumpa_pumpa2"] {
        let frame = arena.create_dummy_frame().unwrap();
        arena.set_frame_name(frame, Some(name)).unwrap();
        arena.graph.link_to(frame, Some(primary)).unwrap();
        owned_frames.push(frame);
    }

    let census = session.pumper_census().unwrap();
    assert_eq!(census.entries.len(), 4);

    // 1. Non-zero id=2, FRAME_MODEL hose, valid home+next via u16 truncation.
    let e0 = &census.entries[0];
    assert_eq!(e0.id, 2);
    assert_eq!(e0.scene_cigarettes, [true; 4]);
    assert_eq!(e0.hose, Some(PumperHose::Model { parented: true }));
    assert!(e0.pump_frame && e0.camera_frame && e0.pumpa_pumpa);
    assert_eq!(
        e0.home_node,
        Ok(PumperHomeNode {
            index: 0,
            pos: [1.0, 2.0, 3.0],
            conns: 1,
            next: Some((1, [4.0, 5.0, 6.0])),
        })
    );
    assert_eq!(e0.pump_node, Some(1));
    assert_eq!(e0.refusal, None);

    // 2. Absent hose, 0 connections (next == None), no refusal.
    let e1 = &census.entries[1];
    assert_eq!(e1.hose, Some(PumperHose::Absent));
    assert_eq!(
        e1.home_node,
        Ok(PumperHomeNode {
            index: 1,
            pos: [4.0, 5.0, 6.0],
            conns: 0,
            next: None,
        })
    );
    assert_eq!(e1.refusal, None);

    // 3. Out-of-bounds connection target and non-Model frame are both flagged as refusals.
    let e2 = &census.entries[2];
    assert!(e2.home_node.is_err());
    let e2_refusal = e2.refusal.as_deref().unwrap();
    assert!(e2_refusal.contains("outside web"), "{e2_refusal}");
    assert!(e2_refusal.contains("expected Model"), "{e2_refusal}");

    // 4. Frameless pumper + missing home_node_id reports both refusals.
    let e3 = &census.entries[3];
    assert!(e3.home_node.is_err());
    let refusal = e3.refusal.as_deref().unwrap();
    assert!(refusal.contains("no frame"), "{refusal}");
    assert!(refusal.contains("nodes[-1]"), "{refusal}");

    let (_, arena) = session.content_and_arena_mut_for_test();
    for key in owned_frames {
        arena.graph.link_to(key, None).unwrap();
        arena.release(key).unwrap();
    }
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());
}

#[test]
fn predict_pumper_pump_time_reads_notify_notes_and_clamps_unsigned_below_1000() {
    use crate::actor_world::predict_pumper_pump_time;
    use crate::animation_set_keys::{AnimationSetData, AnimationSetOwner, FrameAnim, ANIMF_NOTE};
    let make_set = |notes: &[(u16, u16)]| {
        let mut keys_words = vec![ANIMF_NOTE as u16, 0, notes.len() as u16];
        for &(ticks, _) in notes {
            keys_words.push(ticks);
        }
        for &(_, code) in notes {
            keys_words.push(code);
        }
        AnimationSetOwner {
            vtable_ls3df: 0x1009_b3e0,
            refcount: 1,
            options: 1,
            data: Some(AnimationSetData {
                num_anims: 1,
                end_time: 100,
                anims: vec![FrameAnim {
                    frame_name: b"notify".to_vec(),
                    keys_words,
                    guard_lo: 0,
                    guard_hi: 0,
                }],
            }),
        }
    };
    // 10 * 40 = 400 ms, 85 * 40 = 3400 ms -> diff 3000 ms.
    let normal = make_set(&[(10, 0x2a), (20, 0x3e), (85, 0x2b)]);
    assert_eq!(predict_pumper_pump_time(&normal), (400, 3400, 3000));
    // 10 * 40 = 400 ms, 30 * 40 = 1200 ms -> diff 800 ms < 1000 => clamped to 1000.
    let short = make_set(&[(10, 0x2a), (30, 0x2b)]);
    assert_eq!(predict_pumper_pump_time(&short), (400, 1200, 1000));
    // note_end < note_start: unsigned wrap is >= 1000 (native cmpl $0x3e8 + jae).
    let reversed = make_set(&[(30, 0x2a), (10, 0x2b)]);
    assert_eq!(
        predict_pumper_pump_time(&reversed),
        (1200, 400, (-800i32) as u32)
    );
}

#[test]
fn pumper_census_loads_5ds_in_scratch_without_side_effects_and_preflight_tracks_model_hose() {
    use crate::animation_set_keys::ANIMF_NOTE;
    let five_ds = |end_time: u16, frames: &[(&[u8], &[u16])]| {
        let mut payload = Vec::new();
        payload.extend_from_slice(&(frames.len() as u16).to_le_bytes());
        payload.extend_from_slice(&end_time.to_le_bytes());
        let table = payload.len();
        payload.resize(table + frames.len() * 8, 0);
        for (index, (name, keys)) in frames.iter().enumerate() {
            let name_at = payload.len() as u32;
            payload.extend_from_slice(name);
            payload.push(0);
            if payload.len() % 2 == 1 {
                payload.push(0);
            }
            let keys_at = payload.len() as u32;
            for word in *keys {
                payload.extend_from_slice(&word.to_le_bytes());
            }
            payload[table + index * 8..table + index * 8 + 4]
                .copy_from_slice(&name_at.to_le_bytes());
            payload[table + index * 8 + 4..table + index * 8 + 8]
                .copy_from_slice(&keys_at.to_le_bytes());
        }
        let mut out = b"5DS\0".to_vec();
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(&(payload.len() as i32).to_le_bytes());
        out.extend_from_slice(&payload);
        out
    };
    let fixture = Fixture::new();
    let push_f32 = |words: &mut Vec<u16>, v: f32| {
        let bits = v.to_bits();
        words.push((bits & 0xffff) as u16);
        words.push((bits >> 16) as u16);
    };
    let mut pos_keys = vec![crate::animation_set_keys::ANIMF_POS as u16, 0, 1, 0];
    for v in [3.0f32, 4.0, 5.0] {
        push_f32(&mut pos_keys, v);
    }
    fixture.write(
        "anims/pumpar hadice.5ds",
        &five_ds(50, &[(b"base", &pos_keys)]),
    );
    fixture.write(
        "anims/breath01a.5ds",
        &five_ds(25, &[(b"spine", &pos_keys)]),
    );
    // notify notes: 0x2a at tick 10 (400 ms), 0x2b at tick 60 (2400 ms) -> pump_time 2000 ms.
    let notify_keys = [ANIMF_NOTE as u16, 0, 2, 10, 60, 0x2a, 0x2b];
    fixture.write(
        "anims/pumpar.5ds",
        &five_ds(75, &[(b"notify", &notify_keys)]),
    );

    // 1. With a selected host message pump and a FRAME_MODEL hose on the first pumper:
    let mut session = session_after_shadow_models(&fixture);
    let scene = session.scene().unwrap().unwrap();
    let (content, _) = session.content_and_arena_mut_for_test();
    let pumper = content.create_mission_actor_for_test(25);
    give_actor_frame(&mut session, pumper, [0.0; 3], [0.0, 0.0, 1.0]);
    let (_, arena) = session.content_and_arena_mut_for_test();
    let primary = arena.scene_primary_sector(scene).unwrap().frame();
    let hose = arena.create_model().unwrap().0;
    arena.set_frame_name(hose, Some(b"_pumpa_hadice0")).unwrap();
    arena.graph.link_to(hose, Some(primary)).unwrap();
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));

    // C_pumper is now owned: preflight refuses only because this fixture has no
    // web (and dummy actor frame instead of FRAME_MODEL), with zero side effects.
    let (result, presents) = presented_actors_game_init(&mut session);
    let err = result.unwrap_err();
    assert!(err.contains("mission actor 0: C_pumper::GameInit"), "{err}");
    assert_eq!(presents, 0);

    let counts_before = session.owned_counts().unwrap();
    let pumps_before = session.host_message_pump().counts();
    let census = session.pumper_census().unwrap();
    // Scratch loads have zero side effects on arena, caches, or host pump counts.
    assert_eq!(session.owned_counts().unwrap(), counts_before);
    assert_eq!(session.host_message_pump().counts(), pumps_before);
    assert_eq!(census.anims.len(), 3);
    let hose_pred = census.anims[0].as_ref().unwrap();
    assert_eq!(
        (
            hose_pred.index,
            hose_pred.name,
            hose_pred.end_time_ms,
            hose_pred.t0_channels.as_ref(),
            hose_pred.pump_notes
        ),
        (
            575,
            b"pumpar hadice.i3d".as_slice(),
            Some(2000),
            Some(&Ok(1)),
            None
        )
    );
    let breath_pred = census.anims[1].as_ref().unwrap();
    assert_eq!(
        (
            breath_pred.index,
            breath_pred.name,
            breath_pred.end_time_ms,
            breath_pred.t0_channels.as_ref(),
            breath_pred.pump_notes
        ),
        (
            0,
            b"breath01a.i3d".as_slice(),
            Some(1000),
            Some(&Ok(1)),
            None
        )
    );
    let pump_pred = census.anims[2].as_ref().unwrap();
    assert_eq!(
        (
            pump_pred.index,
            pump_pred.name,
            pump_pred.end_time_ms,
            pump_pred.t0_channels.as_ref(),
            pump_pred.pump_notes
        ),
        (
            574,
            b"pumpar.i3d".as_slice(),
            Some(3000),
            Some(&Ok(0)),
            Some((400, 2400, 2000))
        )
    );

    // Exercise live hose anim_cache.Create -> SetAnimation -> Tick(0) -> Release,
    // and live C_pumper::SetAnim -> C_animations_machine_de_luxe::SetAnim ->
    // anim_cache.Create("breath01a.i3d") -> SetAnimation -> Tick(0) -> SetAnimTime(0, 0) -> Release,
    // then verify terminal disposal leaves zero leaked animation_sets or owners!
    let hose_model = crate::model_loading::ModelKey(hose);
    let hose_set = session
        .bind_model_animation_and_tick_zero(hose_model, b"pumpar hadice.i3d")
        .unwrap()
        .expect("hose animation set created");
    {
        let (content, arena) = session.content_and_arena_mut_for_test();
        // Cache holds 1 ref + hose model's IPolSet holds 1 ref = 2.
        assert_eq!(arena.animation_sets().ref_count(hose_set), Ok(2));
        // Bind pumper actor's anims machine to a live model with a "spine" child.
        let pumper_model = arena.create_model().unwrap().0;
        let spine = arena.create_dummy_frame().unwrap();
        arena.set_frame_name(spine, Some(b"spine")).unwrap();
        arena.graph.link_to(spine, Some(pumper_model)).unwrap();
        arena.add_model_member_for_test(crate::model_loading::ModelKey(pumper_model), spine);
        let state = content.actors.world.pumper_mut(pumper).unwrap();
        state.anims.init_actor(pumper, Some(pumper_model));
        state.anim = u32::MAX;
        state.next_anim = 0;
        state.anim_once = true;
        state.anim_use_track = false;
    }
    let mut tracks = crate::animation_blending::AnimationTracks::default();
    session.pumper_set_anim(pumper, 0.0, &mut tracks).unwrap();
    let pumper_model_key = {
        let (content, arena) = session.content_and_arena_mut_for_test();
        let state = content.actors.world.pumper(pumper).unwrap();
        assert_eq!(state.anim, 0);
        assert!(state.anims.machine.anim0_on && !state.anims.machine.stage_blending);
        let pm = state.anims.model.unwrap();
        let sp = arena.links(pm).unwrap().child.unwrap();
        // Tick(0) during SetAnim sampled breath01a.5ds "spine" pos=[3,4,5].
        assert_eq!(arena.frame_local_position(sp).unwrap(), [3.0, 4.0, 5.0]);
        let breath_set = arena
            .original_model_driver_animation_set(crate::model_loading::ModelKey(pm), 0)
            .unwrap()
            .expect("breath01a bound to slot 0");
        assert_eq!(arena.animation_sets().ref_count(breath_set), Ok(2));
        pm
    };
    let (_, arena) = session.content_and_arena_mut_for_test();
    arena.graph.link_to(hose, None).unwrap();
    arena.close(hose_model).unwrap();
    arena.release(hose).unwrap();
    arena
        .close(crate::model_loading::ModelKey(pumper_model_key))
        .unwrap();
    arena.release(pumper_model_key).unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), Default::default());

    // 2. Without a selected HostMessagePumpMode, census.anims reports the refusal cleanly.
    let mut unpumped = session_after_car_tables_without_pump(&fixture);
    let (content2, _) = unpumped.content_and_arena_mut_for_test();
    content2.create_mission_actor_for_test(25);
    let census2 = unpumped.pumper_census().unwrap();
    assert_eq!(census2.anims.len(), 3);
    for anim in &census2.anims {
        assert!(
            anim.as_ref()
                .unwrap_err()
                .contains("no host message pump mode selected"),
            "{anim:?}"
        );
    }
    unpumped.discard_terminal().unwrap();
    assert_eq!(unpumped.owned_counts().unwrap(), Default::default());
}

#[test]
fn session_sound_table_construct_sound_and_pumper_init_release_sounds_round_trip_cleanly() {
    fn minimal_mono_pcm_wav() -> Vec<u8> {
        let mut wav = Vec::new();
        let data = [0i16, 1000, -1000, 0];
        let data_bytes = (data.len() * 2) as u32;
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // mono
        wav.extend_from_slice(&22050u32.to_le_bytes());
        wav.extend_from_slice(&(22050u32 * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        for s in data {
            wav.extend_from_slice(&s.to_le_bytes());
        }
        wav
    }

    type SoundDatRow<'a> = (u32, &'a [(&'a str, u32)], &'a [(u8, [f32; 8])]);

    fn build_sounds_dat(rows: &[SoundDatRow<'_>]) -> Vec<u8> {
        let mut out = Vec::new();
        for w in [2u32, 1, 2, 0, rows.len() as u32] {
            out.extend_from_slice(&w.to_le_bytes());
        }
        for &(id, files, settings) in rows {
            out.extend_from_slice(&0u32.to_le_bytes()); // desc_len
            out.extend_from_slice(&id.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes()); // unknown
            out.push(files.len() as u8);
            out.push(settings.len() as u8);
            for &(name, thresh) in files {
                out.extend_from_slice(&(name.len() as u32).to_le_bytes());
                out.extend_from_slice(name.as_bytes());
                out.extend_from_slice(&thresh.to_le_bytes());
            }
            for &(kind, floats) in settings {
                let mut block = [0u8; 36];
                block[0] = kind;
                for (i, v) in floats.into_iter().enumerate() {
                    block[4 + i * 4..8 + i * 4].copy_from_slice(&v.to_le_bytes());
                }
                out.extend_from_slice(&block);
            }
        }
        out
    }

    let fixture = Fixture::new();
    let wav = minimal_mono_pcm_wav();
    fixture.write("Sounds/step.wav", &wav);
    fixture.write("Sounds/fuel.wav", &wav);
    // Sound IDs for default pumper: [30, 121, 122, 123, 124, 125].
    // - 30: present (step.wav), kind=1 (Point -> 1)
    // - 121: present (fuel.wav), kind=2 (Spot -> 2)
    // - 122: row present, file missing (missing.wav) -> ConstructSound fails, disables row, releases frame
    // - 123: absent from table -> ConstructSound returns false without RNG draw, releases frame
    // - 124: present (step.wav, cache hit!), kind=0 (Ambient -> 3)
    // - 125: present (fuel.wav, cache hit!), kind=1 (Point -> 1)
    let dat = build_sounds_dat(&[
        (
            30,
            &[("step.wav", 100)],
            &[(1, [1.5, 18.0, 0.5, 0.25, 0.4, 0.9, 0.85, 0.15])],
        ),
        (
            121,
            &[("fuel.wav", 100)],
            &[(2, [2.0, 25.0, 0.4, 0.2, 0.6, 1.2, 0.7, 0.1])],
        ),
        (
            122,
            &[("missing.wav", 100)],
            &[(1, [1.0, 10.0, 0.5, 0.5, 0.5, 1.0, 1.0, 0.0])],
        ),
        (
            124,
            &[("step.wav", 100)],
            &[(0, [1.0, 12.0, 0.5, 0.5, 0.5, 1.0, 0.6, 0.0])],
        ),
        (
            125,
            &[("fuel.wav", 100)],
            &[(1, [1.0, 14.0, 0.5, 0.5, 0.5, 1.0, 0.9, 0.2])],
        ),
    ]);
    fixture.write("tables/sounds.dat", &dat);

    let mut session = session_after_shadow_models(&fixture);
    assert!(session.sound_table().is_loaded());
    assert_eq!(session.sound_table().row_count(), 5);

    let (content, _) = session.content_and_arena_mut_for_test();
    let pumper = content.create_mission_actor_for_test(25);
    let actor_frame = give_actor_frame(&mut session, pumper, [1.0, 0.0, 2.0], [0.0, 0.0, 1.0]);

    // Census is strictly read-only and makes zero CRT RNG draws.
    session.game_inline_mut().seed_random(777);
    let rng_before_census = session.game_state().random_state();
    let census = session.pumper_census().unwrap();
    assert_eq!(session.game_state().random_state(), rng_before_census);
    assert_eq!(census.sounds.len(), 6);
    assert!(census.sounds[0].row_found && census.sounds[0].files[0].1 == Ok(true));
    assert!(census.sounds[2].row_found && census.sounds[2].files[0].1 == Ok(false));
    assert!(!census.sounds[3].row_found);

    // Run C_pumper::InitSounds (0x480e20) over live session owners.
    // Expected RNG draws: slots 0, 1, 2, 4, 5 each draw 2 (rnd(100) + rnd(variants));
    // slot 3 (id 123 missing) draws 0 -> total 10 draws from seed 777.
    let mut expected_rng = crate::game_housekeeping::GameRandom::default();
    expected_rng.seed(777);
    for _ in 0..10 {
        expected_rng.source().next_raw().unwrap();
    }
    session.pumper_init_sounds(pumper).unwrap();
    assert_eq!(session.game_state().random_state(), expected_rng.state());
    // Row 122 was disabled on open failure.
    assert!(!session.sound_table().find_row(122).unwrap().enabled);

    let sounds = {
        let world = &session.loader().unwrap().content.actors.world;
        world.pumper(pumper).unwrap().sounds
    };
    assert!(sounds[0].is_some());
    assert!(sounds[1].is_some());
    assert!(sounds[2].is_none());
    assert!(sounds[3].is_none());
    assert!(sounds[4].is_some());
    assert!(sounds[5].is_some());

    // Verify exact audio parameters, SetOn(false) (both frame bit & mixer), SetLoop(false), and LinkTo(actor_frame).
    let s0 = sounds[0].unwrap();
    assert_eq!(session.arena().state(s0.frame()).unwrap().flags & 1, 0);
    assert_eq!(
        session.arena().links(s0.frame()).unwrap().parent,
        Some(actor_frame)
    );
    {
        let s0_state = session.audio().sound(s0.frame().0).unwrap();
        assert!(!s0_state.on && !s0_state.looping);
        assert_eq!(s0_state.sound_type, 1);
        assert_eq!(s0_state.range, [1.5, 18.0, 0.5, 0.25]);
        assert_eq!(s0_state.cone, [0.4, 0.9]);
        assert_eq!(s0_state.volume, 0.85);
        assert_eq!(s0_state.out_volume, 0.15);
    }

    let s1 = sounds[1].unwrap();
    assert_eq!(session.audio().sound(s1.frame().0).unwrap().sound_type, 2);
    let s4 = sounds[4].unwrap();
    assert_eq!(session.audio().sound(s4.frame().0).unwrap().sound_type, 3);

    // ReleaseSounds (0x480f00) moves the 4 live sounds into actor_sound_buffer and clears pumper.sounds.
    session.pumper_release_sounds(pumper).unwrap();
    assert_eq!(session.actor_sound_buffer().len(), 4);
    assert_eq!(session.owned_counts().unwrap().actor_sound_buffer, 4);
    {
        let world = &session.loader().unwrap().content.actors.world;
        assert!(world
            .pumper(pumper)
            .unwrap()
            .sounds
            .iter()
            .all(Option::is_none));
    }

    // Re-running InitSounds takes back all 4 buffered sounds via FrmActBuff_GetActorSound (0x546aa0)
    // with ZERO RNG draws (slot 2 is disabled, slot 3 is absent -> 0 draws too!).
    let rng_before_reinit = session.game_state().random_state();
    session.pumper_init_sounds(pumper).unwrap();
    assert_eq!(session.game_state().random_state(), rng_before_reinit);
    assert!(session.actor_sound_buffer().is_empty());
    {
        let world = &session.loader().unwrap().content.actors.world;
        let restored = world.pumper(pumper).unwrap().sounds;
        assert_eq!(restored[0], Some(s0));
        assert_eq!(restored[1], Some(s1));
        assert_eq!(restored[2], None);
        assert_eq!(restored[3], None);
        assert_eq!(restored[4], Some(s4));
        assert_eq!(restored[5], sounds[5]);
    }

    // Move one sound to buffer (keeping 3 on pumper + 1 in buffer) to test BOTH disposal paths together!
    session.pumper_release_sounds(pumper).unwrap();
    session.pumper_init_sound(pumper, 0).unwrap();
    assert_eq!(session.actor_sound_buffer().len(), 3);

    // Terminal disposal cleans up both pumper-held sounds and actor_sound_buffer with ZERO leaked owners!
    if let Err(err) = session.discard_terminal() {
        panic!(
            "discard_terminal failed: {err:?}; failure={:?}",
            session.discard_failure()
        );
    }
    assert_eq!(session.owned_counts().unwrap(), Default::default());
    // Process-start sound_table survives mission disposal.
    assert!(session.sound_table().is_loaded());
    assert_eq!(session.sound_table().row_count(), 5);

    // 2. Error-path ownership: mid-init_sound Err (UnsupportedSoundType(3)) retains
    // the created sound in pumper.sounds[0] so PumperRelease disposes it cleanly with zero leaks.
    let fixture_err = Fixture::new();
    fixture_err.write("Sounds/vol3.wav", &wav);
    let dat_vol3 = build_sounds_dat(&[(
        30,
        &[("vol3.wav", 100)],
        &[(3, [1.0, 10.0, 0.5, 0.5, 0.5, 1.0, 1.0, 0.0])],
    )]);
    fixture_err.write("tables/sounds.dat", &dat_vol3);
    let mut err_session = session_after_shadow_models(&fixture_err);
    let (content, _) = err_session.content_and_arena_mut_for_test();
    let pumper_err = content.create_mission_actor_for_test(25);
    give_actor_frame(&mut err_session, pumper_err, [0.0; 3], [0.0, 0.0, 1.0]);
    let init_err = err_session.pumper_init_sound(pumper_err, 0).unwrap_err();
    assert!(init_err.contains("UnsupportedSoundType(3)"), "{init_err}");
    {
        let world = &err_session.loader().unwrap().content.actors.world;
        assert!(world.pumper(pumper_err).unwrap().sounds[0].is_some());
    }
    err_session.discard_terminal().unwrap();
    assert_eq!(err_session.owned_counts().unwrap(), Default::default());

    // 3. Duplicate (actor, number) in ReleaseSounds refuses without orphaning the live sound frame,
    // and terminal disposal frees both the buffered sound and the still-held pumper sound.
    let mut dup_session = session_after_shadow_models(&fixture);
    let (content, _) = dup_session.content_and_arena_mut_for_test();
    let pumper_dup = content.create_mission_actor_for_test(25);
    give_actor_frame(&mut dup_session, pumper_dup, [0.0; 3], [0.0, 0.0, 1.0]);
    dup_session.pumper_init_sound(pumper_dup, 0).unwrap();
    dup_session.pumper_release_sounds(pumper_dup).unwrap();
    assert_eq!(dup_session.actor_sound_buffer().len(), 1);
    let extra_sound = dup_session.create_sound_frame_for_test();
    {
        let (content, _) = dup_session.content_and_arena_mut_for_test();
        content.actors.world.pumper_mut(pumper_dup).unwrap().sounds[0] = Some(extra_sound);
    }
    let dup_err = dup_session.pumper_release_sounds(pumper_dup).unwrap_err();
    assert!(dup_err.contains("duplicate buffered sound"), "{dup_err}");
    {
        let world = &dup_session.loader().unwrap().content.actors.world;
        assert_eq!(
            world.pumper(pumper_dup).unwrap().sounds[0],
            Some(extra_sound)
        );
    }
    dup_session.discard_terminal().unwrap();
    assert_eq!(dup_session.owned_counts().unwrap(), Default::default());

    // 4. pumper_census respects configured sound_cache directories (empty dirs => no implicit Sounds\).
    let mut empty_dir_session = session_after_shadow_models(&fixture);
    let (content, _) = empty_dir_session.content_and_arena_mut_for_test();
    content.create_mission_actor_for_test(25);
    empty_dir_session.del_sound_cache_dir_for_test(b"Sounds");
    let census_empty = empty_dir_session.pumper_census().unwrap();
    assert!(census_empty.sounds[0].row_found);
    assert_eq!(census_empty.sounds[0].files[0].1, Ok(false));
    empty_dir_session.discard_terminal().unwrap();
    assert_eq!(
        empty_dir_session.owned_counts().unwrap(),
        Default::default()
    );
}

#[test]
fn actors_game_init_runs_pumper_game_init_and_ground_with_zero_leaks() {
    use crate::animation_set_keys::{ANIMF_NOTE, ANIMF_POS};
    use crate::game_collision::{
        DYNCOLLF_DOG_PUMPER, DYNCOLLF_LOWER, DYNCOLLF_UPPER, DYNCOLL_OBB, DYNCOLL_SPHERE,
        KLZ_LEVEL_VERTICES, KLZ_MAGIC,
    };
    use crate::pumper_actor::{PUMPER_NOTIFY_CALLBACK_TOKEN, PUMPER_STATE_IDLE};

    let push_u32 = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
    let push_f32 = |out: &mut Vec<u8>, v: f32| out.extend_from_slice(&v.to_le_bytes());
    // 1. Minimal KLZ with 1x1 cell [-10, 10] x [-10, 10] and a floor triangle at y = 0.0.
    let klz = {
        let mut data = Vec::new();
        for f in [-10.0, -10.0, 10.0, 10.0, 20.0, 20.0] {
            push_f32(&mut data, f);
        }
        push_u32(&mut data, 1);
        push_u32(&mut data, 1);
        push_f32(&mut data, 20.0);
        for _ in 0..3 {
            push_u32(&mut data, 0);
        }
        push_u32(&mut data, 1); // face_count
        for _ in 0..11 {
            push_u32(&mut data, 0);
        }
        push_u32(&mut data, 3); // vertex_count
        push_u32(&mut data, 0);
        assert_eq!(data.len(), 0x68);
        data.resize(data.len() + 20, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, (u32::from(KLZ_LEVEL_VERTICES) << 16) | 0);
        push_u32(&mut data, 1);
        push_u32(&mut data, 2);
        for f in [0.0, -1.0, 0.0, 0.0] {
            push_f32(&mut data, f);
        }
        for v in [[0.0, 0.0, 0.0], [0.0, 0.0, 8.0], [8.0, 0.0, 0.0]] {
            for f in v {
                push_f32(&mut data, f);
            }
        }
        push_u32(&mut data, 0);
        push_u32(&mut data, 1); // cell 0 ref count
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_f32(&mut data, 10.0);
        push_u32(
            &mut data,
            (u32::from(lhr_assets::klz::PrimitiveKind::Triangle.tag()) << 24) | 0,
        );
        data.resize(data.len() + 4, 0);
        let mut file = Vec::new();
        push_u32(&mut file, KLZ_MAGIC);
        push_u32(&mut file, 5);
        push_u32(&mut file, 0x18);
        push_u32(&mut file, 0);
        push_u32(&mut file, 0);
        push_u32(&mut file, 0);
        file.extend_from_slice(&data);
        file
    };

    // 2. check.bin with home node 666 at [1.0, 0.4, 1.0] connected to node 667 at [4.0, 0.4, 5.0].
    let make_node = |id: u16, pos: [f32; 3], conns: u8| {
        let mut bytes = [0u8; 30];
        for (slot, value) in pos.into_iter().enumerate() {
            bytes[slot * 4..slot * 4 + 4].copy_from_slice(&value.to_bits().to_le_bytes());
        }
        bytes[0xe..0x10].copy_from_slice(&id.to_le_bytes());
        bytes[0x1d] = conns;
        bytes
    };
    let mut check_bin = 0x01ab_cedfu32.to_le_bytes().to_vec();
    check_bin.extend_from_slice(&2u32.to_le_bytes());
    check_bin.extend_from_slice(&make_node(666, [1.0, 0.4, 1.0], 1));
    check_bin.extend_from_slice(&make_node(667, [4.0, 0.4, 5.0], 0));
    let mut conn = [0u8; 8];
    conn[0..2].copy_from_slice(&1u16.to_le_bytes());
    check_bin.extend_from_slice(&conn);

    // 3. Animations (pumpar hadice.5ds, breath01a.5ds, pumpar.5ds with notify notes 0x2a/0x2b).
    let five_ds = |end_time: u16, frames: &[(&[u8], &[u16])]| {
        let mut payload = Vec::new();
        payload.extend_from_slice(&(frames.len() as u16).to_le_bytes());
        payload.extend_from_slice(&end_time.to_le_bytes());
        let table = payload.len();
        payload.resize(table + frames.len() * 8, 0);
        for (index, (name, keys)) in frames.iter().enumerate() {
            let name_at = payload.len() as u32;
            payload.extend_from_slice(name);
            payload.push(0);
            if payload.len() % 2 == 1 {
                payload.push(0);
            }
            let keys_at = payload.len() as u32;
            for word in *keys {
                payload.extend_from_slice(&word.to_le_bytes());
            }
            payload[table + index * 8..table + index * 8 + 4]
                .copy_from_slice(&name_at.to_le_bytes());
            payload[table + index * 8 + 4..table + index * 8 + 8]
                .copy_from_slice(&keys_at.to_le_bytes());
        }
        let mut out = b"5DS\0".to_vec();
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(&(payload.len() as i32).to_le_bytes());
        out.extend_from_slice(&payload);
        out
    };
    let mut pos_keys = vec![ANIMF_POS as u16, 0, 1, 0];
    for v in [0.0f32, 0.0, 0.0] {
        let bits = v.to_bits();
        pos_keys.push((bits & 0xffff) as u16);
        pos_keys.push((bits >> 16) as u16);
    }
    let notify_keys = [ANIMF_NOTE as u16, 0, 2, 10, 60, 0x2a, 0x2b];

    // 4. Minimal version-4 .tck file for turn1.tck (version, start_pos, end_pos, length, key_time, pos[], dir[]).
    let mut tck = Vec::new();
    tck.extend_from_slice(&4u32.to_le_bytes()); // version = 4
    for f in [0.0f32; 6] {
        push_f32(&mut tck, f);
    }
    tck.extend_from_slice(&200u32.to_le_bytes()); // length
    tck.extend_from_slice(&100u32.to_le_bytes()); // key_time
    tck.extend_from_slice(&1u32.to_le_bytes()); // pos_count = 1
    for f in [0.0f32, 0.0, 0.0] {
        push_f32(&mut tck, f);
    }
    tck.extend_from_slice(&0u32.to_le_bytes()); // dir_count = 0

    // 5. Minimal PCM WAV + tables/sounds.dat for pumper sound_ids [30, 121..125].
    let wav = {
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&40u32.to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&22050u32.to_le_bytes());
        w.extend_from_slice(&44100u32.to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&4u32.to_le_bytes());
        w.extend_from_slice(&[0u8; 4]);
        w
    };
    let mut sounds_dat = Vec::new();
    for w in [2u32, 1, 2, 0, 6] {
        sounds_dat.extend_from_slice(&w.to_le_bytes());
    }
    for id in [30u32, 0x79, 0x7a, 0x7b, 0x7c, 0x7d] {
        sounds_dat.extend_from_slice(&0u32.to_le_bytes()); // desc_len
        sounds_dat.extend_from_slice(&id.to_le_bytes());
        sounds_dat.extend_from_slice(&0u32.to_le_bytes()); // unknown
        sounds_dat.push(1u8); // num_files
        sounds_dat.push(1u8); // num_params
        sounds_dat.extend_from_slice(&8u32.to_le_bytes());
        sounds_dat.extend_from_slice(b"pump.wav");
        sounds_dat.extend_from_slice(&100u32.to_le_bytes());
        let mut block = [0u8; 36];
        block[0] = 2u8; // 3D sound
        for (i, v) in [1.0f32, 10.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0]
            .into_iter()
            .enumerate()
        {
            block[4 + i * 4..8 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        sounds_dat.extend_from_slice(&block);
    }

    let fixture = Fixture::new();
    fixture.write("missions/mise01/tree.klz", &klz);
    fixture.write("missions/mise01/check.bin", &check_bin);
    fixture.write(
        "anims/pumpar hadice.5ds",
        &five_ds(50, &[(b"base", &pos_keys)]),
    );
    fixture.write(
        "anims/breath01a.5ds",
        &five_ds(25, &[(b"spine", &pos_keys)]),
    );
    fixture.write(
        "anims/pumpar.5ds",
        &five_ds(75, &[(b"notify", &notify_keys)]),
    );
    fixture.write("anims/turn1.tck", &tck);
    let cig_model = pedestrian_4ds(b"aaa000");
    fixture.write("models/FMVcigareta2.4ds", &cig_model);
    fixture.write("models/FMVcigara.4ds", &cig_model);
    fixture.write("Sounds/pump.wav", &wav);
    fixture.write("tables/sounds.dat", &sounds_dat);

    let mut session = session_after_shadow_models_in(&fixture, &[b"models"]);
    session.load_collision_for_new_mission("mise01").unwrap();
    let scene = session.scene().unwrap().unwrap();
    let (content, _) = session.content_and_arena_mut_for_test();
    let pumper = content.create_mission_actor_for_test(25);
    let detector = content.create_mission_actor_for_test(5);
    // Give the pumper a FRAME_MODEL root with child bones, scene cigarette, and notify frame.
    let (pumper_frame, scene_cig, notify_child, hose_model, pump_frame, cam_frame, pumpa_pumpa) = {
        let (content, arena) = session.content_and_arena_mut_for_test();
        let primary = arena.scene_primary_sector(scene).unwrap().frame();
        let adopt = |arena: &mut crate::model_loading::ModelArena, key| {
            arena.scene_add_frame(scene, key).unwrap();
            arena.release(key).unwrap();
        };
        let root = arena.create_model().unwrap().0;
        arena.set_frame_name(root, Some(b"pumper0")).unwrap();
        arena.link_frame(root, Some(primary), 0).unwrap();
        arena.set_frame_position(root, [1.0, 0.4, 1.0]).unwrap();
        arena.scene_add_frame(scene, root).unwrap();
        let root_ref = arena.lookup_reference(root);
        let pstate = content.actors.world.state_mut(pumper).unwrap();
        pstate.frame = Some(root_ref);
        pstate.release_frame = 1;

        let scene_cig = arena.create_dummy_frame().unwrap();
        arena
            .set_frame_name(scene_cig, Some(b"_pumpa_cigaro0"))
            .unwrap();
        arena.set_frame_on(scene_cig, 1).unwrap();
        arena.link_frame(scene_cig, Some(root), 0).unwrap();
        adopt(arena, scene_cig);

        let notify_child = arena.create_dummy_frame().unwrap();
        arena.set_frame_name(notify_child, Some(b"notify")).unwrap();
        arena.link_frame(notify_child, Some(root), 0).unwrap();
        adopt(arena, notify_child);

        for bone in [b"r_hand".as_slice(), b"neck", b"l_hand"] {
            let b = arena.create_dummy_frame().unwrap();
            arena.set_frame_name(b, Some(bone)).unwrap();
            arena.link_frame(b, Some(root), 0).unwrap();
            adopt(arena, b);
        }

        let hose_parent = arena.create_dummy_frame().unwrap();
        arena.link_frame(hose_parent, Some(primary), 0).unwrap();
        adopt(arena, hose_parent);
        let hose_model = arena.create_model().unwrap().0;
        arena
            .set_frame_name(hose_model, Some(b"_pumpa_hadice0"))
            .unwrap();
        arena.set_frame_on(hose_model, 0).unwrap();
        arena.link_frame(hose_model, Some(hose_parent), 0).unwrap();
        adopt(arena, hose_model);

        let pump_frame = arena.create_dummy_frame().unwrap();
        arena.set_frame_name(pump_frame, Some(b"_pumpa0")).unwrap();
        arena.link_frame(pump_frame, Some(primary), 0).unwrap();
        adopt(arena, pump_frame);
        let cam_frame = arena.create_dummy_frame().unwrap();
        arena
            .set_frame_name(cam_frame, Some(b"_pumpa_camera0"))
            .unwrap();
        arena.link_frame(cam_frame, Some(primary), 0).unwrap();
        adopt(arena, cam_frame);
        let pumpa_pumpa = arena.create_dummy_frame().unwrap();
        arena
            .set_frame_name(pumpa_pumpa, Some(b"_pumpa_pumpa0"))
            .unwrap();
        arena.link_frame(pumpa_pumpa, Some(primary), 0).unwrap();
        adopt(arena, pumpa_pumpa);
        (
            root,
            scene_cig,
            notify_child,
            hose_model,
            pump_frame,
            cam_frame,
            pumpa_pumpa,
        )
    };
    give_actor_frame(&mut session, detector, [3.0, 0.0, 4.0], [0.0, 0.0, 1.0]);
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));

    // Read-only census predicts ground hit at y = 0.0 before GameInit runs!
    let census = session.pumper_census().unwrap();
    assert_eq!(census.entries.len(), 1);
    assert_eq!(
        census.entries[0].ground_prediction,
        Some(Ok(Some([1.0, 0.0, 1.0])))
    );

    // Predict exact CRT RNG sequence for seed 4242:
    // 1. ground_timer: rnd(100) + 100
    // 2. InitSounds (6 sounds, each draws rnd(100) and rnd(1) inside ConstructSound)
    // 3. wait_timer: rnd(2000) + 2000
    let mut expected_rng = crate::game_housekeeping::GameRandom::default();
    expected_rng.seed(4242);
    let mut expected_src = expected_rng.source();
    let mut expected_ground_timer = crate::police_state::PoliceTimer::new();
    expected_ground_timer.reset((expected_src.next_raw().unwrap() % 100) + 100);
    for _ in 0..6 {
        let _ = expected_src.next_raw().unwrap(); // file weight rnd(100)
        let _ = expected_src.next_raw().unwrap(); // setting rnd(1)
    }
    let mut expected_wait_timer = crate::police_state::PoliceTimer::new();
    expected_wait_timer.reset((expected_src.next_raw().unwrap() % 2000) + 2000);

    session.game_inline_mut().seed_random(4242);
    let (result, _presents) = presented_actors_game_init(&mut session);
    assert_eq!(result, Ok(()));

    // Verify full C_pumper::GameInit + C_pumper::ground state!
    let report = session.actors_game_init().unwrap();
    assert!(report.completed);
    assert_eq!(report.pumper_inits.len(), 1);
    assert_eq!(report.pumper_inits[0].actor, pumper);
    assert_eq!(report.pumper_inits[0].cigarettes_opened, 4);
    assert!(report.pumper_inits[0].hose_initialized);
    assert_eq!(report.pumper_inits[0].pump_time, 2000);
    assert_eq!(report.pumper_inits[0].home_node, 0);
    assert_eq!(report.pumper_inits[0].next_node, Some(1));
    assert_eq!(report.pumper_inits[0].ground_hit, Some([1.0, 0.0, 1.0]));

    {
        let world = &session.loader().unwrap().content.actors.world;
        let state = world.state(pumper).unwrap();
        // ground() snapped position from [1.0, 0.4, 1.0] down to floor [1.0, 0.0, 1.0]!
        assert_eq!(state.pos(), [1.0, 0.0, 1.0]);
        // dir = normalize([4-1, 0, 5-1]) = [0.6, 0.0, 0.8]
        assert_eq!(state.dir(), [0.6, 0.0, 0.8]);

        let ps = world.pumper(pumper).unwrap();
        assert_eq!(ps.state, PUMPER_STATE_IDLE);
        assert_eq!(ps.anim, 0);
        assert_eq!(ps.next_anim, 0);
        assert!(ps.anim_once);
        assert!(!ps.anim_use_track);
        assert_eq!(ps.anims.model, Some(pumper_frame));
        assert_eq!(ps.hadice, Some(hose_model));
        assert!(ps.hadice_parent.is_some());
        assert_eq!(ps.pump_frame, Some(pump_frame));
        assert_eq!(ps.camera_frame, Some(cam_frame));
        assert_eq!(ps.pumpa_pumpa, Some(pumpa_pumpa));
        assert_eq!(ps.pump_time, 2000);
        assert_eq!(ps.last_node, Some(0));
        assert_eq!(ps.node, Some(1));
        assert_eq!(ps.ground_timer, expected_ground_timer);
        assert_eq!(ps.wait_timer, expected_wait_timer);
        assert!(!ps.pumping);
        assert_eq!(ps.particles, [-1, -1, -1]);
        assert!(ps.sounds.iter().all(Option::is_some));
        assert_eq!(ps.notify_frame, Some(notify_child));
        // Both colls[0] (sphere, 0x100002) and colls[1] (OBB, 0x100001) inserted!
        let c0 = ps.coll_objects[0].as_ref().unwrap();
        let c1 = ps.coll_objects[1].as_ref().unwrap();
        assert_eq!(c0.kind, DYNCOLL_SPHERE);
        assert_eq!(c0.flags, DYNCOLLF_DOG_PUMPER | DYNCOLLF_UPPER);
        assert_eq!(c1.kind, DYNCOLL_OBB);
        assert_eq!(c1.flags, DYNCOLLF_DOG_PUMPER | DYNCOLLF_LOWER);
        assert!(c0.in_cell() && c1.in_cell());
    }
    // Scene cigarette turned off, hose turned on, notify callback installed, track loaded,
    // and ground() cleared next_coll_owners!
    assert_eq!(session.arena().graph.frame_is_on(scene_cig), Ok(false));
    assert_eq!(session.arena().graph.frame_is_on(hose_model), Ok(true));
    assert_eq!(
        session.arena().frame_callback(notify_child),
        Ok(Some(PUMPER_NOTIFY_CALLBACK_TOKEN))
    );
    assert!(crate::frame_transform::frame_callback_wants_note(
        session.arena().state(notify_child).unwrap().flags
    ));
    assert_eq!(session.animation_tracks().tracks().len(), 1);
    assert_eq!(session.animation_tracks().tracks()[0].name, "turn1.tck");
    assert!(session.collision().next_coll_owners().is_empty());
    assert_eq!(session.collision().dynamic_entry_count(), 2);

    // Check all 4 opened cigarette models are present, turned off, and then
    // cleaned up by PumperRelease during terminal disposal!
    {
        let world = &session.loader().unwrap().content.actors.world;
        let ps = world.pumper(pumper).unwrap();
        assert!(ps.cigarettes.iter().all(Option::is_some));
        for cig in ps.cigarettes.into_iter().flatten() {
            assert_eq!(session.arena().graph.frame_is_on(cig), Ok(false));
        }
    }

    // Terminal disposal cleans up ALL pumper GameInit owners (4 cigarette models,
    // 6 sound frames, 2 dynamic collisions, hose/idle animations, notify callback),
    // detector runtime, and scene frames with ZERO leaks!
    let discard = session.discard_terminal_after_interrupted_init_host();
    assert!(
        discard.is_ok(),
        "discard failed: {discard:?}, failure={:?}",
        session.discard_failure()
    );
    assert_eq!(session.owned_counts().unwrap(), Default::default());

    // Preflight refuses an unselected host_message_pump with zero side effects!
    let mut unpumped = session_after_car_tables_without_pump(&fixture);
    let scene2 = unpumped.scene().unwrap().unwrap();
    {
        let (content, arena) = unpumped.content_and_arena_mut_for_test();
        let p2 = content.create_mission_actor_for_test(25);
        let primary = arena.scene_primary_sector(scene2).unwrap().frame();
        let root = arena.create_model().unwrap().0;
        arena.link_frame(root, Some(primary), 0).unwrap();
        arena.scene_add_frame(scene2, root).unwrap();
        let st = content.actors.world.state_mut(p2).unwrap();
        st.frame = Some(arena.lookup_reference(root));
        st.release_frame = 1;
    }
    assert_eq!(unpumped.execute(InitStep::PlayerSelect), Ok(()));
    let counts_before = unpumped.owned_counts().unwrap();
    let (res, presents) = presented_actors_game_init(&mut unpumped);
    let err = res.unwrap_err();
    assert!(err.contains("selected host message pump"), "{err}");
    assert_eq!(presents, 0);
    assert_eq!(unpumped.owned_counts().unwrap(), counts_before);
    assert_eq!(unpumped.actors_game_init(), None);
    unpumped.discard_terminal().unwrap();
    assert_eq!(unpumped.owned_counts().unwrap(), Default::default());
}

#[test]
fn actors_game_init_runs_bridge_game_init_ai_update_shutdown_gamedone_with_zero_leaks() {
    use crate::bridge_actor::{
        TrafficBridgeEntry, TrafficCarPathSnapshot, BRIDGE_DOWN, BRIDGE_LOWERING, BRIDGE_RAISING,
        BRIDGE_SIGNAL, BRIDGE_START, BRIDGE_UP, PARNIK_NODES, PARNIK_ROUTES, SOUND_BRIDGE_DOWN,
        SOUND_BRIDGE_LOWER, SOUND_BRIDGE_RAISE, SOUND_BRIDGE_SIGNAL, SOUND_BRIDGE_START,
        SOUND_BRIDGE_UP, SOUND_PARNIK_HORN,
    };
    use crate::collision_volumes::VolumeGeometry;
    use crate::game_collision::COLLHF_MOVING;
    use lhr_assets::klz::{PrimitiveId, PrimitiveKind};

    fn minimal_mono_pcm_wav() -> Vec<u8> {
        let data = [0i16, 1000, -1000, 0];
        let data_bytes = (data.len() * 2) as u32;
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&22050u32.to_le_bytes());
        wav.extend_from_slice(&44100u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        for s in data {
            wav.extend_from_slice(&s.to_le_bytes());
        }
        wav
    }

    // Build a KLZ with 1 OBB volume bound to link 0 ("LLsklap01").
    let klz = {
        let mut out = Vec::new();
        let names = b"LLsklap01\0";
        let link_off = 0x18usize;
        let link_rec_off = link_off + 4;
        let data_off = (link_rec_off + 4 + names.len() + 3) & !3;
        out.extend_from_slice(b"GifC");
        out.extend_from_slice(&5u32.to_le_bytes());
        out.extend_from_slice(&(data_off as u32).to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(link_rec_off as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(names);
        while out.len() < data_off {
            out.push(0);
        }
        let mut data = vec![0u8; 0x68];
        let put_u32 = |buf: &mut [u8], at: usize, v: u32| {
            buf[at..at + 4].copy_from_slice(&v.to_le_bytes());
        };
        let put_f32 = |buf: &mut [u8], at: usize, v: f32| put_u32(buf, at, v.to_bits());
        put_f32(&mut data, 0x00, -100.0);
        put_f32(&mut data, 0x04, -100.0);
        put_f32(&mut data, 0x08, 100.0);
        put_f32(&mut data, 0x0c, 100.0);
        put_f32(&mut data, 0x10, 200.0);
        put_f32(&mut data, 0x14, 200.0);
        put_u32(&mut data, 0x18, 1);
        put_u32(&mut data, 0x1c, 1);
        put_f32(&mut data, 0x20, 10.0);
        put_u32(&mut data, 0x50, 1); // 1 OBB
                                     // Grid X lines, Z lines, and reserved dword
        for v in [-100.0f32, 100.0, -100.0, 100.0] {
            data.extend_from_slice(&v.to_le_bytes());
        }
        data.extend_from_slice(&[0; 4]);
        let mut obb = vec![0u8; 0xa0];
        obb[0..4].copy_from_slice(&0x83u32.to_le_bytes()); // VOLTYPE_OBB | VOLF_NONFACE
        obb[4..8].copy_from_slice(&0u32.to_le_bytes()); // link 0
        for (i, v) in [-2.0f32, -1.0, -3.0, 2.0, 1.0, 3.0].into_iter().enumerate() {
            obb[8 + i * 4..12 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        let id_mat: [f32; 16] = [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        for (i, v) in id_mat.into_iter().enumerate() {
            obb[32 + i * 4..36 + i * 4].copy_from_slice(&v.to_le_bytes());
            obb[96 + i * 4..100 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        data.extend_from_slice(&obb);
        // Cell table header + 1 empty cell
        data.extend_from_slice(&[0; 4]);
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&[0; 8]);
        data.extend_from_slice(&0.0f32.to_le_bytes());
        out.extend_from_slice(&data);
        out
    };

    // Build synthetic tables/parnik.def with 4 routes x 7 nodes spaced 20m apart along +Z.
    let mut parnik_def = Vec::new();
    parnik_def.extend_from_slice(&(PARNIK_ROUTES as u32).to_le_bytes());
    parnik_def.extend_from_slice(&(PARNIK_NODES as u32).to_le_bytes());
    for r in 0..PARNIK_ROUTES {
        for n in 0..PARNIK_NODES {
            let pos = [(r as f32) * 10.0, 0.0_f32, (n as f32) * 20.0];
            let dir = [0.0_f32, 0.0, 1.0];
            for v in pos.into_iter().chain(dir) {
                parnik_def.extend_from_slice(&v.to_le_bytes());
            }
        }
    }

    // Build synthetic tables/sounds.dat containing all 7 bridge sound IDs.
    let bridge_sound_ids = [
        SOUND_BRIDGE_RAISE,
        SOUND_BRIDGE_UP,
        SOUND_BRIDGE_LOWER,
        SOUND_BRIDGE_DOWN,
        SOUND_BRIDGE_START,
        SOUND_BRIDGE_SIGNAL,
        SOUND_PARNIK_HORN,
    ];
    let mut sounds_dat = Vec::new();
    for word in [2u32, 1, 2, 0, bridge_sound_ids.len() as u32] {
        sounds_dat.extend_from_slice(&word.to_le_bytes());
    }
    for sid in bridge_sound_ids {
        let mut block = vec![0u8; 0x35c];
        block[0..4].copy_from_slice(&sid.to_le_bytes());
        block[0x40..0x44].copy_from_slice(&1u32.to_le_bytes());
        block[0x5c..0x5c + 10].copy_from_slice(b"bridge.wav");
        block[0x358..0x35c].copy_from_slice(&3u32.to_le_bytes());
        for (i, v) in [1.0f32, 10.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0]
            .into_iter()
            .enumerate()
        {
            block[4 + i * 4..8 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        sounds_dat.extend_from_slice(&block);
    }

    let fixture = Fixture::new();
    fixture.write("missions/mise01/tree.klz", &klz);
    fixture.write("tables/parnik.def", &parnik_def);
    fixture.write("tables/sounds.dat", &sounds_dat);
    fixture.write("Sounds/bridge.wav", &minimal_mono_pcm_wav());
    fixture.write("models/lodriver.4ds", &pedestrian_4ds(b"aaa000"));

    let mut session = session_after_shadow_models_in(&fixture, &[b"models"]);
    let scene = session.scene().unwrap().unwrap();
    let (bridge0, bridge1, leaf0, light_l0) = {
        let (content, arena) = session.content_and_arena_mut_for_test();
        let primary = arena.scene_primary_sector(scene).unwrap().frame();
        let adopt = |arena: &mut crate::model_loading::ModelArena, key| {
            arena.scene_add_frame(scene, key).unwrap();
            arena.release(key).unwrap();
        };

        // Bridge 0: L-prefixed leaves ("LLsklap01" / "LLsklap02") + 6 lights + nadparnik1.
        let b0 = content.create_mission_actor_for_test(20);
        let l0 = arena.create_dummy_frame().unwrap();
        arena.set_frame_name(l0, Some(b"LLsklap01")).unwrap();
        arena.set_frame_position(l0, [10.0, 2.0, 0.0]).unwrap();
        arena.link_frame(l0, Some(primary), 0).unwrap();
        arena.scene_add_frame(scene, l0).unwrap();
        let l0_ref = arena.lookup_reference(l0);
        let l0_other = arena.create_dummy_frame().unwrap();
        arena.set_frame_name(l0_other, Some(b"LLsklap02")).unwrap();
        arena
            .set_frame_position(l0_other, [20.0, 2.0, 0.0])
            .unwrap();
        arena.link_frame(l0_other, Some(primary), 0).unwrap();
        let l0_other_ref = arena.lookup_reference(l0_other);
        adopt(arena, l0_other);
        {
            let st = content.actors.world.state_mut(b0).unwrap();
            st.frame = Some(l0_ref);
            st.release_frame = 1;
        }
        assert_eq!(
            content
                .actors
                .world
                .init_bridge_linked(b0, Some(l0_other_ref), true),
            Ok(true)
        );
        let mut light_l0 = None;
        for name in crate::bridge_actor::BRIDGE_LIGHT_NAMES_L {
            let light = arena.create_projector().unwrap();
            arena.set_frame_name(light, Some(name)).unwrap();
            arena.set_frame_on(light, 1).unwrap();
            arena.link_frame(light, Some(primary), 0).unwrap();
            if light_l0.is_none() {
                light_l0 = Some(light);
            }
            adopt(arena, light);
        }
        let over1 = arena.create_dummy_frame().unwrap();
        arena
            .set_frame_name(over1, Some(crate::bridge_actor::BRIDGE_OVER_NAME_L))
            .unwrap();
        arena
            .set_dummy_bound_box(over1, [[-2.0, 0.0, -3.0], [2.0, 4.0, 3.0]])
            .unwrap();
        arena.set_frame_position(over1, [15.0, 2.0, 0.0]).unwrap();
        arena.link_frame(over1, Some(primary), 0).unwrap();
        adopt(arena, over1);

        // Bridge 1: non-L leaves ("sklapx01" / "sklapx02") + 6 lights + nadparnik2.
        let b1 = content.create_mission_actor_for_test(20);
        let l1 = arena.create_dummy_frame().unwrap();
        arena.set_frame_name(l1, Some(b"sklapx01")).unwrap();
        arena.set_frame_position(l1, [-10.0, 2.0, 0.0]).unwrap();
        arena.link_frame(l1, Some(primary), 0).unwrap();
        arena.scene_add_frame(scene, l1).unwrap();
        let l1_ref = arena.lookup_reference(l1);
        let l1_other = arena.create_dummy_frame().unwrap();
        arena.set_frame_name(l1_other, Some(b"sklapx02")).unwrap();
        arena
            .set_frame_position(l1_other, [-20.0, 2.0, 0.0])
            .unwrap();
        arena.link_frame(l1_other, Some(primary), 0).unwrap();
        let l1_other_ref = arena.lookup_reference(l1_other);
        adopt(arena, l1_other);
        {
            let st = content.actors.world.state_mut(b1).unwrap();
            st.frame = Some(l1_ref);
            st.release_frame = 1;
        }
        assert_eq!(
            content
                .actors
                .world
                .init_bridge_linked(b1, Some(l1_other_ref), false),
            Ok(true)
        );
        for name in crate::bridge_actor::BRIDGE_LIGHT_NAMES_OTHER {
            let light = arena.create_projector().unwrap();
            arena.set_frame_name(light, Some(name)).unwrap();
            arena.link_frame(light, Some(primary), 0).unwrap();
            adopt(arena, light);
        }
        let over2 = arena.create_dummy_frame().unwrap();
        arena
            .set_frame_name(over2, Some(crate::bridge_actor::BRIDGE_OVER_NAME_OTHER))
            .unwrap();
        arena
            .set_dummy_bound_box(over2, [[-1.0, 0.0, -1.0], [1.0, 2.0, 1.0]])
            .unwrap();
        arena.set_frame_position(over2, [-15.0, 2.0, 0.0]).unwrap();
        arena.link_frame(over2, Some(primary), 0).unwrap();
        adopt(arena, over2);

        (b0, b1, l0, light_l0.unwrap())
    };

    // Load tree.klz after LLsklap01 exists so link 0 binds to leaf0!
    session.load_collision_for_new_mission("mise01").unwrap();
    assert_eq!(session.execute(InitStep::PlayerSelect), Ok(()));

    let census = session.bridge_census().unwrap();
    assert_eq!(census.entries.len(), 2);
    assert_eq!(census.entries[0].leaf_colls, 1);
    assert_eq!(census.entries[0].lights_found, 6);
    assert!(census.entries[0].over_found);
    assert_eq!(census.parnik_def_bytes, Some(parnik_def.len()));

    let (res, _) = presented_actors_game_init(&mut session);
    assert_eq!(res, Ok(()));
    let report = session.actors_game_init().unwrap();
    assert_eq!(report.bridge_inits.len(), 2);
    assert_eq!(report.bridge_inits[0].index, 0);
    assert_eq!(report.bridge_inits[0].leaf_colls, 1);
    assert_eq!(report.bridge_inits[0].lights_found, 6);
    assert!(report.bridge_inits[0].has_nadparnik_coll);
    assert_eq!(report.bridge_inits[0].warmup_ticks, 0);
    assert_eq!(report.bridge_inits[1].index, 1);
    assert!(report.bridge_inits[1].parnik_def_loaded);
    assert_eq!(report.bridge_inits[1].warmup_ticks, 60);

    // Leaf0's KLZ OBB volume now has COLLHF_MOVING set.
    let obb_id = PrimitiveId {
        kind: PrimitiveKind::Obb,
        index: 0,
    };
    assert_ne!(
        session
            .collision()
            .level()
            .unwrap()
            .volume(obb_id)
            .unwrap()
            .properties
            & COLLHF_MOVING,
        0
    );

    // Both steamships were created, named "most_parnik", and advanced by 60 warmup ticks.
    {
        let globals = session
            .loader()
            .unwrap()
            .content
            .actors
            .world
            .bridge_globals();
        for ship in &globals.parnik {
            let m = ship.model.expect("steamship model created");
            assert_eq!(session.arena().frame(m).unwrap().name_bytes, b"most_parnik");
            assert!(ship.sound.is_some());
        }
    }

    // Exercise full bridge0 state cycle: DOWN -> SIGNAL (blocked by traffic car!) -> START -> RAISING -> UP -> LOWERING -> DOWN!
    {
        let world = &mut session.content_and_arena_mut_for_test().0.actors.world;
        world.bridge_globals_mut().bridge_need_up[0] = 1;
        world
            .bridge_traffic_registry_mut()
            .bridges
            .push(TrafficBridgeEntry {
                bridge: bridge0,
                node: 7,
            });
        world
            .bridge_traffic_registry_mut()
            .active_cars
            .push(TrafficCarPathSnapshot {
                next_node: 0,
                path_road_nodes: vec![7],
            });
    }
    session.bridge_ai_in_session(bridge0, 1000).unwrap();
    assert_eq!(
        session
            .loader()
            .unwrap()
            .content
            .actors
            .world
            .bridge(bridge0)
            .unwrap()
            .state,
        BRIDGE_SIGNAL
    );
    // Signal expires while a car is still on the bridge: stays in BRIDGE_SIGNAL with timer=1000.
    session.bridge_ai_in_session(bridge0, 5000).unwrap();
    {
        let b = session
            .loader()
            .unwrap()
            .content
            .actors
            .world
            .bridge(bridge0)
            .unwrap();
        assert_eq!(b.state, BRIDGE_SIGNAL);
        assert_eq!(b.timer, 1000);
        assert_eq!(b.phase, 1);
    }
    // Car leaves -> next tick enters BRIDGE_START, then BRIDGE_RAISING (inserts nadparnik_coll)!
    session
        .content_and_arena_mut_for_test()
        .0
        .actors
        .world
        .bridge_traffic_registry_mut()
        .active_cars
        .clear();
    session.bridge_ai_in_session(bridge0, 2000).unwrap();
    assert_eq!(
        session
            .loader()
            .unwrap()
            .content
            .actors
            .world
            .bridge(bridge0)
            .unwrap()
            .state,
        BRIDGE_START
    );
    // Force sound off so BRIDGE_START advances to BRIDGE_RAISING on the next tick.
    let dyn_before_b0 = session.collision().dynamic_entry_count();
    let b0_sound = session
        .loader()
        .unwrap()
        .content
        .actors
        .world
        .bridge(bridge0)
        .unwrap()
        .sound
        .unwrap();
    let audio = session.arena().host_sound_backend().unwrap().audio.clone();
    let sid = session.arena().sound(b0_sound).unwrap().audio_id().clone();
    audio.set_sound_playback(&sid, false, true).unwrap();
    session.bridge_ai_in_session(bridge0, 1000).unwrap();
    assert_eq!(
        session
            .loader()
            .unwrap()
            .content
            .actors
            .world
            .bridge(bridge0)
            .unwrap()
            .state,
        BRIDGE_RAISING
    );
    assert!(
        session
            .loader()
            .unwrap()
            .content
            .actors
            .world
            .bridge(bridge0)
            .unwrap()
            .nadparnik_inserted
    );
    assert_eq!(session.collision().dynamic_entry_count(), dyn_before_b0 + 1);

    // Advance raising to mid-angle and run Update: leaf OBB matrix in tree.klz updates and light blinks!
    session.bridge_ai_in_session(bridge0, 15000).unwrap();
    let mat_before = session
        .collision()
        .level()
        .unwrap()
        .volume_geometry(obb_id)
        .unwrap();
    session.bridge_update_in_session(bridge0, 600).unwrap();
    let mat_after = session
        .collision()
        .level()
        .unwrap()
        .volume_geometry(obb_id)
        .unwrap();
    assert_ne!(mat_before, mat_after);
    assert!(matches!(mat_after, VolumeGeometry::Obb { .. }));
    assert_eq!(session.arena().graph.frame_is_on(light_l0), Ok(false));

    // Finish raising -> BRIDGE_UP (`bridge_is_up[0] == 1`).
    session.bridge_ai_in_session(bridge0, 20000).unwrap();
    assert_eq!(
        session
            .loader()
            .unwrap()
            .content
            .actors
            .world
            .bridge(bridge0)
            .unwrap()
            .state,
        BRIDGE_UP
    );
    session
        .content_and_arena_mut_for_test()
        .0
        .actors
        .world
        .bridge_globals_mut()
        .bridge_need_up[0] = 0;
    session.bridge_ai_in_session(bridge0, 15000).unwrap();
    assert_eq!(
        session
            .loader()
            .unwrap()
            .content
            .actors
            .world
            .bridge(bridge0)
            .unwrap()
            .state,
        BRIDGE_LOWERING
    );

    // Test C_bridge::ShutDown(true): sets byte +0x13c and erases nadparnik_coll from gifCollision!
    session.bridge_shut_down_in_session(bridge0, true).unwrap();
    {
        let b = session
            .loader()
            .unwrap()
            .content
            .actors
            .world
            .bridge(bridge0)
            .unwrap();
        assert_eq!(b.shutdown_byte(), 1);
        assert!(!b.nadparnik_inserted);
    }
    assert_eq!(session.collision().dynamic_entry_count(), dyn_before_b0);
    // Hurries lowering to BRIDGE_DOWN.
    session.bridge_ai_in_session(bridge0, 1000).unwrap();
    {
        let b = session
            .loader()
            .unwrap()
            .content
            .actors
            .world
            .bridge(bridge0)
            .unwrap();
        assert_eq!(b.state, BRIDGE_DOWN);
        assert_eq!(b.phase, 7);
    }
    // Direct native C_bridge::GameDone (0x56a600) on bridge0 and bridge1:
    // verifies frame restoration (C_actor::GameDone), global_first_bridge=true,
    // steamship model release, native parnik[i].sound retention (0x56a66c..0x56a69b),
    // and host BridgeRelease still releasing those sounds during discard_terminal()
    // with ZERO leaks!
    session.bridge_game_done_in_session(bridge0).unwrap();
    session.bridge_game_done_in_session(bridge1).unwrap();
    {
        let world = &session.loader().unwrap().content.actors.world;
        assert!(world.bridge_globals().global_first_bridge);
        assert!(world.bridges_holding_game_init_state().is_empty());
        assert!(world.bridge_globals().holds_live_steamships());
        for slot in 0..2 {
            assert!(world.bridge_globals().parnik[slot].model.is_none());
            assert!(world.bridge_globals().parnik[slot].sound.is_some());
        }
    }
    let _ = leaf0;

    // Terminal disposal frees remaining parnik[i].sound via host BridgeRelease with ZERO leaks!
    let discard = session.discard_terminal();
    assert!(
        discard.is_ok(),
        "discard failed: {discard:?}, failure={:?}",
        session.discard_failure()
    );
    assert_eq!(session.owned_counts().unwrap(), Default::default());

    // Preflight refuses a bridge without resolved other_frame with zero side effects.
    let mut bad = session_after_shadow_models(&fixture);
    let bad_scene = bad.scene().unwrap().unwrap();
    {
        let (content, arena) = bad.content_and_arena_mut_for_test();
        let b = content.create_mission_actor_for_test(20);
        let primary = arena.scene_primary_sector(bad_scene).unwrap().frame();
        let f = arena.create_dummy_frame().unwrap();
        arena.link_frame(f, Some(primary), 0).unwrap();
        arena.scene_add_frame(bad_scene, f).unwrap();
        let st = content.actors.world.state_mut(b).unwrap();
        st.frame = Some(arena.lookup_reference(f));
        st.release_frame = 1;
    }
    assert_eq!(bad.execute(InitStep::PlayerSelect), Ok(()));
    let counts_before = bad.owned_counts().unwrap();
    let (res, presents) = presented_actors_game_init(&mut bad);
    let err = res.unwrap_err();
    assert!(err.contains("no resolved other_frame"), "{err}");
    assert_eq!(presents, 0);
    assert_eq!(bad.owned_counts().unwrap(), counts_before);
    bad.discard_terminal().unwrap();
    assert_eq!(bad.owned_counts().unwrap(), Default::default());

    // Preflight refuses truncated tables/parnik.def for index != 0 bridge with zero side effects.
    std::fs::write(fixture.0.join("tables").join("parnik.def"), [0u8; 16]).unwrap();
    let mut trunc = session_after_shadow_models(&fixture);
    let trunc_scene = trunc.scene().unwrap().unwrap();
    {
        let (content, arena) = trunc.content_and_arena_mut_for_test();
        let primary = arena.scene_primary_sector(trunc_scene).unwrap().frame();
        let mk = |name: &[u8], arena: &mut crate::model_loading::ModelArena| {
            let f = arena.create_dummy_frame().unwrap();
            arena.set_frame_name(f, Some(name)).unwrap();
            arena.link_frame(f, Some(primary), 0).unwrap();
            arena.scene_add_frame(trunc_scene, f).unwrap();
            f
        };
        let f0 = mk(b"LLsklap01", arena);
        let o0 = mk(b"LLsklap02", arena);
        arena.release(o0).unwrap();
        let b0 = content.create_mission_actor_for_test(20);
        {
            let st = content.actors.world.state_mut(b0).unwrap();
            st.frame = Some(arena.lookup_reference(f0));
            st.release_frame = 1;
        }
        content
            .actors
            .world
            .init_bridge_linked(b0, Some(arena.lookup_reference(o0)), true)
            .unwrap();
        let f1 = mk(b"sklapx01", arena);
        let o1 = mk(b"sklapx02", arena);
        arena.release(o1).unwrap();
        let b1 = content.create_mission_actor_for_test(20);
        {
            let st = content.actors.world.state_mut(b1).unwrap();
            st.frame = Some(arena.lookup_reference(f1));
            st.release_frame = 1;
        }
        content
            .actors
            .world
            .init_bridge_linked(b1, Some(arena.lookup_reference(o1)), false)
            .unwrap();
    }
    assert_eq!(trunc.execute(InitStep::PlayerSelect), Ok(()));
    let counts_before = trunc.owned_counts().unwrap();
    let (res, presents) = presented_actors_game_init(&mut trunc);
    let err = res.unwrap_err();
    assert!(err.contains("tables/parnik.def truncated"), "{err}");
    assert_eq!(presents, 0);
    assert_eq!(trunc.owned_counts().unwrap(), counts_before);
    trunc.discard_terminal().unwrap();
    assert_eq!(trunc.owned_counts().unwrap(), Default::default());
}
