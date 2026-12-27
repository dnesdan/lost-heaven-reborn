use super::control_actions::{run_global, with_global};
use super::*;
use crate::sledovacka::{
    SledovackaStatus, DRIVER_STATE_REVERSE_TO_NODE, SLEDF_BOKOVKA, SLEDF_MOVE_BACKWARDS,
    SLEDF_ROADS, SLEDOVACKA_RADAR_COLOR, VEHDETAIL_BODY_COLLS_EACH_STEP, VEHDETAIL_WHEEL_RAYS,
};

fn add_drive_car(a: &mut Actors, pos: [f32; 3]) -> (ActorReferenceId, FrameKey) {
    let (car, frame) = scene_actors::add_car(&mut a.session, a.scene, pos);
    a.world_mut().car_mut(car).unwrap().set_test_analog_brake();
    (car, frame)
}

fn walker_or_driver(a: &mut Actors, car: ActorReferenceId, driving: bool) {
    let agent = a.agent;
    if driving {
        a.world_mut()
            .car_mut(car)
            .unwrap()
            .claim_seat(0, agent)
            .unwrap();
        assert!(a
            .world_mut()
            .human_mut(agent)
            .unwrap()
            .apply_intern_use_car(car, 0, 3));
    } else {
        a.world_mut().car_mut(car).unwrap().release_seat(agent);
        assert!(a
            .world_mut()
            .human_mut(agent)
            .unwrap()
            .apply_intern_from_car(true, true));
    }
}

include!("drive_lifecycle_tests.rs");

