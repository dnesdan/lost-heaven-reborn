// Real mission actors, VM leases, model arena and collision grid. The
// synthetic scene needs only the indicated Init owners, not game data.
use super::*;
use crate::actor_world::{get_frame_actor, live_frame_key};
use crate::game_mission_core::ACTOR_BOX_NEW;
use crate::mission_options::OPTION_LOW;
use crate::original_program::RuntimeFields;

fn init_physics(session: &mut MissionLoadSession) {
    session.mission_options.set_game_sounds(OPTION_LOW);
    session.mission_options.set_game_effects(OPTION_LOW);
    session
        .collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -2.0,
            min_z: -5.0,
            cell_size_x: 2.0,
            cell_size_z: 10.0,
            width: 64,
            height: 4,
        });
    session.player_select_for_init().unwrap();
    session.actors_game_init_for_init().unwrap();
    session.actor_lists_for_init().unwrap();
    session.mark_game_initialized_for_init().unwrap();
}

#[test]
fn explosion_moves_a_loaded_scene_box_across_cells_and_updates_its_live_matrices() {
    let fixture = ScriptTestFixture::new("blast-scene-box");
    let mut payload = vec![0, 1];
    for field in [1.0f32, 1.0, 2.0, 0.45, 0.01] {
        payload.extend(field.to_le_bytes());
    }
    let mut records = chunk(0xae20, &actor_record(b"parcel", ACTOR_BOX_NEW, &payload));
    records.extend(detector_actor_chunk(
        b"button",
        b"blast",
        b"explosion 4,8\nwait 5000",
    ));
    let start = [1.96875, 0.0, 0.0];
    fixture.write_mission(
        "scene_box",
        &four_ds(&[dummy_frame_at(b"parcel", start), dummy_frame(b"button")]),
        &scene2(&records),
    );
    let (mut session, _) = open_test_mission(&fixture, "scene_box");
    let mut scripts = MissionScriptTickState::new();
    let actor = world(&session)
        .owned_actor_references()
        .find(|&id| world(&session).box_new(id).is_ok())
        .unwrap();
    let frame = world(&session).state(actor).unwrap().frame.unwrap();
    let key = live_frame_key(&session.arena, frame).unwrap();
    session
        .arena
        .set_hr_bounds_for_test(key, [[-0.1; 3], [0.1; 3]]);
    init_physics(&mut session);
    let original = &world(&session).box_new(actor).unwrap().thing;
    let collision = original.coll.key();
    let old_inverse = original.inv_matrix;
    assert_eq!(original.thing_type, PHTHING_BOX);
    assert_eq!(session.collision.dynamic_cell(&original.coll).unwrap().x, 1);
    assert!(session.actor_lists.inactive_actors.contains(&actor));
    let entries = session.collision.dynamic_entry_count();

    step(&mut session, &mut scripts, 16);
    let hit = world(&session).box_new(actor).unwrap();
    assert_eq!(hit.hit, 1);
    assert!(hit.thing.velocity[0] > 0.0);
    assert!(session.actor_lists.active_actors.contains(&actor));
    assert_eq!(session.arena.frame_world_position(key).unwrap(), start);
    let mut previous = start;
    for _ in 0..4 {
        step(&mut session, &mut scripts, 16);
        let pos = session.arena.frame_world_position(key).unwrap();
        let matrix = session.arena.world_matrix(key).unwrap();
        assert!(pos[0] > previous[0] && pos[1] < previous[1]);
        previous = pos;
        let actors = &session.loader.as_ref().unwrap().content.actors.world;
        let body = &actors.box_new(actor).unwrap().thing;
        let coll = actors.resolve_dynamic_collision_object(collision).unwrap();
        assert_eq!(actors.state(actor).unwrap().pos(), pos);
        assert_eq!(coll.owner, Some(actor));
        assert_eq!(coll.frame, Some(frame));
        assert_eq!(coll.sphere_pos, pos);
        assert_eq!(body.matrix, matrix);
        assert_ne!(body.inv_matrix, old_inverse);
        for (binding, expected) in [(coll.matrix, matrix), (coll.inv_matrix, body.inv_matrix)] {
            assert_eq!(
                actors
                    .resolve_dynamic_collision_matrix(&mut session.arena, binding.unwrap())
                    .unwrap(),
                expected.elements
            );
        }
        assert_eq!(session.collision.dynamic_entry_count(), entries);
        assert!(actors.public_physics_actors().is_empty());
    }
    let body = &world(&session).box_new(actor).unwrap().thing;
    let cell = session.collision.dynamic_cell(&body.coll).unwrap();
    assert_eq!(cell.x, 2);
    assert!(cell.objects.contains(&collision));
    assert!(!session
        .collision
        .dynamic_slot(1, cell.y)
        .is_some_and(|old| old.objects.contains(&collision)));
    close(session, scripts);
}

