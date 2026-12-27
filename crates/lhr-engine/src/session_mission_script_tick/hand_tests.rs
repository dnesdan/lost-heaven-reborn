// Use the same live model and actor across the global and per-actor VMs.
use super::*;
use crate::actor_world::ActorVtable;

// Exercise DuplicateHierarchy and InitBox over the synthetic mesh bounds.
fn prop(session: &mut MissionLoadSession) -> FrameKey {
    let scene = session.scene().unwrap().unwrap();
    let arena = &mut session.arena;
    let primary = arena.scene_primary_sector(scene).unwrap().frame();
    let model = session
        .driver
        .create_model_frame(arena, &session.resources, scene)
        .unwrap();
    let status = session
        .caches
        .open_static_model(
            arena,
            &session.installation,
            model,
            b"test.i3d",
            &mut session.cache_memory,
        )
        .unwrap();
    assert_eq!(status, 0);
    let root = model.root();
    arena.rename_original_model(model, Some(b"pistol")).unwrap();
    arena.set_frame_on(root, 1).unwrap();
    arena.link_frame(root, Some(primary), 0).unwrap();
    arena.scene_add_frame(scene, root).unwrap();
    arena.update_frame(root).unwrap();
    arena.release(root).unwrap();
    root
}

fn drops(session: &MissionLoadSession) -> Vec<ActorReferenceId> {
    let world = world(session);
    world
        .owned_actor_references()
        .filter(|&id| world.state(id).unwrap().vtable == ActorVtable::DropInWeapon)
        .collect()
}

fn settle(
    session: &mut MissionLoadSession,
    scripts: &mut MissionScriptTickState,
    actor: ActorReferenceId,
) {
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .set_actor_act_state(
            actor,
            ACTSTATE_INACTIVE,
            Some(session.game_inline.act_state_changed_mut()),
        )
        .unwrap();
    step(session, scripts, 16);
    assert!(world(session).state(actor).is_err());
    assert!(!session.actor_lists.active_actors().contains(&actor));
}

#[test]
fn global_link_and_entity_unlink_use_the_same_hand_model_until_the_box_rests() {
    let fixture = ScriptTestFixture::new("hand-entity");
    let mut body = chunk(
        0xae50,
        &program_record(
            b"GameInitStart",
            b"commandblock 1\ndim_act 1\ndim_frm 1\nfindactor 0,\"guard\"\n\
              findframe 0,\"pistol\"\nhuman_linktohand 0,0,left\ncommandblock 0",
        ),
    );
    body.extend(entity_actor_chunks(
        b"guard",
        b"give",
        b"commandblock 1\ndim_act 2\ndim_frm 2\nfindactor 1,\"guard\"\n\
          findframe 1,\"pistol\"\ncommandblock 0\n\
          commandblock 1\nhuman_unlinkfromhand 1,1\ncommandblock 0",
    ));
    fixture.write_mission("hand", &four_ds(&[]), &scene2(&body));
    let (mut session, _) = open_test_mission(&fixture, "hand");
    let mut scripts = MissionScriptTickState::new();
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
    let guard = world(&session)
        .owned_actor_references()
        .find(|&id| world(&session).entity(id).is_ok())
        .unwrap();
    let right = add_box(&mut session, b"right", [1.0, 2.0, 1.0]);
    let left = add_box(&mut session, b"left", [-1.0, 2.0, 1.0]);
    let hands = &mut player_mut(&mut session, guard).runtime;
    hands.right_hand = Some(right);
    hands.left_hand = Some(left);
    let (model, _) = source_model(&mut session, [3.0; 3]);
    session
        .arena
        .set_hr_bounds_for_test(model, [[-0.1; 3], [0.1; 3]]);
    let reference = session.arena.lookup_reference(model);
    let refs = session.arena.frame(model).unwrap().references;
    let parent = session.arena.links(model).unwrap().parent;
    step(&mut session, &mut scripts, 16);
    assert_eq!(session.arena.links(model).unwrap().parent, Some(left));
    assert_eq!(session.arena.frame_local_position(model).unwrap(), [0.0; 3]);
    let pos = session.arena.frame_world_position(model).unwrap();
    assert_eq!(pos, [-1.0, 2.0, 1.0]);
    assert!(drops(&session).is_empty());

    step(&mut session, &mut scripts, 16);
    let [actor]: [_; 1] = drops(&session).try_into().unwrap();
    assert_eq!(world(&session).state(actor).unwrap().frame, Some(reference));
    assert_eq!(
        world(&session).actor_act_state_word(actor),
        Ok(ACTSTATE_ACTIVE)
    );
    assert_eq!(session.arena.links(model).unwrap().parent, parent);
    assert_eq!(session.arena.frame_world_position(model).unwrap(), pos);
    assert!(frame_is_on_flag(session.arena.state(model).unwrap().flags));
    let physics = world(&session).public_physics(actor).unwrap();
    assert_eq!(physics.weight, 10.0);
    assert_eq!(physics.velocity, [0.0, -0.11, 0.0]);
    assert_eq!(physics.friction, 0.45);
    assert_eq!(physics.coll.flags, DYNCOLLF_DROPPED);
    assert!(physics.coll.in_cell());
    assert!(!session
        .using_object
        .objects()
        .iter()
        .any(|e| e.object == UsingObjectId::DroppedWeapon(actor)));
    assert!(session.game_lists.boxes.is_empty());
    settle(&mut session, &mut scripts, actor);
    let [key]: [_; 1] = session.game_lists.boxes.as_slice().try_into().unwrap();
    assert_eq!(key.frame(), reference);
    assert_eq!(world(&session).placed_boxes[&key].id, 0);
    assert_eq!(session.arena.frame(model).unwrap().references, refs);
    assert_eq!(
        session
            .box_action(UsingObjectId::BoxPlacement(key))
            .unwrap()
            .frame,
        Some(reference)
    );
    assert!(!session.has_world_items());
    close(session, scripts);
}

