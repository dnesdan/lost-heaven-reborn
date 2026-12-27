//! Two different actor worlds. The receiving car owns a fresh zone vector,
//! seat list, model and garage binding, including when labels are identical.
use super::*;
use crate::car_database::{CarIndexRecord, IndexTable};
use crate::combat_gameplay::VEHICLE_ESCAPE_MS;
use crate::game_collision::DynamicCollisionGrid;
use crate::game_definition_tables::GameDefinitionTables;
use crate::game_loadsave_lifecycle::ProfileFileIntake;
use crate::human_actor::{ACTOR_CAR, HUMAN_PROPERTY_ENERGY};
use crate::mission_load_session::game_tick::script_vehicle::tests::hits::hit_model;
use crate::mission_load_session::game_tick::tests::{
    find_test_child, open_gameplay_test_session, read_level_vertex_positions, spawn_dummy_actor,
    spawn_model_actor, TestFixture,
};
use crate::mission_load_session::{garage::borrow_garage, MissionOwnedCounts};
use crate::original_program::ScriptGarageCommand;
use crate::vehicle_small_accessors::DEFZONE_BODY;

#[path = "transition_car_original.rs"]
mod original;

const FORWARD: [f32; 3] = [0., 0., 1.];
const OUTSIDE: [f32; 3] = [12., 0., -5.];
const SALOON: &str = "Models/saloon02.4ds";

fn dispatch(session: &mut MissionLoadSession, command: ScriptVehicleCommand) {
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    borrow_vehicles!(session)
        .execute_with_police(
            world,
            &mut session.arena,
            &mut session.game_inline,
            session.indicators.as_mut(),
            &mut session.police_init,
            &mut borrow_actions!(session),
            command,
        )
        .unwrap();
}

fn energies(session: &mut MissionLoadSession, id: ActorReferenceId) -> [f32; 4] {
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    let dead = world.actor_dead(id).unwrap();
    let (car, services) = world.car_and_services_mut(id).unwrap();
    let selector = car.show_energy_selector().unwrap();
    let readings = std::array::from_fn(|i| {
        car.set_show_energy(i as i32).unwrap();
        car.show_car_energy(services, dead).unwrap()
    });
    car.set_show_energy(selector).unwrap();
    readings
}

fn request(
    session: &mut MissionLoadSession,
    owner: ActorReferenceId,
    speed: f32,
    target: &str,
    gate: &str,
) {
    let world = &session.loader.as_ref().unwrap().content.actors.world;
    session
        .gameplay_tick
        .request_mission_change(
            world,
            &mut session.arena,
            &mut session.game_inline,
            &mut session.mission_counters,
            Some(owner),
            Request::new(target.as_bytes(), gate.as_bytes(), speed).unwrap(),
        )
        .unwrap();
}

struct TestScene {
    _files: TestFixture,
    session: MissionLoadSession,
    player: BoundActor,
    vehicle: BoundActor,
    panel: FrameKey,
}

