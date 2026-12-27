// Public, synthetic scenes. Exercise both program paths and the same live
// placements, collision grid, frame owners and use registrations.
use super::*;
use crate::actor_world::{get_frame_actor, ActorCollisionResolver, ActorSource};
use crate::collision_query::{prepare_line_query, CollisionLineRequest};
use crate::game_collision::{DynamicCollisionKey, DYNCOLLF_BOX, DYNCOLL_OBB};
use crate::game_mission_world::{BOXID_NONE, USING_ACTION_DROP_BOX, USING_ACTION_PICK_UP_BOX};
use crate::human_actor::{ACTOR_CAR, ACTOR_PLAYER};
use crate::mission_load_session::game_tick::tests::spawn_dummy_actor;
use crate::mission_load_session::{GameInitProgramDiagnostic, GAME_INIT_DISPATCH_BUDGET};

#[path = "box_drop_tests.rs"]
mod dropped;

fn floats(session: &MissionLoadSession) -> &[f32] {
    world(session)
        .owned_actor_references()
        .find_map(|actor| world(session).detector(actor).ok())
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap()
        .fields
        .floats
        .as_deref()
        .unwrap()
}

fn run_start(session: &mut MissionLoadSession) {
    session
        .run_global_program_start(
            &mut DispatchBudget::new(GAME_INIT_DISPATCH_BUDGET).unwrap(),
            &mut GameInitProgramDiagnostic,
        )
        .unwrap();
}

fn global_and_actor(
    tag: &str,
    global: &[u8],
    actor: &[u8],
) -> (
    ScriptTestFixture,
    MissionLoadSession,
    MissionScriptTickState,
) {
    let fixture = ScriptTestFixture::new(tag);
    let mut body = chunk(0xae50, &program_record(b"GameInitStart", global));
    body.extend(detector_actor_chunk(b"button", b"objects", actor));
    fixture.write_mission(
        "box_test",
        &four_ds(&[dummy_frame(b"button")]),
        &scene2(&body),
    );
    let (mut session, _) = open_test_mission(&fixture, "box_test");
    install_box_grid(&mut session);
    (fixture, session, MissionScriptTickState::new())
}

fn install_box_grid(session: &mut MissionLoadSession) {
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
}

#[test]
fn actor_add_detaches_a_real_mission_actor_and_publishes_a_live_obb_and_pickup() {
    let (_fixture, mut session, mut scripts) = open_objects(
        "boxes-actor",
        b"commandblock 1\ndim_flt 3\nfuckingbox_add 0,\"parcel\"\nfuckingbox_recompile\n\
          fuckingbox_add_dest 0,\"button\"\ndetector_setsignal -1,0\n\
          fuckingbox_getnumbox 0,0\nfuckingbox_getnumdest 0,1\n\
          fuckingbox_getnumdest 0,3\nfuckingbox_getnumbox 0,-1\ncommandblock 0",
        false,
    );
    let scene = session.scene().unwrap().unwrap();
    let pos = [-4.0, 0.25, 5.0];
    let frame = add_box(&mut session, b"parcel", pos);
    let reference = session.arena.lookup_reference(frame);
    let content = &mut session.loader.as_mut().unwrap().content;
    let actor = content.create_mission_actor_for_test(1);
    let actors = &mut content.actors.world;
    assert!(actors
        .init(
            actor,
            Some(reference),
            &mut ModelActorFrames::borrow(&mut session.arena, true)
        )
        .unwrap());
    actors
        .base_game_init(&mut session.arena, scene, actor)
        .unwrap();
    assert!(get_frame_actor(&session.arena, frame).unwrap().is_some());
    session.rebuild_actor_lists_from_mission().unwrap();
    step(&mut session, &mut scripts, 16);
    assert_eq!(floats(&session), [1.0, 1.0, 0.0]);
    assert!(get_frame_actor(&session.arena, frame).unwrap().is_none());
    assert!(!world(&session)
        .source(ActorSource::Primary)
        .contains(&Some(actor)));
    assert!(!world(&session).owned_actor_references().any(|a| a == actor));
    assert!(!session.actor_lists.active_actors.contains(&actor));
    assert!(session.game_lists.removed_box_actors.is_empty());
    assert_eq!(session.game_lists.boxes.len(), 1);
    let key = session.game_lists.boxes[0];
    assert_eq!(key.frame(), reference);
    let coll = world(&session)
        .resolve_dynamic_collision_object(DynamicCollisionKey::BoxPlacement(key))
        .unwrap();
    assert_eq!((coll.kind, coll.flags), (DYNCOLL_OBB, DYNCOLLF_BOX));
    assert!(coll.in_cell());
    assert_eq!(coll.owner, None);
    assert_eq!(coll.bbox, [[-0.1; 3], [0.1; 3]]);
    assert_eq!(
        coll.matrix,
        Some(DynamicCollisionMatrix::FrameWorld(reference))
    );
    assert_eq!(
        coll.inv_matrix,
        Some(DynamicCollisionMatrix::BoxInvMatrix(key))
    );
    let item = session
        .box_action(UsingObjectId::BoxPlacement(key))
        .unwrap();
    assert_eq!(item.pos, pos);
    assert_eq!(item.radius_sq, 0.5);
    assert_eq!(item.item.ammo_loaded, USING_ACTION_PICK_UP_BOX);
    assert_eq!(item.frame, Some(reference));
    assert!(item.actor.is_none());
    let (mut query, _) = prepare_line_query(&CollisionLineRequest {
        origin: [pos[0], pos[1], pos[2] - 1.0],
        delta: [0.0, 0.0, 2.0],
        selector: 0,
        reject_mask: 0,
    })
    .unwrap();
    let mut resolver = ActorCollisionResolver {
        world: &session.loader.as_ref().unwrap().content.actors.world,
        arena: &mut session.arena,
    };
    assert_eq!(
        session
            .collision
            .line_in_dynamics(DYNCOLLF_BOX, &mut query, &mut resolver)
            .unwrap(),
        None
    );
    assert_eq!(
        session
            .collision
            .line_in_dynamics(0, &mut query, &mut resolver)
            .unwrap(),
        Some(DynamicCollisionKey::BoxPlacement(key))
    );
    assert!((query.best_fraction - 0.45).abs() < 1e-5);
    close(session, scripts);
}

