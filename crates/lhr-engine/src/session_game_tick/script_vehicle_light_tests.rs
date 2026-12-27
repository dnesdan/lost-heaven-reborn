//! Synthetic lamp records with real scene frames, vehicle memory and teardown.
use super::*;
use crate::actor_world::ACTSTATE_INACTIVE;
use crate::cutscene_recorder::CutsceneHost;
use crate::original_program::{ScriptCarLight, ScriptCarLight::*, ScriptLightMode::*};
use crate::vehicle_small_accessors::{
    LIGHTTYPE_INDICATOR_L, LIGHTTYPE_INDICATOR_R, LIGHTTYPE_LIGHT_L, LIGHTTYPE_LIGHT_R,
    LIGHTTYPE_REAR, VLIGHT_BRAKE_AUTO, VLIGHT_INDICATOR_AUTO, VLIGHT_INDICATOR_L,
    VLIGHT_INDICATOR_R, VLIGHT_LIGHT, VLIGHT_MAIN, VLIGHT_PROJECTORS, VLIGHT_PROJECTOR_INDICATOR,
    VLIGHT_PROJECTOR_LIGHT, VLIGHT_PROJECTOR_MAIN, VLIGHT_REVERSE_AUTO,
};

#[derive(Clone, Copy)]
struct Lamp {
    source: FrameKey,
    billboard: FrameKey,
    projector: FrameKey,
    light: FrameKey,
}

impl Lamp {
    fn assert_projector_only(self, session: &MissionLoadSession) {
        let is_on = |frame| session.arena.graph.frame_is_on(frame).unwrap();
        assert!(is_on(self.source));
        assert!(is_on(self.billboard));
        assert!(is_on(self.projector));
        assert!(!is_on(self.light));
    }

    fn assert_on(self, session: &MissionLoadSession, billboard: bool, projected: bool) {
        let is_on = |frame| session.arena.graph.frame_is_on(frame).unwrap();
        assert!(is_on(self.source), "transform marker must not be switched");
        assert_eq!(is_on(self.billboard), billboard);
        assert_eq!(is_on(self.projector), projected);
        assert_eq!(is_on(self.light), projected);
    }
}

fn lamps<const N: usize>(
    session: &mut MissionLoadSession,
    scene: SceneKey,
    car: ActorReferenceId,
    kinds: [(u16, &[u8]); N],
) -> [Lamp; N] {
    let root = live_frame(world(session), &session.arena, car).unwrap();
    let arena = &mut session.arena;
    let result = kinds.map(|(_, name)| {
        let source = arena.create_dummy_frame().unwrap();
        let billboard = arena.create_dummy_frame().unwrap();
        for (frame, parent, label) in [(source, root, name), (billboard, source, b"BILLBOARD0")] {
            arena.set_frame_name(frame, Some(label)).unwrap();
            arena.link_frame(frame, Some(parent), 0).unwrap();
            arena.scene_add_frame(scene, frame).unwrap();
            arena.release(frame).unwrap();
        }
        arena.set_frame_position(source, [0.5, 1.0, 2.0]).unwrap();
        arena.set_frame_on(source, 1).unwrap();
        arena.update_frame(source).unwrap();
        let projector = arena.create_projector().unwrap();
        let light = arena.create_light().unwrap();
        for target in [billboard, projector, light] {
            arena.set_frame_on(target, 0).unwrap();
        }
        Lamp {
            source,
            billboard,
            projector,
            light,
        }
    });
    let records = std::array::from_fn::<_, N, _>(|i| {
        let Lamp {
            source,
            billboard,
            projector,
            light,
        } = result[i];
        (kinds[i].0, [source, billboard, projector, light])
    });
    let (state, services) = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .car_and_services_mut(car)
        .unwrap();
    state.install_test_lamps(services, arena, &records);
    result
}

fn request(session: &mut MissionLoadSession, car: ActorReferenceId, command: ScriptCarLight) {
    dispatch(session, Lights { car, command }).unwrap();
}

