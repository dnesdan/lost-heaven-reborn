use super::*;
use crate::game_collision::{DynamicCollisionGrid, DynamicCollisionKey};
use crate::mission_load_session::collision_response::{high_ledge, quarter_grade};
use crate::native_precision::Pc24PrecisionState;

fn pedestrian_grid(a: &mut Actors) {
    a.session
        .collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -12.,
            min_z: -12.,
            cell_size_x: 1.,
            cell_size_z: 1.,
            width: 26,
            height: 26,
        });
}

fn locked_leaf(a: &mut Actors, hinge: [f32; 3], width: f32) -> ActorReferenceId {
    let leaf = Pc24PrecisionState::run_owner(
        &mut a.session,
        |s| &mut s.precision,
        |s| scene_actors::add_leaf(s, hinge, width),
    );
    a.world_mut().set_door_locked(leaf, true).unwrap();
    leaf
}

fn open_leaf(a: &mut Actors, leaf: ActorReferenceId) {
    a.world_mut().set_door_locked(leaf, false).unwrap();
    Pc24PrecisionState::run_owner(
        &mut a.session,
        |s| &mut s.precision,
        |s| {
            let world = &mut s.loader.as_mut().unwrap().content.actors.world;
            world
                .door_set_open_pose(&mut s.arena, &mut s.collision, leaf, 100.)
                .unwrap();
        },
    );
}

fn assert_clear_step(a: &mut Actors, from: [f32; 3]) -> [f32; 3] {
    let to = a.position();
    assert!(
        (to[0] - from[0]).hypot(to[2] - from[2]) <= 0.2501,
        "{from:?} -> {to:?}"
    );
    assert_eq!(
        a.session.on_foot_dynamic_hit(a.agent, from, to).unwrap(),
        None
    );
    assert!(a.session.collision.next_coll_owners().is_empty());
    assert!(a.entity().game_init_state().ghost.actors.is_empty());
    to
}

#[test]
fn web_ingress_follows_the_grade_but_rejects_a_single_high_step() {
    for ledge in [false, true] {
        let mut a = open(
            "npc-web-grade",
            "enemy_move 2,run\nenemy_wait\nenemy_stop",
            &[(1, [0., 0.75, 3.]), (2, [0., 1., 4.])],
            &[(0, 1, 2)],
        );
        if ledge {
            a.session.collision = high_ledge();
            a.advance(24);
            assert_eq!(a.position(), [0.; 3]);
            assert_eq!(a.human().velocity(), [0.; 3]);
            assert_eq!(a.fields().program_counter(), 5);
            assert!(!a.entity().game_init_state().action_manager.is_empty());
        }
        a.session.collision = quarter_grade();
        let mut strides = 0;
        for _ in 0..32 {
            let before = a.position();
            a.advance(1);
            let [x, y, z] = a.position();
            assert_eq!(x, 0.);
            assert!((y - z * 0.25).abs() < 0.0001);
            assert!(z >= before[2] && z - before[2] <= 0.2501);
            strides += usize::from(z > before[2]);
            assert_eq!(a.fields().program_counter(), 5);
            if a.entity().game_init_state().action_manager.is_empty() {
                break;
            }
        }
        assert_eq!(strides, 16);
        let [_, y, z] = a.position();
        assert_eq!(z, 4.);
        assert!((y - 1.).abs() < 0.0001);
        assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
        assert!(a.entity().game_init_state().action_manager.is_empty());
        a.advance(1);
        assert_eq!(a.fields().program_counter(), 6);
        a.finish();
    }
}