#[test]
fn recompile_uses_enabled_world_neighbors_and_strict_height_and_radius() {
    let (_fixture, mut session, mut scripts) = open_objects(
        "boxes-stack",
        b"commandblock 1\ndim_flt 3\nfuckingbox_add -8,\"lower\"\nfuckingbox_add 9,\"lower\"\n\
          fuckingbox_add 121212,\"upper\"\nfuckingbox_add -8,\"absent\"\n\
          fuckingbox_recompile\nfuckingbox_recompile\nfuckingbox_getnumbox -8,0\n\
          fuckingbox_getnumbox 121212,1\nfuckingbox_getnumbox 9,2\ncommandblock 0",
        false,
    );
    let lower = add_box(&mut session, b"lower", [0.0; 3]);
    let upper = add_box(&mut session, b"upper", [0.0, 0.5, 0.0]);
    step(&mut session, &mut scripts, 16);
    assert_eq!(floats(&session), [1.0, 1.0, 0.0]);
    let [bottom, top]: [_; 2] = session.game_lists.boxes.as_slice().try_into().unwrap();
    assert_eq!(bottom.frame(), session.arena.lookup_reference(lower));
    assert!(session
        .box_action(UsingObjectId::BoxPlacement(bottom))
        .is_none());
    assert!(session
        .box_action(UsingObjectId::BoxPlacement(top))
        .is_none());
    for (pos, listed) in [
        ([0.0, 0.2, 0.0], true),
        ([0.0, 1.0, 0.0], true),
        ([0.0, 0.7, 0.625], false),
        ([0.0, 0.7, 0.64], true),
    ] {
        session.arena.set_frame_position(upper, pos).unwrap();
        session.arena.update_frame(upper).unwrap();
        session.place_dropped_box(top.frame(), 11).unwrap();
        assert_eq!(
            session
                .box_action(UsingObjectId::BoxPlacement(bottom))
                .is_some(),
            listed
        );
        assert!(session
            .box_action(UsingObjectId::BoxPlacement(top))
            .is_some());
        assert_eq!(
            session
                .using_object
                .objects()
                .iter()
                .filter(|e| e.object == UsingObjectId::BoxPlacement(top))
                .count(),
            1
        );
    }
    assert_eq!(world(&session).placed_boxes[&top].id, 11);
    close(session, scripts);
}