#[test]
fn hand_guards_skip_foreign_parents_invalid_slots_nonhumans_and_nonmodels() {
    let (_fixture, mut session, mut scripts, _) = drop_scene(
        "hand-guards",
        b"commandblock 1\ndim_act 3\ndim_frm 3\ngetactiveplayer 0\nfindactor 1,\"button\"\n\
          findframe 0,\"pistol\"\nfindframe 1,\"button\"\nhuman_linktohand -1,0\n\
          human_linktohand 1,0\nhuman_linktohand 2,0\nhuman_linktohand 3,0\n\
          human_linktohand 0,-1\nhuman_linktohand 0,1\nhuman_linktohand 0,2\n\
          human_linktohand 0,3\nhuman_unlinkfromhand 0,0,9\ncommandblock 0",
    );
    let (model, _) = source_model(&mut session, [4.0; 3]);
    let original = session.arena.links(model).unwrap().parent;
    step(&mut session, &mut scripts, 16);
    assert_eq!(session.arena.links(model).unwrap().parent, original);
    assert!(frame_is_on_flag(session.arena.state(model).unwrap().flags));
    assert!(session.game_lists.frame_placements.is_empty());
    assert!(drops(&session).is_empty());
    finish(session, scripts);
}

#[test]
fn hand_relink_saves_once_and_positive_unlink_drops_a_copy_without_inventory_effects() {
    let (_fixture, mut session, mut scripts, player) = drop_scene(
        "hand-relink",
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\ndim_frm 1\nfindframe 0,\"pistol\"\n\
          human_linktohand 0,0,right,dont_move\ncommandblock 0\n\
          commandblock 1\nhuman_linktohand 0,0,left\ncommandblock 0\n\
          commandblock 1\nhuman_unlinkfromhand 0,0,65545,-3,44\ncommandblock 0",
    );
    let model = prop(&mut session);
    let part = session.arena.links(model).unwrap().child.unwrap();
    session
        .arena
        .set_frame_position(model, [1.0, 2.0, 0.8])
        .unwrap();
    session.arena.graph.assign_scale(model, [2.0; 3]).unwrap();
    session.arena.update_frame(model).unwrap();
    let original = session.arena.world_matrix(model).unwrap();
    let parent = session.arena.links(model).unwrap().parent;
    let carried = GameItem::new(8, 2, 4);
    let owner = player_mut(&mut session, player);
    owner.inventory_mut().set_right_hand(carried);
    let right = owner.runtime.right_hand;
    step(&mut session, &mut scripts, 16);
    assert_eq!(session.arena.links(model).unwrap().parent, right);
    assert_eq!(session.arena.world_matrix(model).unwrap(), original);
    step(&mut session, &mut scripts, 16);
    assert_eq!(session.arena.frame_local_position(model).unwrap(), [0.0; 3]);
    assert_eq!(
        session.arena.frame_world_position(model).unwrap(),
        [-0.5, 1.0, 0.8]
    );
    assert_eq!(session.arena.graph.frame_scale(model).unwrap(), [2.0; 3]);
    assert_eq!(session.game_lists.frame_placements.len(), 1);
    step(&mut session, &mut scripts, 16);
    let [id]: [_; 1] = ids(&session).try_into().unwrap();
    let record = *session.world_item(id).unwrap();
    assert_eq!(id, UsingObjectId::DroppedWeapon(record.actor.unwrap()));
    assert_eq!(
        (
            record.item.id,
            record.item.ammo_loaded,
            record.item.ammo_spare
        ),
        (9, -3, 44)
    );
    assert_eq!(record.pos, [-0.5, 1.4, 0.8]);
    assert_eq!(
        world(&session)
            .human(player)
            .unwrap()
            .inventory()
            .right_hand(),
        &carried
    );
    let copy = FrameKey(record.frame.unwrap().identity());
    assert_ne!(copy, model);
    let child = session.arena.links(copy).unwrap().child.unwrap();
    assert_ne!(child, part);
    assert_eq!(session.arena.graph.frame_scale(copy).unwrap(), [2.0; 3]);
    assert_eq!(session.arena.links(model).unwrap().parent, None);
    assert!(!frame_is_on_flag(session.arena.state(model).unwrap().flags));
    let detector = world(&session)
        .owned_actor_references()
        .find_map(|a| world(&session).detector(a).ok())
        .unwrap();
    let fields = &detector.program().unwrap().runtime().unwrap().fields;
    assert_eq!(
        fields.get_frame_reg(0),
        Some(session.arena.lookup_reference(model))
    );
    Pc24PrecisionState::run_owner(
        &mut session,
        |s| &mut s.precision,
        |s| s.release_world_items(),
    )
    .unwrap();
    assert!(session.arena.frame(copy).is_err());
    assert!(session.arena.frame(child).is_err());
    assert_eq!(session.arena.links(model).unwrap().parent, parent);
    assert_eq!(session.arena.world_matrix(model).unwrap(), original);
    assert!(frame_is_on_flag(session.arena.state(model).unwrap().flags));
    finish(session, scripts);
}

