// Shared player / script movement over the live session grid.
use super::*;
use crate::entity_actor::game_init::AiGhostActor;
use crate::frame_transform::FrameKey;
use crate::game_collision::{DynamicCollisionObject, DYNCOLLF_DROPPED};
use crate::human_actor::{create_dyn_colls, erase_dyn_colls, ACTOR_PLAYER};
use crate::mission_load_session::GameplayInputState;

fn add_player(s: &mut MissionLoadSession) -> (ActorReferenceId, FrameKey) {
    let scene = s.scene().unwrap().unwrap();
    let (player, frame) = spawn_dummy_actor(s, scene, ACTOR_PLAYER, [0.0; 3], FORWARD);
    s.game_inline.set_player(Some(player));
    let world = s.action_world_mut().unwrap();
    world.state_mut_inner(player).unwrap().set_alive(true);
    world.human_mut(player).unwrap().set_alive(true);
    (player, frame)
}

fn install_spheres(s: &mut MissionLoadSession, actor: ActorReferenceId) {
    let world = &mut s.loader.as_mut().unwrap().content.actors.world;
    let reference = world.state(actor).unwrap().frame_id().unwrap();
    let frame = FrameKey(reference.identity());
    assert!(create_dyn_colls(
        world.human_mut(actor).unwrap(),
        actor,
        frame,
        Some(reference),
        Some(frame),
        &mut s.collision,
        |key| s.arena.frame_world_position(key).unwrap(),
    )
    .unwrap());
    world
        .sync_on_foot_collisions(&mut s.arena, &mut s.collision, actor)
        .unwrap();
}

fn remove_spheres(s: &mut MissionLoadSession, actor: ActorReferenceId) {
    let world = &mut s.loader.as_mut().unwrap().content.actors.world;
    assert_eq!(
        erase_dyn_colls(world.human_mut(actor).unwrap(), &mut s.collision).unwrap(),
        2
    );
}

#[test]
fn gameplay_forward_stops_at_locked_and_unlocked_leaves_until_manual_use_clears_the_path() {
    let fixture = TestFixture::new("foot-player-door");
    let (mut s, _, _) = open_gameplay_test_session(&fixture);
    s.collision.install_dynamic_grid_for_test(grid());
    let (player, frame) = add_player(&mut s);
    let door = add_leaf(&mut s, [-0.75, 0.0, 0.56], 1.5);
    assert!(leaf(&s, door).using_listed);
    let forward = GameplayInputState {
        forward: 1.0,
        ..Default::default()
    };
    let use_key = GameplayInputState {
        enter_exit_car_pressed: true,
        ..Default::default()
    };
    for locked in [true, false] {
        s.action_world_mut()
            .unwrap()
            .set_door_locked(door, locked)
            .unwrap();
        for _ in 0..8 {
            let tick = s.tick_gameplay(83, &forward).unwrap();
            assert_eq!(tick.player_pos, [0.0; 3]);
            assert_eq!(s.game_inline.player_speed(), 0.0);
            assert_eq!(s.arena.frame_world_position(frame).unwrap(), [0.0; 3]);
            assert_eq!(leaf(&s, door).motion_state(), Some(DoorMotionState::Closed));
        }
        s.tick_gameplay(1, &use_key).unwrap();
        if locked {
            assert_eq!(leaf(&s, door).motion_state(), Some(DoorMotionState::Closed));
            assert!(s.gameplay_tick.combat.active_toast().is_some());
        }
    }
    assert_eq!(
        leaf(&s, door).motion_state(),
        Some(DoorMotionState::Opening)
    );
    assert_eq!(
        s.on_foot_dynamic_hit(player, [0.0; 3], GOAL).unwrap(),
        Some(DynamicCollisionKey::Actor {
            actor: door,
            slot: 0
        })
    );
    s.tick_mission_objects(500).unwrap();
    assert_eq!(leaf(&s, door).motion_state(), Some(DoorMotionState::Open));
    assert!(leaf(&s, door).coll.in_cell());
    for _ in 0..8 {
        s.tick_gameplay(83, &forward).unwrap();
    }
    assert!(s.arena.frame_world_position(frame).unwrap()[2] > 1.0);
    assert_eq!(leaf(&s, door).motion_state(), Some(DoorMotionState::Open));
    s.release_gameplay_tick_host().unwrap();
    s.discard_terminal().unwrap();
    assert_eq!(s.owned_counts().unwrap(), MissionOwnedCounts::default());
}

