// Exercise the script VM and the normal gameplay controller separately.
// A line query through the same grid verifies the observer's view of each slot.
use super::*;
use crate::actor_world::ActorCollisionResolver;
use crate::collision_query::{prepare_line_query, CollisionLineRequest};
use crate::game_collision::{
    DynamicCollisionGrid, DynamicCollisionKey, DYNCOLLF_LOWER, DYNCOLLF_UPPER,
};
use crate::host_message_pump::HostMessagePumpMode;
use crate::human_actor::{ACTOR_PLAYER, DYN_COLLS_OFFSET};
use crate::mission_load_session::{
    human_player_game_init::tests::attach_human_rig, GameplayInputState,
};

fn init_rig(a: &mut Actors, actor: ActorReferenceId, player: bool) {
    let s = &mut a.session;
    s.select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();
    s.collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -20.0,
            min_z: -20.0,
            cell_size_x: 2.0,
            cell_size_z: 2.0,
            width: 20,
            height: 20,
        });
    attach_human_rig(s, a.scene, actor);
    if player {
        s.player_game_init_in_session(a.scene, actor).unwrap();
        s.game_inline.set_player(Some(actor));
    } else {
        s.human_game_init_in_session(a.scene, actor, false).unwrap();
    }
    assert_eq!(s.collision.dynamic_entry_count(), 2);
}

fn centers(a: &Actors, actor: ActorReferenceId) -> [[f32; 3]; 2] {
    a.world()
        .human(actor)
        .unwrap()
        .runtime
        .coll_objects
        .each_ref()
        .map(|slot| slot.as_ref().unwrap().sphere_pos)
}

fn hit_at(
    s: &mut MissionLoadSession,
    center: [f32; 3],
    slot: usize,
) -> Option<DynamicCollisionKey> {
    let mask = [DYNCOLLF_UPPER, DYNCOLLF_LOWER][slot];
    let (mut q, _) = prepare_line_query(&CollisionLineRequest {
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
        .line_in_dynamics(mask, &mut q, &mut resolver)
        .unwrap()
}

fn assert_moved(a: &mut Actors, actor: ActorReferenceId, old: [[f32; 3]; 2]) {
    let frames = a.world().human(actor).unwrap().runtime.coll_frames;
    let new = centers(a, actor);
    for slot in 0..2 {
        let mut expected = a
            .session
            .arena
            .frame_world_position(frames[slot].unwrap())
            .unwrap();
        expected[1] += DYN_COLLS_OFFSET[slot];
        assert_eq!(new[slot], expected);
        let object = a.world().human(actor).unwrap().runtime.coll_objects[slot]
            .as_ref()
            .unwrap();
        let cell = a.session.collision.dynamic_cell(object).unwrap();
        assert_eq!(
            (cell.x, cell.y),
            (
                ((expected[0] + 20.) / 2.) as u32,
                ((expected[2] + 20.) / 2.) as u32
            )
        );
        assert!(cell.objects.contains(&object.key()));
        assert_eq!(hit_at(&mut a.session, old[slot], slot), None);
        assert_eq!(
            hit_at(&mut a.session, expected, slot),
            Some(DynamicCollisionKey::Actor {
                actor,
                slot: slot as u32
            })
        );
    }
    assert_eq!(a.session.collision.dynamic_entry_count(), 2);
}

#[test]
fn stationary_setpos_and_setplacement_publish_both_spheres_in_the_new_cells() {
    let mut a = Actors::open(
        "foot-placement",
        "dim_frm 1\nfindframe 0,\"destination\"\ncommandblock 0\n\
         commandblock 1\nactor_setpos 0,0\ncommandblock 0\n\
         commandblock 1\nactor_setplacement 0,0\ncommandblock 0\nwait 5000",
    );
    // Resolve the target actor before replacing the dummy with a complete rig.
    a.advance(1);
    let actor = a.leader;
    init_rig(&mut a, actor, false);
    let base = a.world().human(actor).unwrap().runtime.coll_frames[1].unwrap();
    a.session
        .arena
        .set_frame_position(base, [0.25, 1.0, 0.5])
        .unwrap();
    let target = FrameKey(a.fields().get_frame_reg(0).unwrap().identity());
    let mut old = centers(&a, actor);
    for (slot, &center) in old.iter().enumerate() {
        assert_eq!(
            hit_at(&mut a.session, center, slot),
            Some(DynamicCollisionKey::Actor {
                actor,
                slot: slot as u32
            })
        );
    }
    for dest in [[13., 0., 9.], [-13., 0., -9.]] {
        a.session.arena.set_frame_position(target, dest).unwrap();
        a.session
            .arena
            .set_frame_direction(target, [1., 0., 0.], 0.)
            .unwrap();
        a.session.arena.update_frame(target).unwrap();
        a.advance(1);
        assert_eq!(a.world().state(actor).unwrap().pos(), dest);
        assert_eq!(a.world().human(actor).unwrap().velocity(), [0.0; 3]);
        assert_moved(&mut a, actor, old);
        old = centers(&a, actor);
    }
    a.advance(2);
    assert_eq!(centers(&a, actor), old);
    a.session.human_game_done_in_session(actor).unwrap();
    assert_eq!(a.session.collision.dynamic_entry_count(), 0);
    a.finish();
}

#[test]
fn player_walk_and_idle_bone_change_update_the_same_registered_spheres() {
    let mut a = Actors::open("foot-player-cells", "commandblock 0\nwait 5000");
    let player = a
        .session
        .loader
        .as_mut()
        .unwrap()
        .content
        .create_mission_actor_for_test(ACTOR_PLAYER);
    init_rig(&mut a, player, true);
    let idle = GameplayInputState::default();
    a.session.tick_gameplay(16, &idle).unwrap();
    let old = centers(&a, player);
    let moving = GameplayInputState {
        forward: 1.0,
        ..Default::default()
    };
    for _ in 0..24 {
        a.session.tick_gameplay(83, &moving).unwrap();
    }
    assert!(a.session.game_inline.player_pos()[2] > old[0][2] + 3.0);
    assert_moved(&mut a, player, old);
    let base = a.world().human(player).unwrap().runtime.coll_frames[1].unwrap();
    let stopped = centers(&a, player);
    a.session
        .arena
        .set_frame_position(base, [0., 1.5, 0.])
        .unwrap();
    a.session.arena.update_frame(base).unwrap();
    a.session.tick_gameplay(16, &idle).unwrap();
    let idle_centers = centers(&a, player);
    assert_eq!(idle_centers[0], stopped[0]);
    assert_ne!(idle_centers[1], stopped[1]);
    let mut expected = a.session.arena.frame_world_position(base).unwrap();
    expected[1] += DYN_COLLS_OFFSET[1];
    assert_eq!(idle_centers[1], expected);
    a.session.release_gameplay_tick_host().unwrap();
    a.session.player_game_done_in_session(player).unwrap();
    assert_eq!(a.session.collision.dynamic_entry_count(), 0);
    a.finish();
}
