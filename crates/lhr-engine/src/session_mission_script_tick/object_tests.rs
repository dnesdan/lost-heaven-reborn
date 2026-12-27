// Live programs over synthetic, opened scenes. No original data required.
use super::*;
use crate::actor_frames::ModelActorFrames;
use crate::actor_world::{ActorWorld, FrameActorData, ACTSTATE_ACTIVE, ACTSTATE_INACTIVE};
use crate::door_actor::{DoorMotionState, DoorState, DOORF_NO_USE, DOORF_USING};
use crate::frame_transform::FrameKey;
use crate::game_collision::{DynamicCollisionGrid, DynamicCollisionMatrix};
use crate::ph_thing_state::{PhThingSound, PHTHING_BOX};
use crate::using_object::{UsingObjectId, USING_ACTION_CLOSE_DOOR, USING_ACTION_OPEN_DOOR};

#[path = "physics_object_tests.rs"]
mod physics_object_tests;

fn world(session: &MissionLoadSession) -> &ActorWorld {
    &session.loader().unwrap().content.actors.world
}

fn open_objects(
    tag: &str,
    source: &[u8],
    door: bool,
) -> (
    ScriptTestFixture,
    MissionLoadSession,
    MissionScriptTickState,
) {
    let fixture = ScriptTestFixture::new(tag);
    let mut body = Vec::new();
    if door {
        let mut data = vec![8, 0, 0, 0, 0, 0, 0];
        data.extend(0.5f32.to_le_bytes());
        data.extend([0, 0]);
        data.extend(0.0078125f32.to_le_bytes());
        data.extend(0.015625f32.to_le_bytes());
        data.extend([0; 48]);
        data.push(0);
        body.extend(chunk(0xae20, &actor_record(b"cabinet", 6, &data)));
    }
    body.extend(detector_actor_chunk(b"button", b"objects", source));
    fixture.write_mission(
        "object_test",
        &four_ds(&[dummy_frame(b"button"), dummy_frame(b"cabinet")]),
        &scene2(&body),
    );
    let (mut session, _) = open_test_mission(&fixture, "object_test");
    session
        .collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -100.0,
            min_z: -100.0,
            cell_size_x: 10.0,
            cell_size_z: 10.0,
            width: 20,
            height: 20,
        });
    (fixture, session, MissionScriptTickState::new())
}

fn step(session: &mut MissionLoadSession, scripts: &mut MissionScriptTickState, dt: u32) {
    let report = tick_mission_scripts_in_gameplay(session, scripts, dt).unwrap();
    assert_eq!(scripts.global_init_frontier, None);
    assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
}