#[test]
fn global_and_actor_share_ordered_destinations_and_replacement_invalidates_the_old_handle() {
    let (_fixture, mut session, mut scripts) = global_and_actor(
        "boxes-move",
        b"commandblock 1\ndim_flt 2\nfuckingbox_add -3,\"first\"\nfuckingbox_add -3,\"second\"\n\
          fuckingbox_add_dest -3,\"dock\"\nfuckingbox_add_dest -3,\"shelf\"\n\
          fuckingbox_add_dest 8,\"shelf\"\nfuckingbox_add_dest -3,\"absent\"\n\
          fuckingbox_recompile\nfuckingbox_getnumbox -3,0\nfuckingbox_getnumdest -3,1\ncommandblock 0",
        b"commandblock 1\ndim_flt 3\nfuckingbox_move 8\nfuckingbox_move -3\n\
          fuckingbox_getnumbox -3,0\nfuckingbox_getnumdest -3,1\nfuckingbox_getnumbox 121212,2\ncommandblock 0",
    );
    let initial = [3.0, 4.0, 1.0];
    let first = add_box(&mut session, b"first", initial);
    let second = add_box(&mut session, b"second", [-2.0; 3]);
    let dock = add_box(&mut session, b"dock", [-3.0; 3]);
    let parent = add_box(&mut session, b"platform", [10.0, 0.0, 0.0]);
    let local = [1.0, 2.0, 5.0];
    let shelf = add_box(&mut session, b"shelf", local);
    session.arena.link_frame(shelf, Some(parent), 0).unwrap();
    session
        .arena
        .set_frame_direction(shelf, [1.0, 0.0, 0.0], 0.0)
        .unwrap();
    let (player, hand) = spawn_carrier(&mut session, true);
    run_start(&mut session);
    let global = session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap();
    assert_eq!(global.fields.floats.as_deref().unwrap(), [2.0, 2.0]);
    let old = session.game_lists.boxes[0];
    assert!(session
        .box_action(UsingObjectId::BoxPlacement(old))
        .is_some());
    // A player has already reserved the last destination when MOVE
    // takes it for another box. The next one must replace the offer.
    let held = add_box(&mut session, b"held", [0.0, 0.9, 0.8]);
    let frame = session.arena.lookup_reference(held);
    session.place_dropped_box(frame, -3).unwrap();
    let pickup = UsingObjectId::BoxPlacement(session.game_lists.boxes[2]);
    session.use_box_action(player, pickup).unwrap();
    let original_drop = UsingObjectId::BoxDestination(session.arena.lookup_reference(shelf));
    assert!(session.box_action(original_drop).is_some());
    assert_eq!(session.arena.links(held).unwrap().parent, Some(hand));
    step(&mut session, &mut scripts, 16);
    assert_eq!(floats(&session), [1.0, 1.0, 1.0]);
    let [kept, replaced]: [_; 2] = session.game_lists.boxes.as_slice().try_into().unwrap();
    assert_eq!(kept.frame(), session.arena.lookup_reference(second));
    assert_eq!(replaced.frame(), old.frame());
    assert_ne!(replaced, old);
    assert_eq!(world(&session).placed_boxes[&replaced].id, BOXID_NONE);
    assert!(world(&session).placed_boxes[&replaced].coll.in_cell());
    assert!(world(&session)
        .resolve_dynamic_collision_object(DynamicCollisionKey::BoxPlacement(old))
        .is_none());
    assert!(session
        .box_action(UsingObjectId::BoxPlacement(old))
        .is_none());
    assert!(session
        .box_action(UsingObjectId::BoxPlacement(replaced))
        .is_none());
    assert_eq!(session.arena.links(first).unwrap().parent, Some(parent));
    assert_eq!(session.arena.frame_local_position(first).unwrap(), local);
    assert_eq!(
        session.arena.frame_world_position(first).unwrap(),
        [11.0, 2.0, 5.0]
    );
    assert!(session.arena.frame_local_direction(first).unwrap()[0] > 0.99);
    assert_eq!(session.game_lists.frame_placements[0].frame(), frame);
    assert_eq!(session.game_lists.frame_placements[1].pos(), initial);
    assert_eq!(session.game_lists.box_placement_temp[1].pos(), initial);
    assert!(session.box_action(original_drop).is_none());
    assert!(session.use_box_action(player, original_drop).is_err());
    assert_eq!(session.arena.links(held).unwrap().parent, Some(hand));
    let remaining = session.arena.lookup_reference(dock);
    assert_eq!(session.game_lists.box_dests[0].frame, remaining);
    let drop = session
        .box_action(UsingObjectId::BoxDestination(remaining))
        .unwrap();
    assert_eq!(drop.item.ammo_loaded, USING_ACTION_DROP_BOX);
    assert_eq!(drop.radius_sq, 1.0);
    assert_eq!(drop.pos, [-3.0; 3]);
    let world = &session.loader.as_ref().unwrap().content.actors.world;
    assert!(world
        .resolve_dynamic_collision_matrix(
            &mut session.arena,
            DynamicCollisionMatrix::BoxInvMatrix(old)
        )
        .is_err());
    let current = world
        .resolve_dynamic_collision_matrix(
            &mut session.arena,
            DynamicCollisionMatrix::BoxInvMatrix(replaced),
        )
        .unwrap();
    assert_eq!(
        current,
        session
            .arena
            .world_matrix(first)
            .unwrap()
            .inverse()
            .unwrap()
            .0
            .elements
    );
    session
        .use_box_action(player, UsingObjectId::BoxDestination(remaining))
        .unwrap();
    assert!(session.game_lists.box_dests.is_empty());
    assert_eq!(session.arena.frame_local_position(held).unwrap(), [-3.0; 3]);
    close(session, scripts);
}

