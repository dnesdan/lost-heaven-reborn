//! Door contacts for the host's on-foot script controller. A refused step
//! stands in for a low move ratio. The host has no native AI stuck counter.
#![forbid(unsafe_code)]

use super::{ActorReferenceId, MissionLoadSession};
use crate::door_actor::DoorMotionState;
use crate::game_collision::DynamicCollisionKey;

impl MissionLoadSession {
    // mafia-re 2a0d9f5 game/ai/jp_ai_checkpoints.cpp:2503-2509,2540-2549,
    // game/actors/C_human.cpp:6725-6739 and game/actors/C_door.cpp:88-146,
    // 405-422. Only a closed contact gets Use_Actor. Player USE membership
    // is independent. SetState owns the master, lock and opening side.
    pub(super) fn script_dynamic_contact(
        &mut self,
        walker: ActorReferenceId,
        from: [f32; 3],
        to: [f32; 3],
    ) -> Result<Option<DynamicCollisionKey>, String> {
        let Some(hit) = self.on_foot_dynamic_hit(walker, from, to)? else {
            return Ok(None);
        };
        let DynamicCollisionKey::Actor {
            actor: door,
            slot: 0,
        } = hit
        else {
            return Ok(Some(hit));
        };
        if self.game_inline.get_player() != Some(walker)
            && self
                .action_world()?
                .door(door)
                .is_ok_and(|leaf| leaf.motion_state() == Some(DoorMotionState::Closed))
        {
            self.use_initialized_door(door, Some(walker))?;
        }
        // Never toggle an open leaf or advance its angle here. A later
        // step must clear the actual box after the mission object pass.
        Ok(Some(hit))
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::{open_gameplay_test_session, spawn_dummy_actor, TestFixture};
    use super::super::{Motion, ESCRIPTF_STOPPED};
    use super::*;
    use crate::door_actor::{DoorState, ACTOR_DOOR, DOORF_IN_GAMEINIT};
    use crate::game_collision::DynamicCollisionGrid;
    use crate::human_actor::{ACTOR_ENTITY, HUMAN_PROPERTY_SPEED};
    use crate::mission_load_session::{collision_response::wall_at_five, MissionOwnedCounts};
    use crate::native_precision::Pc24PrecisionState;

    const FORWARD: [f32; 3] = [0.0, 0.0, 1.0];
    const GOAL: [f32; 3] = [0.0, 0.0, 1.5];

    mod dynamics {
        include!("door/dynamics.rs");
    }

    fn grid() -> DynamicCollisionGrid {
        DynamicCollisionGrid {
            min_x: -10.0,
            min_z: -10.0,
            cell_size_x: 5.0,
            cell_size_z: 5.0,
            width: 4,
            height: 4,
        }
    }

    fn with_walker(check: impl FnOnce(&mut MissionLoadSession, ActorReferenceId)) {
        let fixture = TestFixture::new("script-doors");
        let (mut session, scene, _) = open_gameplay_test_session(&fixture);
        session.collision.install_dynamic_grid_for_test(grid());
        let (actor, _) = spawn_dummy_actor(&mut session, scene, ACTOR_ENTITY, [0.0; 3], FORWARD);
        let world = session.action_world_mut().unwrap();
        world.state_mut_inner(actor).unwrap().set_alive(true);
        world.human_mut(actor).unwrap().set_alive(true);
        world
            .set_human_property(actor, HUMAN_PROPERTY_SPEED, 1.0)
            .unwrap();
        Pc24PrecisionState::run_owner(&mut session, |s| &mut s.precision, |s| check(s, actor));
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    use super::super::tests::add_leaf;

    fn leaf(s: &MissionLoadSession, door: ActorReferenceId) -> &DoorState {
        s.action_world().unwrap().door(door).unwrap()
    }

    fn walk(s: &mut MissionLoadSession, walker: ActorReferenceId) -> Motion {
        s.walk_script_order(walker, GOAL, 0.0, false, false, 100)
            .unwrap()
    }

    #[test]
    fn disabled_player_use_still_opens_for_the_walker_and_only_object_time_moves_the_leaf() {
        with_walker(|s, walker| {
            let door = add_leaf(s, [0.75, 0.0, 0.56], -1.5);
            let world = &mut s.loader.as_mut().unwrap().content.actors.world;
            world
                .door_enable_using(door, false, &mut s.using_object)
                .unwrap();
            assert!(!leaf(s, door).using_listed);
            let closed = leaf(s, door).inv_matrix;
            assert!(walk(s, walker) == Motion::Blocked);
            assert_eq!(leaf(s, door).motion_state(), Some(DoorMotionState::Opening));
            assert_ne!(leaf(s, door).reverse, 0);
            assert_eq!(leaf(s, door).angle, 0.0);
            assert_eq!(leaf(s, door).inv_matrix, closed);
            assert!(walk(s, walker) == Motion::Blocked);
            assert_eq!(leaf(s, door).angle, 0.0);
            s.tick_mission_objects(1).unwrap();
            let partial = leaf(s, door).angle;
            assert!(partial > 0.0);
            assert_ne!(leaf(s, door).inv_matrix, closed);
            assert!(walk(s, walker) == Motion::Blocked);
            assert_eq!(leaf(s, door).angle, partial);
            assert_eq!(s.action_position(walker).unwrap(), [0.0; 3]);
            s.tick_mission_objects(500).unwrap();
            assert_eq!(leaf(s, door).motion_state(), Some(DoorMotionState::Open));
            assert!(leaf(s, door).coll.in_cell());
            assert!(!leaf(s, door).using_listed);
            assert!(
                s.walk_script_order(walker, GOAL, 0.0, false, false, 1000)
                    .unwrap()
                    == Motion::Arrived
            );
            assert_eq!(s.action_position(walker).unwrap(), GOAL);
            assert_eq!(leaf(s, door).motion_state(), Some(DoorMotionState::Open));
        });
    }

    #[test]
    fn locked_nearest_leaf_holds_the_order_without_using_a_farther_door() {
        with_walker(|s, walker| {
            let beyond = add_leaf(s, [-0.75, 0.0, 0.59], 1.5);
            let locked = add_leaf(s, [-0.75, 0.0, 0.56], 1.5);
            s.action_world_mut()
                .unwrap()
                .set_door_locked(locked, true)
                .unwrap();
            for _ in 0..3 {
                assert!(walk(s, walker) == Motion::Blocked);
                assert!(s.gameplay_tick.combat.active_toast().is_none());
                s.tick_mission_objects(500).unwrap();
                assert_eq!(s.action_position(walker).unwrap(), [0.0; 3]);
                for door in [locked, beyond] {
                    assert_eq!(leaf(s, door).motion_state(), Some(DoorMotionState::Closed));
                }
            }
            let entity = s.action_world().unwrap().entity(walker).unwrap();
            assert_eq!(entity.game_init_state().walk_retry_time, 300);
            assert_eq!(entity.process_state().process_flags & ESCRIPTF_STOPPED, 0);
            s.action_world_mut()
                .unwrap()
                .set_door_locked(locked, false)
                .unwrap();
            assert!(walk(s, walker) == Motion::Blocked);
            assert_eq!(
                leaf(s, locked).motion_state(),
                Some(DoorMotionState::Opening)
            );
            assert_eq!(
                leaf(s, beyond).motion_state(),
                Some(DoorMotionState::Closed)
            );
        });
    }

    #[test]
    fn independent_leaves_are_encountered_in_contact_order_including_a_center_ray_miss() {
        with_walker(|s, walker| {
            // The left edge misses the centre line by five centimetres.
            // It is registered first, but the right leaf contacts first.
            let left = add_leaf(s, [-1.05, 0.0, 0.56], 1.0);
            let right = add_leaf(s, [0.96, 0.0, 0.56], -1.0);
            assert!(walk(s, walker) == Motion::Blocked);
            assert_eq!(
                leaf(s, right).motion_state(),
                Some(DoorMotionState::Opening)
            );
            assert_eq!(leaf(s, left).motion_state(), Some(DoorMotionState::Closed));
            s.tick_mission_objects(500).unwrap();
            assert!(walk(s, walker) == Motion::Blocked);
            assert_eq!(leaf(s, right).motion_state(), Some(DoorMotionState::Open));
            assert_eq!(leaf(s, left).motion_state(), Some(DoorMotionState::Opening));
            assert_eq!(s.action_position(walker).unwrap(), [0.0; 3]);
            s.tick_mission_objects(500).unwrap();
            assert!(walk(s, walker) == Motion::Moving);
        });
    }

    #[test]
    fn nearby_off_path_and_overhead_doors_allow_the_step_and_stay_closed() {
        with_walker(|s, walker| {
            let side = add_leaf(s, [0.42, 0.0, 0.56], 1.0);
            let above = add_leaf(s, [-0.5, 2.0, 0.56], 1.0);
            assert!(
                s.walk_script_order(walker, GOAL, 0.0, false, false, 1000)
                    .unwrap()
                    == Motion::Arrived
            );
            for door in [side, above] {
                assert_eq!(leaf(s, door).motion_state(), Some(DoorMotionState::Closed));
            }
        });
    }

    #[test]
    fn an_open_state_with_a_blocking_pose_neither_closes_nor_allows_passage() {
        with_walker(|s, walker| {
            let door = add_leaf(s, [-0.75, 0.0, 0.56], 1.5);
            let world = &mut s.loader.as_mut().unwrap().content.actors.world;
            world
                .door_set_open_pose(&mut s.arena, &mut s.collision, door, 0.0)
                .unwrap();
            assert!(walk(s, walker) == Motion::Blocked);
            assert_eq!(leaf(s, door).motion_state(), Some(DoorMotionState::Open));
            assert_eq!(leaf(s, door).angle, 0.0);
            assert_eq!(s.action_position(walker).unwrap(), [0.0; 3]);
        });
    }

    #[test]
    fn a_door_without_live_collision_does_not_change_the_walk() {
        with_walker(|s, walker| {
            let scene = s.scene().unwrap().unwrap();
            let (id, _) = spawn_dummy_actor(s, scene, ACTOR_DOOR, [0.0, 0.0, 0.56], FORWARD);
            assert!(!leaf(s, id).coll.in_cell());
            assert!(walk(s, walker) == Motion::Moving);
            assert!(s.action_position(walker).unwrap()[2] > 0.0);
            assert_eq!(leaf(s, id).flags & DOORF_IN_GAMEINIT, 0);
        });
    }

    #[test]
    fn static_wall_stops_the_step_before_any_request_beyond_it() {
        with_walker(|s, walker| {
            // The wall fixture loads only the static KLZ level.
            let grid = *s.collision.dynamic_grid().unwrap();
            s.collision = wall_at_five();
            s.collision.install_dynamic_grid_for_test(grid);
            let door = add_leaf(s, [-0.75, 0.0, 5.3], 1.5);
            let goal = [0.0, 0.0, 7.0];
            assert_eq!(
                s.on_foot_dynamic_hit(walker, [0.0; 3], goal).unwrap(),
                Some(DynamicCollisionKey::Actor {
                    actor: door,
                    slot: 0
                })
            );
            for _ in 0..2 {
                s.walk_script_order(walker, goal, 0.0, false, true, 2000)
                    .unwrap();
                let z = s.action_position(walker).unwrap()[2];
                assert!(z > 4.0 && z < 5.0, "wall stop z={z}");
                assert_eq!(leaf(s, door).motion_state(), Some(DoorMotionState::Closed));
            }
        });
    }
}
