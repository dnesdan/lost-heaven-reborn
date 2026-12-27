fn running_seated_hunt(a: &mut Actors) -> (ActorReferenceId, FrameKey) {
    let start = [6.0, 0.0, -18.0];
    let (car, frame) = add_drive_car(a, start);
    a.place(a.agent, [5.0, 0.0, -18.0]);
    for _ in 0..30 {
        a.advance(1);
        if a.world().car(car).unwrap().script_speed_mps() >= 2.0 {
            break;
        }
    }
    assert_eq!(a.session.script_human_seat(a.agent), Some(0));
    assert!(a.entity().game_init_state().script_passenger.is_some());
    assert!(a.session.sledovacka.has_car(car));
    let vehicle = a.world().car(car).unwrap();
    assert!(vehicle.script_speed_mps() >= 2.0);
    assert!(vehicle.drive_power_applied().unwrap());
    (car, frame)
}

#[test]
fn global_remove_driver_stops_a_moving_order_and_the_real_usecar_can_exit() {
    let mut a = with_global(
        "remove-moving-driver",
        "findactor 2,\"sedan\"\nentity_usecar 2,0\nentity_car_hunt 2,0\nentity_usecar\nsetnoanimhit 1,1\nend",
        "findactor 2,\"sedan\"\ncar_remove_driver 2",
    );
    let (car, frame) = running_seated_hunt(&mut a);
    let stopped = a.session.arena.frame_world_position(frame).unwrap();
    run_global(&mut a);
    let vehicle = a.world().car(car).unwrap();
    assert_eq!(vehicle.seat_owner(0), Some(a.agent));
    assert_eq!(vehicle.script_speed_mps(), 0.0);
    assert!(!vehicle.drive_power_applied().unwrap());
    assert!(!a.session.sledovacka.has_car(car));
    a.advance(6);
    assert!(a.human().no_anim_hit());
    assert_eq!(a.human().car(), None);
    assert_eq!(a.world().car(car).unwrap().seat_owner(0), None);
    assert!(a.entity().game_init_state().script_passenger.is_none());
    assert_eq!(
        a.session.arena.frame_world_position(frame).unwrap(),
        stopped
    );
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn lethal_shot_during_usecar_hunt_stops_before_detachment_and_runs_death_once() {
    use crate::mission_load_session::game_tick::human_damage::MissionHumanDamage::{
        Ignored, Killed,
    };
    let mut a = Actors::open(
        "hunt-driver-shot",
        "dim_flt 667\nfindactor 2,\"sedan\"\nentity_usecar 2,0\nentity_car_hunt 2,0\nend\n\
         event death\ncommandblock 1\nlet flt[0] = flt[0] + 1\nreturn",
    );
    let (car, frame) = running_seated_hunt(&mut a);
    let stopped = a.session.arena.frame_world_position(frame).unwrap();
    let hit =
        |a: &mut Actors| scene_actors::hit_driver(&mut a.session, &mut a.state, a.leader, a.agent);
    assert_eq!(hit(&mut a), Killed);
    assert!(a.state.frontiers.is_empty(), "{:?}", a.state.frontiers);
    assert!(a.world().actor_dead(a.agent).unwrap());
    assert_eq!(a.energy(a.agent), 0.0);
    assert_eq!(a.human().car(), None);
    assert!(a.entity().game_init_state().script_passenger.is_none());
    assert_eq!(a.entity().game_init_state().command_state, 0);
    assert!(!a.session.sledovacka.has_car(car));
    let vehicle = a.world().car(car).unwrap();
    assert_eq!(vehicle.seat_owner(0), None);
    assert!(!vehicle.driver_killed().unwrap());
    assert_eq!(vehicle.script_speed_mps(), 0.0);
    assert!(!vehicle.drive_power_applied().unwrap());
    assert_eq!(a.fields().get_float_reg(0), 1.0);
    assert_eq!(a.fields().get_float_reg(666), 2.0);
    assert!(a.fields().gosub_stack.is_empty());
    let score = a.session.game_inline.score().get_score();
    let hits = a.human().runtime.hits;
    assert_eq!(hit(&mut a), Ignored);
    a.advance(10);
    assert_eq!(a.fields().get_float_reg(0), 1.0);
    assert_eq!(a.session.game_inline.score().get_score(), score);
    assert_eq!(a.human().runtime.hits, hits);
    assert_eq!(
        a.session.arena.frame_world_position(frame).unwrap(),
        stopped
    );
    assert!(!a.session.sledovacka.has_car(car));
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn moveto_driver_death_without_a_handler_consumes_the_held_instruction_once() {
    let mut a = Actors::open(
        "moveto-driver-death",
        "findactor 2,\"sedan\"\ndim_frm 1\nfindframe 0,\"destination\"\n\
         entity_car_moveto 2,0,vzad\nsetnoanimhit 1,1\nend",
    );
    let (car, _) = add_drive_car(&mut a, [13.0, 0.0, 25.0]);
    walker_or_driver(&mut a, car, true);
    a.advance(2);
    assert_eq!(a.fields().program_counter(), 7);
    assert!(a.world().car(car).unwrap().script_speed_mps() < 0.0);
    a.world_mut()
        .car_mut(car)
        .unwrap()
        .set_driver_killed(true)
        .unwrap();
    a.advance(1);
    assert_eq!(
        a.session.sledovacka.action_status(car),
        SledovackaStatus::DriverDead as u32
    );
    assert_eq!(a.world().car(car).unwrap().script_speed_mps(), 0.0);
    a.advance(3);
    assert!(!a.session.sledovacka.has_car(car));
    assert!(a.world().actor_dead(a.agent).unwrap());
    assert_eq!(a.energy(a.agent), 100.0);
    assert_eq!(a.fields().program_counter(), 8);
    assert_eq!(a.fields().command_time, 50);
    assert_eq!(a.entity().game_init_state().command_state, 0);
    assert!(!a.human().no_anim_hit());
    a.session.leave_gameplay_seat(Some(a.agent)).unwrap();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn exploded_hunt_resolves_the_live_3d_distance_and_never_restarts() {
    for (tag, steps, offset, expected) in [
        (
            "hunt-wreck-near",
            6,
            [0.0, 0.0, 49.9],
            SledovackaStatus::Done,
        ),
        (
            "hunt-wreck-limit",
            6,
            [30.0, 40.0, 0.0],
            SledovackaStatus::Failed,
        ),
        (
            "hunt-wreck-road",
            2,
            [0.0, 0.0, 80.0],
            SledovackaStatus::Failed,
        ),
    ] {
        let mut a = with_global(
            tag,
            "dim_flt 667\nfindactor 2,\"sedan\"\nentity_car_hunt 2,0\nsetnoanimhit 1,1\nend",
            "findactor 2,\"sedan\"\ncar_explosion 2",
        );
        let (car, frame) = add_drive_car(&mut a, [6.0, 0.0, -18.0]);
        a.advance(steps);
        let vehicle = a.world().car(car).unwrap();
        assert_eq!(vehicle.script_speed_mps() > 0.0, steps > 5);
        let selector = vehicle.show_energy_selector().unwrap();
        let origin = vehicle.drive_position().unwrap();
        let stopped = a.session.arena.frame_world_position(frame).unwrap();
        a.place(a.leader, std::array::from_fn(|i| origin[i] + offset[i]));
        run_global(&mut a);
        assert!(
            a.world().actor_dead(car).unwrap() && a.session.gameplay_tick.vehicle_disabled(frame)
        );
        a.advance(1);
        assert_eq!(a.session.sledovacka.action_status(car), expected as u32);
        assert!(a.session.sledovacka.has_car(car));
        let vehicle = a.world().car(car).unwrap();
        assert!(!vehicle.drive_engine_on().unwrap());
        assert!(!vehicle.drive_power_applied().unwrap());
        assert_eq!(vehicle.show_energy_selector().unwrap(), selector);
        a.advance(1);
        assert!(!a.session.sledovacka.has_car(car));
        if expected == SledovackaStatus::Failed {
            assert_eq!(a.fields().get_float_reg(666), 1.0);
            assert_eq!(a.entity().game_init_state().command_state, 1);
            a.advance(1);
        }
        assert_eq!(a.fields().get_float_reg(666), 0.0);
        assert_eq!(a.entity().game_init_state().command_state, 0);
        a.advance(3);
        assert!(a.human().no_anim_hit());
        assert_eq!(
            a.session.arena.frame_world_position(frame).unwrap(),
            stopped
        );
        let vehicle = a.world().car(car).unwrap();
        assert_eq!(vehicle.script_speed_mps(), 0.0);
        assert!(!vehicle.drive_engine_on().unwrap());
        assert!(!vehicle.drive_power_applied().unwrap());
        scene_actors::remove_car(&mut a.session, car);
        a.finish();
    }
}

#[test]
fn moveto_wreck_cannot_arrive_or_restart_after_a_global_explosion() {
    let mut a = with_global(
        "moveto-wreck",
        "findactor 2,\"sedan\"\ndim_frm 1\nfindframe 0,\"yard\"\nentity_usecar 2,0\n\
         entity_car_moveto 2,0,stopvzad\nsetnoanimhit 1,1\nend",
        "findactor 2,\"sedan\"\ncar_explosion 2",
    );
    let (car, frame) = add_drive_car(&mut a, [0.0, 0.0, 25.0]);
    a.place(a.agent, [-1.0, 0.0, 25.0]);
    a.advance(7);
    assert_eq!(a.session.script_human_seat(a.agent), Some(0));
    assert!(a.world().car(car).unwrap().script_speed_mps() < 0.0);
    assert_eq!(a.session.sledovacka.elements()[0].driver.next_node, 1);
    let stopped = a.session.arena.frame_world_position(frame).unwrap();
    run_global(&mut a);
    a.advance(1);
    assert!(!a.human().no_anim_hit());
    assert_eq!(a.human().car(), None);
    assert!(!a.session.sledovacka.has_car(car));
    assert_eq!(a.entity().game_init_state().command_state, 0);
    a.advance(5);
    assert!(!a.human().alive());
    assert!(!a.human().no_anim_hit());
    assert_eq!(
        a.session.arena.frame_world_position(frame).unwrap(),
        stopped
    );
    let vehicle = a.world().car(car).unwrap();
    assert_eq!(vehicle.script_speed_mps(), 0.0);
    assert!(!vehicle.drive_engine_on().unwrap());
    assert!(!vehicle.drive_power_applied().unwrap());
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn moveto_respects_both_lock_owners_before_turning_and_resumes_after_unlock() {
    let mut a = Actors::open(
        "moveto-locks",
        "findactor 2,\"sedan\"\ndim_frm 1\nfindframe 0,\"destination\"\nentity_car_moveto 2,0,vzad\nend",
    );
    let start = [3.0, 0.0, 20.0];
    let (car, frame) = add_drive_car(&mut a, start);
    walker_or_driver(&mut a, car, true);
    let direction = a.session.arena.frame_world_direction(frame).unwrap();
    let check_held = |a: &mut Actors| {
        a.advance(2);
        assert_eq!(a.session.arena.frame_world_position(frame).unwrap(), start);
        assert_eq!(
            a.session.arena.frame_world_direction(frame).unwrap(),
            direction
        );
        let vehicle = a.world().car(car).unwrap();
        assert_eq!(vehicle.script_speed_mps(), 0.0);
        assert!(!vehicle.drive_power_applied().unwrap());
        assert_eq!(a.session.sledovacka.action_status(car), 0);
        assert_eq!(a.session.sledovacka.elements()[0].driver.next_node, 1);
    };
    a.world_mut().car_mut(car).unwrap().lock_car(true).unwrap();
    check_held(&mut a);
    let (vehicle, services) = a.world_mut().car_and_services_mut(car).unwrap();
    vehicle.lock_vehicle(services, true).unwrap();
    vehicle.lock_car(false).unwrap();
    check_held(&mut a);
    let (vehicle, services) = a.world_mut().car_and_services_mut(car).unwrap();
    vehicle.lock_vehicle(services, false).unwrap();
    vehicle.set_destroy_motor(true).unwrap();
    // The unmodified reverse order must pull away and turn once both
    // locks clear. Its 2.5 m/s target cannot accelerate a car at -5 m/s.
    assert_eq!(a.session.sledovacka.elements()[0].driver.path[1].speed, 2.5);
    a.advance(1);
    let vehicle = a.world().car(car).unwrap();
    assert_eq!(vehicle.script_speed_mps(), -0.25);
    assert_eq!(vehicle.test_applied_throttles(), [0.0, 1.0]);
    let turning = a.session.arena.frame_world_direction(frame).unwrap();
    assert_ne!(turning, direction);
    assert_ne!(a.session.arena.frame_world_position(frame).unwrap(), start);

    // At -5 m/s the motor brake latches. It still prevents acceleration
    // at exactly -1 m/s, even though VZAD requests more speed.
    a.world_mut()
        .car_mut(car)
        .unwrap()
        .set_drive_motion(-5.0, turning)
        .unwrap();
    a.advance(1);
    let vehicle = a.world().car(car).unwrap();
    assert_eq!(vehicle.script_speed_mps(), -4.8);
    assert_eq!(vehicle.test_applied_throttles(), [0.0; 2]);
    let braking = a.session.arena.frame_world_direction(frame).unwrap();
    assert!((braking[0] - turning[0]).abs() < 1e-6);
    a.world_mut()
        .car_mut(car)
        .unwrap()
        .set_drive_motion(-1.0, braking)
        .unwrap();
    a.advance(1);
    let vehicle = a.world().car(car).unwrap();
    assert_eq!(vehicle.script_speed_mps(), -0.8);
    assert_eq!(vehicle.test_applied_throttles(), [0.0; 2]);
    a.advance(1);
    let vehicle = a.world().car(car).unwrap();
    assert!(vehicle.script_speed_mps() < -1.0);
    assert!(vehicle.drive_power_applied().unwrap());
    assert_eq!(vehicle.test_applied_throttles(), [0.0, 1.0]);
    assert_eq!(vehicle.seat_owner(0), Some(a.agent));
    assert_eq!(a.session.sledovacka.action_status(car), 0);
    assert_ne!(
        a.session.arena.frame_world_direction(frame).unwrap(),
        braking
    );
    a.release();
    walker_or_driver(&mut a, car, false);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn hunt_uses_the_live_destroy_motor_brake_latch() {
    let mut a = Actors::open(
        "hunt-motor-brake",
        "findactor 2,\"sedan\"\nentity_car_hunt 2,0\nend",
    );
    let (car, _) = add_drive_car(&mut a, [6.0, 0.0, -28.0]);
    a.advance(5);
    a.world_mut()
        .car_mut(car)
        .unwrap()
        .set_destroy_motor(true)
        .unwrap();
    for (before, powered) in [(4.0, true), (4.1, false), (1.0, false), (0.99, true)] {
        a.world_mut()
            .car_mut(car)
            .unwrap()
            .set_script_speed_mps(before);
        a.advance(1);
        let vehicle = a.world().car(car).unwrap();
        assert_eq!(vehicle.drive_power_applied().unwrap(), powered);
        assert_eq!(vehicle.script_speed_mps() > before, powered);
    }
    a.release();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}