#[test]
fn cargo_uses_the_ancestor_cars_live_collision_switch() {
    for enabled in [false, true] {
        let (_fixture, mut session, mut scripts) = open_objects(
            "boxes-cargo",
            b"commandblock 1\ndim_flt 1\nfuckingbox_add 7,\"crate\"\nfuckingbox_add_dest 7,\"slot\"\n\
              fuckingbox_move 7\nfuckingbox_getnumbox 121212,0\ncommandblock 0",
            false,
        );
        let scene = session.scene().unwrap().unwrap();
        let (car, truck) =
            spawn_dummy_actor(&mut session, scene, ACTOR_CAR, [0.0; 3], [0.0, 0.0, 1.0]);
        let cargo = add_box(&mut session, b"crate", [-3.0; 3]);
        let dest = add_box(&mut session, b"slot", [3.0; 3]);
        session.arena.link_frame(dest, Some(truck), 0).unwrap();
        let actors = &mut session.loader.as_mut().unwrap().content.actors.world;
        actors
            .base_game_init(&mut session.arena, scene, car)
            .unwrap();
        actors
            .car_mut(car)
            .unwrap()
            .set_special_dynamic_colls(enabled);
        step(&mut session, &mut scripts, 16);
        assert_eq!(floats(&session), [1.0]);
        assert_eq!(session.arena.links(cargo).unwrap().parent, Some(truck));
        let placed = &world(&session).placed_boxes[&session.game_lists.boxes[0]];
        assert_eq!(placed.on, enabled);
        assert_eq!(placed.coll.in_cell(), enabled);
        assert!(session.game_lists.box_dests.is_empty());
        assert!(session.game_lists.box_dest_object.is_none());
        close(session, scripts);
    }
}

#[test]
fn expired_frame_fails_at_the_first_valid_count_without_overwriting_the_register() {
    let (_fixture, mut session, mut scripts) = global_and_actor(
        "boxes-stale",
        b"commandblock 1\nfuckingbox_add 2,\"parcel\"\nfuckingbox_recompile\ncommandblock 0",
        b"commandblock 1\ndim_flt 1\nlet flt[0] = 9\nfuckingbox_getnumbox 2,-1\n\
          fuckingbox_getnumbox 2,1\nfuckingbox_getnumbox 2,0\ncommandblock 0",
    );
    let scene = session.scene().unwrap().unwrap();
    let original = add_box(&mut session, b"parcel", [1.0; 3]);
    run_start(&mut session);
    let old = session.game_lists.boxes[0];
    session.arena.link_frame(original, None, 0).unwrap();
    session.arena.scene_delete_frame(scene, original).unwrap();
    let replacement = add_box(&mut session, b"parcel", [2.0; 3]);
    assert_ne!(session.arena.lookup_reference(replacement), old.frame());
    assert!(session
        .box_action(UsingObjectId::BoxPlacement(old))
        .is_none());
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(report.total_isolated_actors, 1);
    let stop = &scripts.frontiers[0];
    assert_eq!((stop.program_counter, stop.opcode), (5, Some(157)));
    assert!(stop.reason.contains("not live"), "{stop:?}");
    assert_eq!(floats(&session), [9.0]);
    session.release_placed_boxes().unwrap();
    assert_eq!(session.collision.dynamic_entry_count(), 0);
    assert!(session.game_lists.boxes.is_empty());
    assert!(world(&session).placed_boxes.is_empty());
    assert!(session.using_object.objects().is_empty());
    close(session, scripts);
}

#[test]
fn expired_destination_cannot_redirect_a_carried_box_or_overwrite_a_valid_register() {
    let (_fixture, mut session, mut scripts) = global_and_actor(
        "boxes-stale-dest",
        b"commandblock 1\nfuckingbox_add 2,\"parcel\"\nfuckingbox_recompile\n\
          fuckingbox_add_dest 2,\"dock\"\ncommandblock 0",
        b"commandblock 1\ndim_flt 1\nlet flt[0] = 7\nfuckingbox_getnumdest 2,-1\n\
          fuckingbox_getnumdest 2,0\ncommandblock 0",
    );
    let scene = session.scene().unwrap().unwrap();
    let (player, hand) = spawn_carrier(&mut session, true);
    let parcel = add_box(&mut session, b"parcel", [0.0, 0.9, 0.8]);
    let dock = add_box(&mut session, b"dock", [2.0; 3]);
    run_start(&mut session);
    let pickup = UsingObjectId::BoxPlacement(session.game_lists.boxes[0]);
    session.use_box_action(player, pickup).unwrap();
    let dest = session.game_lists.box_dests[0].frame;
    let drop = UsingObjectId::BoxDestination(dest);
    assert!(session.box_action(drop).is_some());
    session.arena.link_frame(dock, None, 0).unwrap();
    session.arena.scene_delete_frame(scene, dock).unwrap();
    let replacement = add_box(&mut session, b"dock", [4.0; 3]);
    assert_ne!(session.arena.lookup_reference(replacement), dest);
    assert!(session.box_action(drop).is_none());
    assert!(session.use_box_action(player, drop).is_err());
    assert_eq!(session.arena.links(parcel).unwrap().parent, Some(hand));
    assert!(session.game_lists.interrupted_box_action.is_none());
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(report.total_isolated_actors, 1);
    let stop = &scripts.frontiers[0];
    assert_eq!((stop.program_counter, stop.opcode), (4, Some(158)));
    assert!(stop.reason.contains("not live"), "{stop:?}");
    assert_eq!(floats(&session), [7.0]);
    close(session, scripts);
}