fn flags(session: &MissionLoadSession, car: ActorReferenceId) -> u32 {
    world(session).car(car).unwrap().light_requests().unwrap()
}

fn seat_driver(session: &mut MissionLoadSession, scene: SceneKey, car: ActorReferenceId) {
    let (player, _) = spawn_dummy_actor(session, scene, ACTOR_PLAYER, [10., 0., 20.], FORWARD);
    session.game_inline.set_player(Some(player));
    dispatch(
        session,
        ForceSeat {
            human: Some(player),
            car: Some(car),
            seat: 0,
        },
    )
    .unwrap();
}

pub(in crate::mission_load_session) fn exercise_carlight_programs(
    mut session: MissionLoadSession,
    scene: SceneKey,
) {
    let (player, _) = spawn_dummy_actor(&mut session, scene, ACTOR_PLAYER, [10., 0., 20.], FORWARD);
    session.game_inline.set_player(Some(player));
    session.game_inline.set_night_mission(false);
    let (car, _) = install_car(&mut session, scene);
    let [main, right] = lamps(
        &mut session,
        scene,
        car,
        [
            (LIGHTTYPE_REAR, b"LIGHTRE0"),
            (LIGHTTYPE_LIGHT_R, b"LIGHTLI1"),
        ],
    );
    // Recorded cars skip the automatic engine/mission switch in C_car::Update.
    session.with_recorder(|_, host| host.set_actor_cutscene_play(car.identity(), true));
    let mut budget = DispatchBudget::new(100).unwrap();
    session
        .run_global_program_start(&mut budget, &mut GameInitProgramDiagnostic)
        .unwrap();
    session
        .run_owned_global_program_in_world(
            b"GameInitEnd",
            &mut SessionGameDiffPrograms,
            &mut budget,
            &mut GameInitProgramDiagnostic,
            GAME_INIT_PROGRAM_LOCALES,
        )
        .unwrap();
    assert_eq!(
        flags(&session, car),
        VLIGHT_BRAKE_AUTO
            | VLIGHT_REVERSE_AUTO
            | VLIGHT_MAIN
            | VLIGHT_LIGHT
            | VLIGHT_INDICATOR_L
            | VLIGHT_PROJECTOR_LIGHT
            | VLIGHT_PROJECTOR_INDICATOR
    );
    main.assert_on(&session, false, false);
    session.tick_vehicle_lights(16).unwrap();
    // 2,1 in one block never realizes the intermediate projected request.
    main.assert_on(&session, true, false);
    // Recording detail suppresses the extra light. For alternating lamps
    // that branch switches the visual off again, unlike MAIN.
    right.assert_on(&session, true, false);
    let report = session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert_eq!(
        report.mission_scripts.total_isolated_actors, 0,
        "{:?}",
        session.gameplay_tick.mission_scripts.frontiers
    );
    assert_eq!(report.mission_scripts.entity_programs_ticked, 1);
    assert_eq!(
        flags(&session, car),
        VLIGHT_BRAKE_AUTO
            | VLIGHT_REVERSE_AUTO
            | VLIGHT_MAIN
            | VLIGHT_INDICATOR_R
            | VLIGHT_PROJECTOR_MAIN
            | VLIGHT_PROJECTOR_INDICATOR
    );
    main.assert_projector_only(&session);
    right.assert_on(&session, false, false);
    session.with_recorder(|_, host| host.set_actor_cutscene_play(car.identity(), false));
    session.tick_vehicle_lights(16).unwrap();
    main.assert_on(&session, false, false);
    finish(session, car);
}

