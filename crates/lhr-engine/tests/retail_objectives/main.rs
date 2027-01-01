//! Opt-in, headless scene probes. Only the Chapter 7 transfer below actually
//! carries the outgoing session into the next scene. Other scenes start cold.
#![forbid(unsafe_code)]

mod chapters_14_19;
mod chapters_4_5_7;
mod chapters_9_13;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use lhr_engine::actor_world::{ActorSource, ActorVtable};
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
    GameplayInputState, MissionLoadSession, MissionOwnedCounts, MissionTransition,
};
use lhr_engine::mission_new_game_order::{NewMissionAttempt, NewMissionRequest, NewMissionResult};
use lhr_engine::model_loading::{ModelArena, ModelError};
use lhr_engine::native_precision::Pc24PrecisionState;

use lhr_engine::scene_ownership::SceneKey;
use lhr_engine::scene_projection::SceneRenderBackend;
use lhr_engine::scene_render::SceneSnapshotSequence;
use lhr_engine::scene_resources::SceneScreen;
use lhr_engine::session_input::KeyboardMouseInput;

static SAVE_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn retail_game_data_root() -> PathBuf {
    let candidate = std::env::var_os("LHR_GAME_DATA")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("LHR_GAME_ROOT").filter(|v| !v.is_empty()))
        .or_else(|| std::env::var_os("LHR_MAFIA_ROOT").filter(|v| !v.is_empty()))
        .map(PathBuf::from)
        .expect("Set LHR_GAME_ROOT to a retail installation");
    assert!(
        candidate.is_dir(),
        "Invalid installation directory: {}",
        candidate.display()
    );
    candidate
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
        loop {
            let seq = SAVE_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let sanitized: String = tag
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            let path = std::env::temp_dir().join(format!(
                "lhr_objectives_{}_{}_{}",
                std::process::id(),
                seq,
                sanitized
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self { path },
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => panic!("create temp save dir {}: {err}", path.display()),
            }
        }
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

#[derive(Default, Debug, Clone, Copy)]
struct UniqueActorCounts {
    total: usize,
    detectors: usize,
    cars: usize,
    traffic_cars: usize,
    entities: usize,
    humans: usize,
    players: usize,
    doors: usize,
    airplanes: usize,
    wagons: usize,
    railways: usize,
}

impl UniqueActorCounts {
    fn human_characters(&self) -> usize {
        self.entities + self.humans + self.players
    }
}

fn inspect_unique_actors(session: &MissionLoadSession) -> UniqueActorCounts {
    let mut counts = UniqueActorCounts::default();
    let Some(loader) = session.loader() else {
        return counts;
    };
    let world = &loader.content.actors.world;
    let mut seen = HashSet::new();
    for source in [ActorSource::Primary, ActorSource::Static] {
        for actor_id in world.source(source).iter().flatten().copied() {
            if !seen.insert(actor_id) {
                continue;
            }
            counts.total += 1;
            {
                let state = world.state(actor_id).expect("missing actor state");
                match state.vtable {
                    ActorVtable::Detector => counts.detectors += 1,
                    ActorVtable::Car | ActorVtable::CarEx => counts.cars += 1,
                    ActorVtable::TrafficCar => counts.traffic_cars += 1,
                    ActorVtable::Entity => counts.entities += 1,
                    ActorVtable::Human => counts.humans += 1,
                    ActorVtable::Player => counts.players += 1,
                    ActorVtable::Door => counts.doors += 1,
                    ActorVtable::Airplane => counts.airplanes += 1,
                    ActorVtable::Wagon => counts.wagons += 1,
                    ActorVtable::Railway => counts.railways += 1,
                    _ => {}
                }
            }
        }
    }
    counts
}

fn boot_retail_scene_with_transition(
    mafia_root: &Path,
    scene_name: &str,
    incoming: Option<MissionTransition>,
) -> MissionLoadSession {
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
    if let Some(transfer) = incoming {
        session
            .stage_mission_change(scene_name, transfer)
            .unwrap_or_else(|e| panic!("stage_mission_change({scene_name}) failed: {e}"));
    }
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
    session
        .finish_incoming_transition()
        .unwrap_or_else(|e| panic!("finish_incoming_transition({scene_name}) failed: {e}"));

    let initial_pos = session
        .player_select()
        .map(|select| select.player_pos)
        .unwrap_or([0.0; 3]);
    let initial_yaw = session.gameplay_tick_state().player_yaw;
    session.enable_mise01_mission(scene_name, initial_pos, initial_yaw);
    session
}

fn boot_retail_scene(mafia_root: &Path, scene_name: &str) -> MissionLoadSession {
    boot_retail_scene_with_transition(mafia_root, scene_name, None)
}

fn record_and_skip_cutscene(session: &mut MissionLoadSession, cutscenes: &mut Vec<String>) {
    if session.gameplay_tick_state().cutscene_host.is_playing() {
        if let Some(rep) = session
            .gameplay_tick_state()
            .cutscene_host
            .active_rep_name
            .clone()
        {
            if !cutscenes.iter().any(|c| c.eq_ignore_ascii_case(&rep)) {
                cutscenes.push(rep);
            }
        }
        session.skip_active_cutscene();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MotionOwner {
    Player,
    FreeCamera,
}

// A scene entered without its previous mission may lack the transferred player.
// The host still writes camera motion into report.player_pos in that case.
fn motion_owner(session: &MissionLoadSession, scene: &str) -> MotionOwner {
    use lhr_engine::actor_world::ActorPhase;
    use lhr_engine::frame_transform::FrameKey;
    let selected = session.player_select().and_then(|report| report.player);
    assert_eq!(
        session.game_state().get_player(),
        selected,
        "{scene}: player owner"
    );
    let camera = session.gameplay_tick_state().free_camera_anchor_active;
    let Some(player) = selected else {
        assert!(camera, "{scene}: neither player nor free camera");
        assert!(
            session.gameplay_tick_state().in_car.is_none(),
            "{scene}: camera in car"
        );
        return MotionOwner::FreeCamera;
    };
    assert!(!camera, "{scene}: selected player replaced by camera");
    let world = &session.loader().unwrap().content.actors.world;
    assert_eq!(
        world.phase(player),
        Ok(ActorPhase::Ready),
        "{scene}: player phase"
    );
    let state = world.state(player).expect("live player actor");
    assert_eq!(state.vtable, ActorVtable::Player, "{scene}: player type");
    let frame = state.frame_id().expect("selected player frame");
    let pos = session
        .arena()
        .frame_local_position(FrameKey(frame.identity()))
        .expect("live player frame");
    assert!(
        pos.iter().all(|v| v.is_finite()),
        "{scene}: invalid player frame"
    );
    MotionOwner::Player
}

fn expected_owner(scene: &str) -> MotionOwner {
    match scene {
        "mise04-mesto" | "mise04-krajina" | "MISE04-MOTOREST" | "mise05-mesto"
        | "MISE07-SALIERY" | "MISE09-MESTO" | "mise09-krajina" | "MISE10-MESTO"
        | "MISE10-LETISTE" | "mise11-mesto" | "MISE11-VILA" | "MISE12-SALIERY"
        | "MISE13-RESTAURACE" | "MISE13-MESTO2" | "MISE13-ZRADCE" | "mise14-mesto"
        | "mise15-mesto" | "mise16-mesto" | "mise16-krajina" | "mise17-mesto" | "mise19-mesto"
        | "MISE16-LETISTE" | "mise17-vezeni" | "mise18-pristav" | "mise19-banka" => {
            MotionOwner::FreeCamera
        }
        _ => MotionOwner::Player,
    }
}

fn assert_clean_vm_state(session: &MissionLoadSession, scene_name: &str, phase: &str) {
    assert_eq!(
        motion_owner(session, scene_name),
        expected_owner(scene_name),
        "{scene_name} ({phase}): motion owner"
    );
    let gameplay = session.gameplay_tick_state();
    let vm = &gameplay.mission_scripts;
    assert!(
        vm.global_init_frontier.is_none(),
        "{scene_name} ({phase}): global_init_frontier={:?}",
        vm.global_init_frontier
    );
    // Only the observed cold-start compile interruptions are permitted. Check
    // actor identities as well as counts so a newly broken script fails the run.
    use lhr_engine::actor_world::ActorProgramKind::{Detector, Entity};
    use lhr_engine::original_program::RuntimeStage;
    let known: &[_] = match scene_name {
        "MISE05-SALIERY" => &[(54, Detector, None)],
        "MISE10-LETISTE" => &[(47, Entity, None), (52, Entity, None)],
        "mise15-mesto" => &[(293, Entity, Some(4122))],
        _ => &[],
    };
    assert!(
        vm.frontiers.len() <= known.len()
            && vm
                .frontiers
                .iter()
                .all(|f| f.stage == RuntimeStage::CompileInterrupted
                    && f.program_counter == 0
                    && known.contains(&(f.actor.identity(), f.kind, f.opcode))),
        "{scene_name} ({phase}): script frontiers={:?}",
        vm.frontiers
    );
    assert!(
        !gameplay.combat.game_over,
        "{scene_name} ({phase}): unexpected game_over (hp={})",
        gameplay.combat.player_health
    );
}

fn assert_binary_save_reload_roundtrip(
    session: &mut MissionLoadSession,
    scene_name: &str,
) -> usize {
    let owner = motion_owner(session, scene_name);
    let snapshot = session.capture_binary_save_snapshot(scene_name, &[]);
    let save_dir = TempSaveDir::new(scene_name);
    let slot_path = save_binary_slot_typed(save_dir.path(), 0, "Tommy", 0, &snapshot)
        .unwrap_or_else(|e| panic!("{scene_name}: save_binary_slot_typed failed: {e}"));
    let raw_bytes = std::fs::read(&slot_path)
        .unwrap_or_else(|e| panic!("{scene_name}: read saved slot failed: {e}"));
    assert!(
        raw_bytes.len() >= 256,
        "{scene_name}: encrypted binary save slot unexpectedly small ({} bytes)",
        raw_bytes.len()
    );
    let decoded = decode_binary_savegame_bytes_typed(&raw_bytes)
        .unwrap_or_else(|e| panic!("{scene_name}: decode_binary_savegame_bytes_typed failed: {e}"));
    assert!(
        decoded.mission_name.eq_ignore_ascii_case(scene_name),
        "{scene_name}: decoded mission_name '{}' mismatch",
        decoded.mission_name
    );
    assert_eq!(
        decoded.player.health, snapshot.player.health,
        "{scene_name}: decoded player health mismatch"
    );
    // A no-op restore must fail even when the saved and live pose match.
    let saved_hp = decoded.player.health;
    assert!(saved_hp > 0);
    session.restore_player_lives(
        if saved_hp == 1 { 2 } else { saved_hp - 1 },
        decoded.player.max_health.max(2),
    );
    assert_ne!(session.gameplay_tick_state().combat.player_health, saved_hp);
    session
        .apply_binary_save_snapshot(&decoded)
        .unwrap_or_else(|e| panic!("{scene_name}: apply_binary_save_snapshot failed: {e}"));

    assert_eq!(
        session.gameplay_tick_state().combat.player_health,
        saved_hp,
        "{scene_name}: health after restore"
    );
    for tick in 1..=20u32 {
        if session.gameplay_tick_state().cutscene_host.is_playing() {
            session.skip_active_cutscene();
        }
        let report = session
            .tick_gameplay(33, &GameplayInputState::default())
            .unwrap_or_else(|e| panic!("{scene_name}: post-restore tick #{tick} failed: {e}"));
        assert!(
            report.player_pos.iter().all(|v| v.is_finite()),
            "{scene_name}: non-finite player_pos {:?} after restore tick #{tick}",
            report.player_pos
        );
        assert_clean_vm_state(session, scene_name, "post-restore");
    }
    eprintln!(
        "[restored] {scene_name} owner={owner:?} bytes={}",
        raw_bytes.len()
    );
    raw_bytes.len()
}

fn teardown_and_assert_zero_leaks(session: &mut MissionLoadSession, scene_name: &str) {
    assert_clean_vm_state(session, scene_name, "before teardown");
    let interruptions = session
        .gameplay_tick_state()
        .mission_scripts
        .frontiers
        .len();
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
    eprintln!("[closed] {scene_name} compile_interruptions={interruptions}");
}
