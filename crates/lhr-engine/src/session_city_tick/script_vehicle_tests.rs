use super::*;
use crate::human_actor::{ACTOR_ENTITY, HUMAN_PROPERTY_SPEED};
use crate::mission_load_session::game_tick::{
    script_actions::{self, borrow_actions, tests as scene_actors},
    script_vehicle::borrow_vehicles,
};
use crate::original_program::{ScriptEntityAction, ScriptVehicleCommand};

fn crew_fixture(tag: &str) -> TestFixture {
    let fixture = TestFixture::new(tag);
    fixture.write("Models/rider.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
    for name in ["breath01a", "AutoSpolStativ", "AutoRidicStativ", "run1"] {
        fixture.write(&format!("Anims/{name}.5ds"), &synthetic_5ds(b"base"));
    }
    fixture
}

fn city_step(session: &mut MissionLoadSession) -> CityTickReport {
    // Direct script placements save return links on the session's city owner.
    let mut city = std::mem::take(&mut session.gameplay_tick.city_tick);
    let report = tick_city_actors(session, &mut city, 50).unwrap();
    session.gameplay_tick.city_tick = city;
    report
}

pub(super) fn vehicle_command(session: &mut MissionLoadSession, command: ScriptVehicleCommand) {
    borrow_vehicles!(session)
        .execute_with_police(
            &mut session.loader.as_mut().unwrap().content.actors.world,
            &mut session.arena,
            &mut session.game_inline,
            session.indicators.as_mut(),
            &mut session.police_init,
            &mut borrow_actions!(session),
            command,
        )
        .unwrap();
}

fn seat(
    session: &mut MissionLoadSession,
    human: ActorReferenceId,
    car: ActorReferenceId,
    seat: i32,
) {
    vehicle_command(
        session,
        ScriptVehicleCommand::ForceSeat {
            human: Some(human),
            car: Some(car),
            seat,
        },
    );
    assert_eq!(session.script_human_seat(human), Some(seat as usize));
}

fn pose(session: &MissionLoadSession, model: ModelKey) -> Option<AnimationSetKey> {
    session
        .arena
        .original_model_driver_animation_set(model, 0)
        .unwrap()
}

fn check_rider(
    session: &mut MissionLoadSession,
    rider: (ActorReferenceId, ModelKey),
    car: ActorReferenceId,
    index: usize,
    clip: AnimationSetKey,
) {
    let (actor, model) = rider;
    let frame = resolve_live_actor_frame(session, car).unwrap();
    assert_eq!(session.script_human_seat(actor), Some(index));
    let world = &session.loader.as_ref().unwrap().content.actors.world;
    assert_eq!(world.human(actor).unwrap().car(), Some(car));
    assert_eq!(world.car(car).unwrap().seat_owner(index), Some(actor));
    assert!(session.arena.graph.frame_is_on(frame).unwrap());
    assert!(session.arena.graph.frame_is_on(model.root()).unwrap());
    assert_eq!(
        session.arena.links(model.root()).unwrap().parent,
        Some(frame)
    );
    let local = scene_actors::SEATS[index];
    assert_eq!(
        session.arena.frame_local_position(model.root()).unwrap(),
        local
    );
    let expected = session
        .arena
        .world_matrix(frame)
        .unwrap()
        .try_transform_point(local)
        .unwrap();
    let actual = session.arena.frame_world_position(model.root()).unwrap();
    assert!(
        dist_sq_3d(expected, actual) < 1e-6,
        "{expected:?} vs {actual:?}"
    );
    assert_eq!(pose(session, model), Some(clip));
}

fn check_release(
    session: &mut MissionLoadSession,
    scene: SceneKey,
    car: ActorReferenceId,
    actors: &[(ActorReferenceId, ModelKey)],
) {
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    session.release_gameplay_tick_host().unwrap();
    assert_eq!(session.gameplay_tick.city_tick, CityTickState::default());
    let world = &session.loader.as_ref().unwrap().content.actors.world;
    let vehicle = world.car(car).unwrap();
    for index in 0..scene_actors::SEATS.len() {
        assert_eq!(vehicle.seat_owner(index), None);
    }
    for &(actor, model) in actors {
        assert_eq!(world.human(actor).unwrap().car(), None);
        assert!(session.arena.graph.frame_is_on(model.root()).unwrap());
        assert_eq!(
            session.arena.links(model.root()).unwrap().parent,
            Some(primary)
        );
        assert_eq!(pose(session, model), None);
    }
    scene_actors::remove_car(session, car);
}

#[test]
fn mission_humans_board_only_their_script_seats_and_release_active_locomotion() {
    let fixture = crew_fixture("script-taxi");
    let (mut session, scene, _) = open_city_test_session(&fixture);
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    let mut spawn = |kind, name: &[u8], pos| {
        spawn_model_actor(&mut session, scene, kind, name, b"rider.i3d", pos)
    };
    let player = spawn(ACTOR_PLAYER, b"Tommy", [12.0, 0.0, 10.0]);
    let paulie = spawn(ACTOR_ENTITY, b"Paulie", [14.0, 0.0, 12.0]);
    let sam = spawn(ACTOR_ENTITY, b"Sam", [48.0, 0.0, 15.0]);
    let guard = spawn(ACTOR_ENTITY, b"FarGuard", [60.0, 0.0, 60.0]);
    session.game_inline.set_player(Some(player.0));
    let (car, frame) = scene_actors::add_car(&mut session, scene, [10.0, 0.0, 10.0]);
    let bone = session.arena.model(paulie.1).unwrap().frames[0];
    session
        .arena
        .graph
        .change_flags(bone, 0, UNOWNED_ANIM_CALLBACK_FLAGS)
        .unwrap();

    assert_eq!(city_step(&mut session).mission_humans_animated, 4);
    let city = &session.gameplay_tick.city_tick;
    assert!(city.human_idle_anim_attempted);
    let idle = city.human_idle_anim_set.unwrap();
    assert_eq!(city.mission_humans.len(), 4);
    assert_eq!(
        session.arena.state(bone).unwrap().flags & UNOWNED_ANIM_CALLBACK_FLAGS,
        0
    );
    assert_ne!(
        session
            .arena
            .original_model_animation_time(paulie.1, 0)
            .unwrap(),
        session
            .arena
            .original_model_animation_time(sam.1, 0)
            .unwrap()
    );

    // A real player entry alone must neither board nor hide anyone else.
    seat(&mut session, player.0, car, 0);
    assert_eq!(city_step(&mut session).mission_humans_animated, 3);
    assert_eq!(session.gameplay_tick.in_car, Some(car));
    assert!(session.arena.graph.frame_is_on(player.1.root()).unwrap());
    assert_eq!(
        session.arena.links(player.1.root()).unwrap().parent,
        Some(frame)
    );
    assert_eq!(
        session.arena.frame_local_position(player.1.root()).unwrap(),
        scene_actors::SEATS[0]
    );
    assert!(
        !session
            .gameplay_tick
            .city_tick
            .human_passenger_anim_attempted
    );
    assert!(!session.gameplay_tick.city_tick.human_driver_anim_attempted);
    for (actor, model) in [paulie, sam, guard] {
        assert_eq!(session.script_human_seat(actor), None);
        assert_eq!(pose(&session, model), Some(idle));
        assert!(session.arena.graph.frame_is_on(model.root()).unwrap());
        assert_eq!(
            session.arena.links(model.root()).unwrap().parent,
            Some(primary)
        );
    }

    // The first actor discovered sits in the back. A distant actor sits in
    // front. The closest pedestrian has an approach order but no seat.
    let runner = spawn_model_actor(
        &mut session,
        scene,
        ACTOR_ENTITY,
        b"runner",
        b"rider.i3d",
        [10.5, 0.0, 10.0],
    );
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    world.state_mut_inner(runner.0).unwrap().set_alive(true);
    world.human_mut(runner.0).unwrap().set_alive(true);
    script_actions::install(
        world,
        &mut session.arena,
        &mut borrow_actions!(session),
        &mut session.collision,
        runner.0,
        0,
        ScriptEntityAction::ApproachCar {
            car,
            seat: 1,
            run: true,
        },
    )
    .unwrap();
    let (human, entity) = world.human_and_entity_mut(runner.0).unwrap();
    human.set_dir([0.0, 0.0, 1.0]);
    human
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_SPEED, 1.0f32.to_bits());
    assert!(human.apply_go_front(true, false));
    entity.game_init_state_mut().script_walking = 1;

    seat(&mut session, paulie.0, car, 2);
    seat(&mut session, sam.0, car, 1);
    assert_eq!(city_step(&mut session).mission_humans_animated, 4);
    let city = &session.gameplay_tick.city_tick;
    let passenger = city.human_passenger_anim_set.unwrap();
    let run = city.script_locomotion.get(5).flatten().unwrap();
    assert_ne!(passenger, idle);
    assert_ne!(run, passenger);
    check_rider(&mut session, paulie, car, 2, passenger);
    check_rider(&mut session, sam, car, 1, passenger);
    for ((actor, model), clip) in [(runner, run), (guard, idle)] {
        assert_eq!(session.script_human_seat(actor), None);
        assert_eq!(pose(&session, model), Some(clip));
        assert_eq!(
            session.arena.links(model.root()).unwrap().parent,
            Some(primary)
        );
        assert!(session.arena.graph.frame_is_on(model.root()).unwrap());
    }

    // A one-sided human latch must not keep the old passenger pose alive.
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .car_mut(car)
        .unwrap()
        .release_seat(paulie.0);
    assert_eq!(city_step(&mut session).mission_humans_animated, 4);
    assert_eq!(session.script_human_seat(paulie.0), None);
    assert_eq!(pose(&session, paulie.1), Some(idle));
    check_rider(&mut session, sam, car, 1, passenger);
    seat(&mut session, paulie.0, car, 2);
    assert_eq!(city_step(&mut session).mission_humans_animated, 4);
    check_rider(&mut session, paulie, car, 2, passenger);
    assert_eq!(pose(&session, runner.1), Some(run));

    check_release(
        &mut session,
        scene,
        car,
        &[player, paulie, sam, guard, runner],
    );
    // Only the mission cache may still hold these clips before disposal.
    for key in [idle, passenger, run] {
        assert_eq!(session.arena.animation_sets().ref_count(key), Ok(1));
    }
    assert_eq!(
        session.arena.state(bone).unwrap().flags & UNOWNED_ANIM_CALLBACK_FLAGS,
        UNOWNED_ANIM_CALLBACK_FLAGS
    );
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn script_hunt_moves_its_own_visible_crew_while_both_pool_cars_follow_the_road() {
    use crate::mission_load_session::mission_script_tick::{
        MissionScriptTickReport, MissionScriptTickState,
    };
    use crate::original_program::{ScriptControl, ScriptDriveOrder, ScriptDriveStatus};

    let fixture = crew_fixture("script-hunt");
    let nodes = [
        build_road_node([0.0, 0.0, 0.0], 12.0, &[(0x8000, 1)]),
        build_road_node([0.0, 0.0, 100.0], 12.0, &[(0x8000, 0)]),
    ];
    let links = [build_road_link([0.0, 0.0, 50.0], 12.0, 0, 1)];
    fixture.write("missions/mise01/road.bin", &build_road_bin(&nodes, &links));
    let (mut session, scene, _) = open_city_test_session(&fixture);
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();
    let player = scene_actors::add_player(&mut session, scene, [44.5, 0.0, 40.0]);
    let (first, first_frame, _) = attach_pooled_traffic_car(&mut session, scene, true);
    let (second, second_frame, _) = attach_pooled_traffic_car(&mut session, scene, false);
    let pool = [(first, first_frame), (second, second_frame)];
    let start = [18.5, 3.25, 14.0];
    let heading = direction_from_yaw(PI * 0.25);
    let (car, frame) = scene_actors::add_car(&mut session, scene, start);
    session
        .arena
        .set_frame_direction(frame, heading, 0.0)
        .unwrap();
    session.arena.update_frame(frame).unwrap();
    let vehicle = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .car_mut(car)
        .unwrap();
    vehicle.set_test_analog_brake();
    vehicle
        .set_drive_pose(&session.arena.world_matrix(frame).unwrap(), heading, 0.0)
        .unwrap();
    let driver = spawn_model_actor(
        &mut session,
        scene,
        ACTOR_ENTITY,
        b"driver",
        b"rider.i3d",
        [0.0; 3],
    );
    let passenger = spawn_model_actor(
        &mut session,
        scene,
        ACTOR_ENTITY,
        b"passenger",
        b"rider.i3d",
        [1.0; 3],
    );
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    world.state_mut_inner(driver.0).unwrap().set_alive(true);
    world.human_mut(driver.0).unwrap().set_alive(true);
    seat(&mut session, driver.0, car, 0);
    seat(&mut session, passenger.0, car, 1);
    vehicle_command(
        &mut session,
        ScriptVehicleCommand::Invisible { car, hidden: true },
    );
    assert_eq!(city_step(&mut session).traffic_cars_active, 2);
    assert!(!session.arena.graph.frame_is_on(frame).unwrap());
    vehicle_command(
        &mut session,
        ScriptVehicleCommand::Invisible { car, hidden: false },
    );
    assert_eq!(city_step(&mut session).mission_humans_animated, 2);
    let city = &session.gameplay_tick.city_tick;
    let driver_set = city.human_driver_anim_set.unwrap();
    let passenger_set = city.human_passenger_anim_set.unwrap();
    assert_ne!(driver_set, passenger_set);
    assert_ne!(Some(driver_set), city.human_idle_anim_set);
    assert_ne!(Some(passenger_set), city.human_idle_anim_set);
    let mut progress = [
        city.traffic_cars[0].seg_progress,
        city.traffic_cars[1].seg_progress,
    ];
    assert_eq!(session.arena.frame_world_position(frame).unwrap(), start);
    check_rider(&mut session, driver, car, 0, driver_set);
    check_rider(&mut session, passenger, car, 1, passenger_set);

    let session = &mut session;
    let status = borrow_actions!(session)
        .drive(
            &mut session.loader.as_mut().unwrap().content.actors.world,
            &mut session.arena,
            &mut borrow_vehicles!(session),
            session.indicators.as_mut(),
            driver.0,
            car,
            ScriptDriveOrder::Hunt {
                target: player,
                flags: 0,
            },
        )
        .unwrap();
    assert_eq!(status, ScriptDriveStatus::Running);
    assert!(session.sledovacka.has_car(car));
    assert_eq!(
        session.sledovacka.elements()[0].script_owner,
        Some(driver.0)
    );
    // A hidden traffic frame is not a spare model for a mission car.
    session.arena.set_frame_on(first_frame, 0).unwrap();
    let mut scripts = MissionScriptTickState::default();
    let mut report = MissionScriptTickReport::default();
    for step in 1..=15 {
        let city_report = city_step(session);
        assert_eq!(city_report.traffic_cars_active, 2);
        assert_eq!(city_report.traffic_cars_moved, 2);
        assert_eq!(city_report.mission_humans_animated, 2);
        assert!(!session.arena.graph.frame_is_on(first_frame).unwrap());
        assert!(session.arena.graph.frame_is_on(second_frame).unwrap());
        for (index, (actor, root)) in pool.into_iter().enumerate() {
            let traffic = &session.gameplay_tick.city_tick.traffic_cars[index];
            assert_eq!((traffic.car_actor, traffic.frame), (Some(actor), root));
            assert!(traffic.seg_progress > progress[index]);
            progress[index] = traffic.seg_progress;
            assert_eq!(traffic.pos[0].abs(), TRAFFIC_LANE_OFFSET_M);
            assert_eq!(traffic.pos[1], 0.0);
            assert_eq!(
                session.arena.frame_world_position(root).unwrap(),
                traffic.pos
            );
        }
        Pc24PrecisionState::run_owner(
            session,
            |s| &mut s.precision,
            |s| s.tick_script_actions(&mut scripts, &mut report, 50),
        );
        assert!(scripts.frontiers.is_empty(), "{:?}", scripts.frontiers);
        assert_eq!(report.newly_isolated_actors, 0);
        // The script driver waits for the sight check, then accelerates
        // along the diagonal. Every pose must agree with the live car.
        let pos = session.arena.frame_world_position(frame).unwrap();
        let dir = session.arena.frame_world_direction(frame).unwrap();
        assert!(dist_sq_3d(dir, heading) < 1e-6);
        if step <= 5 {
            assert_eq!(pos, start);
        } else {
            let n = (step - 5) as f32;
            let distance = 0.01 * n * (n + 1.0) * 0.5;
            let expected = std::array::from_fn(|i| start[i] + distance * heading[i]);
            assert!(
                dist_sq_3d(pos, expected) < 1e-6,
                "step {step}: {pos:?} vs {expected:?}"
            );
            let world = &session.loader.as_ref().unwrap().content.actors.world;
            let base = world.state(car).unwrap();
            assert!(dist_sq_3d(base.pos(), pos) < 1e-6);
            assert!(dist_sq_3d(base.dir(), dir) < 1e-6);
            assert!((world.car(car).unwrap().script_speed_mps() - n * 0.2).abs() < 1e-3);
        }
        check_rider(session, driver, car, 0, driver_set);
        check_rider(session, passenger, car, 1, passenger_set);
    }
    // Removing the drive order leaves the real occupants in their car.
    // No pool model needs to reappear or rejoin a road after the chase.
    borrow_actions!(session)
        .control(
            &mut session.loader.as_mut().unwrap().content.actors.world,
            &mut session.arena,
            &mut borrow_vehicles!(session),
            session.game_inline.act_state_changed_mut(),
            ScriptControl::RemoveDriver { car },
        )
        .unwrap();
    assert!(!session.sledovacka.has_car(car));
    let stopped = session.arena.frame_world_position(frame).unwrap();
    let world = &session.loader.as_ref().unwrap().content.actors.world;
    let vehicle = world.car(car).unwrap();
    assert_eq!(vehicle.script_speed_mps(), 0.0);
    assert!(!vehicle.drive_power_applied().unwrap());
    for _ in 0..5 {
        assert_eq!(city_step(session).traffic_cars_moved, 2);
    }
    assert_eq!(session.arena.frame_world_position(frame).unwrap(), stopped);
    check_rider(session, driver, car, 0, driver_set);
    check_rider(session, passenger, car, 1, passenger_set);
    assert!(!session.arena.graph.frame_is_on(first_frame).unwrap());
    for (index, (actor, root)) in pool.into_iter().enumerate() {
        let traffic = &session.gameplay_tick.city_tick.traffic_cars[index];
        assert_eq!((traffic.car_actor, traffic.frame), (Some(actor), root));
        assert!(traffic.seg_progress > progress[index]);
    }
    assert!(session
        .gameplay_tick
        .city_tick
        .commandeered_traffic_cars
        .is_empty());
    scene_actors::leave_car(session, driver.0, car);
    assert_eq!(session.script_human_seat(passenger.0), Some(1));
    check_release(session, scene, car, &[driver, passenger]);
    assert!(!session.sledovacka.has_car(car));
    for (_, root) in pool {
        assert!(!session.arena.graph.frame_is_on(root).unwrap());
        assert_eq!(session.arena.links(root).unwrap().parent, None);
    }
    for key in [driver_set, passenger_set] {
        assert_eq!(session.arena.animation_sets().ref_count(key), Ok(1));
    }
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}