#[test]
fn carlight_main_supersedes_the_driver_switch_without_lighting_the_flashers() {
    let fixture = TestFixture::new("vehicle-driver-lamps");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    session.game_inline.set_night_mission(true);
    let (car, _) = install_car(&mut session, scene);
    let [main, flash] = lamps(
        &mut session,
        scene,
        car,
        [
            (LIGHTTYPE_REAR, b"LIGHTRE0"),
            (LIGHTTYPE_LIGHT_R, b"LIGHTLI1"),
        ],
    );
    seat_driver(&mut session, scene, car);
    assert_eq!(session.tick_vehicle_lights(16).unwrap(), 1);
    main.assert_on(&session, true, true);
    let report = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                toggle_headlights: true,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(report.city_tick.headlights_lit, 0);
    assert!(!session.headlights_active());
    main.assert_on(&session, false, false);
    flash.assert_on(&session, false, false);
    request(&mut session, car, Main(On));
    assert!(session
        .gameplay_tick
        .city_tick
        .headlights_override
        .is_none());
    let report = session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert_eq!(report.city_tick.headlights_lit, 1);
    assert!(session.headlights_active());
    main.assert_on(&session, true, false);
    flash.assert_on(&session, false, false);
    finish(session, car);
}

#[test]
fn carlight_detail_follows_camera_boundaries_and_recording_override() {
    let fixture = TestFixture::new("vehicle-lamp-distance");
    let (mut session, scene, camera) = open_gameplay_test_session(&fixture);
    session.game_inline.set_night_mission(true);
    let (car, _) = install_car(&mut session, scene);
    let [main] = lamps(&mut session, scene, car, [(LIGHTTYPE_REAR, b"LIGHTRE0")]);
    seat_driver(&mut session, scene, car);
    let [x, y, z] = world(&session).state(car).unwrap().pos();
    for (distance, billboard, projected) in
        [(99., true, true), (100., true, false), (150., false, false)]
    {
        session
            .arena
            .set_frame_position(camera.frame(), [x + distance, y, z])
            .unwrap();
        session.arena.update_frame(camera.frame()).unwrap();
        session.tick_vehicle_lights(16).unwrap();
        main.assert_on(&session, billboard, projected);
    }
    session.with_recorder(|_, host| host.set_actor_cutscene_play(car.identity(), true));
    session.tick_vehicle_lights(16).unwrap();
    main.assert_projector_only(&session);
    session.with_recorder(|_, host| host.set_actor_cutscene_play(car.identity(), false));
    session.tick_vehicle_lights(16).unwrap();
    main.assert_on(&session, false, false);
    finish(session, car);
}

#[test]
fn carlight_tunnel_request_follows_the_sector_change_after_the_vehicle_update() {
    let fixture = TestFixture::new("vehicle-tunnel-lamps");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    session.game_inline.set_night_mission(false);
    let (car, model) = install_car(&mut session, scene);
    let [main] = lamps(&mut session, scene, car, [(LIGHTTYPE_REAR, b"LIGHTRE0")]);
    world_mut(&mut session)
        .car_mut(car)
        .unwrap()
        .start_drive_engine()
        .unwrap();
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    let tunnel = session.arena.create_sector_frame().unwrap().frame();
    session
        .arena
        .set_frame_name(tunnel, Some(b"sector tunelmnh"))
        .unwrap();
    session.arena.link_frame(tunnel, Some(primary), 0).unwrap();
    session.arena.scene_add_frame(scene, tunnel).unwrap();
    session.arena.release(tunnel).unwrap();
    session.arena.link_frame(model, Some(tunnel), 0).unwrap();
    session.tick_vehicle_lights(16).unwrap();
    main.assert_on(&session, false, false);
    assert_ne!(flags(&session, car) & VLIGHT_MAIN, 0);
    session.tick_vehicle_lights(16).unwrap();
    main.assert_projector_only(&session);
    assert_eq!(
        session.arena.links(main.projector).unwrap().parent,
        Some(tunnel)
    );
    session.arena.link_frame(model, Some(primary), 0).unwrap();
    session.tick_vehicle_lights(16).unwrap();
    assert_eq!(flags(&session, car) & VLIGHT_PROJECTORS, 0);
    main.assert_projector_only(&session);
    session.tick_vehicle_lights(16).unwrap();
    main.assert_on(&session, false, false);
    finish(session, car);
}

