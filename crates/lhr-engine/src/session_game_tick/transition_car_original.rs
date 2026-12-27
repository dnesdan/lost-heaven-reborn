//! Opt-in regression with a separately installed game. The two scenes have
//! a car with the same label. The incoming player must get the new instance.
#![forbid(unsafe_code)]

use super::*;
use crate::game_camera_projection::GameCameraProjection;
use crate::game_init_order::PresentedFrame;
use crate::game_loadsave_controls::profile_bindings_after_load_save_init;
use crate::host_message_pump::HostMessagePumpMode;
use crate::host_scene_adapters::InspectionScreen;
use crate::indicators::{IndicatorsState, TimerClock};
use crate::load_scene_callback::{LoadingScreenDevice, LoadingScreenFrame};
use crate::mission_new_game_order::{NewMissionAttempt, NewMissionRequest, NewMissionResult};
use crate::model_loading::ModelError;
use crate::scene_projection::SceneRenderBackend;
use crate::scene_render::SceneSnapshotSequence;
use crate::session_input::KeyboardMouseInput;

const SCENE: &str = "mise03-morello";
const CAR: &str = "blackha";

struct Headless;

impl LoadingScreenDevice for Headless {
    fn set_alpha_blend_state(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn present_loading_screen(&mut self, _: LoadingScreenFrame<'_>) -> Result<(), String> {
        Ok(())
    }
}

impl SceneRenderBackend for Headless {
    fn render_scene(&mut self, arena: &ModelArena, scene: SceneKey) -> Result<u32, ModelError> {
        assert!(arena.scene_active_camera(scene)?.is_none());
        Ok(0x8000_0005)
    }
}

fn boot(arrival: Option<MissionTransition>) -> MissionLoadSession {
    let root = std::env::var_os("LHR_GAME_ROOT").expect("set LHR_GAME_ROOT");
    let installation = lhr_assets::Installation::open(std::path::PathBuf::from(root)).unwrap();
    let mut session =
        MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
    session.set_permissive_original_data(true);
    session.enable_scene_color_key_cutout().unwrap();
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();
    let clock = TimerClock {
        hour: 12,
        minute: 0,
        second: 0,
    };
    session
        .install_indicators(IndicatorsState::constructed(clock))
        .unwrap();
    session.read_car_database_for_startup().unwrap();
    session.run_startup_prefix().unwrap();
    if let Some(change) = arrival {
        session.stage_mission_change(SCENE, change).unwrap();
    }
    let profile = ProfileFileIntake::NoProfileFile;
    session.adopt_load_save_profile(profile).unwrap();
    let bindings = profile_bindings_after_load_save_init(profile).unwrap();
    session
        .adopt_keyboard_mouse_input(KeyboardMouseInput::from_profile(bindings).unwrap())
        .unwrap();
    let mut screen = InspectionScreen {
        size: [1024, 768],
        viewport: [0, 0, 1024, 768],
    };
    let result = session
        .start_new_game_mission_presented(
            &mut NewMissionAttempt::default(),
            NewMissionRequest {
                mission: SCENE,
                model_directories: &[b"Models"],
                projection: GameCameraProjection {
                    global_mode: 0,
                    screen_flag_46f4: false,
                },
            },
            &mut screen,
            &mut Headless,
            [1024, 768],
            &mut SceneSnapshotSequence::default(),
            |_: PresentedFrame<'_>| Ok(()),
        )
        .unwrap();
    assert!(matches!(result, NewMissionResult::InitReturned));
    session
        .stream_base_blocks_around_player(170., Some(20))
        .unwrap();
    session
}

fn close(mut session: MissionLoadSession) {
    session
        .discard_terminal_after_interrupted_init_host()
        .unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

fn local_car(session: &MissionLoadSession) -> ActorReferenceId {
    let frame = session.find_scene_frame_ci(CAR).unwrap();
    let world = &session.loader.as_ref().unwrap().content.actors.world;
    world
        .owned_actor_references()
        .find(|&id| world.car(id).is_ok() && live_frame(world, &session.arena, id) == Ok(frame))
        .unwrap()
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with the original story scenes, faster in release"]
fn multilevel_car_crosses_the_game_init_boundary_with_all_three_entry_speeds() {
    let mut source = boot(None);
    source.finish_incoming_transition().unwrap();
    source.ensure_initialized_from_scene().unwrap();
    let car = local_car(&source);
    let human = source.game_inline.get_player();
    dispatch(
        &mut source,
        ScriptVehicleCommand::ForceSeat {
            human,
            car: Some(car),
            seat: 0,
        },
    );
    assert_eq!(source.gameplay_tick.in_car, Some(car));
    assert_eq!(source.car_driving_level(car), Some(0));
    request(&mut source, car, -1., SCENE, CAR);
    dispatch(
        &mut source,
        ScriptVehicleCommand::SetLevel { car, level: 1 },
    );
    assert_eq!(source.car_driving_level(car), Some(1));
    dispatch(
        &mut source,
        ScriptVehicleCommand::SwitchShowEnergy { car, selector: 1 },
    );
    dispatch(
        &mut source,
        ScriptVehicleCommand::ShowDamage { car, show: true },
    );
    let world = &mut source.loader.as_mut().unwrap().content.actors.world;
    let (state, services) = world.car_and_services_mut(car).unwrap();
    state.set_script_speed_mps(7.25);
    state.start_drive_engine().unwrap();
    services.with_precision(|services| {
        state.hit_by_blast(services, FORWARD, 8.).unwrap();
        state
            .hit_by_stroke(services, &mut source.arena, 4., |_, _| Ok(true))
            .unwrap();
    });
    let damaged = state.carried_energy(services).unwrap();
    let readings = energies(&mut source, car);
    assert!(
        readings.iter().all(|&v| (0.0..1.0).contains(&v)),
        "{readings:?}"
    );
    source.gameplay_tick.combat.car_health = 42.5;
    source.gameplay_tick.combat.car_fuel = 0.375;
    let changes = [-1., 0., 72.].map(|speed| {
        if speed >= 0. {
            request(&mut source, car, speed, SCENE, CAR);
        }
        source.capture_mission_change().unwrap().unwrap()
    });
    close(source);

    for (change, speed) in changes.into_iter().zip([7.25, 0., 20.]) {
        let command = change.speed_kmh();
        let mut dest = boot(Some(change));
        let parked = local_car(&dest);
        let incoming = dest.incoming_change.as_ref().unwrap().vehicle.unwrap();
        assert_ne!(incoming.id, parked);
        assert_ne!(incoming.id, car);
        assert_eq!(dest.car_driving_level(incoming.id), Some(0));
        // Distinguish the arrival's CalmVehicle from a GameInit call.
        let world = &mut dest.loader.as_mut().unwrap().content.actors.world;
        world
            .car_mut(incoming.id)
            .unwrap()
            .session_handles_mut()
            .calm_report = None;
        dest.finish_incoming_transition().unwrap();
        assert_eq!(dest.car_driving_level(parked), Some(0));
        assert_eq!(dest.car_driving_level(incoming.id), Some(1));
        assert_eq!(energies(&mut dest, parked), [1.; 4]);
        assert_eq!(
            energies(&mut dest, incoming.id),
            if command < 0. { readings } else { [1.; 4] }
        );
        let world = &dest.loader.as_ref().unwrap().content.actors.world;
        let (state, services) = world.car_and_services(incoming.id).unwrap();
        assert_eq!(state.seat_owner(0), dest.game_inline.get_player());
        assert_eq!(state.show_energy_selector(), Ok(1));
        assert_eq!(state.is_show_damage(), Ok(true));
        assert_eq!(state.session_handles().calm_report.is_some(), command == 0.);
        assert_eq!(state.script_speed_mps(), speed);
        if command < 0. {
            assert_eq!(state.carried_energy(services).unwrap(), damaged);
        }
        let gt = &dest.gameplay_tick;
        assert_eq!(gt.in_car, Some(incoming.id));
        assert_eq!(
            (gt.car_speed_mps, gt.vehicle_drive.speed_mps),
            (speed, speed)
        );
        assert_eq!(gt.combat.car_health, if command < 0. { 42.5 } else { 100. });
        assert_eq!(gt.vehicle_health(incoming.frame), gt.combat.car_health);
        assert_eq!(gt.combat.car_fuel, 0.375);
        assert!(dest.load_save_progress.last_stolen.is_some());
        dest.tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert_eq!(dest.gameplay_tick.in_car, Some(incoming.id));
        close(dest);
    }
}
