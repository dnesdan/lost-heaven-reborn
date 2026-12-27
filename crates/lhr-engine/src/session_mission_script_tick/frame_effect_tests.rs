use super::*;

mod switches {
    include!("frame_switch_tests.rs");
}

#[test]
fn vector_literal_moves_the_live_detector_and_arms_the_new_position() {
    let source = b"commandblock 1\ndim_frm 1\ndim_flt 4\nfindframe 0,\"\"\n\
        vect_set 1,8.25,1,-1.5\nfrm_setpos 0,1\ndetector_waitforuse 2002,0\ncommandblock 0";
    let mut m = TestMission::open("vector-arm", source);
    m.script_tick();
    m.check(6, &[0., 8.25, 1., -1.5]);
    let action = m
        .world()
        .detector(m.detector)
        .unwrap()
        .using_object
        .as_ref()
        .unwrap();
    assert_eq!(action.pos, [8.25, 1., -1.5]);
    m.finish();
}

#[test]
fn line_queries_read_both_inputs_before_writing_overlapping_vectors() {
    let mut m = TestMission::open(
        "vector-line",
        b"commandblock 1\ndim_flt 13\n\
        vect_set 0,1.25,1,1\nvect_set 3,0,0,8\ncoll_testline 6,0,3,7,10\n\
        coll_testline 0,0,3,0,3\ncommandblock 0",
    );
    m.session.collision = crate::mission_load_session::collision_response::wall_at_five();
    m.script_tick();
    let point = [1.25, 1., 5.];
    let normal = [0., 0., -1.];
    m.check(7, &[&point[..], &normal, &[1.], &point, &normal].concat());
    m.finish();
}

#[test]
fn invalid_vector_ranges_skip_the_query_and_a_miss_preserves_both_outputs() {
    let mut m = TestMission::open(
        "vector-miss",
        b"commandblock 1\ndim_flt 9\n\
        vect_set 0,1,1,1\nvect_set 3,0,0,-6\nvect_set 6,2,3,4\n\
        vect_set 7,7,7,7\nvect_set -1,7,7,7\ncoll_testline 6,0,3,0,7\n\
        coll_testline 7,-1,3,0,3\ncoll_testline 8,0,3,0,3\ncommandblock 0",
    );
    m.session.collision = crate::mission_load_session::collision_response::wall_at_five();
    m.script_tick();
    m.check(11, &[1., 1., 1., 0., 0., -6., 2., 3., 0.]);
    m.finish();
}

// Empty FINDFRAME uses the embedded program's owner, even while unparented.
const MOVE_AND_ARM: &[u8] = b"commandblock 1\ndim_frm 1\ndim_flt 4\nfindframe 0,\"\"\n\
    let flt[1] = 8\nlet flt[2] = 1\nlet flt[3] = 1\nfrm_setpos 0,1\n\
    detector_waitforuse 2002,0\nlet flt[0] = 42\ncommandblock 0";

#[test]
fn move_and_arm_in_one_block_uses_new_position_and_sector_for_interaction() {
    let mut m = TestMission::open("move-and-arm", MOVE_AND_ARM);
    let primary = m
        .session
        .arena
        .scene_primary_sector(m.scene)
        .unwrap()
        .frame();
    m.session.arena.link_frame(m.frame, None, 0).unwrap();
    m.tick(false);
    m.check(8, &[0., 8., 1., 1.]);
    assert_eq!(
        m.session.arena.links(m.frame).unwrap().parent,
        Some(primary)
    );
    let action = m
        .world()
        .detector(m.detector)
        .unwrap()
        .using_object
        .as_ref()
        .unwrap();
    assert_eq!(action.pos, [8., 1., 1.]);
    assert_eq!(
        action.sector,
        Some(m.session.arena.lookup_reference(primary))
    );
    assert!(m.session.gameplay_tick.interaction_prompt().is_none());
    m.tick(true);
    m.check(8, &[0., 8., 1., 1.]);

    assert!(m.session.apply_saved_player_pose([8., 0., 0.], 0.0));
    m.tick(false);
    assert_eq!(m.session.gameplay_tick.detector_action_id(), Some(2002));
    m.tick(true);
    m.check(9, &[0., 8., 1., 1.]);
    m.tick(false);
    assert_eq!(m.fields().floats.as_deref().unwrap()[0], 42.);
    m.finish();
}

#[test]
fn move_and_arm_keeps_non_sector_parent_and_samples_world_not_local_position() {
    let mut m = TestMission::open("move-parented", MOVE_AND_ARM);
    let arena = &mut m.session.arena;
    arena
        .set_frame_position(m.player_frame, [4., 0., 0.])
        .unwrap();
    arena.link_frame(m.frame, Some(m.player_frame), 0).unwrap();
    m.script_tick();
    m.check(8, &[0., 8., 1., 1.]);
    assert_eq!(
        m.session.arena.links(m.frame).unwrap().parent,
        Some(m.player_frame)
    );
    assert_eq!(
        m.session.arena.frame_local_position(m.frame).unwrap(),
        [8., 1., 1.]
    );
    let action = m
        .world()
        .detector(m.detector)
        .unwrap()
        .using_object
        .as_ref()
        .unwrap();
    assert_eq!(action.pos, [12., 1., 1.]);
    m.finish();
}

#[test]
fn move_and_arm_respects_a_locked_sector() {
    let mut m = TestMission::open("move-locked", MOVE_AND_ARM);
    let backdrop = m
        .session
        .arena
        .scene_backdrop_sector(m.scene)
        .unwrap()
        .frame();
    m.session
        .arena
        .link_frame(m.frame, Some(backdrop), 0)
        .unwrap();
    m.script_tick();
    m.check(8, &[0., 8., 1., 1.]);
    let action = m
        .world()
        .detector(m.detector)
        .unwrap()
        .using_object
        .as_ref()
        .unwrap();
    assert_eq!(action.pos, [8., 1., 1.]);
    assert_eq!(
        action.sector,
        Some(m.session.arena.lookup_reference(backdrop))
    );
    m.finish();
}