#[test]
fn carlight_main_wakes_then_realizes_projectors_once_and_keeps_a_realized_pair_in_mode_one() {
    let fixture = TestFixture::new("vehicle-main-lights");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    session.game_inline.set_night_mission(true);
    let (car, model) = install_car(&mut session, scene);
    let [main] = lamps(&mut session, scene, car, [(LIGHTTYPE_REAR, b"LIGHTRE0")]);
    seat_driver(&mut session, scene, car);
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .set_actor_act_state(
            car,
            ACTSTATE_INACTIVE,
            Some(session.game_inline.act_state_changed_mut()),
        )
        .unwrap();
    *session.game_inline.act_state_changed_mut() = false;
    request(&mut session, car, Main(Projected));
    assert_eq!(
        world(&session).actor_act_state_word(car),
        Ok(ACTSTATE_ACTIVE)
    );
    assert!(session.game_inline.act_state_changed());
    assert_eq!(flags(&session, car) & VLIGHT_PROJECTORS, VLIGHT_PROJECTORS);
    main.assert_on(&session, false, false);
    session.tick_cutscene_scene_frame(16).unwrap();
    main.assert_on(&session, true, true);
    for target in [main.projector, main.light] {
        assert_eq!(
            session.arena.links(target).unwrap().parent,
            session.arena.links(model).unwrap().parent
        );
        assert_eq!(
            session.arena.frame_world_position(target).unwrap(),
            session.arena.frame_world_position(main.source).unwrap()
        );
    }
    request(&mut session, car, Main(On));
    assert_eq!(
        flags(&session, car) & VLIGHT_PROJECTORS,
        VLIGHT_PROJECTORS & !VLIGHT_PROJECTOR_MAIN
    );
    assert_eq!(
        world(&session).car(car).unwrap().main_lights_manual(),
        Ok(false)
    );
    session.tick_vehicle_lights(16).unwrap();
    main.assert_on(&session, true, true);
    request(&mut session, car, Main(Off));
    assert_eq!(
        world(&session).car(car).unwrap().main_lights_manual(),
        Ok(true)
    );
    session.tick_vehicle_lights(16).unwrap();
    main.assert_on(&session, false, false);
    request(&mut session, car, Main(Projected));
    session.tick_vehicle_lights(16).unwrap();
    main.assert_on(&session, true, true);
    session
        .leave_gameplay_seat(session.game_inline.get_player())
        .unwrap();
    session.car_deactivate_in_session(car, 0).unwrap();
    for target in [main.projector, main.light] {
        assert_eq!(session.arena.links(target).unwrap().parent, None);
    }
    session.car_game_done_in_session(car).unwrap();
    main.assert_on(&session, false, false);
    finish(session, car);
}

#[test]
fn carlight_indicators_respect_auto_before_set_and_use_the_vehicle_blink_clock() {
    let fixture = TestFixture::new("vehicle-indicators");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    session.game_inline.set_night_mission(false);
    let (car, _) = install_car(&mut session, scene);
    let [left, right, flash_l, flash_r] = lamps(
        &mut session,
        scene,
        car,
        [
            (LIGHTTYPE_INDICATOR_L, b"LIGHTIN0"),
            (LIGHTTYPE_INDICATOR_R, b"LIGHTIN1"),
            (LIGHTTYPE_LIGHT_L, b"LIGHTLI0"),
            (LIGHTTYPE_LIGHT_R, b"LIGHTLI1"),
        ],
    );
    seat_driver(&mut session, scene, car);
    request(&mut session, car, Left(Projected));
    request(&mut session, car, Right(Projected));
    request(&mut session, car, Light(Projected));
    // Each 100 ms call is capped at 83 ms. The two clocks compare against
    // the same threshold with different equality rules.
    for _ in 0..3 {
        session.tick_vehicle_lights(100).unwrap();
        left.assert_on(&session, false, false);
        right.assert_on(&session, false, false);
        flash_l.assert_on(&session, false, false);
        flash_r.assert_on(&session, true, true);
    }
    session.tick_vehicle_lights(51).unwrap();
    left.assert_on(&session, true, true);
    right.assert_on(&session, true, true);
    flash_r.assert_on(&session, true, true);
    session.tick_vehicle_lights(1).unwrap();
    flash_l.assert_on(&session, true, true);
    flash_r.assert_on(&session, false, false);
    let both = VLIGHT_INDICATOR_L | VLIGHT_INDICATOR_R;
    request(&mut session, car, IndicatorsOff { automatic: true });
    assert_eq!(flags(&session, car) & both, both);
    assert_ne!(flags(&session, car) & VLIGHT_PROJECTOR_INDICATOR, 0);
    request(&mut session, car, Left(Off));
    assert_ne!(flags(&session, car) & VLIGHT_INDICATOR_AUTO, 0);
    assert_eq!(flags(&session, car) & both, both);
    assert_eq!(flags(&session, car) & VLIGHT_PROJECTOR_INDICATOR, 0);
    session.tick_vehicle_lights(16).unwrap();
    left.assert_on(&session, false, false);
    right.assert_on(&session, false, false);
    request(&mut session, car, Right(Projected));
    request(&mut session, car, IndicatorsOff { automatic: false });
    assert_eq!(flags(&session, car) & (both | VLIGHT_INDICATOR_AUTO), 0);
    assert_ne!(flags(&session, car) & VLIGHT_PROJECTOR_INDICATOR, 0);
    finish(session, car);
}

