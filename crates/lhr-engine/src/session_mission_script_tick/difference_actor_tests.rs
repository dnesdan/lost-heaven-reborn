use super::*;
use crate::game_housekeeping::FRAME_TYPE_MODEL;

fn character(fixture: &ScriptTestFixture, payload: &[u8]) -> Vec<u8> {
    let rig = [
        b"base".as_slice(),
        b"back1",
        b"back2",
        b"neck",
        b"r_hand",
        b"l_hand",
        b"notify",
    ];
    fixture.write("Models/rig.4ds", &four_ds(&rig.map(dummy_frame)));
    let mut model = frame_record(FRAME_TYPE_MODEL, b"extra", b"holder");
    model.extend(name(b"rig.i3d"));
    let mut record = chunk(CT_DIFF_FRAME, &model);
    record.extend(chunk(CT_DIFF_FRAME_ACTOR, payload));
    record
}

#[test]
fn load_differences_player_file_data_initializes_a_human_entity_and_releases_it() {
    let fixture = ScriptTestFixture::new("difference-character");
    let mut actor = 2u32.to_le_bytes().to_vec();
    actor.push(6);
    actor.extend(1u32.to_le_bytes());
    actor.extend(3u32.to_le_bytes());
    actor.extend([0u8; 64]);
    fixture.write(
        "diff/extra.chg",
        &chunk(CT_DIFF, &character(&fixture, &actor)),
    );
    let (mut session, _, mut scripts) = open(
        &fixture,
        b"loaddifferences \"extra.chg\"\ncleardifferences\nwait 3000",
    );
    session
        .select_host_message_pump(crate::host_message_pump::HostMessagePumpMode::NoWindow)
        .unwrap();
    session
        .collision
        .install_dynamic_grid_for_test(crate::game_collision::DynamicCollisionGrid {
            min_x: -100.,
            min_z: -100.,
            cell_size_x: 10.,
            cell_size_z: 10.,
            width: 20,
            height: 20,
        });
    let before = session.owned_counts().unwrap();
    step(&mut session, &mut scripts);
    let frame = live_frame_key(&session.arena, session.game_lists.diff_frames[0]).unwrap();
    let slot = get_frame_actor(&session.arena, frame).unwrap().unwrap();
    let actor = session.arena.actor_data_record(slot).unwrap().unwrap();
    let world = &session.loader().unwrap().content.actors.world;
    assert_eq!(world.actor_type_word(actor).unwrap(), 27);
    let human = world.human(actor).unwrap();
    assert_eq!(human.human_type_mask(), 1);
    assert_eq!(human.voice_index(), 3);
    assert!(human.runtime.game_init_entered);
    assert_eq!(session.game_state().get_player(), None);
    assert!(session.actor_lists.active_actors().contains(&actor));
    let live = session.owned_counts().unwrap();
    assert_eq!(live.poses, before.poses + 3);
    assert_eq!(
        live.collision_dynamic_objects,
        before.collision_dynamic_objects + 2
    );
    step(&mut session, &mut scripts);
    let after = session.owned_counts().unwrap();
    assert_eq!(after.poses, before.poses);
    assert_eq!(
        after.collision_dynamic_objects,
        before.collision_dynamic_objects
    );
    assert!(!session.actor_lists.active_actors().contains(&actor));
    assert!(session.arena.frame(frame).is_err());
    finish(session, scripts);
}

#[test]
fn load_differences_rejects_repeated_ownership_and_retires_the_first_binding_once() {
    for (tag, reason) in [
        ("frame", "duplicate difference frame"),
        ("actor", "difference actor slot already belongs to"),
    ] {
        let fixture = ScriptTestFixture::new(&format!("difference-duplicate-{tag}"));
        let mut records = dummy(b"unique", b"holder");
        if tag == "actor" {
            records.extend(chunk(CT_DIFF_FRAME_ACTOR, &1u32.to_le_bytes()));
            records.extend(chunk(CT_DIFF_FRAME_ACTOR, &33u32.to_le_bytes()));
        } else {
            records.extend(dummy(b"unique", b"trigger"));
        }
        fixture.write("diff/duplicate.chg", &chunk(CT_DIFF, &records));
        let (mut session, scene, mut scripts) = open(
            &fixture,
            b"commandblock 1\nloaddifferences \"duplicate.chg\"\nsetmissionnumber 19\ncommandblock 0",
        );
        tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 1).unwrap();
        assert_eq!(scripts.frontiers.len(), 1);
        assert!(
            scripts.frontiers[0].reason.contains(reason),
            "{:?}",
            scripts.frontiers
        );
        assert_eq!(session.mission_counters.next_mission_number(), 0);
        assert_eq!(session.game_lists.diff_frames.len(), 1);
        let frame = find(&session, scene, b"unique").unwrap();
        assert_eq!(
            session.arena.links(frame).unwrap().parent,
            find(&session, scene, b"holder")
        );
        if tag == "actor" {
            let slot = get_frame_actor(&session.arena, frame).unwrap().unwrap();
            let actor = session.arena.actor_data_record(slot).unwrap().unwrap();
            assert_eq!(
                session
                    .loader()
                    .unwrap()
                    .content
                    .actors
                    .world
                    .actor_type_word(actor)
                    .unwrap(),
                1
            );
        }
        finish(session, scripts);
    }
}

#[test]
fn load_differences_unpublished_actor_and_program_are_retired_at_close() {
    for (tag, broken, error) in [
        ("actor", CT_DIFF_FRAME_ACTOR, "MissingVersion"),
        ("source", CT_DIFF_PROGRAMS, "LoadSourceCode"),
    ] {
        let fixture = ScriptTestFixture::new(&format!("difference-broken-{tag}"));
        let records = if broken == CT_DIFF_FRAME_ACTOR {
            character(&fixture, &2u32.to_le_bytes())
        } else {
            let mut programs = program_record(b"kept", b"end")[6..].to_vec();
            programs.extend([0, 3, 0, 0, 0, b'b', b'a', b'd', 8, 0, 0, 0, b'x']);
            chunk(CT_DIFF_PROGRAMS, &programs)
        };
        fixture.write("diff/broken.chg", &chunk(CT_DIFF, &records));
        let (mut session, _, mut scripts) = open(
            &fixture,
            b"commandblock 1\nloaddifferences \"broken.chg\"\nsetmissionnumber 19\ncommandblock 0",
        );
        tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 1).unwrap();
        assert_eq!(scripts.frontiers.len(), 1, "{tag}");
        let reason = &scripts.frontiers[0].reason;
        assert!(reason.contains(error), "{reason}");
        assert_eq!(session.mission_counters.next_mission_number(), 0);
        assert_eq!(
            session.game_state().diff_programs().len(),
            usize::from(broken == CT_DIFF_PROGRAMS)
        );
        finish(session, scripts);
    }
}