#[test]
fn placed_box_blocks_both_walkers_and_prevents_reaching_through_to_use_a_door() {
    with_walker(|s, walker| {
        let door = add_leaf(s, [-0.75, 0.0, 0.56], 1.5);
        let scene = s.scene().unwrap().unwrap();
        let parent = s.arena.scene_primary_sector(scene).unwrap().frame();
        let parcel = s.arena.create_dummy_frame().unwrap();
        s.arena
            .set_frame_position(parcel, [0.0, 0.4, 0.55])
            .unwrap();
        s.arena.link_frame(parcel, Some(parent), 0).unwrap();
        s.arena.scene_add_frame(scene, parcel).unwrap();
        // Let the hierarchy derive the parcel's bounding sphere as well as
        // its box. A direct test override would leave a zero-radius sphere.
        let contents = s.arena.create_dummy_frame().unwrap();
        s.arena.link_frame(contents, Some(parcel), 0).unwrap();
        s.arena.scene_add_frame(scene, contents).unwrap();
        s.arena
            .set_hr_bounds_for_test(contents, [[-0.1; 3], [0.1; 3]]);
        s.arena.release(contents).unwrap();
        s.arena.release(parcel).unwrap();
        s.place_dropped_box(s.arena.lookup_reference(parcel), 7)
            .unwrap();
        let key = DynamicCollisionKey::BoxPlacement(s.game_lists.boxes[0]);
        let shape = s
            .action_world()
            .unwrap()
            .resolve_dynamic_collision_object(key)
            .unwrap();
        assert!(shape.sphere_radius > 0.1);
        assert_eq!(
            s.on_foot_dynamic_hit(walker, [0.0; 3], GOAL).unwrap(),
            Some(key)
        );
        assert!(walk(s, walker) == Motion::Blocked);
        assert_eq!(s.action_position(walker).unwrap(), [0.0; 3]);
        assert_eq!(leaf(s, door).motion_state(), Some(DoorMotionState::Closed));
        let (player, frame) = add_player(s);
        // The 50 ms step reaches the box at 5 cm, short of the door at 12 cm.
        assert_eq!(
            s.on_foot_dynamic_hit(player, [0.0; 3], [0.0, 0.0, 0.0875])
                .unwrap(),
            Some(key)
        );
        let forward = GameplayInputState {
            forward: 1.0,
            ..Default::default()
        };
        let pos = s
            .tick_on_foot_movement(Some(player), Some(frame), 50, 0.05, &forward, &mut false)
            .unwrap();
        assert_eq!(pos, [0.0; 3]);
        assert_eq!(s.game_inline.player_speed(), 0.0);
        s.release_placed_boxes().unwrap();
        assert!(walk(s, walker) == Motion::Blocked);
        assert_eq!(leaf(s, door).motion_state(), Some(DoorMotionState::Opening));
    });
}

#[test]
fn posture_drives_the_head_sweep_and_a_wall_does_not_cancel_vertical_jump_motion() {
    with_walker(|s, walker| {
        let lintel = add_leaf(s, [-0.75, 1.50, 0.56], 1.5);
        let hit = Some(DynamicCollisionKey::Actor {
            actor: lintel,
            slot: 0,
        });
        assert_eq!(s.on_foot_dynamic_hit(walker, [0.0; 3], GOAL).unwrap(), hit);
        s.action_world_mut()
            .unwrap()
            .human_mut(walker)
            .unwrap()
            .set_crouching(true);
        assert_eq!(s.on_foot_dynamic_hit(walker, [0.0; 3], GOAL).unwrap(), None);
        let (player, _) = add_player(s);
        assert_eq!(s.on_foot_dynamic_hit(player, [0.0; 3], GOAL).unwrap(), hit);
        s.gameplay_tick.crouching = true;
        assert_eq!(s.on_foot_dynamic_hit(player, [0.0; 3], GOAL).unwrap(), None);
        s.gameplay_tick.crouching = false;
        assert_eq!(
            s.player_dynamic_step(Some(player), [0.0; 3], [0.0, 0.1, 0.4], true)
                .unwrap(),
            [0.0, 0.1, 0.0]
        );
        assert_eq!(
            leaf(s, lintel).motion_state(),
            Some(DoorMotionState::Closed)
        );
    });
}