#[test]
fn hidden_city_traffic_stays_dark_across_night_updates_until_shown_again() {
    use crate::mission_load_session::city_tick::ActiveTrafficCarState;
    use crate::traffic_car_actor::TrafficCarElement;

    let fixture = TestFixture::new("hidden-traffic-lamps");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    session.game_inline.set_night_mission(true);
    session.traffic_generator.set_visible(true).unwrap();
    let (car, frame) = install_car(&mut session, scene);
    let [main] = lamps(&mut session, scene, car, [(LIGHTTYPE_REAR, b"LIGHTRE0")]);
    session
        .traffic_car_statics
        .v_elems_external
        .push(TrafficCarElement {
            active: true,
            frame: Some(frame),
            car: Some(car),
            ..Default::default()
        });
    session
        .gameplay_tick
        .city_tick
        .traffic_cars
        .push(ActiveTrafficCarState {
            pool_index: 0,
            frame,
            car_actor: Some(car),
            from_id: 0,
            to_id: 1,
            seg_progress: 0.,
            seg_length: 10.,
            pos: [12., 0., 20.],
            dir: FORWARD,
            speed_mps: 0.,
            target_speed_mps: 0.,
            lane_offset_m: 0.,
            wheel_spin_rad: 0.,
            wheel_frames: Vec::new(),
        });
    let show = |s: &mut MissionLoadSession, visible| {
        let world = &mut s.loader.as_mut().unwrap().content.actors.world;
        borrow_vehicles!(s)
            .set_traffic_visible(world, &mut s.arena, &mut s.game_inline, visible)
            .unwrap();
    };
    assert_eq!(session.tick_vehicle_lights(16).unwrap(), 1);
    main.assert_projector_only(&session);
    show(&mut session, false);
    main.assert_on(&session, false, false);
    // Even an independent frame refresh cannot lift the traffic owner gate.
    session.arena.set_frame_on(frame, 1).unwrap();
    assert_eq!(session.tick_vehicle_lights(16).unwrap(), 0);
    main.assert_on(&session, false, false);
    assert_eq!(flags(&session, car) & VLIGHT_MAIN, 0);
    // The construction-only fallback must observe the same visibility gate.
    let mut city = std::mem::take(&mut session.gameplay_tick.city_tick);
    city.traffic_cars[0].car_actor = None;
    assert_eq!(city_tick::tick_night_headlights(&mut session, &mut city), 0);
    main.assert_on(&session, false, false);
    city.traffic_cars[0].car_actor = Some(car);
    session.gameplay_tick.city_tick = city;
    show(&mut session, true);
    main.assert_projector_only(&session);
    assert_eq!(session.tick_vehicle_lights(16).unwrap(), 1);
    session.traffic_car_statics.v_elems_external.clear();
    session.gameplay_tick.city_tick.traffic_cars.clear();
    finish(session, car);
}