fn registers(session: &MissionLoadSession, actor: ActorReferenceId) -> &RuntimeFields {
    &world(session)
        .detector(actor)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap()
        .fields
}

#[test]
fn spawn_limit_invalidates_both_programs_then_releases_the_frame_for_another_script() {
    use std::fmt::Write;
    let fixture = ScriptTestFixture::new("physics-limit");
    let mut batch = String::from("commandblock 1\ndim_frm 1\ndim_act 4\ndim_flt 2\n");
    for index in 0..30 {
        let speed = if index == 0 { -1 } else { 0 };
        writeln!(
            batch,
            "findframe 0,\"prop{index}\"\ncreate_physicalobject 0,0,{speed},2"
        )
        .unwrap();
    }
    // The leased VM must see the cleared register before NextCommand.
    // A fresh lookup can still find the queued actor until the second
    // invalidation. Its frame must decline a second owner in this pass.
    batch.push_str(
        "findactor 0,\"prop0\"\nfindactor 1,\"prop1\"\nsetnullactor 2\ncommandblock 0\n\
         commandblock 1\nfindframe 0,\"prop30\"\ncreate_physicalobject 0,1,-1,2\n\
         compareactors 0,2,0\nfindactor 3,\"prop0\"\ncompareactors 3,2,1\n\
         findframe 0,\"prop0\"\ncreate_physicalobject 0,1,1,8\ncommandblock 0\nwait 5000",
    );
    // Keep the wait outside both batches. UseDetector advances one command,
    // and only the next COMMANDBLOCK enables both creations in a single pass.
    // mafia-re 2a0d9f5 game/actors/C_detector.cpp:380-389,453-459,
    // game/mission/C_program.cpp:2768-2778,3656-3659.
    let next =
        b"commandblock 1\ndim_act 2\ndim_frm 1\nfindactor 0,\"prop0\"\nfindactor 1,\"prop1\"\n\
                 commandblock 0\ndetector_waitforuse\ncommandblock 1\n\
                 findframe 0,\"prop0\"\ncreate_physicalobject 0,0,0,3\n\
                 findframe 0,\"prop31\"\ncreate_physicalobject 0,0,0,4\ncommandblock 0\nwait 5000";
    // The active list is built from the last primary actor first.
    let mut records = detector_actor_chunk(b"next", b"reuse", next);
    records.extend(detector_actor_chunk(b"first", b"batch", batch.as_bytes()));
    fixture.write_mission(
        "spawn_limit",
        &four_ds(&[dummy_frame(b"next"), dummy_frame(b"first")]),
        &scene2(&records),
    );
    let (mut session, _) = open_test_mission(&fixture, "spawn_limit");
    let mut scripts = MissionScriptTickState::new();
    let frames: Vec<_> = (0..32)
        .map(|index| {
            add_box(
                &mut session,
                format!("prop{index}").as_bytes(),
                [index as f32 * 3.0, 5.0, 0.0],
            )
        })
        .collect();
    init_physics(&mut session);
    let [first, next]: [ActorReferenceId; 2] = session
        .actor_lists
        .active_actors
        .clone()
        .try_into()
        .unwrap();
    let refs = session.arena.frame(frames[0]).unwrap().references;
    let entries = session.collision.dynamic_entry_count();
    step(&mut session, &mut scripts, 16);
    let initial = session.physics_clear_statics().0.to_vec();
    assert_eq!(initial.len(), 30);
    let oldest = initial[0];
    assert_eq!(registers(&session, first).get_actor_reg(0), Some(oldest));
    assert_eq!(registers(&session, next).get_actor_reg(0), Some(oldest));
    let wait_pc = registers(&session, next).program_counter();
    assert!(!registers(&session, next).continuation());
    assert!(!scripts.is_waiting_for_use(next));
    assert!(session.actor_lists.active_actors.contains(&next));
    assert!(session.actor_lists.active_actors.contains(&oldest));
    assert_eq!(session.arena.frame(frames[0]).unwrap().references, refs + 1);
    let body = world(&session).public_physics(oldest).unwrap();
    let old_collision = body.coll.key();
    let PhThingSound::Frame(sound) = body.sound else {
        panic!("missing sound owner")
    };
    assert!(live_frame_key(&session.arena, sound).is_ok());

    step(&mut session, &mut scripts, 16);
    let after = session.physics_clear_statics().0.to_vec();
    assert_eq!(after.len(), 30);
    assert_eq!(&after[..29], &initial[1..]);
    assert_eq!(world(&session).public_physics_actors(), after);
    assert_eq!(session.collision.dynamic_entry_count(), entries + 30);
    assert_eq!(
        registers(&session, first).floats.as_deref().unwrap(),
        &[1.0, 0.0]
    );
    assert_eq!(registers(&session, first).get_actor_reg(3), None);
    for id in [first, next] {
        assert_eq!(registers(&session, id).get_actor_reg(0), None);
        assert_eq!(registers(&session, id).get_actor_reg(1), Some(initial[1]));
    }
    assert!(world(&session).state(oldest).is_err());
    assert!(!session.actor_lists.active_actors.contains(&oldest));
    assert!(world(&session)
        .resolve_dynamic_collision_object(old_collision)
        .is_none());
    assert!(live_frame_key(&session.arena, sound).is_err());
    assert_eq!(session.arena.frame(frames[0]).unwrap().references, refs);
    assert!(get_frame_actor(&session.arena, frames[0])
        .unwrap()
        .is_none());
    assert_eq!(
        session.arena.frame_world_position(frames[0]).unwrap(),
        [0.0, 5.0, 0.0]
    );
    let newest = world(&session).public_physics(after[29]).unwrap();
    assert_eq!(
        newest.coll.frame,
        Some(session.arena.lookup_reference(frames[30]))
    );
    assert!(newest.velocity[1] > 1.0);

    // The other detector reuses the released frame and schedules two
    // inactive actors for removal in the same pass.
    assert!(scripts.is_waiting_for_use(next));
    assert_eq!(registers(&session, next).program_counter(), wait_pc);
    assert!(session.actor_lists.inactive_actors.contains(&next));
    assert!(!session.actor_lists.active_actors.contains(&next));
    scripts.trigger_detector_use(next);
    step(&mut session, &mut scripts, 16);
    assert!(!scripts.is_waiting_for_use(next));
    assert_eq!(registers(&session, next).program_counter(), wait_pc + 1);
    assert!(session.actor_lists.active_actors.contains(&next));
    assert!(!session.actor_lists.inactive_actors.contains(&next));
    assert_eq!(session.physics_clear_statics().0, after.as_slice());
    assert!(get_frame_actor(&session.arena, frames[0])
        .unwrap()
        .is_none());
    step(&mut session, &mut scripts, 16);
    assert_eq!(registers(&session, next).program_counter(), wait_pc + 7);
    assert!(!registers(&session, next).continuation());
    let live = session.physics_clear_statics().0;
    assert_eq!(live.len(), 30);
    assert_eq!(&live[..28], &after[2..]);
    assert_eq!(world(&session).public_physics_actors(), live);
    for &retired in &initial[1..3] {
        assert!(world(&session).state(retired).is_err());
        assert!(!session.actor_lists.inactive_actors.contains(&retired));
    }
    for id in [first, next] {
        assert_eq!(registers(&session, id).get_actor_reg(1), None);
    }
    for (actor, frame, weight) in [(live[28], frames[0], 3.0), (live[29], frames[31], 4.0)] {
        let body = world(&session).public_physics(actor).unwrap();
        assert_eq!(body.coll.frame, Some(session.arena.lookup_reference(frame)));
        assert_eq!(body.weight, weight);
        assert!(body.coll.in_cell());
        assert!(session.actor_lists.inactive_actors.contains(&actor));
    }
    assert_eq!(session.collision.dynamic_entry_count(), entries + 30);
    close(session, scripts);
}