#[test]
fn move_remembers_multiple_failed_connections_and_rechecks_a_reopened_one() {
    for reopen in [false, true] {
        // A-B-T, A-C-T, A-D-T in increasing cost order. The first two
        // departures hit distinct locked leaves before their midpoints.
        let mut a = open(
            "npc-three-branches",
            "enemy_move 5,run\nenemy_wait\nenemy_stop",
            &[
                (4, [-5., 0., 0.]),
                (1, [0.; 3]),
                (2, [0., 0., 4.]),
                (5, [0., 0., 8.]),
                (3, [4., 0., 0.]),
            ],
            &[
                (1, 2, 2),
                (2, 3, 2),
                (1, 4, 2),
                (4, 3, 2),
                (1, 0, 2),
                (0, 3, 2),
            ],
        );
        pedestrian_grid(&mut a);
        let first = locked_leaf(&mut a, [-0.75, 0., 1.5], 1.5);
        let second = locked_leaf(&mut a, [1.5, 0., 0.], 1.);
        for (actor, to) in [(first, [0., 0., 4.]), (second, [4., 0., 0.])] {
            assert_eq!(
                a.session.on_foot_dynamic_hit(a.agent, [0.; 3], to).unwrap(),
                Some(DynamicCollisionKey::Actor { actor, slot: 0 })
            );
        }
        let mut visited_b = false;
        let mut visited_d = false;
        let mut tried_second = false;
        for _ in 0..132 {
            let from = a.position();
            a.advance(1);
            let [x, _, z] = assert_clear_step(&mut a, from);
            assert_eq!(a.fields().program_counter(), 5);
            let init = a.entity().game_init_state();
            assert_eq!(init.action_manager.uid, 1);
            let route = &init.action_manager.script_route;
            if init.action_manager.is_empty() {
                assert!(route.blocked.is_empty());
                assert_eq!(route.previous, None);
                break;
            }
            if !tried_second && x > 0.5 && init.walk_retry_time > 0 {
                assert_eq!(route.blocked, [(1, 2)]);
                tried_second = true;
                if reopen {
                    open_leaf(&mut a, first);
                }
            }
            if x == -5. && z == 0. {
                visited_d = true;
                assert_eq!(
                    a.entity()
                        .game_init_state()
                        .action_manager
                        .script_route
                        .blocked,
                    [(1, 2), (1, 4)]
                );
            }
            if x == 0. && z == 4. {
                visited_b = true;
                assert_eq!(
                    a.entity()
                        .game_init_state()
                        .action_manager
                        .script_route
                        .blocked,
                    [(1, 4)]
                );
            }
        }
        assert!(tried_second);
        assert_eq!(visited_d, !reopen);
        assert_eq!(visited_b, reopen);
        let [x, _, z] = a.position();
        assert!(x.hypot(z - 8.) <= 0.001);
        assert!(a.entity().game_init_state().action_manager.is_empty());
        let web = a.session.navigation.web_path().unwrap();
        for slot in 0..3 {
            assert_eq!(web.node(1).unwrap().connection(slot).unwrap().flags(), 2);
        }
        a.advance(1);
        assert_eq!(a.fields().program_counter(), 6);
        a.finish();
    }
}

#[test]
fn near_entry_needs_both_authored_reach_and_a_passable_diagonal() {
    for (width, obstructed, shortcut) in [
        (0u16, true, false),
        (0, false, false),
        (50, true, false),
        (50, false, true),
    ] {
        let mut a = Actors::open_with_setup(
            "npc-web-near-entry",
            "enemy_move 2,run\nenemy_wait\nenemy_stop",
            |fixture| {
                let mut bytes =
                    script_web(&[(1, [0.49, 0., 0.]), (2, [0.49, 0., 4.])], &[(0, 1, 2)]);
                bytes[8 + 0x10..8 + 0x12].copy_from_slice(&width.to_le_bytes());
                fixture.write("missions/mise07/check.bin", &bytes);
            },
        );
        pedestrian_grid(&mut a);
        let goal = [0.49, 0., 4.];
        if obstructed {
            let leaf = locked_leaf(&mut a, [-1.45, 0., 0.56], 1.50);
            assert_eq!(
                a.session
                    .on_foot_dynamic_hit(a.agent, [0.; 3], goal)
                    .unwrap(),
                Some(DynamicCollisionKey::Actor {
                    actor: leaf,
                    slot: 0
                })
            );
        }
        for tick in 0..24 {
            let from = a.position();
            a.advance(1);
            let to = assert_clear_step(&mut a, from);
            if tick == 0 {
                if shortcut {
                    assert!(to[2] > 0.2);
                } else {
                    assert_eq!(to, [0.25, 0., 0.]);
                }
            }
            if !shortcut && tick == 1 {
                assert_eq!(to, [0.49, 0., 0.]);
            }
            assert_eq!(a.entity().game_init_state().action_manager.uid, 1);
            assert_eq!(a.fields().program_counter(), 5);
            if a.entity().game_init_state().action_manager.is_empty() {
                break;
            }
        }
        let [x, _, z] = a.position();
        assert!((x - goal[0]).hypot(z - goal[2]) <= 0.001);
        assert!(a.entity().game_init_state().action_manager.is_empty());
        a.finish();
    }
}

#[test]
fn move_skirts_a_centred_bystander_after_no_detour_but_keeps_an_occupied_goal() {
    for z in [2., 4.] {
        let mut a = open(
            "npc-web-no-detour",
            "enemy_move 2,run\nenemy_wait\nenemy_stop",
            &[(1, [0.; 3]), (2, [0., 0., 4.])],
            &[(0, 1, 2)],
        );
        pedestrian_grid(&mut a);
        let blocker = a.leader;
        let frame = a.frame(blocker);
        let fixed = [0., 0., z];
        a.place(blocker, fixed);
        add_pedestrian_collisions(&mut a, blocker);
        let mut retried = false;
        let mut sidestepped = false;
        for _ in 0..72 {
            let from = a.position();
            a.advance(1);
            let to = assert_clear_step(&mut a, from);
            assert_eq!(a.fields().program_counter(), 5);
            let init = a.entity().game_init_state();
            assert_eq!(init.action_manager.uid, 1);
            retried |= init.walk_retry_time >= 500;
            if to[0] != 0. {
                assert!(retried);
                sidestepped = true;
            }
            if init.action_manager.is_empty() {
                break;
            }
        }
        assert!(retried);
        assert_eq!(a.session.arena.frame_world_position(frame).unwrap(), fixed);
        let [x, _, end] = a.position();
        if z == 2. {
            assert!(sidestepped);
            assert!(x.hypot(end - 4.) <= 0.001);
            assert!(a.entity().game_init_state().action_manager.is_empty());
        } else {
            assert!(!sidestepped);
            assert!(end < 3.5);
            assert_eq!(a.human().velocity(), [0.; 3]);
            assert!(!a.entity().game_init_state().action_manager.is_empty());
        }
        let world = &mut a.session.loader.as_mut().unwrap().content.actors.world;
        assert_eq!(
            crate::human_actor::erase_dyn_colls(
                world.human_mut(blocker).unwrap(),
                &mut a.session.collision
            )
            .unwrap(),
            2
        );
        a.finish();
    }
}