impl TestScene {
    fn new(arriving: bool) -> Self {
        let files = TestFixture::new("car-change");
        files.write(SALOON, &hit_model());
        files.write("Models/player.4ds", &hit_model());
        let (mut session, scene, _) = open_gameplay_test_session(&files);
        session
            .adopt_load_save_profile(ProfileFileIntake::NoProfileFile)
            .unwrap();
        session.definition_tables = GameDefinitionTables::for_player_inventory_test();
        session
            .collision
            .install_dynamic_grid_for_test(DynamicCollisionGrid {
                min_x: -100.,
                min_z: -100.,
                cell_size_x: 10.,
                cell_size_z: 10.,
                width: 20,
                height: 20,
            });
        if arriving {
            // Handle zero belongs to another local actor. A carried handle or
            // an accidental garage no-op would keep precisely the wrong car.
            let (other, _) =
                spawn_dummy_actor(&mut session, scene, ACTOR_CAR, [40., 0., 40.], FORWARD);
            session.remember_entered_car(other).unwrap();
            assert_eq!(session.load_save_progress.last_stolen, Some(0));
        }
        let (id, frame, _) = spawn_model_actor(
            &mut session,
            scene,
            ACTOR_PLAYER,
            "Models/player.4ds",
            [0.; 3],
            FORWARD,
        );
        session
            .arena
            .set_frame_name(frame, Some(b"player"))
            .unwrap();
        let player = BoundActor { id, frame };
        session.game_inline.set_player(Some(id));
        let world = &mut session.loader.as_mut().unwrap().content.actors.world;
        let rider = world.human_mut(id).unwrap();
        rider.set_alive(true);
        for bank in [&mut rider.properties, &mut rider.current_properties] {
            bank.set_component_bits(HUMAN_PROPERTY_ENERGY, 100_f32.to_bits());
        }
        world.state_mut_inner(id).unwrap().set_alive(true);
        let (id, frame, _) =
            spawn_model_actor(&mut session, scene, ACTOR_CAR, SALOON, OUTSIDE, FORWARD);
        session.arena.set_frame_name(frame, Some(b"sedan")).unwrap();
        let vehicle = BoundActor { id, frame };
        let panel = find_test_child(&session.arena, frame, b"SIDE");
        let body = find_test_child(&session.arena, frame, b"BODY");
        let world = &mut session.loader.as_mut().unwrap().content.actors.world;
        let (car, services) = world.car_and_services_mut(id).unwrap();
        car.set_test_car_model(b"saloon");
        car.set_test_roadworthy_powertrain();
        car.set_test_seats(services, &[[-0.4, 0.6, 0.1], [0.4, 0.6, 0.1]]);
        car.set_test_hit_zones(
            services,
            &mut session.arena,
            &[(body, DEFZONE_BODY), (panel, DEFZONE_BODY)],
        );
        session.car_game_init_in_session(scene, id).unwrap();
        session.ensure_initialized_from_scene().unwrap();
        Self {
            _files: files,
            session,
            player,
            vehicle,
            panel,
        }
    }

    fn request_departure(&mut self, seat: i32, speed: f32) {
        let session = &mut self.session;
        let id = self.vehicle.id;
        dispatch(
            session,
            ScriptVehicleCommand::ForceSeat {
                human: Some(self.player.id),
                car: Some(id),
                seat,
            },
        );
        assert_eq!(session.load_save_progress.last_stolen, None);
        request(session, id, speed, "destination", "gate");
    }

    fn depart(&mut self, speed: f32) -> MissionTransition {
        self.request_departure(0, speed);
        let session = &mut self.session;
        let id = self.vehicle.id;
        // All of this happens *after* CHANGE_MISSION requested the transfer.
        // The signed speed and energy must come from the captured actor.
        let world = &mut session.loader.as_mut().unwrap().content.actors.world;
        let (car, services) = world.car_and_services_mut(id).unwrap();
        car.set_script_speed_mps(-4.75);
        car.set_gear(-1).unwrap();
        car.start_drive_engine().unwrap();
        car.set_break_motor(true);
        car.set_must_steal(true).unwrap();
        car.set_destroy_motor(true).unwrap();
        assert!(car.destroy_motor_brakes(5.).unwrap());
        services.with_precision(|services| {
            car.hit_by_blast(services, FORWARD, 2.0).unwrap();
            assert!(car
                .hit_by_shot(services, &mut session.arena, self.panel, 8.0)
                .unwrap());
        });
        dispatch(
            session,
            ScriptVehicleCommand::SwitchShowEnergy {
                car: id,
                selector: 1,
            },
        );
        dispatch(
            session,
            ScriptVehicleCommand::ShowDamage {
                car: id,
                show: true,
            },
        );
        let point = [1.75, 0.9, -1.];
        let hit = session
            .arena
            .world_matrix(self.vehicle.frame)
            .unwrap()
            .transform_point(point);
        session.deform_car_body_meshes(
            self.vehicle.frame,
            point,
            FORWARD,
            hit,
            FORWARD,
            true,
            0.5,
            None,
        );
        session.gameplay_tick.combat.car_health = 38.75;
        session.gameplay_tick.combat.car_fuel = 0.3125;
        session
            .gameplay_tick
            .set_wheel_punctured(self.vehicle.frame, 2);
        assert_eq!(energies(session, id), [0.96875, 0.875, 0.955, 0.75]);
        session.capture_mission_change().unwrap().unwrap()
    }

