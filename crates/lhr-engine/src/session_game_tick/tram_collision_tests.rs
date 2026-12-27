use super::super::tests::{open_gameplay_test_session, spawn_dummy_actor, TestFixture};
use super::super::{script_vehicle, GameplayInputState, SceneKey, ACTOR_PLAYER};
use super::*;
use crate::actor_world::ActorCollisionResolver;
use crate::collision_query::{prepare_line_query, CollisionLineRequest};
use crate::game_collision::{DynamicCollisionGrid, DYNCOLLF_RAIL};
use crate::host_message_pump::HostMessagePumpMode;
use crate::human_actor::DYN_COLLS_OFFSET;
use crate::mission_load_session::{
    human_player_game_init::tests::attach_human_rig, MissionOwnedCounts,
};

fn world(s: &MissionLoadSession) -> &ActorWorld {
    &s.loader.as_ref().unwrap().content.actors.world
}

fn interact(s: &mut MissionLoadSession) -> [f32; 3] {
    s.tick_gameplay(
        16,
        &GameplayInputState {
            enter_exit_car_pressed: true,
            ..Default::default()
        },
    )
    .unwrap()
    .player_pos
}

fn open_grid(fixture: &TestFixture) -> (MissionLoadSession, SceneKey) {
    let (mut s, scene, _) = open_gameplay_test_session(fixture);
    s.collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -10.0,
            min_z: -10.0,
            cell_size_x: 5.0,
            cell_size_z: 5.0,
            width: 12,
            height: 12,
        });
    (s, scene)
}

fn at_stop(
    s: &mut MissionLoadSession,
    scene: SceneKey,
) -> (ActorReferenceId, ActorReferenceId, FrameKey) {
    s.select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();
    let player = s
        .loader
        .as_mut()
        .unwrap()
        .content
        .create_mission_actor_for_test(ACTOR_PLAYER);
    attach_human_rig(s, scene, player);
    let init = s.player_game_init_in_session(scene, player).unwrap();
    assert_eq!(init.human.dyn_colls_inserted, 2);
    s.game_inline.set_player(Some(player));
    let (tram, frame) =
        spawn_dummy_actor(s, scene, ACTOR_RAILWAY, [4.0, 0.0, 3.0], [0.0, 0.0, 1.0]);
    let tick = s.tick_gameplay(16, &GameplayInputState::default()).unwrap();
    assert_eq!(tick.player_pos, [2.0, 0.0, 3.0]);
    (player, tram, frame)
}

fn wagon_keys(s: &MissionLoadSession, tram: ActorReferenceId) -> &[DynamicCollisionKey] {
    &world(s).railway(tram).unwrap().runtime().unwrap().dyn_colls[0]
}

fn probe(
    s: &mut MissionLoadSession,
    center: [f32; 3],
    index: usize,
) -> Option<DynamicCollisionKey> {
    let mask = DYNCOLLF_RAIL | [DYNCOLLF_UPPER, DYNCOLLF_LOWER][index];
    let (mut query, _) = prepare_line_query(&CollisionLineRequest {
        origin: [center[0] - 2.0, center[1], center[2]],
        delta: [4.0, 0.0, 0.0],
        selector: mask as i32,
        reject_mask: 0,
    })
    .unwrap();
    let mut resolver = ActorCollisionResolver {
        world: &s.loader.as_ref().unwrap().content.actors.world,
        arena: &mut s.arena,
    };
    s.collision
        .line_in_dynamics(mask, &mut query, &mut resolver)
        .unwrap()
}

fn close(mut s: MissionLoadSession) {
    s.release_gameplay_tick_host().unwrap();
    s.discard_terminal().unwrap();
    assert_eq!(s.owned_counts().unwrap(), MissionOwnedCounts::default());
}