#[test]
fn car_approach_replans_around_a_locked_leaf_before_claiming_the_seat() {
    for wait in ["enemy_wait\n", ""] {
        let mut a = open(
            "npc-door-dynamic-route",
            &format!("findactor 2,\"sedan\"\nenemy_move_to_car 2,1,run\n{wait}entity_usecar 2,1\nentity_wait"),
            &[(1, [11., 0., 1.]), (2, [11., 0., 9.])],
            &[(0, 1, 2)],
        );
        a.place(a.agent, [9., 0., 1.]);
        let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [7.25, 0., 9.]);
        let leaf = locked_leaf(&mut a, [8.25, 0., 5.], 1.5);
        // Keep the seat unavailable until the last real step is observable.
        a.world_mut().set_car_speed(car, 0.2).unwrap();
        let mut retried = false;
        let mut crossed = false;
        let mut reached = false;
        for _ in 0..100 {
            let from = a.position();
            a.advance(1);
            let [x, _, z] = assert_clear_step(&mut a, from);
            let init = a.entity().game_init_state();
            assert_eq!(init.action_manager.uid, if wait.is_empty() { 2 } else { 1 });
            assert_eq!(a.fields().program_counter(), 6);
            assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
            retried |= init.walk_retry_time >= 500;
            if from[2] < 5. && z >= 5. {
                assert!(retried && x == 11., "{x} {z}");
                crossed = true;
            }
            if (x - 9.).hypot(z - 9.) <= 0.151 {
                reached = true;
                break;
            }
        }
        assert!(crossed && reached);
        assert_eq!(
            a.world().door(leaf).unwrap().motion_state(),
            Some(crate::door_actor::DoorMotionState::Closed)
        );
        a.world_mut().set_car_speed(car, 0.).unwrap();
        a.advance(if wait.is_empty() { 1 } else { 2 });
        assert_eq!(a.world().car(car).unwrap().seat_owner(1), Some(a.agent));
        assert_eq!(a.human().car(), Some(car));
        a.release();
        scene_actors::remove_car(&mut a.session, car);
        a.finish();
    }
}

#[test]
fn chained_usecar_inside_the_radius_waits_for_the_actual_door() {
    for bystander in [true, false] {
        let mut a = Actors::open(
            "npc-door-chain-occupied",
            "findactor 2,\"sedan\"\nenemy_move_to_car 2,1\nentity_usecar 2,1\nentity_wait",
        );
        let (car, _) = scene_actors::add_car(&mut a.session, a.scene, [-1.75, 0., 4.]);
        let blocker = a.leader;
        let leaf = if bystander {
            a.place(blocker, [0., 0., 4.]);
            add_pedestrian_collisions(&mut a, blocker);
            None
        } else {
            Some(locked_leaf(&mut a, [-0.75, 0., 3.45], 1.5))
        };
        a.advance(80);
        let [x, _, z] = a.position();
        assert!(z < 3.5 && (x + 1.75).hypot(z - 4.) < 3.);
        assert_eq!(a.fields().program_counter(), 6);
        assert_eq!(a.entity().game_init_state().action_manager.uid, 2);
        assert_eq!(a.human().velocity(), [0.; 3]);
        assert_eq!(a.world().car(car).unwrap().seat_owner(1), None);
        assert_eq!(a.human().car(), None);
        if let Some(leaf) = leaf {
            open_leaf(&mut a, leaf);
        } else {
            a.place(blocker, [2., 0., 4.]);
            let world = &mut a.session.loader.as_mut().unwrap().content.actors.world;
            world
                .sync_on_foot_collisions(&mut a.session.arena, &mut a.session.collision, blocker)
                .unwrap();
        }
        a.advance(16);
        assert_eq!(a.world().car(car).unwrap().seat_owner(1), Some(a.agent));
        assert_eq!(a.human().car(), Some(car));
        assert_eq!(a.entity().game_init_state().action_manager.uid, 2);
        if bystander {
            finish_car_pickup(a, car);
        } else {
            a.release();
            scene_actors::remove_car(&mut a.session, car);
            a.finish();
        }
    }
}