#[test]
fn init_clear_drops_the_ordered_handles_but_terminal_cleanup_owns_the_grid_entries() {
    let (_fixture, mut session, mut scripts) = open_objects(
        "boxes-init",
        b"commandblock 1\nfuckingbox_add 0,\"parcel\"\nfuckingbox_recompile\ncommandblock 0",
        false,
    );
    add_box(&mut session, b"parcel", [0.0; 3]);
    step(&mut session, &mut scripts, 16);
    let key = session.game_lists.boxes[0];
    session.game_lists.init_box_placement_clear();
    assert!(session.game_lists.boxes.is_empty());
    assert_eq!(session.owned_counts().unwrap().box_placements, 1);
    assert_eq!(session.collision.dynamic_entry_count(), 1);
    assert!(session
        .box_action(UsingObjectId::BoxPlacement(key))
        .is_some());
    close(session, scripts);
}

#[test]
fn foreign_grid_keeps_the_placement_and_action_for_the_original_owner() {
    let (_fixture, mut session, mut scripts) = open_objects(
        "boxes-grid",
        b"commandblock 1\nfuckingbox_add 4,\"parcel\"\nfuckingbox_recompile\ncommandblock 0",
        false,
    );
    add_box(&mut session, b"parcel", [0.0; 3]);
    step(&mut session, &mut scripts, 16);
    let key = session.game_lists.boxes[0];
    let mut original = std::mem::take(&mut session.collision);
    assert!(session.release_placed_boxes().is_err());
    assert_eq!(original.dynamic_entry_count(), 1);
    assert!(session
        .box_action(UsingObjectId::BoxPlacement(key))
        .is_some());
    std::mem::swap(&mut session.collision, &mut original);
    session.release_placed_boxes().unwrap();
    assert_eq!(session.collision.dynamic_entry_count(), 0);
    assert!(session
        .box_action(UsingObjectId::BoxPlacement(key))
        .is_none());
    close(session, scripts);
}

#[test]
fn detector_on_a_box_is_retired_only_after_its_own_program_returns() {
    let (_fixture, mut session, mut scripts) = open_objects(
        "boxes-retire",
        b"commandblock 1\nfuckingbox_add 2,\"button\"\nfuckingbox_recompile\n\
          fuckingbox_add_dest 2,\"target\"\ncommandblock 0",
        false,
    );
    let scene = session.scene().unwrap().unwrap();
    add_box(&mut session, b"target", [4.0; 3]);
    let detector = world(&session)
        .owned_actor_references()
        .find(|&a| world(&session).detector(a).is_ok())
        .unwrap();
    let frame = world(&session).state(detector).unwrap().frame.unwrap();
    let root = FrameKey(frame.identity());
    session
        .arena
        .set_hr_bounds_for_test(root, [[-0.1; 3], [0.1; 3]]);
    session
        .detector_game_init_in_session(scene, detector)
        .unwrap();
    session.actor_lists.active_actors.push(detector);
    step(&mut session, &mut scripts, 16);
    assert_eq!(session.game_lists.box_dests.len(), 1);
    assert_eq!(session.game_lists.boxes[0].frame(), frame);
    assert!(get_frame_actor(&session.arena, root).unwrap().is_none());
    assert!(!world(&session)
        .owned_actor_references()
        .any(|a| a == detector));
    assert!(session.game_lists.interrupted_box_actor.is_none());
    assert_eq!(session.collision.dynamic_entry_count(), 1);
    close(session, scripts);
}

