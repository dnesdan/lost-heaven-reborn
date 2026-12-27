// Real C_program dispatch over opened synthetic missions and live actor owners.
use super::*;
use crate::script_scheduler::FrameReferenceId;

mod pedestrian_collisions {
    include!("foot_placement_tests.rs");
}

#[test]
fn actor_setplacement_unseats_a_passenger_without_stopping_the_car_or_resetting_track_test() {
    use crate::human_actor::{ANIM_BREATH01A, HUMAN_ACTION_STAND};
    use crate::inventory_system::GameItem;
    let mut a = Actors::open(
        "placement-passenger",
        "dim_flt 2\ndim_frm 1\nfindframe 0,\"destination\"\nfindactor 2,\"sedan\"\n\
         human_force_settocar 1,2,2\nhuman_getseatidx 1,0\ncommandblock 0\n\
         commandblock 1\nactor_setplacement 1,0\nhuman_getseatidx 1,1\ncommandblock 0",
    );
    let (car, car_frame) = scene_actors::add_car(&mut a.session, a.scene, [8., 0., 0.]);
    let agent = a.agent;
    let person = a.frame(agent);
    let primary = a
        .session
        .arena
        .scene_primary_sector(a.scene)
        .unwrap()
        .frame();
    a.advance(1);
    assert_eq!(
        a.session.arena.links(person).unwrap().parent,
        Some(car_frame)
    );
    assert_eq!(a.world().car(car).unwrap().seat_owner(2), Some(agent));
    let vehicle = a.world_mut().car_mut(car).unwrap();
    vehicle.set_script_speed_mps(6.);
    vehicle.publish_drive_power(0.75).unwrap();
    vehicle.start_drive_engine().unwrap();
    let target = FrameKey(a.fields().get_frame_reg(0).unwrap().identity());
    a.session
        .arena
        .set_frame_direction(target, [-1., 0., 0.], 0.)
        .unwrap();
    a.session.arena.update_frame(target).unwrap();
    let dir = a.session.arena.frame_world_direction(target).unwrap();
    a.session.definition_tables = synthetic_firearm(1.0);
    let weapon = GameItem::new(8, 3, 7);
    let rider = a.world_mut().human_mut(agent).unwrap();
    assert!(rider.inventory().system().in_car());
    *rider.inventory_mut().system_mut().car_item_mut() = weapon;
    rider.set_using_car(Some(car));
    rider.runtime.track_test = 17;
    rider.animation_machine.bind_model(None);
    rider.animation_machine.playback_mut().unwrap().track = 6;
    let changes = rider.del_extended_anim_calls();
    a.advance(1);
    assert_eq!(a.fields().floats.as_deref().unwrap(), &[2., -1.]);
    let rider = a.human();
    assert_eq!(
        (rider.car(), rider.using_car(), rider.seat()),
        (None, None, 2)
    );
    assert_eq!(rider.action_state(), HUMAN_ACTION_STAND);
    assert_eq!(rider.runtime.track_test, 17);
    assert_eq!(rider.animation_machine().playback().unwrap().track, -1);
    assert_eq!(rider.del_extended_anim_calls(), changes + 1);
    assert_eq!((rider.anim_id(), rider.next_anim_id()), (0, ANIM_BREATH01A));
    assert!(rider.person_anim_request().is_some());
    assert!(!rider.inventory().system().in_car());
    assert_eq!(rider.inventory().system().right_hand(), &weapon);
    assert_eq!((rider.runtime.pos, rider.dir()), ([13., 0., 9.], dir));
    assert_eq!(a.world().state(agent).unwrap().dir(), dir);
    assert_eq!(a.session.arena.links(person).unwrap().parent, Some(primary));
    assert_eq!(a.position(), [13., 0., 9.]);
    assert!(a.session.arena.frame_world_direction(person).unwrap()[0] < -0.999);
    let vehicle = a.world().car(car).unwrap();
    assert_eq!(vehicle.seat_owner(2), None);
    assert!(vehicle.drive_engine_on().unwrap());
    assert_eq!(vehicle.script_speed_mps(), 6.);
    assert_eq!(vehicle.test_applied_throttles(), [0.75, 0.]);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn actor_setplacement_returns_the_driver_to_foot_controls_and_clears_the_live_police_car() {
    use crate::indicators::{INDF_CAR_DAMAGE, INDF_RADAR, INDF_SPEED_LIMITER, INDF_TACHOMETR};
    use crate::mission_load_session::GameplayInputState;
    let mut a = Actors::open(
        "placement-player-exit",
        "dim_flt 1\nfindactor 0,\"player_target\"\nfindactor 2,\"sedan\"\ndim_frm 1\n\
         findframe 0,\"destination\"\nhuman_force_settocar 0,2,0\ncommandblock 0\n\
         commandblock 1\nactor_setplacement 0,0\nhuman_getseatidx 0,0\ncommandblock 0\nend",
    );
    let player = scene_actors::add_player(&mut a.session, a.scene, [1., 0., 0.]);
    make_live(a.world_mut(), player);
    let person = a.frame(player);
    let (car, frame) = scene_actors::add_car(&mut a.session, a.scene, [8., 0., 0.]);
    let seat_hud = INDF_CAR_DAMAGE | INDF_RADAR | INDF_SPEED_LIMITER | INDF_TACHOMETR;
    a.session.police_init.apply_set_active(true, 0, false);
    a.session.police_init.add_person(player.identity(), None);
    let input = GameplayInputState::default();
    let first = a.session.tick_gameplay(16, &input).unwrap();
    assert!(first.in_car);
    assert_eq!(a.session.camera_runtime.car_frame(), Some(frame));
    assert_eq!(
        a.session.indicators().unwrap().radar_player_car(),
        Some(car)
    );
    assert_eq!(
        a.session.police_init.car_for_human(player.identity()),
        Some(car.identity())
    );
    a.session.indicators.as_mut().unwrap().add_flags(seat_hud);
    let target = FrameKey(a.fields().get_frame_reg(0).unwrap().identity());
    a.session
        .arena
        .set_frame_direction(target, [1., 0., 0.], 0.)
        .unwrap();
    a.session.arena.update_frame(target).unwrap();
    let vehicle = a.world_mut().car_mut(car).unwrap();
    vehicle.start_drive_engine().unwrap();
    vehicle.set_drive_has_driver(true).unwrap();
    a.world_mut()
        .human_mut(player)
        .unwrap()
        .apply_do_aimed(true);
    a.world_mut()
        .player_mut(player)
        .unwrap()
        .runtime
        .car_free_look = true;
    for step in 0..2 {
        let report = a.session.tick_gameplay(16, &input).unwrap();
        let gt = a.session.gameplay_tick_state();
        assert_eq!(
            report.mission_scripts.total_isolated_actors, 0,
            "{:?}",
            gt.mission_scripts.frontiers
        );
        assert!(!report.in_car, "step {step}");
        assert_eq!(gt.in_car, None);
        assert!((gt.player_yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        assert_eq!([report.player_pos[0], report.player_pos[2]], [13., 9.]);
        assert_eq!(a.session.camera_runtime.car_frame(), None);
        assert_eq!(a.session.indicators().unwrap().radar_player_car(), None);
        assert_eq!(a.session.indicators().unwrap().show_flags() & seat_hud, 0);
        assert_eq!(a.session.police_init.car_for_human(player.identity()), None);
        assert_eq!(a.world().car(car).unwrap().seat_owner(0), None);
        assert!(!a.world().car(car).unwrap().drive_engine_on().unwrap());
        let rider = a.world().human(player).unwrap();
        assert_eq!(
            (rider.car(), rider.using_car(), rider.seat()),
            (None, None, 0)
        );
        assert!(!rider.aimed() && !rider.inventory().system().in_car());
        assert!(!a.world().player(player).unwrap().runtime.car_free_look);
        assert_ne!(a.session.arena.links(person).unwrap().parent, Some(frame));
        assert!(a.session.arena.frame_world_direction(person).unwrap()[0] > 0.999);
        if step == 0 {
            assert_eq!(a.fields().floats.as_deref().unwrap(), &[-1.]);
        }
    }
    a.session.release_gameplay_tick_host().unwrap();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn placement_of_a_moving_driver_stops_the_car_and_unblocks_a_waiting_usecar() {
    let mut a = control_actions::with_global(
        "placement-moving-driver",
        "findactor 0,\"player_target\"\nfindactor 2,\"sedan\"\nhuman_force_settocar 0,2,0\n\
         commandblock 0\nwait 300\nentity_usecar 2,1\nsetnoanimhit 1,1\nend",
        "findactor 1,\"player_target\"\ndim_frm 1\nfindframe 0,\"yard\"\nactor_setplacement 1,0",
    );
    let player = scene_actors::add_player(&mut a.session, a.scene, [1., 0., 0.]);
    make_live(a.world_mut(), player);
    let (car, frame) = scene_actors::add_car(&mut a.session, a.scene, [8., 0., 0.]);
    let idle = GameplayInputState::default();
    let first = a.session.tick_gameplay(50, &idle).unwrap();
    assert!(first.in_car && first.mission_scripts.global_init_ran);
    let drive = GameplayInputState {
        forward: 1.,
        ..Default::default()
    };
    for _ in 0..25 {
        let report = a.session.tick_gameplay(50, &drive).unwrap();
        assert!(report.in_car);
        assert_eq!(report.mission_scripts.total_isolated_actors, 0);
    }
    let parked = a.session.arena.frame_world_position(frame).unwrap();
    assert!(parked[2] > 2., "{parked:?}");
    let vehicle = a.world().car(car).unwrap();
    assert_eq!(vehicle.seat_owner(0), Some(player));
    assert!(vehicle.script_speed_mps() > 0.1);
    assert!(vehicle.drive_power_applied().unwrap());
    assert_eq!(a.fields().program_counter(), 9);
    assert_eq!(a.entity().game_init_state().action_manager.uid, 0);

    a.place(a.agent, [parked[0] + 1.5, parked[1], parked[2]]);
    control_actions::run_global(&mut a);
    assert_eq!(a.session.gameplay_tick_state().in_car, None);
    assert_eq!(a.session.gameplay_tick_state().car_speed_mps, 0.);
    let vehicle = a.world().car(car).unwrap();
    assert_eq!(vehicle.seat_owner(0), None);
    assert_eq!(vehicle.script_speed_mps(), 0.);
    assert_eq!(vehicle.test_applied_throttles(), [0.; 2]);
    for _ in 0..4 {
        let report = a.session.tick_gameplay(50, &idle).unwrap();
        assert!(!report.in_car);
        assert_eq!(report.mission_scripts.total_isolated_actors, 0);
    }
    assert_eq!(a.session.script_human_seat(a.agent), Some(1));
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), Some(a.agent));
    assert!(a.human().no_anim_hit());
    assert_eq!(a.session.arena.frame_world_position(frame).unwrap(), parked);
    a.session.release_gameplay_tick_host().unwrap();
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn actor_setplacement_checks_the_car_before_the_frame_and_keeps_a_failed_exit_prefix() {
    use crate::human_actor::HUMAN_ACTION_STAND;
    let mut a = Actors::open(
        "placement-unseat-stale",
        "findactor 2,\"sedan\"\ndim_frm 1\nfindframe 0,\"destination\"\n\
         commandblock 0\ncommandblock 1\nactor_setplacement 0,0\ncommandblock 0\n\
         commandblock 1\nhuman_force_settocar 0,2,1\ncommandblock 0\n\
         commandblock 1\nactor_setplacement 0,0\ncommandblock 0",
    );
    let (car, frame) = scene_actors::add_car(&mut a.session, a.scene, [8., 0., 0.]);
    let leader = a.leader;
    let person = a.frame(leader);
    let original = a.world().state(leader).unwrap().frame_id().unwrap();
    let stale = FrameReferenceId::from_existing(original.identity());
    a.advance(1);
    let rider = a.world_mut().human_mut(leader).unwrap();
    assert_eq!(rider.seat(), -1);
    rider.set_car(Some(car));
    let before = rider.runtime.pos;
    *a.world_mut().actor_frame_mut(leader).unwrap() = Some(stale);
    // The null seat returns early even with a stale attachment.
    a.advance(1);
    let rider = a.world().human(leader).unwrap();
    assert_eq!((rider.runtime.pos, rider.car()), (before, Some(car)));
    *a.world_mut().actor_frame_mut(leader).unwrap() = Some(original);
    a.world_mut().human_mut(leader).unwrap().set_car(None);
    a.advance(1);
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), Some(leader));
    *a.world_mut().actor_frame_mut(leader).unwrap() = Some(stale);
    assert_eq!(a.tick().newly_isolated_actors, 1);
    let error = &a.state.frontiers[0];
    assert_eq!(error.opcode, Some(110));
    assert!(
        error.reason.contains("stale script placement frame"),
        "{error:?}"
    );
    let rider = a.world().human(leader).unwrap();
    assert_eq!(
        (rider.car(), rider.using_car(), rider.seat()),
        (None, None, 1)
    );
    assert_eq!(rider.action_state(), HUMAN_ACTION_STAND);
    assert_eq!(rider.runtime.pos, [13., 0., 9.]);
    assert!(rider.inventory().system().in_car());
    assert_eq!(a.session.arena.links(person).unwrap().parent, Some(frame));
    assert_eq!(a.world().car(car).unwrap().seat_owner(1), Some(leader));
    *a.world_mut().actor_frame_mut(leader).unwrap() = Some(original);
    a.world_mut().car_mut(car).unwrap().release_seat(leader);
    a.session.release_gameplay_tick_host().unwrap();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn actor_setplacement_keeps_the_occupied_car_heading_through_the_next_drive_and_calm_ticks() {
    use crate::mission_load_session::GameplayInputState;
    let mut a = Actors::open(
        "placement-drive-tick",
        "findactor 0,\"player_target\"\nfindactor 2,\"sedan\"\ndim_frm 1\nfindframe 0,\"destination\"\n\
         human_force_settocar 0,2,0\ncommandblock 0\ncommandblock 1\nactor_setplacement 2,0\n\
         commandblock 0\ncommandblock 1\ncar_calm 2\ncommandblock 0\nend",
    );
    let player = scene_actors::add_player(&mut a.session, a.scene, [1., 0., 0.]);
    let (car, frame) = scene_actors::add_car(&mut a.session, a.scene, [8., 0., 0.]);
    a.world_mut()
        .car_mut(car)
        .unwrap()
        .set_test_roadworthy_powertrain();
    let input = GameplayInputState::default();
    let first = a.session.tick_gameplay(16, &input).unwrap();
    assert!(first.in_car);
    assert_eq!(a.world().car(car).unwrap().seat_owner(0), Some(player));
    let target = FrameKey(a.fields().get_frame_reg(0).unwrap().identity());
    a.session
        .arena
        .set_frame_direction(target, [1., 0., 0.], 0.)
        .unwrap();
    a.session.arena.update_frame(target).unwrap();
    let destination = [13., 0., 9.];
    for step in 0..3 {
        let report = a.session.tick_gameplay(16, &input).unwrap();
        let gameplay = a.session.gameplay_tick_state();
        assert_eq!(
            report.mission_scripts.total_isolated_actors, 0,
            "{:?}",
            gameplay.mission_scripts.frontiers
        );
        assert_eq!(gameplay.in_car, Some(car));
        assert!((gameplay.player_yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        assert_eq!(report.player_pos[0], destination[0]);
        assert_eq!(report.player_pos[2], destination[2]);
        let actor = a.world().state(car).unwrap();
        assert!(actor.dir()[0] > 0.999 && actor.dir()[2].abs() < 1e-5);
        let state = a.world().car(car).unwrap();
        assert_eq!(state.seat_owner(0), Some(player));
        assert_eq!(state.session_handles().dyn_colls.len(), 2);
        if step == 0 {
            assert!(state.session_handles().calm_report.is_none());
            assert_eq!(actor.pos(), destination);
            assert_eq!(state.drive_position().unwrap(), destination);
            assert!(state
                .session_handles()
                .dyn_coll_objects
                .iter()
                .all(|c| c.in_cell() && c.sphere_pos == destination));
            let (vehicle, services) = a.world_mut().car_and_services_mut(car).unwrap();
            assert!(vehicle.script_car_order_usable(services, || false).unwrap());
        } else {
            let calm = state
                .session_handles()
                .calm_report
                .expect("CAR_CALM at next tick");
            assert_eq!((calm.calm, calm.ticks), (true, 1));
        }
        let dir = a.session.arena.frame_world_direction(frame).unwrap();
        assert!(
            dir[0] > 0.999 && dir[2].abs() < 1e-5,
            "step {step}: {dir:?}"
        );
    }
    a.session.release_gameplay_tick_host().unwrap();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn actor_setplacement_copies_the_target_world_direction_and_resets_the_human_machine() {
    let mut a = Actors::open(
        "placement-humanoid",
        "dim_frm 1\nfindframe 0,\"destination\"\ncommandblock 0\n\
         commandblock 1\nactor_setplacement 1,0\ncommandblock 0",
    );
    a.advance(1);
    let target = FrameKey(a.fields().get_frame_reg(0).unwrap().identity());
    let parent = a.frame(a.leader);
    let original = a.session.arena.links(target).unwrap().parent;
    a.session
        .arena
        .set_frame_direction(parent, [1., 0., 0.], 0.)
        .unwrap();
    a.session.arena.link_frame(target, Some(parent), 0).unwrap();
    a.session
        .arena
        .set_frame_direction(target, [0., 0., 1.], 0.)
        .unwrap();
    let dest = a.session.arena.frame_world_position(target).unwrap();
    let dir = a.session.arena.frame_world_direction(target).unwrap();
    let agent = a.agent;
    let human = a.world_mut().human_mut(agent).unwrap();
    human.runtime.track_test = 1;
    human.animation_machine.bind_model(None);
    let machine = human.animation_machine.playback_mut().unwrap();
    machine.ext_on = true;
    machine.track = 8;
    machine.blend = 0.75;
    a.advance(1);
    assert_eq!(a.world().state(agent).unwrap().pos(), dest);
    assert_eq!(a.world().state(agent).unwrap().dir(), dir);
    assert!(dir[0] > 0.999);
    let human = a.human();
    assert_eq!((human.runtime.pos, human.dir()), (dest, dir));
    assert_eq!(human.runtime.track_test, 0);
    let machine = human.animation_machine().playback().unwrap();
    assert_eq!(
        (machine.ext_on, machine.track, machine.blend),
        (false, -1, 0.)
    );
    a.session.arena.link_frame(target, original, 0).unwrap();
    a.finish();
}

#[test]
fn placement_global_setpos_then_actor_setdir_uses_the_moved_frame_in_three_dimensions() {
    let orders = "dim_frm 2\nfindframe 0,\"destination\"\nfindframe 1,\"aim\"\n\
                  actor_setdir 1,2\nactor_setdir 1,1\ncommandblock 0\n\
                  commandblock 1\nactor_setdir 1,0\ncommandblock 0";
    let mut a = Actors::open_with_setup("placement-global", orders, |fixture| {
        let global = b"commandblock 1\ndim_act 1\ndim_frm 1\nfindactor 0,\"agent\"\n\
                       findframe 0,\"destination\"\nactor_setpos 0,0\ncommandblock 0";
        let source = format!("commandblock 1\ndim_act 2\nfindactor 1,\"agent\"\n{orders}");
        let mut body = chunk(0xae50, &program_record(b"GameInitStart", global));
        body.extend(entity_actor_chunks(b"agent", b"orders", source.as_bytes()));
        body.extend(entity_actor_chunks(b"leader", b"other", b"end"));
        let frames = four_ds(&[
            dummy_frame_at(b"destination", [13.0, -4.0, 9.0]),
            dummy_frame_at(b"aim", [16.0, 0.0, 9.0]),
        ]);
        fixture.write_mission("mise07", &frames, &scene2(&body));
    });
    a.advance(1);
    assert_eq!(a.state.global_init_frontier, None);
    let position = [13.0, -4.0, 9.0];
    assert_eq!(a.position(), position);
    let actor = a.world().state(a.agent).unwrap();
    assert_eq!(actor.pos(), position);
    assert_eq!(a.human().runtime.pos, position);
    assert_eq!(actor.dir(), [0.6, 0.8, 0.0]);
    assert_eq!(a.human().dir(), actor.dir());
    let frame = a.frame(a.agent);
    let dir = a.session.arena.frame_local_direction(frame).unwrap();
    assert!((dir[0] - 0.6).abs() < 1e-5 && (dir[1] - 0.8).abs() < 1e-5 && dir[2].abs() < 1e-5);
    // The target is now coincident. Normalize's zero branch chooses +Y.
    a.advance(1);
    assert_eq!(a.human().dir(), [0.0, 1.0, 0.0]);
    assert_eq!(a.world().state(a.agent).unwrap().dir(), a.human().dir());
    a.finish();
}

#[test]
fn placement_under_a_parent_writes_world_input_to_local_pos_and_updates_from_local_pose() {
    let mut a = Actors::open(
        "placement-parent",
        "dim_frm 1\nfindframe 0,\"destination\"\nactor_setpos 1,0\ncommandblock 0\n\
         commandblock 1\nactorupdateplacement 1\ncommandblock 0",
    );
    let (frame, parent) = (a.frame(a.agent), a.frame(a.leader));
    let previous = a.session.arena.links(frame).unwrap().parent;
    a.session.arena.link_frame(frame, Some(parent), 0).unwrap();
    a.advance(1);
    assert_eq!(
        a.session.arena.frame_local_position(frame).unwrap(),
        [13., 0., 9.]
    );
    assert_eq!(a.position(), [19., 0., 9.]);
    assert_eq!(a.world().state(a.agent).unwrap().pos(), [13., 0., 9.]);
    let local = [-3.0, 1.5, 0.75];
    a.session.arena.set_frame_position(frame, local).unwrap();
    a.session
        .arena
        .set_frame_direction(parent, [1., 0., 0.], 0.)
        .unwrap();
    a.session
        .arena
        .set_frame_direction(frame, [0., 0., 1.], 0.)
        .unwrap();
    a.advance(1);
    let actor = a.world().state(a.agent).unwrap();
    assert_eq!((actor.pos(), actor.dir()), (local, [0., 0., 1.]));
    assert_eq!(
        (a.human().runtime.pos, a.human().dir()),
        (local, [0., 0., 1.])
    );
    assert_eq!(a.session.arena.links(frame).unwrap().parent, Some(parent));
    assert_ne!(a.position(), local);
    a.session.arena.link_frame(frame, previous, 0).unwrap();
    a.finish();
}

#[test]
fn placement_no_frame_is_a_guard_but_stale_frame_stops_after_the_actor_position_store() {
    let mut a = Actors::open(
        "placement-stale",
        "dim_frm 1\nfindframe 0,\"destination\"\ncommandblock 0\n\
         commandblock 1\nactor_setpos 0,0\nactor_setdir 0,0\nactorupdateplacement 0\ncommandblock 0\n\
         commandblock 1\nactor_setpos 0,0\nactor_setpos 1,0\ncommandblock 0",
    );
    a.advance(1);
    let leader = a.leader;
    let original = a
        .world_mut()
        .actor_frame_mut(leader)
        .unwrap()
        .take()
        .unwrap();
    let before = a.world().state(leader).unwrap().pos();
    a.advance(1);
    assert_eq!(a.world().state(leader).unwrap().pos(), before);
    *a.world_mut().actor_frame_mut(leader).unwrap() =
        Some(FrameReferenceId::from_existing(original.identity()));
    assert_eq!(a.tick().newly_isolated_actors, 1);
    let failure = &a.state.frontiers[0];
    assert_eq!(
        (failure.actor, failure.opcode, failure.program_counter),
        (a.agent, Some(109), 13)
    );
    assert!(
        failure.reason.contains("stale script placement frame"),
        "{failure:?}"
    );
    assert_eq!(a.world().state(leader).unwrap().pos(), [13., 0., 9.]);
    assert_eq!(a.world().human(leader).unwrap().runtime.pos, [13., 0., 9.]);
    assert_eq!(a.position(), [0.; 3]);
    *a.world_mut().actor_frame_mut(leader).unwrap() = Some(original);
    a.finish();
}

#[test]
fn actorupdateplacement_publishes_local_position_before_a_failed_direction_rebuild() {
    use crate::native_transform::SQuat;
    let mut a = Actors::open(
        "placement-direction-error",
        "commandblock 0\ncommandblock 1\nactorupdateplacement 0\nactorupdateplacement 1\ncommandblock 0",
    );
    a.advance(1);
    let leader = a.leader;
    let frame = a.frame(leader);
    let dir = a.world().state(leader).unwrap().dir();
    let pos = [-8., 4., 7.];
    a.session.arena.set_frame_position(frame, pos).unwrap();
    // LS3DF's SetRot stores the raw quaternion. GetDir must normalize
    // only when the script reaches its second read.
    a.session
        .arena
        .graph
        .store_frame_rotation(
            frame,
            SQuat {
                wxyz: [f32::NAN, 1., 0., 0.],
            },
        )
        .unwrap();
    assert_eq!(a.tick().newly_isolated_actors, 1);
    let failure = &a.state.frontiers[0];
    assert_eq!((failure.opcode, failure.program_counter), (Some(300), 6));
    assert!(
        failure.reason.contains("ACTORUPDATEPLACEMENT GetDir"),
        "{failure:?}"
    );
    let actor = a.world().state(leader).unwrap();
    assert_eq!((actor.pos(), actor.dir()), (pos, dir));
    assert_eq!(a.world().human(leader).unwrap().runtime.pos, pos);
    a.session
        .arena
        .set_frame_direction(frame, [0., 0., 1.], 0.)
        .unwrap();
    a.session.arena.update_frame(frame).unwrap();
    a.finish();
}

#[test]
fn human_getseatidx_observes_the_latched_human_seat_without_a_reverse_seat_lookup() {
    let mut a = Actors::open(
        "placement-seat",
        "dim_flt 5\nfindactor 2,\"sedan\"\nlet flt[2] = 45\nlet flt[4] = 49\n\
         human_getseatidx 1,0\nhuman_getseatidx 0,1\nhuman_getseatidx 2,2\ncommandblock 0\n\
         commandblock 1\nhuman_getseatidx 1,3\nhuman_getseatidx 0,4\ncommandblock 0",
    );
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [8., 0., 0.]);
    let (agent, leader) = (a.agent, a.leader);
    a.world_mut()
        .human_mut(leader)
        .unwrap()
        .set_car(Some(agent));
    a.advance(1);
    assert_eq!(
        a.fields().floats.as_deref().unwrap(),
        &[-1., -1., 45., 0., 49.]
    );
    // Seat is an i32. A value beyond f32's integer range rounds once on store.
    assert!(a
        .world_mut()
        .human_mut(agent)
        .unwrap()
        .apply_intern_use_car(car, 16_777_217, i32::MAX));
    let stale = ActorReferenceId::from_existing(car.identity());
    a.world_mut()
        .human_mut(leader)
        .unwrap()
        .set_car(Some(stale));
    assert_eq!(a.tick().newly_isolated_actors, 1);
    let failure = &a.state.frontiers[0];
    assert_eq!((failure.opcode, failure.program_counter), (Some(337), 14));
    assert!(failure.reason.contains("StaleActor"), "{failure:?}");
    assert_eq!(
        a.fields().floats.as_deref().unwrap(),
        &[-1., -1., 45., 16_777_216., 49.]
    );
    a.world_mut().human_mut(leader).unwrap().set_car(None);
    assert!(a
        .world_mut()
        .human_mut(agent)
        .unwrap()
        .apply_intern_from_car(true, true));
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn detector_getseatidx_tracks_player_entry_and_exit_even_when_the_seat_word_survives() {
    let mut a = Actors::open_with_setup("placement-detector", "end", |fixture| {
        let mut body = entity_actor_chunks(b"agent", b"orders", b"end");
        body.extend(entity_actor_chunks(b"leader", b"other", b"end"));
        body.extend(detector_actor_chunk(
            b"watch",
            b"seats",
            b"commandblock 1\ndim_act 1\ndim_flt 3\nfindactor 0,\"player_target\"\n\
              human_getseatidx 0,0\ncommandblock 0\ncommandblock 1\nhuman_getseatidx 0,1\n\
              commandblock 0\ncommandblock 1\nhuman_getseatidx 0,2\ncommandblock 0",
        ));
        fixture.write_mission("mise07", &four_ds(&[dummy_frame(b"watch")]), &scene2(&body));
    });
    let player = scene_actors::add_player(&mut a.session, a.scene, [1., 0., 0.]);
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [8., 0., 0.]);
    assert!(a
        .world_mut()
        .human_mut(player)
        .unwrap()
        .apply_intern_use_car(car, 2, 3));
    a.advance(1);
    let rider = a.world_mut().human_mut(player).unwrap();
    assert!(rider.apply_intern_from_car(true, true));
    assert_eq!(rider.seat(), 2);
    a.advance(1);
    // The car pointer can be visible before the action changes to CAR.
    a.world_mut().human_mut(player).unwrap().set_car(Some(car));
    a.advance(1);
    let detector = a
        .world()
        .owned_actor_references()
        .find_map(|id| a.world().detector(id).ok())
        .unwrap();
    let fields = &detector.program().unwrap().runtime().unwrap().fields;
    assert_eq!(fields.get_actor_reg(0), Some(player));
    assert_eq!(fields.floats.as_deref().unwrap(), &[2., -1., 2.]);
    a.world_mut().human_mut(player).unwrap().set_car(None);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn car_calm_checks_order_without_contact_and_finishes_before_car_getspeed() {
    let mut a = Actors::open(
        "placement-calm",
        "dim_flt 3\nfindactor 2,\"sedan\"\ncar_calm 1\ncar_calm 2\ncar_getspeed 2,0\ncommandblock 0\n\
         commandblock 1\niscarusable 2,1\ncar_calm 2\ncar_getspeed 2,2\ncommandblock 0",
    );
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [8., 0., 0.]);
    let state = a.world_mut().car_mut(car).unwrap();
    state.set_script_speed_mps(10.0);
    state.set_test_motor_energy(0.0);
    state.set_detail_flags(0x301).unwrap();
    a.advance(1);
    assert_eq!(a.fields().floats.as_deref().unwrap()[0], 36.0);
    assert_eq!(
        a.world().car(car).unwrap().session_handles().calm_report,
        None
    );
    a.world_mut()
        .car_mut(car)
        .unwrap()
        .set_test_roadworthy_powertrain();
    a.advance(1);
    assert_eq!(a.fields().floats.as_deref().unwrap(), &[36.0, 0.0, 0.0]);
    let state = a.world().car(car).unwrap();
    assert_eq!(state.script_speed_mps(), 0.0);
    assert_eq!(state.detail_flags(), Some(0x301));
    let report = state.session_handles().calm_report.unwrap();
    assert!(report.calm);
    assert_eq!(report.ticks, 1);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn placed_car_keeps_motion_and_locks_but_rebuilds_entry_and_dynamic_collisions() {
    use crate::using_object::UsingObjectId;
    let mut a = Actors::open(
        "placement-car",
        "findactor 2,\"sedan\"\ndim_frm 1\nfindframe 0,\"destination\"\n\
         car_lock 2,1\ncar_disable_uo 2,0,0\ncar_enableus 2,0\nactor_setpos 2,0\ncommandblock 0\n\
         commandblock 1\ncar_enableus 2,0\nactor_setdir 2,0\ncommandblock 0\n\
         commandblock 1\ncar_disable_uo 2,0,0\ncar_enableus 2,0\nactorupdateplacement 2\ncommandblock 0",
    );
    let (car, frame) = scene_actors::add_car(&mut a.session, a.scene, [8., 0., 0.]);
    let agent = a.agent;
    let vehicle = a.world_mut().car_mut(car).unwrap();
    vehicle.claim_seat(2, agent).unwrap();
    vehicle.set_drive_motion(-0.25, [1., 0., 0.]).unwrap();
    a.advance(1);
    let destination = [13., 0., 9.];
    assert_eq!(
        a.session.arena.frame_world_position(frame).unwrap(),
        destination
    );
    assert_eq!(a.world().state(car).unwrap().pos(), destination);
    let vehicle = a.world().car(car).unwrap();
    assert_eq!(vehicle.drive_position().unwrap(), destination);
    assert_eq!(vehicle.placement_velocity(), [-0.25, 0., 0.]);
    assert_eq!(vehicle.script_speed_mps(), -0.25);
    assert_eq!(vehicle.car_lock_count(), Some(1));
    assert_eq!(vehicle.seat_owner(2), Some(agent));
    assert_eq!(vehicle.enter_protect_flag(), Some(false));
    assert!(vehicle.seat_enabled(0) && vehicle.seat_enabled(31));
    let seat = |seat, as_driver| UsingObjectId::CarSeat {
        actor: car,
        seat,
        as_driver,
    };
    let expected = [
        seat(2, false),
        seat(1, false),
        seat(1, true),
        seat(0, false),
    ];
    assert_eq!(vehicle.session_handles().using_objects, expected);
    assert_eq!(
        a.session
            .using_object
            .objects()
            .iter()
            .map(|entry| entry.object)
            .collect::<Vec<_>>(),
        expected
    );
    assert!(vehicle.dynamic_colls_on() && vehicle.dynamic_colls_unknown());
    assert_eq!(vehicle.session_handles().dyn_colls.len(), 2);
    assert!(vehicle
        .session_handles()
        .dyn_coll_objects
        .iter()
        .all(|object| object.in_cell() && object.sphere_pos == destination));

    // At exactly 0.3 m/s the gate opens but no seat objects are offered.
    // The local lateral velocity turns with the body. Speed is unchanged.
    let aim = FrameKey(a.fields().get_frame_reg(0).unwrap().identity());
    a.session
        .arena
        .set_frame_position(aim, [18., 0., 9.])
        .unwrap();
    a.world_mut()
        .car_mut(car)
        .unwrap()
        .set_drive_motion(0.3, [1., 0., 0.])
        .unwrap();
    a.advance(1);
    let dir = a.world().state(car).unwrap().dir();
    assert!((dir[0] - 1.).abs() < 1e-5 && dir[1].abs() < 1e-5 && dir[2].abs() < 1e-5);
    let vehicle = a.world().car(car).unwrap();
    assert_eq!(vehicle.enter_protect_flag(), Some(false));
    assert!(vehicle.session_handles().using_objects.is_empty());
    assert!(a.session.using_object.objects().is_empty());
    assert_eq!(vehicle.script_speed_mps(), 0.3);
    let velocity = vehicle.placement_velocity();
    assert!(
        velocity[0].abs() < 1e-5 && velocity[1].abs() < 1e-5 && (velocity[2] + 0.3).abs() < 1e-5
    );

    // Reading the frame back does not run the reset a third time.
    a.session
        .arena
        .set_frame_position(frame, [5., 1., 7.])
        .unwrap();
    a.session
        .arena
        .set_frame_direction(frame, [0., 0., 1.], 0.)
        .unwrap();
    a.advance(1);
    let actor = a.world().state(car).unwrap();
    assert_eq!((actor.pos(), actor.dir()), ([5., 1., 7.], [0., 0., 1.]));
    let vehicle = a.world().car(car).unwrap();
    assert_eq!(vehicle.drive_position().unwrap(), destination);
    assert_eq!(vehicle.placement_velocity(), velocity);
    assert_eq!(vehicle.enter_protect_flag(), Some(true));
    assert!(!vehicle.seat_enabled(0));
    assert_eq!(vehicle.car_lock_count(), Some(1));
    assert_eq!(vehicle.seat_owner(2), Some(agent));
    assert!(vehicle
        .session_handles()
        .dyn_coll_objects
        .iter()
        .all(|object| object.in_cell() && object.sphere_pos == destination));
    a.world_mut().car_mut(car).unwrap().release_seat(agent);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn actor_setpos_consumes_live_wheel_travel_only_after_game_init_has_established_it() {
    use crate::game_collision::DynamicCollisionGrid;
    use crate::human_actor::ACTOR_CAR;
    use crate::mission_load_session::game_tick::tests::spawn_dummy_actor;
    let mut a = Actors::open(
        "placement-wheels",
        "findactor 2,\"sedan\"\ndim_frm 1\nfindframe 0,\"destination\"\n\
         actor_setpos 2,0\ncommandblock 0\ncommandblock 1\nactor_setpos 2,0\ncommandblock 0",
    );
    a.session
        .collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -100.,
            min_z: -100.,
            cell_size_x: 10.,
            cell_size_z: 10.,
            width: 20,
            height: 20,
        });
    let (car, frame) = spawn_dummy_actor(
        &mut a.session,
        a.scene,
        ACTOR_CAR,
        [8., 0., 0.],
        [0., 0., 1.],
    );
    a.session
        .arena
        .set_frame_name(frame, Some(b"sedan"))
        .unwrap();
    let wheel = a.session.arena.create_dummy_frame().unwrap();
    a.session.arena.link_frame(wheel, Some(frame), 0).unwrap();
    a.session
        .arena
        .set_frame_position(wheel, [1., 0.5, 0.])
        .unwrap();
    a.session.arena.set_frame_on(wheel, 0).unwrap();
    let world = &mut a.session.loader.as_mut().unwrap().content.actors.world;
    let (state, services) = world.car_and_services_mut(car).unwrap();
    state.install_placement_test_wheel(services, &mut a.session.arena, wheel);
    a.session.car_game_init_in_session(a.scene, car).unwrap();
    assert!(a.session.arena.graph.frame_is_on(wheel).unwrap());
    a.advance(1);
    assert_eq!(
        a.session.arena.frame_world_position(wheel).unwrap(),
        [14., 0.5, 9.]
    );
    let (state, services) = a.world_mut().car_and_services_mut(car).unwrap();
    state.start_test_wheel_roll(services);
    a.advance(1);
    let (state, services) = a.world_mut().car_and_services_mut(car).unwrap();
    // A second reset consumes the accumulated displacement without
    // overwriting the old phase. 0.75 - 0.25 / 0.5 = 0.25 radians.
    assert_eq!(state.remove_placement_test_wheel(services), 0.25);
    a.session.arena.link_frame(wheel, None, 0).unwrap();
    a.session.arena.release(wheel).unwrap();
    a.session.car_game_done_in_session(car).unwrap();
    a.finish();
}

#[test]
fn car_calm_skips_a_dead_car_before_dereferencing_its_stale_frame() {
    let mut a = Actors::open(
        "placement-calm-stale",
        "findactor 2,\"sedan\"\ncommandblock 0\ncommandblock 1\ncar_calm 2\ncommandblock 0\n\
         commandblock 1\ncar_calm 2\nactorupdateplacement 2\ncommandblock 0",
    );
    let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [8., 0., 0.]);
    a.advance(1);
    let state = a.world_mut().car_mut(car).unwrap();
    state.set_test_roadworthy_powertrain();
    state.set_script_speed_mps(7.5);
    a.world_mut().set_actor_dead(car, true).unwrap();
    let live = a.world().state(car).unwrap().frame_id().unwrap();
    *a.world_mut().actor_frame_mut(car).unwrap() =
        Some(FrameReferenceId::from_existing(live.identity()));
    a.advance(1);
    assert_eq!(a.world().car(car).unwrap().script_speed_mps(), 7.5);
    a.world_mut().set_actor_dead(car, false).unwrap();
    assert_eq!(a.tick().newly_isolated_actors, 1);
    let failure = &a.state.frontiers[0];
    assert_eq!((failure.opcode, failure.program_counter), (Some(315), 10));
    assert!(
        failure.reason.contains("stale script vehicle frame"),
        "{failure:?}"
    );
    let vehicle = a.world().car(car).unwrap();
    assert_eq!(vehicle.script_speed_mps(), 7.5);
    assert_eq!(vehicle.session_handles().calm_report, None);
    *a.world_mut().actor_frame_mut(car).unwrap() = Some(live);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}