#[test]
fn hand_duplication_uses_the_signed_word_before_the_item_id_narrows() {
    for (word, copied) in [(-65527, false), (65536, true)] {
        let script = format!(
            "commandblock 1\ndim_act 1\ngetactiveplayer 0\ndim_frm 1\nfindframe 0,\"pistol\"\n\
             human_linktohand 0,0\nhuman_unlinkfromhand 0,0,{word},37,4\ncommandblock 0",
        );
        let (_fixture, mut session, mut scripts, _) = drop_scene("hand-signed", script.as_bytes());
        let model = prop(&mut session);
        let original = session.arena.lookup_reference(model);
        step(&mut session, &mut scripts, 16);
        let [actor]: [_; 1] = drops(&session).try_into().unwrap();
        let dropped = world(&session).state(actor).unwrap().frame.unwrap();
        assert_eq!(dropped != original, copied);
        assert_eq!(
            frame_is_on_flag(session.arena.state(model).unwrap().flags),
            !copied
        );
        if copied {
            assert!(ids(&session).is_empty());
            settle(&mut session, &mut scripts, actor);
            let key = session.game_lists.boxes[0];
            assert_eq!(key.frame(), dropped);
            assert_eq!(world(&session).placed_boxes[&key].id, 37);
        } else {
            let record = session
                .world_item(UsingObjectId::DroppedWeapon(actor))
                .unwrap();
            assert_eq!(record.item.id, 9);
            settle(&mut session, &mut scripts, actor);
            assert!(session
                .world_item(UsingObjectId::ItemFrame(original))
                .is_some());
            assert!(session.game_lists.boxes.is_empty());
        }
        finish(session, scripts);
    }
}

#[test]
fn occupied_hand_model_keeps_the_existing_physics_owner_when_drop_init_declines() {
    let (_fixture, mut session, mut scripts, _) = drop_scene(
        "hand-occupied",
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\ndim_frm 1\nfindframe 0,\"pistol\"\n\
          create_physicalobject 0,0,0,3\nhuman_linktohand 0,0,left\nhuman_unlinkfromhand 0,0\ncommandblock 0",
    );
    let model = prop(&mut session);
    let frame = session.arena.lookup_reference(model);
    let parent = session.arena.links(model).unwrap().parent;
    step(&mut session, &mut scripts, 16);
    let [actor]: [_; 1] = world(&session).public_physics_actors().try_into().unwrap();
    assert_eq!(world(&session).state(actor).unwrap().frame, Some(frame));
    assert_eq!(world(&session).public_physics(actor).unwrap().weight, 3.0);
    assert_eq!(session.arena.links(model).unwrap().parent, parent);
    assert!(session.game_lists.frame_placements.is_empty());
    assert!(drops(&session).is_empty());
    assert!(!session.has_world_items());
    finish(session, scripts);
}

#[test]
fn refused_hand_drop_releases_only_the_unpublished_copy_and_reports_the_opcode() {
    let (_fixture, mut session, mut scripts, player) = drop_scene(
        "hand-refused",
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\ndim_frm 1\nfindframe 0,\"pistol\"\n\
          human_linktohand 0,0\nhuman_unlinkfromhand 0,0,9\ncommandblock 0",
    );
    let (model, _) = source_model(&mut session, [1.0; 3]);
    let right = player_mut(&mut session, player).runtime.right_hand;
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .set_stopped_for_test(true);
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(report.total_isolated_actors, 1);
    assert_eq!(scripts.frontiers[0].opcode, Some(87));
    assert!(scripts.frontiers[0].reason.contains("factory unavailable"));
    assert_eq!(session.arena.links(model).unwrap().parent, right);
    assert!(frame_is_on_flag(session.arena.state(model).unwrap().flags));
    assert!(drops(&session).is_empty());
    assert!(ids(&session).is_empty());
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .set_stopped_for_test(false);
    finish(session, scripts);
}