#[test]
fn delivery_to_a_detector_consumes_the_destination_without_a_new_placement() {
    let (_fixture, mut session, mut scripts) = open_objects(
        "boxes-detector",
        b"commandblock 1\ndim_flt 2\nfuckingbox_add 0,\"parcel\"\nfuckingbox_recompile\n\
          fuckingbox_add_dest 0,\"button\"\nfuckingbox_move 0\n\
          fuckingbox_getnumbox 121212,0\nfuckingbox_getnumdest 0,1\ncommandblock 0",
        false,
    );
    let scene = session.scene().unwrap().unwrap();
    let frame = add_box(&mut session, b"parcel", [-5.0; 3]);
    let detector = world(&session)
        .owned_actor_references()
        .find(|&a| world(&session).detector(a).is_ok())
        .unwrap();
    session
        .detector_game_init_in_session(scene, detector)
        .unwrap();
    let dest = FrameKey(
        world(&session)
            .state(detector)
            .unwrap()
            .frame
            .unwrap()
            .identity(),
    );
    let position = session.arena.frame_local_position(dest).unwrap();
    step(&mut session, &mut scripts, 16);
    assert_eq!(floats(&session), [0.0, 0.0]);
    assert_eq!(session.arena.frame_local_position(frame).unwrap(), position);
    assert!(session.game_lists.boxes.is_empty());
    assert!(session.game_lists.box_dests.is_empty());
    assert!(session.game_lists.box_dest_object.is_none());
    assert_eq!(session.collision.dynamic_entry_count(), 0);
    close(session, scripts);
}

fn spawn_carrier(
    session: &mut MissionLoadSession,
    bind_animation: bool,
) -> (ActorReferenceId, FrameKey) {
    let scene = session.scene().unwrap().unwrap();
    let (player, root) = spawn_dummy_actor(session, scene, ACTOR_PLAYER, [0.0; 3], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));
    let right = add_box(session, b"hand", [0.0, 0.9, 0.8]);
    session.arena.link_frame(right, Some(root), 0).unwrap();
    let owner = session.arena.lookup_reference(root);
    let actors = &mut session.loader.as_mut().unwrap().content.actors.world;
    let human = actors.human_mut(player).unwrap();
    human.set_alive(true);
    human.human_type_mask = 1;
    human.set_dir([0.0, 0.0, 1.0]);
    human.runtime.right_hand = Some(right);
    if bind_animation {
        human.animation_machine.bind_model(Some(owner));
    }
    actors.state_mut_inner(player).unwrap().set_alive(true);
    (player, right)
}

fn carrier_scene(
    tag: &str,
    bind_animation: bool,
) -> (
    ScriptTestFixture,
    MissionLoadSession,
    ActorReferenceId,
    FrameKey,
    FrameKey,
) {
    carrier_program(
        tag,
        bind_animation,
        b"commandblock 1\ndim_flt 1\nfuckingbox_add 0,\"parcel\"\nfuckingbox_recompile\n\
          fuckingbox_add_dest 0,\"button\"\ncommandblock 0\nlabel test\n\
          fuckingbox_getnumdest 0,0\nwait 16\ngoto test",
    )
}

fn carrier_program(
    tag: &str,
    bind_animation: bool,
    program: &[u8],
) -> (
    ScriptTestFixture,
    MissionLoadSession,
    ActorReferenceId,
    FrameKey,
    FrameKey,
) {
    use crate::mission_load_session::game_tick::tests::{four_ds_with_material, mesh_frame_bytes};

    // Pickup updates the frame and invalidates its cached bounds. Give
    // InitBox real geometry to read again after the transfer to the hand.
    let mesh = mesh_frame_bytes(
        0,
        [0.0, 0.9, 0.8],
        b"parcel",
        &[[-0.1; 3], [0.1, -0.1, 0.1], [0.1; 3]],
        &[[0, 1, 2]],
        None,
    );
    let fixture = ScriptTestFixture::new(tag);
    fixture.write_mission(
        "object_test",
        &four_ds_with_material(&[dummy_frame(b"button"), mesh]),
        &scene2(&detector_actor_chunk(b"button", b"objects", program)),
    );
    let (mut session, scene) = open_test_mission(&fixture, "object_test");
    install_box_grid(&mut session);
    let (player, right) = spawn_carrier(&mut session, bind_animation);
    let parcel = session
        .arena
        .scene_find_frame(
            scene,
            Some(b"parcel"),
            0xffff,
            crate::frame_lookup::MAX_LOOKUP_VISITS,
        )
        .unwrap()
        .unwrap();
    let actors = &mut session.loader.as_mut().unwrap().content.actors.world;
    let detector = actors
        .owned_actor_references()
        .find(|&actor| actors.detector(actor).is_ok())
        .unwrap();
    let dest = FrameKey(actors.state(detector).unwrap().frame.unwrap().identity());
    let active: Vec<_> = actors.owned_actor_references().collect();
    session.actor_lists.rebuild_from_mission_actors(&active);
    session
        .arena
        .set_frame_position(dest, [0.0, 0.9, 1.0])
        .unwrap();
    session
        .detector_game_init_in_session(scene, detector)
        .unwrap();
    session.using_object.set_action_invalid(12345, true);
    (fixture, session, player, right, parcel)
}

