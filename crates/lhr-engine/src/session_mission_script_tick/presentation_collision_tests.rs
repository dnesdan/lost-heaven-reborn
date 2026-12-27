use super::*;
use crate::game_collision::{DynamicCollisionGrid, DynamicCollisionKey};
use crate::human_actor::DYN_COLLS_OFFSET;

#[test]
fn person_playanim_moves_both_live_npc_spheres_through_the_last_sample() {
    let fixture = ScriptTestFixture::new("person-track-collision");
    write_moving_clip(&fixture);
    let (mut session, scene, mut state) = open(
        &fixture,
        None,
        b"commandblock 1\ndim_act 1\ndim_flt 1\nfindactor 0,\"subject\"\n\
          person_playanim 0,\"clip.i3d\",0\ncommandblock 0\nwait 2000",
    );
    session
        .select_host_message_pump(crate::host_message_pump::HostMessagePumpMode::NoWindow)
        .unwrap();
    session
        .collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: 0.0,
            min_z: 0.0,
            cell_size_x: 4.0,
            cell_size_z: 4.0,
            width: 4,
            height: 4,
        });
    let actor = presenter(&session);
    let model = crate::mission_load_session::human_player_game_init::tests::attach_human_rig(
        &mut session,
        scene,
        actor,
    );
    session
        .arena
        .set_frame_name(model.root(), Some(b"subject"))
        .unwrap();
    let init = session
        .human_game_init_in_session(scene, actor, false)
        .unwrap();
    assert_eq!(init.dyn_colls_inserted, 2);
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    super::super::action_tests::make_live(world, actor);
    let start = [2.0, 0.0, 3.0];
    world.state_mut_inner(actor).unwrap().set_pos(start);
    world.human_mut(actor).unwrap().runtime.pos = start;
    for object in world
        .human(actor)
        .unwrap()
        .runtime
        .coll_objects
        .iter()
        .flatten()
    {
        assert_eq!(session.collision.dynamic_cell(object).unwrap().x, 0);
    }

    // At 150 ms the track still owns the human. At 400 ms even the
    // binding has retired and no later locomotion tick can fix its pose.
    for (deltas, x, cell) in [(&[75, 75][..], 3.5, 0), (&[1, 83, 83, 83][..], 6.0, 1)] {
        for &dt in deltas {
            step(&mut session, &mut state, dt);
        }
        let world = &session.loader.as_ref().unwrap().content.actors.world;
        let human = world.human(actor).unwrap();
        assert_eq!(world.state(actor).unwrap().pos(), [x, 0.0, 3.0]);
        assert_eq!(human.runtime.pos, [x, 0.0, 3.0]);
        assert_eq!(session.collision.dynamic_entry_count(), 2);
        for (index, offset) in DYN_COLLS_OFFSET.into_iter().enumerate() {
            let object = human.runtime.coll_objects[index].as_ref().unwrap();
            let key = DynamicCollisionKey::Actor {
                actor,
                slot: index as u32,
            };
            assert_eq!(object.key(), key);
            assert_eq!(object.sphere_pos, [x, offset, 3.0]);
            let current = session.collision.dynamic_cell(object).unwrap();
            assert_eq!(current.x, cell);
            assert!(current.objects.contains(&key));
        }
    }
    assert!(!session.script_controls_animation(model.root()));
    close(&mut session, &mut state);
}