    fn stage(&mut self, change: MissionTransition) {
        self.session
            .stage_mission_change("destination", change)
            .unwrap();
        let arrival = self.session.incoming_change.as_mut().unwrap();
        arrival.player = Some(self.player);
        arrival.vehicle = Some(self.vehicle);
    }

    fn close(mut self) {
        let session = &mut self.session;
        session.release_gameplay_tick_host().unwrap();
        session.car_game_done_in_session(self.vehicle.id).unwrap();
        let world = &mut session.loader.as_mut().unwrap().content.actors.world;
        let (car, services) = world.car_and_services_mut(self.vehicle.id).unwrap();
        car.set_test_hit_zones(services, &mut session.arena, &[]);
        car.set_test_seats(services, &[]);
        session.definition_tables.unload().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}

#[test]
fn change_preserves_latest_live_energy_or_repairs_without_refuelling_or_resetting_the_display() {
    for (request, speed) in [(-1., -4.75), (0., 0.), (f32::from_bits(1), 0.), (72., 20.)] {
        let mut old = TestScene::new(false);
        let pristine = read_level_vertex_positions(&mut old.session, old.panel);
        let change = old.depart(request);
        let dented = read_level_vertex_positions(&mut old.session, old.panel);
        assert_ne!(dented, pristine);
        let source = old.vehicle.id;
        old.close();
        let mut incoming = TestScene::new(true);
        incoming.stage(change);
        let id = incoming.vehicle.id;
        assert_ne!(id, source);
        let session = &mut incoming.session;
        session.finish_incoming_transition().unwrap();
        let world = &session.loader.as_ref().unwrap().content.actors.world;
        let car = world.car(id).unwrap();
        assert_eq!(car.seat_owner(0), Some(incoming.player.id));
        assert_eq!(world.human(incoming.player.id).unwrap().car(), Some(id));
        assert_eq!(car.show_energy_selector(), Ok(1));
        assert_eq!(car.is_show_damage(), Ok(true));
        assert_eq!(car.break_motor(), request < 0.);
        assert_eq!(car.must_steal(), Some(true));
        assert!(car.destroy_motor());
        assert_eq!(car.script_speed_mps(), speed);
        assert_eq!(car.gear(), Some(if request < 0. { -1 } else { 1 }));
        assert_eq!(car.drive_engine_on(), Ok(speed != 0.));
        assert_eq!(car.placement_at_rest(), request < 0. || speed == 0.);
        assert_eq!(car.placement_velocity(), [0., 0., speed]);
        assert_eq!(car.session_handles().calm_report.is_some(), request == 0.);
        let gt = &session.gameplay_tick;
        assert_eq!(gt.in_car, Some(id));
        assert_eq!(
            (
                gt.car_speed_mps,
                gt.prev_car_speed_mps,
                gt.vehicle_drive.speed_mps
            ),
            (speed, speed, speed)
        );
        assert_eq!(session.game_inline.player_speed(), speed.abs());
        assert_eq!(
            gt.combat.car_health,
            if request < 0. { 38.75 } else { 100. }
        );
        assert_eq!(
            gt.vehicle_health(incoming.vehicle.frame),
            gt.combat.car_health
        );
        assert_eq!(gt.combat.car_fuel, 0.3125);
        assert_eq!(
            gt.punctured_wheels_for_car(incoming.vehicle.frame),
            [false, false, request < 0., false]
        );
        assert_eq!(session.load_save_progress.last_stolen, Some(1));
        assert_eq!(
            read_level_vertex_positions(session, incoming.panel),
            if request < 0. { dented } else { pristine }
        );
        assert_eq!(
            energies(session, id),
            if request < 0. {
                [0.96875, 0.875, 0.955, 0.75]
            } else {
                [1.; 4]
            }
        );
        // A new hit must use the destination mesh and allocation even after
        // the source has released every actor, zone and frame.
        session.finish_vehicle_hit_step().unwrap();
        let world = &mut session.loader.as_mut().unwrap().content.actors.world;
        let (car, services) = world.car_and_services_mut(id).unwrap();
        assert_eq!(car.destroy_motor_brakes(2.).unwrap(), request < 0.);
        assert!(!car.carried_energy(services).unwrap().has_pending_hit());
        services.with_precision(|services| {
            assert!(car
                .hit_by_shot(services, &mut session.arena, incoming.panel, 8.0)
                .unwrap());
        });
        assert_eq!(
            energies(session, id)[3],
            if request < 0. { 0.5 } else { 0.75 }
        );
        incoming.close();
    }
}

#[test]
fn completed_mission_retires_the_outgoing_car_even_if_another_change_runs() {
    let mut scene = TestScene::new(false);
    scene.request_departure(0, 0.);
    let session = &mut scene.session;
    let car = scene.vehicle.id;
    assert_eq!(session.outgoing_garage_actor(), Some(car));
    session
        .gameplay_tick
        .finish_script_mission(&mut session.game_inline, true);
    assert!(session.gameplay_tick.pending_transition.is_none());
    assert!(session.outgoing_garage_actor().is_none());
    assert_eq!(session.gameplay_tick.in_car, Some(car));
    request(session, car, -1., "other", "gate");
    assert!(session.campaign_finished());
    assert!(session.gameplay_tick.pending_transition.is_none());
    assert!(session.outgoing_garage_actor().is_none());
    assert!(session.capture_mission_change().unwrap().is_none());
    scene.close();
}

#[test]
fn changing_cars_after_the_request_keeps_the_first_cars_own_passenger_seat() {
    let mut old = TestScene::new(false);
    old.request_departure(1, 36.);
    let first = old.vehicle.id;
    let player = old.player.id;
    let session = &mut old.session;
    let scene = session.scene().unwrap().unwrap();
    let (other, _) = spawn_dummy_actor(session, scene, ACTOR_CAR, [24., 0., 0.], FORWARD);
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    let (car, services) = world.car_and_services_mut(other).unwrap();
    car.set_test_seats(services, &[[0.; 3], [1.; 3], [2.; 3]]);
    session.car_game_init_in_session(scene, other).unwrap();
    dispatch(
        session,
        ScriptVehicleCommand::ForceSeat {
            human: Some(player),
            car: Some(other),
            seat: 2,
        },
    );
    let world = &session.loader.as_ref().unwrap().content.actors.world;
    assert_eq!(world.car(first).unwrap().num_seats(), 2);
    assert_eq!(world.car(first).unwrap().seat_owner(1), None);
    assert_eq!(world.car(other).unwrap().seat_owner(2), Some(player));
    assert_eq!(world.human(player).unwrap().seat(), 2);
    assert_eq!(session.gameplay_tick.in_car, Some(other));
    assert_eq!(session.outgoing_garage_actor(), Some(first));
    let change = session.capture_mission_change().unwrap().unwrap();
    let carried = change.carried.as_ref().unwrap().vehicle.as_ref().unwrap();
    assert_eq!(carried.model.label, "sedan");
    assert_eq!(carried.seat, 1);

    // Release the extra live car before the fixture closes its own actors.
    dispatch(
        session,
        ScriptVehicleCommand::ForceSeat {
            human: Some(player),
            car: Some(first),
            seat: 0,
        },
    );
    session.car_game_done_in_session(other).unwrap();
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    let (car, services) = world.car_and_services_mut(other).unwrap();
    car.set_test_seats(services, &[]);
    old.close();

    let mut next = TestScene::new(true);
    next.stage(change);
    next.session.finish_incoming_transition().unwrap();
    let world = &next.session.loader.as_ref().unwrap().content.actors.world;
    let car = world.car(next.vehicle.id).unwrap();
    let rider = world.human(next.player.id).unwrap();
    assert_eq!(rider.car(), Some(next.vehicle.id));
    assert_eq!(rider.seat(), 1);
    assert_eq!(car.seat_owner(0), None);
    assert_eq!(car.seat_owner(1), Some(next.player.id));
    assert!(next.session.player_is_passenger());
    next.close();
}

#[test]
fn departure_reads_a_later_seat_in_the_same_car_and_rejects_a_broken_claim_before_close() {
    let mut old = TestScene::new(false);
    old.request_departure(0, 36.);
    let car = old.vehicle.id;
    let player = old.player.id;
    let session = &mut old.session;
    dispatch(
        session,
        ScriptVehicleCommand::ForceSeat {
            human: Some(player),
            car: Some(car),
            seat: 1,
        },
    );
    let change = session.capture_mission_change().unwrap().unwrap();
    assert_eq!(change.carried.unwrap().vehicle.unwrap().seat, 1);
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    world.car_mut(car).unwrap().release_seat(player);
    let error = session.capture_mission_change().unwrap_err();
    assert!(error.contains("departing seat claim 1"), "{error}");
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    world.car_mut(car).unwrap().claim_seat(1, player).unwrap();
    assert!(session.capture_mission_change().unwrap().is_some());
    old.close();
}

#[test]
fn released_seat_must_still_exist_before_the_source_closes() {
    let mut old = TestScene::new(false);
    old.request_departure(1, 36.);
    let car = old.vehicle.id;
    let player = old.player.id;
    let session = &mut old.session;
    session.leave_gameplay_seat(Some(player)).unwrap();
    let change = session.capture_mission_change().unwrap().unwrap();
    assert_eq!(change.carried.unwrap().vehicle.unwrap().seat, 1);
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    assert_eq!(world.human(player).unwrap().car(), None);
    let (state, services) = world.car_and_services_mut(car).unwrap();
    assert_eq!(state.seat_owner(1), None);
    state.set_test_seats(services, &[]);
    let error = session.capture_mission_change().unwrap_err();
    assert!(error.contains("invalid departing seat 1"), "{error}");
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    let (state, services) = world.car_and_services_mut(car).unwrap();
    state.set_test_seats(services, &[[-0.4, 0.6, 0.1], [0.4, 0.6, 0.1]]);
    assert!(session.capture_mission_change().unwrap().is_some());

    // A new request on foot must ignore a lingering host camera binding.
    session.gameplay_tick.in_car = Some(car);
    request(session, car, 0., "destination", "gate");
    let on_foot = session.capture_mission_change().unwrap().unwrap();
    assert!(on_foot.carried.unwrap().vehicle.is_none());
    assert!(session.outgoing_garage_actor().is_none());
    old.close();
}

#[test]
fn departure_uses_the_cars_parked_gauges_if_the_driver_has_left_before_capture() {
    let mut scene = TestScene::new(false);
    scene.depart(-1.);
    let session = &mut scene.session;
    session.gameplay_tick.in_car = None;
    session.sync_driven_vehicle();
    session.gameplay_tick.combat.car_health = 9.;
    session.gameplay_tick.combat.car_fuel = 1.;
    let change = session.capture_mission_change().unwrap().unwrap();
    scene.close();

    let mut incoming = TestScene::new(true);
    incoming.stage(change);
    incoming.session.finish_incoming_transition().unwrap();
    let combat = &incoming.session.gameplay_tick.combat;
    assert_eq!((combat.car_health, combat.car_fuel), (38.75, 0.3125));
    incoming.close();
}

#[test]
fn arrival_preserves_an_active_fuse_and_missing_parts_only_without_repair() {
    let mut old = TestScene::new(false);
    // Both fixtures have a BODY. Resolve the car's mesh before ForceSeat
    // links the player and its identically named mesh beneath the car.
    let root = old.vehicle.frame;
    let bumper = find_test_child(&old.session.arena, root, b"BODY");
    assert_eq!(old.session.arena.links(bumper).unwrap().parent, Some(root));
    old.depart(-1.);
    let id = old.vehicle.id;
    let session = &mut old.session;
    session
        .arena
        .set_frame_name(bumper, Some(b"old.BUMPER"))
        .unwrap();
    session
        .arena
        .set_frame_name(old.panel, Some(b"old.GLASS"))
        .unwrap();
    assert!(session.shatter_glass_frame(old.panel, FORWARD));
    let impact = session.arena.frame_world_position(bumper).unwrap();
    session.detach_crash_parts(root, impact, 12.);
    assert_eq!(session.gameplay_tick.detached_vehicle_part_count(), 1);
    assert_ne!(session.arena.links(bumper).unwrap().parent, Some(root));
    session.gameplay_tick.combat.car_health = 0.;
    let mut events = Vec::new();
    session
        .tick_vehicle_damage(16, OUTSIDE, &mut events)
        .unwrap();
    session
        .tick_vehicle_damage(391, OUTSIDE, &mut events)
        .unwrap();
    let fuse = VEHICLE_ESCAPE_MS - 391;
    assert_eq!(session.gameplay_tick.vehicle_fire_warning_ms(), Some(fuse));
    let inherit = session.capture_mission_change().unwrap().unwrap();
    request(session, id, 36., "destination", "gate");
    let repair = session.capture_mission_change().unwrap().unwrap();
    old.close();

    for (change, repaired) in [(inherit, false), (repair, true)] {
        let mut dest = TestScene::new(true);
        dest.stage(change);
        let session = &mut dest.session;
        let bumper = find_test_child(&session.arena, dest.vehicle.frame, b"BODY");
        session
            .arena
            .set_frame_name(bumper, Some(b"new.BUMPER"))
            .unwrap();
        session
            .arena
            .set_frame_name(dest.panel, Some(b"new.GLASS"))
            .unwrap();
        session.finish_incoming_transition().unwrap();
        for mesh in [bumper, dest.panel] {
            assert_eq!(session.arena.graph.frame_is_on(mesh).unwrap(), repaired);
        }
        assert_eq!(
            session.gameplay_tick.vehicle_fire_warning_ms(),
            (!repaired).then_some(fuse)
        );
        assert_eq!(
            session.gameplay_tick.car_speed_mps,
            if repaired { 10. } else { 0. }
        );
        assert_eq!(
            session.gameplay_tick.combat.car_health,
            if repaired { 100. } else { 0. }
        );
        assert!(!session.take_glass_shatter_audio_trigger());
        assert!(session.gameplay_tick.glass_shards().is_empty());
        assert!(session.take_vehicle_explosion_audio_trigger().is_none());
        session
            .tick_vehicle_damage(16, OUTSIDE, &mut events)
            .unwrap();
        assert_eq!(
            session.gameplay_tick.vehicle_fire_warning_ms(),
            (!repaired).then_some(fuse - 16)
        );
        assert!(events.is_empty());
        dest.close();
    }
}

#[test]
fn only_the_inheriting_request_needs_the_departing_zone_vector() {
    let mut scene = TestScene::new(false);
    scene.depart(-1.);
    let id = scene.vehicle.id;
    let session = &mut scene.session;
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .car_mut(id)
        .unwrap()
        .corrupt_test_zone_range(true);
    assert!(session
        .capture_mission_change()
        .unwrap_err()
        .contains("deform zone range"));
    request(session, id, 0., "destination", "gate");
    let change = session.capture_mission_change().unwrap().unwrap();
    assert!(change
        .carried
        .unwrap()
        .vehicle
        .unwrap()
        .unrepaired
        .is_none());
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .car_mut(id)
        .unwrap()
        .corrupt_test_zone_range(false);
    scene.close();
}

#[test]
fn arrival_registers_the_local_car_for_addlaststolen_without_another_entry_or_a_garage_marker() {
    let mut old = TestScene::new(false);
    let change = old.depart(-1.);
    old.close();
    let mut incoming = TestScene::new(true);
    incoming.stage(change);
    let session = &mut incoming.session;
    let mut model = CarIndexRecord {
        race_cars: 0x40,
        ..Default::default()
    };
    model.id[..6].copy_from_slice(b"SALOON");
    let mut rows = CarIndexRecord::default().to_bytes().to_vec();
    rows.extend(model.to_bytes());
    session
        .car_database
        .read_index_tables(|path| Ok((path == IndexTable::Cars.path()).then(|| rows.clone())))
        .unwrap();
    session.finish_incoming_transition().unwrap();
    assert_eq!(session.load_save_progress.last_stolen, Some(1));
    assert_eq!(session.garage_roster().cars[0], 0);
    let before = session.garage_roster().race_cars;
    assert_eq!(before & 0x40, 0);
    let world = &session.loader.as_ref().unwrap().content.actors.world;
    assert_eq!(world.state(incoming.vehicle.id).unwrap().pos(), OUTSIDE);
    borrow_garage!(session)
        .execute(
            world,
            &mut session.arena,
            session.scene.unwrap(),
            ScriptGarageCommand::AddLastStolen,
        )
        .unwrap();
    session.game_inline.set_mission_passed(true);
    session.game_inline.set_mission_end(1);
    session.update_mission_garage().unwrap();
    let roster = session.garage_roster();
    assert_eq!(&roster.cars[..2], &[0x0200_0001, 0]);
    assert_eq!(roster.race_cars, before | 0x40);
    assert_eq!(session.load_save_progress.last_stolen, None);
    incoming.close();
}

#[test]
fn rejected_arrival_preserves_the_previous_local_garage_handle() {
    let mut old = TestScene::new(false);
    let change = old.depart(-1.);
    old.close();
    for failure in ["seat", "level", "frame", "zones"] {
        let mut incoming = TestScene::new(true);
        let mut candidate = change.clone();
        let car = candidate
            .carried
            .as_mut()
            .unwrap()
            .vehicle
            .as_mut()
            .unwrap();
        if failure == "seat" {
            car.seat = 2;
        } else if failure == "level" {
            car.level = Some(999);
        }
        incoming.stage(candidate);
        let session = &mut incoming.session;
        if failure == "frame" {
            session
                .incoming_change
                .as_mut()
                .unwrap()
                .vehicle
                .as_mut()
                .unwrap()
                .frame = incoming.player.frame;
        }
        if failure == "zones" {
            session
                .loader
                .as_mut()
                .unwrap()
                .content
                .actors
                .world
                .car_mut(incoming.vehicle.id)
                .unwrap()
                .corrupt_test_zone_range(true);
        }
        let error = session.finish_incoming_transition().unwrap_err();
        let expected = match failure {
            "seat" => "incoming seat",
            "level" => "driving level",
            "frame" => "bound frame",
            _ => "deform zone range",
        };
        assert!(error.contains(expected), "{failure}: {error}");
        assert_eq!(session.load_save_progress.last_stolen, Some(0));
        assert!(session.incoming_change.is_none());
        if failure == "zones" {
            session
                .loader
                .as_mut()
                .unwrap()
                .content
                .actors
                .world
                .car_mut(incoming.vehicle.id)
                .unwrap()
                .corrupt_test_zone_range(false);
        }
        incoming.close();
    }
}