#[test]
fn tram_ride_vacates_the_stop_and_returns_both_spheres_at_the_new_exit() {
    let fixture = TestFixture::new("tram-rider");
    let (mut s, scene) = open_grid(&fixture);
    let (player, tram, frame) = at_stop(&mut s, scene);
    s.railway_game_init_in_session(scene, tram).unwrap();
    let entries = s.collision.dynamic_entry_count();
    let keys = [0, 1].map(|slot| DynamicCollisionKey::Actor {
        actor: player,
        slot,
    });
    let old = DYN_COLLS_OFFSET.map(|y| [2.0, y, 3.0]);
    for i in 0..2 {
        assert_eq!(probe(&mut s, old[i], i), Some(keys[i]));
    }

    interact(&mut s);
    assert_eq!(s.gameplay_tick.in_tram, Some(tram));
    assert_eq!(wagon_keys(&s, tram), [keys[1], keys[0]]);
    assert_eq!(s.collision.dynamic_entry_count(), entries - 2);
    s.arena.set_frame_position(frame, [4.0, 0.0, 35.0]).unwrap();
    s.arena.update_frame(frame).unwrap();
    let ride = s.tick_gameplay(16, &GameplayInputState::default()).unwrap();
    assert_eq!(ride.player_pos[2], 35.0);
    for i in 0..2 {
        assert_eq!(probe(&mut s, old[i], i), None);
        let rider = world(&s).human(player).unwrap();
        assert_eq!(rider.car(), Some(tram));
        let sphere = rider.runtime.coll_objects[i].as_ref().unwrap();
        assert!(!sphere.in_cell());
        assert_eq!(sphere.sphere_pos, [0.0, 0.35 + DYN_COLLS_OFFSET[i], 0.0]);
    }
    let exit = interact(&mut s);
    assert_eq!(exit[2], 35.0);
    assert_eq!(s.gameplay_tick.in_tram, None);
    assert!(wagon_keys(&s, tram).is_empty());
    assert_eq!(s.collision.dynamic_entry_count(), entries);
    for i in 0..2 {
        let human = world(&s).human(player).unwrap();
        assert_eq!(human.car(), None);
        assert_eq!(human.runtime.pos, exit);
        let mut center = exit;
        center[1] += DYN_COLLS_OFFSET[i];
        assert_eq!(
            human.runtime.coll_objects[i].as_ref().unwrap().sphere_pos,
            center
        );
        assert_eq!(probe(&mut s, old[i], i), None);
        assert_eq!(probe(&mut s, center, i), Some(keys[i]));
    }
    close(s);
}

#[test]
fn tram_without_game_init_preserves_an_erased_slot_and_restores_after_retry() {
    let fixture = TestFixture::new("tram-rider-retry");
    let (mut s, scene) = open_grid(&fixture);
    let (player, tram, _) = at_stop(&mut s, scene);
    let world_mut = &mut s.loader.as_mut().unwrap().content.actors.world;
    let human = world_mut.human_mut(player).unwrap();
    s.collision
        .dyn_erase(human.runtime.coll_objects[0].as_mut().unwrap())
        .unwrap();
    for retry in [false, true] {
        interact(&mut s);
        assert_eq!(s.gameplay_tick.in_tram, Some(tram));
        assert_eq!(s.collision.dynamic_entry_count(), 0);
        let exit = if retry {
            s.gameplay_tick.combat.game_over = true;
            s.tick_gameplay(
                16,
                &GameplayInputState {
                    retry_game_over: true,
                    ..Default::default()
                },
            )
            .unwrap()
            .player_pos
        } else {
            interact(&mut s)
        };
        assert!(!s.gameplay_tick.is_in_tram());
        assert_eq!(s.collision.dynamic_entry_count(), 1);
        let human = world(&s).human(player).unwrap();
        assert!(!human.runtime.coll_objects[0].as_ref().unwrap().in_cell());
        let mut center = exit;
        center[1] += DYN_COLLS_OFFSET[1];
        assert_eq!(
            human.runtime.coll_objects[1].as_ref().unwrap().sphere_pos,
            center
        );
    }
    close(s);
}

#[test]
fn forced_car_seat_releases_tram_keys_without_an_on_foot_insertion() {
    let fixture = TestFixture::new("tram-rider-car");
    let (mut s, scene, _) = open_gameplay_test_session(&fixture);
    let (car, _) = script_vehicle::tests::install_car(&mut s, scene);
    let (player, tram, _) = at_stop(&mut s, scene);
    s.railway_game_init_in_session(scene, tram).unwrap();
    interact(&mut s);
    assert_eq!(wagon_keys(&s, tram).len(), 2);
    assert!(s.board_live_driver(Some(player), car).unwrap());
    assert!(!s.gameplay_tick.is_in_tram());
    assert!(wagon_keys(&s, tram).is_empty());
    let human = world(&s).human(player).unwrap();
    assert_eq!(human.car(), Some(car));
    assert!(human
        .runtime
        .coll_objects
        .iter()
        .flatten()
        .all(|o| !o.in_cell()));
    script_vehicle::tests::finish(s, car);
}