#[test]
fn hunt_reuses_the_live_chase_and_failure_keeps_the_pc_for_one_more_poll() {
    let mut a = Actors::open(
        "npc-hunt",
        "findactor 2,\"sedan\"\nentity_car_hunt 2,0,BoKoVkA,3,0.2\nsetnoanimhit 1,1\ncommandblock 0",
    );
    let (car, _) = add_drive_car(&mut a, [0.0, 0.0, 30.0]);
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 5);
    assert_eq!(a.entity().game_init_state().command_state, 1);
    let chase = a.session.sledovacka.elements();
    assert_eq!(chase.len(), 1);
    assert_eq!(chase[0].car, car);
    assert_eq!(chase[0].target, Some(a.leader));
    assert_eq!(chase[0].driver.ignored_target, Some(a.leader));
    assert_eq!(
        chase[0].flags & (SLEDF_ROADS | SLEDF_BOKOVKA),
        SLEDF_ROADS | SLEDF_BOKOVKA
    );
    assert_eq!(chase[0].limit, 15_000_000.0);
    assert_eq!(chase[0].driver.power_factor, 1.0);
    let vehicle = a.world().car(car).unwrap();
    let (axis, locked, _, _) = vehicle.script_drive_state();
    assert_eq!(axis, VEHDETAIL_BODY_COLLS_EACH_STEP | VEHDETAIL_WHEEL_RAYS);
    assert!(locked && vehicle.drive_engine_on().unwrap());
    let radar = a.session.indicators.as_ref().unwrap().radar_cars();
    assert_eq!(radar.len(), 1);
    assert_eq!(
        (radar[0].car, radar[0].color),
        (car, SLEDOVACKA_RADAR_COLOR)
    );
    assert!(a
        .session
        .sledovacka
        .set_action_status(car, SledovackaStatus::NoEnergy));
    a.advance(2);
    assert_eq!(a.session.sledovacka.elements().len(), 1);
    assert_eq!(a.fields().program_counter(), 5);
    assert!(a
        .session
        .sledovacka
        .set_action_status(car, SledovackaStatus::Failed));
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 5);
    assert_eq!(a.entity().game_init_state().command_state, 1);
    assert!(a.session.sledovacka.elements().is_empty());
    assert_eq!(
        a.world().car(car).unwrap().script_drive_state(),
        (0, false, true, 1.0)
    );
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 6);
    assert_eq!(a.entity().game_init_state().command_state, 0);
    assert!(!a.human().no_anim_hit());
    a.advance(1);
    assert!(a.human().no_anim_hit());
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn hunt_near_a_visible_stationary_target_completes_in_the_same_block() {
    let mut a = Actors::open(
        "npc-hunt-near",
        "findactor 2,\"sedan\"\nenemy_car_hunt 2,0\nsetnoanimhit 1,1\ncommandblock 0",
    );
    let (car, _) = add_drive_car(&mut a, [0.0; 3]);
    a.advance(1);
    assert!(a.human().no_anim_hit());
    assert!(a.session.sledovacka.elements().is_empty());
    let vehicle = a.world().car(car).unwrap();
    assert!(vehicle.drive_engine_on().unwrap());
    let (axis, locked, _, limit) = vehicle.script_drive_state();
    assert_eq!((axis, locked, limit), (0, false, 1.0));
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn moveto_skips_a_different_car_then_uses_the_last_option_and_the_live_frame() {
    let mut a = Actors::open(
        "npc-moveto",
        "findactor 2,\"sedan\"\ndim_frm 1\nfindframe 0,\"destination\"\n\
         entity_car_moveto 2,0,stop\ncommandblock 0\n\
         commandblock 1\nenemy_car_moveto 2,0,natvrdo,StOpVzAd\nentity_stop",
    );
    let (car, frame) = add_drive_car(&mut a, [1.0, 0.0, 3.0]);
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 9);
    assert!(a.session.sledovacka.elements().is_empty());
    walker_or_driver(&mut a, car, true);
    let start = a.session.arena.frame_world_position(frame).unwrap();
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 10);
    let entry = &a.session.sledovacka.elements()[0];
    assert_eq!(entry.flags, SLEDF_MOVE_BACKWARDS);
    assert_eq!(entry.driver.state, DRIVER_STATE_REVERSE_TO_NODE);
    assert_eq!(entry.driver.end_speed, 0.0);
    assert_eq!(entry.driver.next_node, 1);
    assert_eq!(entry.driver.path.len(), 2);
    assert_eq!(entry.driver.path[0].pos[0], start);
    assert_eq!(entry.driver.path[1].pos[0], [13.0, 0.0, 9.0]);
    a.advance(1);
    assert_eq!(a.session.sledovacka.elements().len(), 1);
    assert!(a
        .session
        .sledovacka
        .set_action_status(car, SledovackaStatus::Done));
    a.advance(1);
    assert_eq!(a.fields().program_counter(), 11);
    assert!(a.session.sledovacka.elements().is_empty());
    assert_eq!(a.entity().game_init_state().command_state, 0);
    walker_or_driver(&mut a, car, false);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn reverse_moveto_updates_the_live_car_and_stops_at_the_last_node() {
    let mut a = Actors::open(
        "npc-moveto-reverse",
        "findactor 2,\"sedan\"\ndim_frm 1\nfindframe 0,\"destination\"\n\
         entity_car_moveto 2,0,stopvzad\nsetnoanimhit 1,1\ncommandblock 0",
    );
    let (car, frame) = add_drive_car(&mut a, [13.0, 0.0, 15.0]);
    walker_or_driver(&mut a, car, true);
    a.advance(4);
    assert_eq!(a.fields().program_counter(), 7);
    let moving = a.session.arena.frame_world_position(frame).unwrap();
    assert!((11.0..15.0).contains(&moving[2]));
    assert!(a.world().car(car).unwrap().script_speed_mps() < 0.0);
    for _ in 0..80 {
        a.advance(1);
        if a.session.sledovacka.elements().is_empty() {
            break;
        }
    }
    assert!(a.session.sledovacka.elements().is_empty());
    assert_eq!(a.entity().game_init_state().command_state, 0);
    assert_eq!(a.fields().program_counter(), 8);
    let stopped = a.session.arena.frame_world_position(frame).unwrap();
    assert!((9.0..=11.0).contains(&stopped[2]), "{stopped:?}");
    assert_eq!(a.world().state(car).unwrap().pos(), stopped);
    let vehicle = a.world().car(car).unwrap();
    assert_eq!(vehicle.drive_position().unwrap(), stopped);
    assert_eq!(vehicle.script_speed_mps(), 0.0);
    let colliders = &vehicle.session_handles().dyn_coll_objects;
    assert!(!colliders.is_empty());
    assert!(colliders
        .iter()
        .all(|obj| obj.in_cell() && obj.sphere_pos == stopped));
    a.advance(1);
    assert!(a.human().no_anim_hit());
    walker_or_driver(&mut a, car, false);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn distant_hunt_retries_a_missing_route_and_reacquires_the_target_in_sight() {
    use crate::road_network::{encode_road_network, RoadLink, RoadNetwork, ROAD_LINK_SIZE};
    let mut a = Actors::open_with_setup(
        "npc-hunt-retry",
        "findactor 2,\"sedan\"\nentity_car_hunt 2,0\nsetnoanimhit 1,1\ncommandblock 0",
        |fixture| {
            let roads = RoadNetwork {
                nodes: Vec::new(),
                links: vec![RoadLink { bytes: [0; ROAD_LINK_SIZE] }],
            };
            fixture.write("missions/mise07/road.bin", &encode_road_network(&roads));
        },
    );
    let (car, _) = add_drive_car(&mut a, [6.0, 0.0, -18.0]);
    a.place(a.leader, [6.0, 0.0, 150.0]);
    a.advance(10);
    let order = &a.session.sledovacka.elements()[0];
    assert_eq!(order.status, 0);
    assert_ne!(order.flags & SLEDF_ROADS, 0);
    assert!(order.driver.path.is_empty());
    assert_eq!((order.driver.next_node, order.limit2, order.timer), (1, -1.0, 51));
    assert_eq!(a.fields().program_counter(), 5);
    assert!(!a.human().no_anim_hit());
    a.place(a.leader, [6.0, 0.0, 0.0]);
    a.advance(5);
    let order = &a.session.sledovacka.elements()[0];
    assert_ne!(order.flags & crate::sledovacka::SLEDF_STRAIGHT, 0);
    assert_eq!(order.driver.path.len(), 2);
    assert!(a.state.frontiers.is_empty());
    a.release();
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn hunt_rechecks_the_moving_target_after_the_sight_delay_and_finishes() {
    let mut a = Actors::open(
        "npc-hunt-straight",
        "findactor 2,\"sedan\"\nentity_car_hunt 2,0\nsetnoanimhit 1,1\ncommandblock 0",
    );
    let start = [6.0, 0.0, -18.0];
    let (car, frame) = add_drive_car(&mut a, start);
    let collider_row = |a: &Actors| {
        let body = &a
            .world()
            .car(car)
            .unwrap()
            .session_handles()
            .dyn_coll_objects[0];
        a.session.collision.dynamic_cell(body).unwrap().y
    };
    assert_eq!(collider_row(&a), 8);
    a.advance(4);
    assert_eq!(a.session.sledovacka.elements()[0].timer2, 200);
    assert_eq!(a.session.arena.frame_world_position(frame).unwrap(), start);
    a.advance(1);
    let entry = &a.session.sledovacka.elements()[0];
    assert_ne!(entry.flags & crate::sledovacka::SLEDF_STRAIGHT, 0);
    assert_eq!(entry.chased, Some(a.leader));
    assert_eq!(entry.driver.path[1].pos[0][2], 0.0);
    a.place(a.leader, [6.0, 0.0, 5.0]);
    a.advance(1);
    assert_eq!(
        a.session.sledovacka.elements()[0].driver.path[1].pos[0][2],
        5.0
    );
    assert!(a.world().car(car).unwrap().script_speed_mps() > 0.0);
    for _ in 0..120 {
        a.advance(1);
        if a.human().no_anim_hit() {
            break;
        }
    }
    assert!(a.human().no_anim_hit());
    assert!(a.session.sledovacka.elements().is_empty());
    let stopped = a.session.arena.frame_world_position(frame).unwrap();
    assert!(stopped[2] > -3.0 && stopped[2] < 5.0, "{stopped:?}");
    assert!(collider_row(&a) > 8);
    assert_eq!(a.world().car(car).unwrap().script_speed_mps(), 0.0);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn dead_driver_removes_the_chase_and_returns_from_the_live_issuers_death_event() {
    let mut a = Actors::open(
        "npc-hunt-dead-driver",
        "dim_flt 667\nfindactor 2,\"sedan\"\nentity_car_hunt 2,1\nsetnoanimhit 1,1\nend\nevent death\nreturn",
    );
    let driver = a.leader;
    let (car, _) = add_drive_car(&mut a, [0.0, 0.0, -22.0]);
    a.world_mut()
        .car_mut(car)
        .unwrap()
        .claim_seat(0, driver)
        .unwrap();
    assert!(a
        .world_mut()
        .human_mut(driver)
        .unwrap()
        .apply_intern_use_car(car, 0, 3));
    a.advance(1);
    a.world_mut().set_actor_dead(driver, true).unwrap();
    a.advance(1);
    assert_eq!(
        a.session.sledovacka.elements()[0].status,
        SledovackaStatus::DriverDead as i32
    );
    a.advance(1);
    assert!(a.session.sledovacka.elements().is_empty());
    assert_eq!(a.fields().program_counter(), 7);
    assert!(a.fields().gosub_stack.is_empty());
    assert_eq!(a.fields().get_float_reg(666), 2.0);
    assert_eq!(a.entity().game_init_state().command_state, 0);
    assert!(!a.human().no_anim_hit());
    assert!(a.world().actor_dead(a.agent).unwrap());
    assert_eq!(a.energy(a.agent), 100.0);
    a.advance(3);
    assert_eq!(a.fields().program_counter(), 7);
    assert!(!a.human().no_anim_hit());
    a.world_mut().set_actor_dead(driver, false).unwrap();
    a.world_mut().car_mut(car).unwrap().release_seat(driver);
    assert!(a
        .world_mut()
        .human_mut(driver)
        .unwrap()
        .apply_intern_from_car(true, true));
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn releasing_a_running_hunt_clears_the_radar_and_restores_the_car() {
    let mut a = Actors::open(
        "npc-hunt-release",
        "findactor 2,\"sedan\"\nentity_car_hunt 2,0\ncommandblock 0",
    );
    let (car, _) = add_drive_car(&mut a, [6.0, 0.0, -18.0]);
    a.advance(8);
    assert!(a.world().car(car).unwrap().script_speed_mps() > 0.0);
    assert_eq!(
        a.session.sledovacka.elements()[0].script_owner,
        Some(a.agent)
    );
    a.release();
    assert!(a.session.sledovacka.elements().is_empty());
    assert!(a
        .session
        .indicators
        .as_ref()
        .unwrap()
        .radar_cars()
        .is_empty());
    assert_eq!(a.entity().game_init_state().command_state, 0);
    let vehicle = a.world().car(car).unwrap();
    let (axis, locked, _, cut_time) = vehicle.script_drive_state();
    assert_eq!((axis, locked, cut_time), (0, false, 1.0));
    assert_eq!(vehicle.script_speed_mps(), 0.0);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn forward_moveto_needs_a_route_and_reaches_the_frame_on_the_same_road() {
    use crate::road_network::{encode_road_network, RoadLink, RoadNetwork, ROAD_LINK_SIZE};
    use crate::sledovacka::{SLEDF_MOVE_ROADS, SLEDF_NATVRDO};
    let order = "findactor 2,\"sedan\"\ndim_frm 1\nfindframe 0,\"destination\"\n\
                 enemy_car_moveto 2,0,natvrdo\nsetnoanimhit 1,1\ncommandblock 0";
    let start = [13.0, 0.0, 0.0];
    let mut a = Actors::open("npc-moveto-no-network", order);
    let (car, _) = add_drive_car(&mut a, start);
    walker_or_driver(&mut a, car, true);
    assert_eq!(a.tick().newly_isolated_actors, 1);
    assert_eq!(a.state.frontiers[0].opcode, Some(0x100e));
    assert!(a.state.frontiers[0].reason.contains("road network"));
    assert!(!a.human().no_anim_hit());
    assert_eq!(
        a.session.sledovacka.elements()[0].script_owner,
        Some(a.agent)
    );
    a.release();
    assert!(a.session.sledovacka.elements().is_empty());
    walker_or_driver(&mut a, car, false);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();

    // Both endpoints are nearest the same link. A direct start/end pair
    // does not traverse any crossings.
    let mut a = Actors::open_with_setup("npc-moveto-forward", order, |fixture| {
        let mut link = RoadLink {
            bytes: [0; ROAD_LINK_SIZE],
        };
        link.bytes[..4].copy_from_slice(&13.0f32.to_le_bytes());
        link.bytes[8..12].copy_from_slice(&5.0f32.to_le_bytes());
        let roads = RoadNetwork {
            nodes: Vec::new(),
            links: vec![link],
        };
        fixture.write("missions/mise07/road.bin", &encode_road_network(&roads));
    });
    let (car, frame) = add_drive_car(&mut a, start);
    walker_or_driver(&mut a, car, true);
    a.advance(1);
    let element = &a.session.sledovacka.elements()[0];
    assert_eq!(element.flags, SLEDF_MOVE_ROADS | SLEDF_NATVRDO);
    assert_eq!(element.driver.end_speed, 1000.0);
    assert_eq!(element.driver.path.len(), 2);
    assert_eq!(element.driver.path[1].distance[0], 9.0);
    for _ in 0..100 {
        a.advance(1);
        if a.human().no_anim_hit() {
            break;
        }
    }
    assert!(a.human().no_anim_hit());
    assert!(a.session.sledovacka.elements().is_empty());
    let stopped = a.session.arena.frame_world_position(frame).unwrap();
    assert!((7.5..=9.0).contains(&stopped[2]), "{stopped:?}");
    walker_or_driver(&mut a, car, false);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}

#[test]
fn dead_fire_target_closes_only_the_shooters_owned_window_without_a_shot() {
    let mut a = Actors::open(
        "npc-dead-fire-window",
        "human_addweapon 1,8,2,2\nentity_action_fire 0,10\nentity_wait\nsetnoanimhit 1,1\ncommandblock 0",
    );
    a.session.definition_tables = synthetic_firearm(40.0);
    let (agent, leader) = (a.agent, a.leader);
    let (car, _) = add_drive_car(&mut a, [0.0; 3]);
    walker_or_driver(&mut a, car, true);
    let vehicle = a.world_mut().car_mut(car).unwrap();
    vehicle.open_window(0, true).unwrap();
    vehicle.open_window(1, true).unwrap();
    a.world_mut().set_actor_dead(leader, true).unwrap();
    a.world_mut()
        .state_mut_inner(leader)
        .unwrap()
        .set_alive(false);
    a.world_mut()
        .human_mut(agent)
        .unwrap()
        .runtime
        .pose_neck_dir = [1.0, 0.0, 0.0];
    a.advance(1);
    assert!(a.entity().game_init_state().action_manager.is_empty());
    assert_eq!(a.ammo(), (2, 2));
    assert_eq!(a.human().runtime.pose_neck_dir, [0.0, 0.0, 1.0]);
    assert!(!a.human().aimed() && !a.human().fire_held());
    assert!(a.session.gameplay_tick.ballistics_fx.tracers.is_empty());
    let vehicle = a.world().car(car).unwrap();
    assert!(!vehicle.is_window_open(0).unwrap());
    assert!(vehicle.is_window_open(1).unwrap());
    a.advance(3);
    assert!(a.human().no_anim_hit());
    walker_or_driver(&mut a, car, false);
    scene_actors::remove_car(&mut a.session, car);
    a.finish();
}