fn close_carrier(mut session: MissionLoadSession) {
    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert!(session.using_object.invalid_items().is_empty());
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn registered_pickup_and_drop_move_the_live_box_and_complete_the_waiting_detector() {
    use crate::human_actor::{box_carry_invalid_actions, HumanCarriedFrame};
    let (_fixture, mut session, player, hand, parcel) = carrier_scene("boxes-use", true);
    let idle = GameplayInputState::default();
    let interact = GameplayInputState {
        enter_exit_car_pressed: true,
        ..Default::default()
    };
    session
        .using_object
        .set_action_invalid(USING_ACTION_PICK_UP_BOX as u32, true);
    session.tick_gameplay(16, &idle).unwrap();
    assert!(session.gameplay_tick.interaction_prompt().is_none());
    session
        .using_object
        .set_action_invalid(USING_ACTION_PICK_UP_BOX as u32, false);
    session.tick_gameplay(16, &idle).unwrap();
    assert_eq!(
        session.gameplay_tick.interaction_prompt(),
        Some("[E] Zvednout bednu")
    );
    let key = session.game_lists.boxes[0];
    let actor = &mut session.loader.as_mut().unwrap().content.actors.world;
    let human = actor.human_mut(player).unwrap();
    human.set_reload_effects(true);
    human.set_fire_held(true);
    human.apply_do_aimed(true);
    human.runtime.throw_swung = true;
    session.tick_gameplay(16, &interact).unwrap();
    let human = world(&session).human(player).unwrap();
    assert_eq!(human.carried_box(), HumanCarriedFrame::Frame(key.frame()));
    assert_eq!(human.runtime.box_index, 0);
    assert!(
        !human.aimed()
            && !human.fire_held()
            && !human.reload_effects()
            && !human.runtime.throw_swung
    );
    assert_eq!(human.runtime.move_anims.len(), 14);
    assert!(human
        .runtime
        .move_anims
        .iter()
        .any(|entry| entry.name == "BednaWalk.i3d"));
    assert_eq!(session.arena.links(parcel).unwrap().parent, Some(hand));
    assert_eq!(
        session.arena.frame_local_position(parcel).unwrap(),
        [0.0; 3]
    );
    assert!(session.game_lists.boxes.is_empty());
    assert!(session
        .box_action(UsingObjectId::BoxPlacement(key))
        .is_none());
    assert!(world(&session)
        .resolve_dynamic_collision_object(DynamicCollisionKey::BoxPlacement(key))
        .is_none());
    assert!(box_carry_invalid_actions()
        .iter()
        .all(|id| session.using_object.invalid_items().contains(id)));
    let dest = session.game_lists.box_dests[0].frame;
    let drop = UsingObjectId::BoxDestination(dest);
    assert_eq!(
        session.box_action(drop).unwrap().item.ammo_loaded,
        USING_ACTION_DROP_BOX
    );
    session.tick_gameplay(16, &idle).unwrap();
    assert_eq!(
        session.gameplay_tick.interaction_prompt(),
        Some("[E] Položit bednu")
    );
    assert_eq!(floats(&session), [1.0]);
    session.tick_gameplay(16, &interact).unwrap();
    assert!(session.box_action(drop).is_none());
    assert!(session.game_lists.box_dests.is_empty());
    assert!(session.game_lists.boxes.is_empty());
    assert_eq!(
        session.arena.frame_local_position(parcel).unwrap(),
        [0.0, 0.9, 1.0]
    );
    assert_eq!(
        session.arena.links(parcel).unwrap().parent,
        session
            .arena
            .links(FrameKey(dest.identity()))
            .unwrap()
            .parent
    );
    let human = world(&session).human(player).unwrap();
    assert_eq!(human.carried_box(), HumanCarriedFrame::Absent);
    assert!(human.runtime.move_anims.is_empty());
    assert_eq!(session.using_object.invalid_items(), &[12345]);
    for _ in 0..6 {
        session.tick_gameplay(16, &idle).unwrap();
    }
    assert_eq!(floats(&session), [0.0]);
    assert!(session.gameplay_tick.mission_scripts.frontiers.is_empty());
    close_carrier(session);
}

#[test]
fn a_foreign_hand_cannot_steal_an_action_and_close_releases_a_carried_box() {
    let (_fixture, mut session, player, hand, parcel) = carrier_scene("boxes-foreign-hand", true);
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    let key = session.game_lists.boxes[0];
    let object = UsingObjectId::BoxPlacement(key);
    let parent = session.arena.links(hand).unwrap().parent;
    let parcel_parent = session.arena.links(parcel).unwrap().parent;
    session.arena.link_frame(hand, parcel_parent, 0).unwrap();
    assert!(session.use_box_action(player, object).is_err());
    assert_eq!(session.arena.links(parcel).unwrap().parent, parcel_parent);
    assert!(session.box_action(object).is_some());
    assert!(session.game_lists.interrupted_box_action.is_none());
    session.arena.link_frame(hand, parent, 0).unwrap();
    session.use_box_action(player, object).unwrap();
    assert!(world(&session).human(player).unwrap().carrying_box());
    assert!(session.use_box_action(player, object).is_err());
    assert!(session.game_lists.box_dest_object.is_some());
    close_carrier(session);
}

#[test]
fn pickup_resets_the_live_weapon_and_releases_only_the_left_hand_clip() {
    use crate::frame_transform::frame_is_on_flag;
    use crate::human_actor::{HumanGameInitValue, GAMEITEM_THOMPSON};
    use crate::inventory_system::GameItem;
    let (_fixture, mut session, player, hand, _) = carrier_scene("boxes-weapon", true);
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    let left = add_box(&mut session, b"left", [-0.5, 0.9, 0.8]);
    let arena = &mut session.arena;
    let root = arena.links(hand).unwrap().parent;
    arena.link_frame(left, root, 0).unwrap();
    let weapon = arena.create_model().unwrap();
    arena.link_frame(weapon.root(), Some(hand), 0).unwrap();
    arena.set_frame_on(weapon.root(), 1).unwrap();
    let clip = arena.create_dummy_frame().unwrap();
    arena.set_frame_name(clip, Some(b"clip")).unwrap();
    arena.link_frame(clip, Some(weapon.root()), 0).unwrap();
    arena.add_frame(weapon, clip).unwrap();
    arena.set_frame_on(clip, 0).unwrap();
    arena.release(clip).unwrap();
    let copy = arena.create_dummy_frame().unwrap();
    arena.link_frame(copy, Some(left), 0).unwrap();
    let copy_id = arena.lookup_reference(copy);
    let actors = &mut session.loader.as_mut().unwrap().content.actors.world;
    let human = actors.human_mut(player).unwrap();
    let item = GameItem::new(GAMEITEM_THOMPSON, 20, 40);
    human.inventory_mut().set_right_hand(item);
    human.runtime.left_hand = Some(left);
    human.runtime.hand_clip = Some(copy);
    human.game_init_fields_mut().hand_clip = HumanGameInitValue::Established(Some(copy_id));
    human.runtime.weapon_model = Some(weapon);
    human.runtime.effect_frame = Some(clip);
    human.runtime.effect_step = 2;
    human.runtime.pump_time = 125;

    let pickup = UsingObjectId::BoxPlacement(session.game_lists.boxes[0]);
    session.use_box_action(player, pickup).unwrap();
    let human = world(&session).human(player).unwrap();
    assert_eq!(human.runtime.hand_clip, None);
    assert!(matches!(
        human.game_init_fields().hand_clip,
        HumanGameInitValue::Established(None)
    ));
    assert!(session.arena.frame(copy).is_err());
    assert_eq!(human.runtime.effect_frame, None);
    assert_eq!(
        (human.runtime.effect_step, human.runtime.pump_time),
        (0, -1)
    );
    assert!(!frame_is_on_flag(
        session.arena.state(weapon.root()).unwrap().flags
    ));
    assert!(frame_is_on_flag(session.arena.state(clip).unwrap().flags));
    assert_eq!(
        session.arena.links(clip).unwrap().parent,
        Some(weapon.root())
    );
    let drop = UsingObjectId::BoxDestination(session.game_lists.box_dests[0].frame);
    session.use_box_action(player, drop).unwrap();
    assert!(frame_is_on_flag(
        session.arena.state(weapon.root()).unwrap().flags
    ));
    assert_eq!(
        world(&session)
            .human(player)
            .unwrap()
            .inventory()
            .right_hand()
            .item_id(),
        GAMEITEM_THOMPSON
    );
    close_carrier(session);
}

#[test]
fn an_interrupted_pickup_keeps_the_reached_prefix_and_cannot_replay_it() {
    let (_fixture, mut session, player, hand, parcel) = carrier_scene("boxes-interrupted", false);
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    let object = UsingObjectId::BoxPlacement(session.game_lists.boxes[0]);
    let error = session.use_box_action(player, object).unwrap_err();
    assert!(error.contains("animation machine"), "{error}");
    assert_eq!(session.arena.links(parcel).unwrap().parent, Some(hand));
    assert_eq!(session.game_lists.interrupted_box_action, Some(object));
    assert!(session.box_action(object).is_some());
    assert_eq!(session.game_lists.frame_placements.len(), 1);
    assert!(session
        .use_box_action(player, object)
        .unwrap_err()
        .contains("replayed"));
    close_carrier(session);
}
