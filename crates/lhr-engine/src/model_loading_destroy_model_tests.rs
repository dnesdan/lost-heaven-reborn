use super::*;

#[test]
fn destroy_model_runs_close_once_and_retires_the_root() {
    // LS3DF RVA 0x33480 `I3D_model::~I3D_model`
    // (mafia-re ls3df/I3D/frames/I3d_model.cpp:25-30): body is Close.
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let root = model.root();
    arena.destroy_model(model).unwrap();
    assert!(matches!(
        arena.model(model),
        Err(ModelError::UnknownModel(_))
    ));
    assert!(matches!(
        arena.frame(root),
        Err(ModelError::UnknownFrame(_))
    ));
    assert!(matches!(
        arena.destroy_model(model),
        Err(ModelError::UnknownModel(_))
    ));
}

#[test]
fn destroy_model_releases_members_but_keeps_external_survivors() {
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let member = arena
        .insert(
            I3dFrameState::dummy(),
            None,
            b"m".to_vec(),
            Vec::new(),
            Some([[0.0; 3]; 2]),
        )
        .unwrap();
    arena.add_frame(model, member).unwrap();
    arena.retain(member).unwrap();
    arena.destroy_model(model).unwrap();
    assert!(arena.frame(member).is_ok());
    // Three holds (creator insert + model membership + external retain)
    // minus the model's hold released by Close: creator + external remain.
    assert_eq!(arena.frame(member).unwrap().references, 2);
    arena.release(member).unwrap();
}

#[test]
fn target_frame_create_add_delete_and_unlink_all_children() {
    let mut arena = ModelArena::default();
    let target_a = arena.create_target_frame().unwrap();
    let target_b = arena.create_target_frame().unwrap();
    assert_eq!(arena.state(target_a).unwrap().kind, FrameKind::Target);
    assert_eq!(arena.target_state(target_a).unwrap().flags(), 1);
    assert!(arena.target_state(target_a).unwrap().frames().is_empty());

    let child1 = arena.create_dummy_frame().unwrap();
    let child2 = arena.create_dummy_frame().unwrap();
    let child3 = arena.create_dummy_frame().unwrap();

    // Add child1 & child2 to target_a, self-link is a no-op.
    arena.target_add_frame(target_a, target_a).unwrap();
    assert!(arena.target_state(target_a).unwrap().frames().is_empty());
    arena.target_add_frame(target_a, child1).unwrap();
    arena.target_add_frame(target_a, child2).unwrap();
    assert_eq!(
        arena.target_state(target_a).unwrap().frames(),
        &[child1, child2]
    );
    assert_ne!(arena.state(child1).unwrap().flags & 0x4000, 0);
    assert_ne!(arena.state(child2).unwrap().flags & 0x4000, 0);

    // Re-adding child1 to target_b removes it from target_a first.
    arena.target_add_frame(target_b, child1).unwrap();
    assert_eq!(arena.target_state(target_a).unwrap().frames(), &[child2]);
    assert_eq!(arena.target_state(target_b).unwrap().frames(), &[child1]);
    assert_ne!(arena.state(child1).unwrap().flags & 0x4000, 0);

    // Deleting a non-member is a non-fatal no-op; deleting child1 clears 0x4000.
    arena.target_delete_frame(target_a, child1).unwrap();
    assert_eq!(arena.target_state(target_a).unwrap().frames(), &[child2]);
    arena.target_delete_frame(target_b, child1).unwrap();
    assert!(arena.target_state(target_b).unwrap().frames().is_empty());
    assert_eq!(arena.state(child1).unwrap().flags & 0x4000, 0);
    arena.target_delete_frame(target_a, child2).unwrap();
    assert!(arena.target_state(target_a).unwrap().frames().is_empty());
    assert_eq!(arena.state(child2).unwrap().flags & 0x4000, 0);

    // UnlinkAllFrameChild detaches all direct children while keeping grandchildren intact.
    let parent = arena.create_dummy_frame().unwrap();
    arena.link_frame(child1, Some(parent), 0).unwrap();
    arena.link_frame(child2, Some(parent), 0).unwrap();
    arena.link_frame(child3, Some(child2), 0).unwrap();
    assert_eq!(arena.links(parent).unwrap().child_count, 2);

    arena.unlink_all_frame_children(parent).unwrap();
    assert_eq!(arena.links(parent).unwrap().child_count, 0);
    assert_eq!(arena.links(parent).unwrap().child, None);
    assert_eq!(arena.links(child1).unwrap().parent, None);
    assert_eq!(arena.links(child2).unwrap().parent, None);
    assert_eq!(arena.links(child3).unwrap().parent, Some(child2));

    // Clean release.
    for key in [child3, child2, child1, parent, target_b, target_a] {
        arena.release(key).unwrap();
    }
    assert_eq!(arena.live_frame_count(), 0);
}

#[test]
fn ergonomic_pose_and_tick_wrappers_manage_pose_refcounts_and_blend() {
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let part = arena.create_dummy_frame().unwrap();
    arena.set_frame_name(part, Some(b"neck")).unwrap();
    arena.add_frame(model, part).unwrap();

    // Without a controller yet, SetPoseBlend returns OBJECTNOTFOUND and tick_model returns false.
    assert_eq!(arena.set_model_pose_blend(model, 0.5).unwrap(), 0x8000_0006);
    assert!(!arena.tick_model(model, 16).unwrap());

    let pose = arena.create_pose().unwrap();
    assert_eq!(arena.pose(pose).unwrap().refcount(), 1);
    assert_eq!(arena.set_model_pose_named(model, b"neck", pose).unwrap(), 0);
    assert_eq!(arena.pose(pose).unwrap().refcount(), 2);
    assert_eq!(arena.set_model_pose_blend(model, 0.75).unwrap(), 0);
    assert_eq!(
        arena.original_model_pose_blend(model).unwrap(),
        0.75_f32.to_bits()
    );
    assert!(arena.tick_model(model, 16).unwrap());

    // Destroying model releases its interpolator hold; caller releases creator hold.
    arena.destroy_model(model).unwrap();
    assert_eq!(arena.pose(pose).unwrap().refcount(), 1);
    assert_eq!(arena.release_pose(pose).unwrap(), 0);
    assert!(arena.pose(pose).is_none());
    arena.release(part).unwrap();
}