#[test]
fn updating_a_pose_never_reactivates_the_erased_lower_sphere() {
    with_walker(|s, walker| {
        install_spheres(s, walker);
        let world = &mut s.loader.as_mut().unwrap().content.actors.world;
        let human = world.human_mut(walker).unwrap();
        let root = human.runtime.coll_frames[0].unwrap();
        let lower = human.runtime.coll_objects[0].as_mut().unwrap();
        let start = lower.sphere_pos;
        s.collision.dyn_erase(lower).unwrap();
        human.runtime.lower_coll_off = true;
        for (x, cell, dead) in [(6.0, 3, false), (-6.0, 0, true)] {
            if dead {
                let human = world.human_mut(walker).unwrap();
                let flags = human
                    .runtime
                    .coll_objects
                    .each_ref()
                    .map(|o| o.as_ref().unwrap().flags);
                assert_eq!(human.apply_deactivate_colls(true, &flags), [true, false]);
                human.runtime.colls_active = false;
                human.runtime.lower_coll_off = false;
                human.runtime.dead = true;
            }
            s.arena.set_frame_position(root, [x, 0.0, 0.0]).unwrap();
            s.arena.update_frame(root).unwrap();
            world
                .sync_on_foot_collisions(&mut s.arena, &mut s.collision, walker)
                .unwrap();
            let slots = &world.human(walker).unwrap().runtime.coll_objects;
            let lower = slots[0].as_ref().unwrap();
            let upper = slots[1].as_ref().unwrap();
            assert_eq!(lower.sphere_pos, start);
            assert!(!lower.in_cell());
            assert_eq!(upper.sphere_pos[0], x);
            assert_eq!(s.collision.dynamic_entry_count(), 1);
            assert_eq!(s.collision.dynamic_cell(upper).unwrap().x, cell);
        }
        remove_spheres(s, walker);
    });
}

#[test]
fn self_and_live_ghost_exclusions_are_per_slot_bounded_and_cleared_on_error() {
    with_walker(|s, walker| {
        install_spheres(s, walker);
        let probe =
            |s: &mut MissionLoadSession| s.on_foot_dynamic_hit(walker, [0.0, 0.0, -1.0], GOAL);
        assert_eq!(probe(s).unwrap(), None);
        let scene = s.scene().unwrap().unwrap();
        let pos = [0.0, 0.0, 0.75];
        let (other, frame) = spawn_dummy_actor(s, scene, ACTOR_ENTITY, pos, FORWARD);
        install_spheres(s, other);
        let hit = Some(DynamicCollisionKey::Actor {
            actor: other,
            slot: 0,
        });
        assert_eq!(probe(s).unwrap(), hit);
        let set_ghost = |s: &mut MissionLoadSession, slot, time| {
            let entity = s.action_world_mut().unwrap().entity_mut(walker).unwrap();
            entity.game_init_state_mut().ghost.actors = vec![AiGhostActor {
                pos,
                time,
                radius_sq: 0.0625,
                actor: Some(other),
                coll_slot: Some(slot),
            }];
        };
        s.game_inline.set_game_time(100);
        set_ghost(s, 1, 100);
        assert_eq!(probe(s).unwrap(), hit);
        set_ghost(s, 0, 100);
        assert_eq!(probe(s).unwrap(), None);
        assert!(s.collision.next_coll_owners().is_empty());
        s.game_inline.set_game_time(101);
        assert_eq!(probe(s).unwrap(), hit);
        set_ghost(s, 0, 200);
        s.arena.set_frame_position(frame, [0.0, 0.0, 1.1]).unwrap();
        s.arena.update_frame(frame).unwrap();
        let world = &mut s.loader.as_mut().unwrap().content.actors.world;
        world
            .sync_on_foot_collisions(&mut s.arena, &mut s.collision, other)
            .unwrap();
        assert_eq!(probe(s).unwrap(), hit);
        // The large upper sphere must not block a pedestrian. Ignore
        // a dropped lower shape too, using the movement selector.
        s.action_world_mut()
            .unwrap()
            .human_mut(other)
            .unwrap()
            .runtime
            .coll_objects[0]
            .as_mut()
            .unwrap()
            .flags |= DYNCOLLF_DROPPED;
        assert_eq!(probe(s).unwrap(), None);
        let mut stale = DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor {
            actor: walker,
            slot: 9,
        });
        s.collision.dyn_insert(&mut stale).unwrap();
        assert!(probe(s).unwrap_err().contains("missing object"));
        assert!(s.collision.next_coll_owners().is_empty());
        assert_eq!(s.collision.next_coll_flag(), 0);
        s.collision.dyn_erase(&mut stale).unwrap();
        remove_spheres(s, other);
        remove_spheres(s, walker);
    });
}