fn close(mut session: MissionLoadSession, mut scripts: MissionScriptTickState) {
    release_mission_script_tick_state(&mut session, &mut scripts);
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

fn init_door(session: &mut MissionLoadSession) -> (ActorReferenceId, FrameKey) {
    let actor = world(session)
        .owned_actor_references()
        .find(|&actor| world(session).door(actor).is_ok())
        .unwrap();
    let frame = FrameKey(
        world(session)
            .state(actor)
            .unwrap()
            .frame
            .unwrap()
            .identity(),
    );
    session
        .arena
        .set_hr_bounds_for_test(frame, [[0.0, 0.0, -0.02], [0.8, 1.0, 0.02]]);
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .reset_door_links(actor)
        .unwrap();
    Pc24PrecisionState::run_owner(
        session,
        |s| &mut s.precision,
        |s| {
            s.door_game_init_for_test(actor).unwrap();
        },
    );
    session.rebuild_actor_lists_from_mission().unwrap();
    (actor, frame)
}

fn leaf(session: &MissionLoadSession, door: ActorReferenceId) -> &DoorState {
    world(session).door(door).unwrap()
}

fn listed(session: &MissionLoadSession, door: ActorReferenceId) -> usize {
    session
        .using_object
        .objects()
        .iter()
        .filter(|entry| entry.object == UsingObjectId::Door(door))
        .count()
}

#[test]
fn gallery_use_gate_then_open_moves_the_live_leaf_before_the_next_script_request() {
    let (_fixture, mut session, mut scripts) = open_objects(
        "objects-use",
        b"commandblock 1\ndim_act 1\nfindactor 0,\"cabinet\"\ndoor_enableus 0,0\n\
          detector_waitforuse\ndoor_open 0,1\ndoor_open 0,0\ncommandblock 0",
        true,
    );
    let (door, frame) = init_door(&mut session);
    let closed = session.arena.world_matrix(frame).unwrap();
    let inverse = leaf(&session, door).inv_matrix;
    assert_eq!(listed(&session, door), 1);
    step(&mut session, &mut scripts, 16);
    assert_eq!(listed(&session, door), 0);
    assert_eq!(leaf(&session, door).flags & (DOORF_NO_USE | DOORF_USING), 0);
    let button = scripts.waiting_for_use[0].actor;
    step(&mut session, &mut scripts, 16);
    assert_eq!(
        leaf(&session, door).motion_state(),
        Some(DoorMotionState::Closed)
    );
    scripts.trigger_detector_use(button);
    step(&mut session, &mut scripts, 16);
    assert_eq!(
        leaf(&session, door).motion_state(),
        Some(DoorMotionState::Closed)
    );
    step(&mut session, &mut scripts, 16);
    assert_eq!(
        leaf(&session, door).motion_state(),
        Some(DoorMotionState::Opening)
    );
    assert_eq!(leaf(&session, door).angle, 0.0);
    assert!(session.actor_lists.active_actors.contains(&door));
    step(&mut session, &mut scripts, 16);
    assert_eq!(
        leaf(&session, door).motion_state(),
        Some(DoorMotionState::Opening)
    );
    assert_eq!(leaf(&session, door).angle, 0.125);
    assert_ne!(session.arena.world_matrix(frame).unwrap(), closed);
    assert_ne!(leaf(&session, door).inv_matrix, inverse);
    assert!(leaf(&session, door).coll.in_cell());
    step(&mut session, &mut scripts, 48);
    let open = leaf(&session, door);
    assert_eq!(open.motion_state(), Some(DoorMotionState::Open));
    assert_eq!(open.angle, open.max_angle);
    assert_eq!(open.using_object.item.ammo_loaded, USING_ACTION_CLOSE_DOOR);
    assert_eq!(listed(&session, door), 0);
    assert!(session.actor_lists.inactive_actors.contains(&door));
    close(session, scripts);
}

#[test]
fn lock_use_membership_and_manual_close_share_the_initialized_actor() {
    let (_fixture, mut session, mut scripts) = open_objects(
        "objects-lock",
        b"commandblock 1\ndim_act 2\nfindactor 0,\"cabinet\"\nfindactor 1,\"button\"\n\
          door_lock 0,1\ndoor_open 0,1\ndoor_open 1,1\ndoor_enableus 0,0\n\
          door_enableus 0,1\ndoor_enableus 0,1\ncommandblock 0",
        true,
    );
    let (door, _) = init_door(&mut session);
    step(&mut session, &mut scripts, 16);
    assert!(leaf(&session, door).is_locked());
    assert_eq!(
        leaf(&session, door).motion_state(),
        Some(DoorMotionState::Closed)
    );
    assert_eq!(listed(&session, door), 1);
    assert!(leaf(&session, door).using_listed);
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .set_door_locked(door, false)
        .unwrap();
    Pc24PrecisionState::run_owner(
        &mut session,
        |s| &mut s.precision,
        |s| {
            assert!(s.use_initialized_door(door, None).unwrap());
            s.tick_mission_objects(64).unwrap();
            assert_eq!(leaf(s, door).motion_state(), Some(DoorMotionState::Open));
            assert!(s.use_initialized_door(door, None).unwrap());
            s.tick_mission_objects(32).unwrap();
        },
    );
    let closed = leaf(&session, door);
    assert_eq!(closed.motion_state(), Some(DoorMotionState::Closed));
    assert_eq!(closed.angle, 0.0);
    assert_eq!(closed.using_object.item.ammo_loaded, USING_ACTION_OPEN_DOOR);
    close(session, scripts);
}

#[test]
fn immediate_pose_parses_integer_percent_clamps_and_still_marks_zero_open() {
    for (percent, expected) in [("12.5", 0.06), ("1e2", 0.005), ("105", 0.5), ("-5", 0.0)] {
        let source = format!(
            "commandblock 1\ndim_act 1\nfindactor 0,\"cabinet\"\ndoor_setopenpose 0,{percent}\ncommandblock 0"
        );
        let (_fixture, mut session, mut scripts) =
            open_objects("objects-pose", source.as_bytes(), true);
        let (door, frame) = init_door(&mut session);
        let before = session.arena.world_matrix(frame).unwrap();
        step(&mut session, &mut scripts, 16);
        assert_eq!(leaf(&session, door).angle, expected);
        assert_eq!(
            leaf(&session, door).motion_state(),
            Some(DoorMotionState::Open)
        );
        assert_eq!(
            world(&session).actor_act_state_word(door),
            Ok(ACTSTATE_INACTIVE)
        );
        assert_eq!(
            session.arena.world_matrix(frame).unwrap() != before,
            expected != 0.0
        );
        close(session, scripts);
    }
}

fn add_box(session: &mut MissionLoadSession, name: &[u8], pos: [f32; 3]) -> FrameKey {
    let scene = session.scene().unwrap().unwrap();
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    let arena = &mut session.arena;
    let frame = arena.create_dummy_frame().unwrap();
    arena.set_frame_name(frame, Some(name)).unwrap();
    arena.set_frame_position(frame, pos).unwrap();
    arena.link_frame(frame, Some(primary), 0).unwrap();
    arena.scene_add_frame(scene, frame).unwrap();
    arena.set_hr_bounds_for_test(frame, [[-0.1; 3], [0.1; 3]]);
    arena.release(frame).unwrap();
    frame
}

#[test]
fn script_explosion_wakes_the_existing_body_and_preserves_its_frame_and_collision() {
    let (_fixture, mut session, mut scripts) = open_objects(
        "blast-body",
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"parcel\"\ncreate_physicalobject 0,0,0,2\n\
          commandblock 0\nexplosion 4,8\nwait 5000",
        false,
    );
    let frame = add_box(&mut session, b"parcel", [2.0, 0.0, 0.0]);
    session.game_initialized = true;
    session.mission_options.set_game_sounds(crate::mission_options::OPTION_LOW);
    step(&mut session, &mut scripts, 16);
    let [actor]: [ActorReferenceId; 1] = world(&session).public_physics_actors().try_into().unwrap();
    assert!(session.actor_lists.inactive_actors.contains(&actor));
    let original = world(&session).public_physics(actor).unwrap();
    assert_eq!(original.velocity, [0.0; 3]);
    let entries = session.collision.dynamic_entry_count();
    step(&mut session, &mut scripts, 16);
    let body = world(&session).public_physics(actor).unwrap();
    assert_eq!(body.velocity, [2.0, 0.0, 0.0]);
    assert_ne!(body.rot_velocity, [0.0; 3]);
    assert_eq!(body.coll.frame, Some(session.arena.lookup_reference(frame)));
    assert_eq!(session.collision.dynamic_entry_count(), entries);
    assert!(session.actor_lists.active_actors.contains(&actor));
    assert!(!session.actor_lists.inactive_actors.contains(&actor));
    close(session, scripts);
}

#[test]
fn physical_objects_bind_live_frames_before_impulse_and_decline_a_second_owner() {
    let (_fixture, mut session, mut scripts) = open_objects(
        "objects-physics",
        b"commandblock 1\ndim_frm 3\nfindframe 0,\"projectile\"\nfindframe 1,\"resting\"\n\
          create_physicalobject 2,1,-1,2\ncreate_physicalobject 0,1,-1.25,0.375\n\
          create_physicalobject 0,1,6,9\ncreate_physicalobject 1,0,0,2.5\ncommandblock 0",
        false,
    );
    let projectile = add_box(&mut session, b"projectile", [0.0; 3]);
    let resting = add_box(&mut session, b"resting", [3.0, 5.0, 2.0]);
    let refs = session.arena.frame(projectile).unwrap().references;
    session.game_initialized = true;
    session.game_inline.seed_random(1);
    step(&mut session, &mut scripts, 16);
    let [first, second]: [ActorReferenceId; 2] =
        world(&session).public_physics_actors().try_into().unwrap();
    assert_eq!(session.physics_clear_statics().0, &[first, second]);
    assert_eq!(session.game_inline.random_source().next_raw(), Some(26500));
    assert_eq!(
        session.arena.frame(projectile).unwrap().references,
        refs + 1
    );
    assert!(session.actor_lists.active_actors.contains(&first));
    assert!(session.actor_lists.inactive_actors.contains(&second));
    let active = world(&session).public_physics(first).unwrap();
    assert_eq!(active.thing_type, PHTHING_BOX);
    assert_eq!(active.weight, 1.0);
    assert_eq!(active.friction, 0.45);
    assert_eq!(active.velocity, [0.0, 1.26, 0.0]);
    assert!(active.rot_velocity[0] < -active.rot_velocity[2]);
    assert!(active.rot_velocity[2] > 0.0);
    assert!(active.coll.in_cell());
    assert_eq!(
        active.coll.matrix,
        Some(DynamicCollisionMatrix::PhThingMatrix(first))
    );
    assert_eq!(
        active.coll.frame,
        Some(session.arena.lookup_reference(projectile))
    );
    assert!(matches!(active.sound, PhThingSound::Frame(_)));
    assert_eq!(
        world(&session).actor_act_state_word(first),
        Ok(ACTSTATE_ACTIVE)
    );
    assert!(world(&session).state(first).unwrap().is_unknown65());
    let inactive = world(&session).public_physics(second).unwrap();
    assert_eq!(inactive.weight, 2.5);
    assert_eq!(inactive.velocity, [0.0; 3]);
    assert_eq!(inactive.rot_velocity, [0.0; 3]);
    assert_eq!(
        inactive.coll.frame,
        Some(session.arena.lookup_reference(resting))
    );
    let reference = session.arena.lookup_reference(projectile);
    assert_eq!(
        ModelActorFrames::borrow(&mut session.arena, true)
            .actor_data(reference)
            .unwrap(),
        FrameActorData::Present(Some(first))
    );
    step(&mut session, &mut scripts, 16);
    let moved = session.arena.frame_world_position(projectile).unwrap();
    assert!(moved[1] > 0.0);
    assert_eq!(
        world(&session)
            .public_physics(first)
            .unwrap()
            .coll
            .sphere_pos,
        moved
    );
    assert_eq!(
        session.arena.frame_world_position(resting).unwrap(),
        [3.0, 5.0, 2.0]
    );
    close(session, scripts);
}
