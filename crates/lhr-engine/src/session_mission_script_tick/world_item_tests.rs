// Public synthetic scene, script and cache data for both world item paths.
use super::*;
use crate::frame_transform::frame_is_on_flag;
use crate::game_collision::DYNCOLLF_DROPPED;
use crate::game_definition_tables::{GameDefinitionTables, ITEM_DEFINITION_STRIDE};
use crate::human_actor::{HumanState, ACTOR_PLAYER, HITSOUND_PISTOL};
use crate::indicators::INDF_THIEF;
use crate::inventory_system::{GameItem, ITEMF_BIG, ITEMF_NO_MERGE, ITEMF_WEAPON};
use crate::mission_load_session::game_tick::tests::{
    four_ds_with_material, mesh_frame_bytes, spawn_dummy_actor,
};
use crate::using_object::{UsingObjects, USINGF_DELETE, USINGF_FRAME};

mod hand_tests {
    include!("hand_tests.rs");
}

fn source_model(session: &mut MissionLoadSession, pos: [f32; 3]) -> (FrameKey, FrameKey) {
    let scene = session.scene().unwrap().unwrap();
    let arena = &mut session.arena;
    let primary = arena.scene_primary_sector(scene).unwrap().frame();
    let model = arena.create_model().unwrap();
    let root = model.root();
    arena.set_frame_name(root, Some(b"pistol")).unwrap();
    arena.set_frame_position(root, pos).unwrap();
    arena.set_frame_on(root, 1).unwrap();
    arena.link_frame(root, Some(primary), 0).unwrap();
    let part = arena.create_dummy_frame().unwrap();
    arena.set_frame_name(part, Some(b"barrel")).unwrap();
    arena.link_frame(part, Some(root), 0).unwrap();
    arena.add_frame(model, part).unwrap();
    arena.release(part).unwrap();
    arena.scene_add_frame(scene, root).unwrap();
    arena.update_frame(root).unwrap();
    arena.release(root).unwrap();
    (root, part)
}

fn ids(session: &MissionLoadSession) -> Vec<UsingObjectId> {
    session
        .using_object
        .objects()
        .iter()
        .map(|e| e.object)
        .filter(|&id| session.world_item(id).is_some())
        .collect()
}

fn item_defs() -> GameDefinitionTables {
    let count = 13;
    let mut bytes = vec![0; count * ITEM_DEFINITION_STRIDE];
    for id in [8, 9, 11, 12] {
        let row = &mut bytes[id * ITEM_DEFINITION_STRIDE..][..ITEM_DEFINITION_STRIDE];
        let flags = ITEMF_WEAPON
            | if id >= 11 {
                ITEMF_BIG | ITEMF_NO_MERGE
            } else {
                0
            };
        row[0x20..0x24].copy_from_slice(&flags.to_le_bytes());
        if id != 8 {
            row[0x24..0x2c].copy_from_slice(b"test.i3d");
        }
        row[0x60..0x64].copy_from_slice(&7u32.to_le_bytes());
        row[0x64..0x68].copy_from_slice(&21u32.to_le_bytes());
    }
    GameDefinitionTables::with_item_table_for_test(bytes, count)
}

fn player_mut(session: &mut MissionLoadSession, player: ActorReferenceId) -> &mut HumanState {
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .human_mut(player)
        .unwrap()
}

fn player_in_scene(session: &mut MissionLoadSession) -> ActorReferenceId {
    let scene = session.scene().unwrap().unwrap();
    let (player, _) = spawn_dummy_actor(session, scene, ACTOR_PLAYER, [0.0; 3], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));
    let right = add_box(session, b"right", [0.0, 1.0, 0.8]);
    let left = add_box(session, b"left", [-0.5, 1.0, 0.8]);
    let human = player_mut(session, player);
    human.set_alive(true);
    human.human_type_mask = 1;
    human.set_dir([0.0, 0.0, 1.0]);
    human.runtime.right_hand = Some(right);
    human.runtime.left_hand = Some(left);
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    world.state_mut_inner(player).unwrap().set_alive(true);
    let actors: Vec<_> = world.owned_actor_references().collect();
    session.actor_lists.rebuild_from_mission_actors(&actors);
    session.definition_tables = item_defs();
    player
}

fn drop_scene(
    tag: &str,
    source: &[u8],
) -> (
    ScriptTestFixture,
    MissionLoadSession,
    MissionScriptTickState,
    ActorReferenceId,
) {
    let fixture = ScriptTestFixture::new(tag);
    let mesh = |name| {
        mesh_frame_bytes(
            0,
            [0.0; 3],
            name,
            &[[-0.1, -0.05, -0.2], [0.1, -0.05, 0.2], [0.1, 0.05, 0.2]],
            &[[0, 1, 2]],
            None,
        )
    };
    fixture.write(
        "Models/test.4ds",
        &four_ds_with_material(&[mesh(b"body"), mesh(b"clip"), dummy_frame(b"zaver1")]),
    );
    fixture.write_mission(
        "pickup",
        &four_ds(&[dummy_frame(b"button")]),
        &scene2(&detector_actor_chunk(b"button", b"give", source)),
    );
    let (mut session, _) = open_test_mission(&fixture, "pickup");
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
    let player = player_in_scene(&mut session);
    (fixture, session, MissionScriptTickState::new(), player)
}

fn finish(mut session: MissionLoadSession, scripts: MissionScriptTickState) {
    session.definition_tables.unload().unwrap();
    close(session, scripts);
}

#[test]
fn create_weapon_from_frame_duplicates_hierarchy_and_restores_once_on_close() {
    let (_fixture, mut session, mut scripts) = open_objects(
        "weapon-copy",
        b"commandblock 1\ndim_frm 2\nfindframe 0,\"pistol\"\nfindframe 1,\"button\"\n\
          createweaponfromframe -1,9\ncreateweaponfromframe 2,9\ncreateweaponfromframe 1,9\n\
          createweaponfromframe 0,-1\ncreateweaponfromframe 0,0\n\
          createweaponfromframe 0,65545,-3,44\ncreateweaponfromframe 0,8\ncommandblock 0",
        false,
    );
    let parent = add_box(&mut session, b"support", [2.0, 0.0, 3.0]);
    let (source, part) = source_model(&mut session, [1.0, 2.0, 3.0]);
    session.arena.link_frame(source, Some(parent), 0).unwrap();
    session.arena.graph.assign_scale(source, [2.0; 3]).unwrap();
    session.arena.update_frame(source).unwrap();
    let expected = session.arena.frame_world_position(source).unwrap();
    let original_refs = session.arena.frame(source).unwrap().references;
    step(&mut session, &mut scripts, 16);
    let [first, second]: [_; 2] = ids(&session).try_into().unwrap();
    let copy = *session.world_item(first).unwrap();
    assert!(copy.scripted);
    assert_eq!(copy.pos, [expected[0], expected[1] + 1.0, expected[2]]);
    assert_eq!(copy.radius_sq, 0.5);
    assert!(copy.actor.is_none() && copy.matrix.is_none());
    assert_eq!(copy.flags, USINGF_DELETE | USINGF_FRAME);
    assert_eq!(
        (copy.item.id, copy.item.ammo_loaded, copy.item.ammo_spare),
        (9, -3, 44)
    );
    assert_eq!(copy.item.using_object, Some(first));
    let spare = session.world_item(second).unwrap().item;
    assert_eq!((spare.id, spare.ammo_loaded, spare.ammo_spare), (8, 0, 0));
    let model = FrameKey(copy.frame.unwrap().identity());
    let primary = session
        .arena
        .scene_primary_sector(session.scene().unwrap().unwrap())
        .unwrap()
        .frame();
    assert_eq!(copy.sector, Some(session.arena.lookup_reference(primary)));
    assert_ne!(model, source);
    let other_part = session.arena.links(model).unwrap().child.unwrap();
    assert_ne!(part, other_part);
    assert_eq!(session.arena.links(other_part).unwrap().parent, Some(model));
    assert!(!frame_is_on_flag(
        session.arena.state(source).unwrap().flags
    ));
    assert_eq!(session.arena.links(source).unwrap().parent, None);
    assert_eq!(
        session.arena.frame(source).unwrap().references,
        original_refs
    );
    assert_eq!(session.game_lists.frame_placements.len(), 1);
    let saved = &session.game_lists.frame_placements[0];
    assert_eq!(saved.parent(), Some(session.arena.lookup_reference(parent)));
    assert_eq!(saved.frame(), session.arena.lookup_reference(source));
    assert_eq!(saved.scale(), [2.0; 3]);
    assert!(saved.on());
    Pc24PrecisionState::run_owner(
        &mut session,
        |s| &mut s.precision,
        |s| s.release_world_items(),
    )
    .unwrap();
    assert!(session.arena.frame(model).is_err());
    assert!(session.arena.frame(other_part).is_err());
    assert!(session.world_item(first).is_none());
    assert!(session.game_lists.frame_placements.is_empty());
    assert_eq!(session.arena.links(source).unwrap().parent, Some(parent));
    assert_eq!(
        session.arena.frame_world_position(source).unwrap(),
        expected
    );
    assert!(frame_is_on_flag(session.arena.state(source).unwrap().flags));
    close(session, scripts);
}

#[test]
fn game_init_clear_releases_only_registered_copies_and_preserves_saved_sources() {
    let (_fixture, mut session, mut scripts) = open_objects(
        "weapon-clear",
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"pistol\"\ncreateweaponfromframe 0,9,7\ncommandblock 0",
        false,
    );
    let (source, _) = source_model(&mut session, [0.0, 0.0, 1.0]);
    step(&mut session, &mut scripts, 1);
    let [id]: [_; 1] = ids(&session).try_into().unwrap();
    let item = *session.world_item(id).unwrap();
    assert_eq!((item.item.ammo_loaded, item.item.ammo_spare), (7, 0));
    let copy = FrameKey(item.frame.unwrap().identity());
    session.clear_using_objects_for_init().unwrap();
    assert!(session.arena.frame(copy).is_err());
    assert!(session.using_object.objects().is_empty());
    assert!(!session.has_world_items());
    assert_eq!(session.game_lists.frame_placements.len(), 1);
    assert!(!frame_is_on_flag(
        session.arena.state(source).unwrap().flags
    ));
    close(session, scripts);
}

#[test]
fn disabling_the_big_slot_spawns_its_crouched_weapon_and_disposes_the_active_actor() {
    let (_fixture, mut session, mut scripts, player) = drop_scene(
        "weapon-displaced",
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\nhuman_addweapon 0,11,3,7\n\
          human_addweapon 0,12,4,8\nhuman_set8slot 0,0\ncommandblock 0",
    );
    player_mut(&mut session, player).set_crouching(true);
    step(&mut session, &mut scripts, 16);
    let [id]: [_; 1] = ids(&session).try_into().unwrap();
    let record = session.world_item(id).unwrap();
    assert_eq!(
        (
            record.item.id,
            record.item.ammo_loaded,
            record.item.ammo_spare
        ),
        (12, 4, 8)
    );
    assert_eq!(record.pos, [0.0, 1.0, 0.0]);
    let actor = record.actor.unwrap();
    assert_eq!(
        world(&session).actor_act_state_word(actor).unwrap(),
        ACTSTATE_ACTIVE
    );
    let inventory = world(&session).human(player).unwrap().inventory();
    assert!(!inventory.can_have_big_weapon());
    assert_eq!(inventory.right_hand(), &GameItem::new(11, 3, 7));
    assert_eq!(inventory.big_weapon().id, 0);
    assert!(inventory.pending_script_drops().is_empty());
    finish(session, scripts);
}

#[test]
fn registered_weapon_prompt_and_e_use_the_same_filtered_item_and_live_inventory() {
    let (_fixture, mut session, _) = open_objects(
        "weapon-e",
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"pistol\"\n\
          createweaponfromframe 0,9,7,10\ncommandblock 0",
        false,
    );
    let player = player_in_scene(&mut session);
    source_model(&mut session, [0.0, 0.0, 0.8]);
    session.using_object = UsingObjects::with_entries(Vec::new(), vec![7]);
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    let [id]: [_; 1] = ids(&session).try_into().unwrap();
    let frame = FrameKey(session.world_item(id).unwrap().frame.unwrap().identity());
    assert!(session.gameplay_tick.interaction_prompt().is_none());
    session.using_object.clear_invalid_items();
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert_eq!(
        session.gameplay_tick.interaction_prompt(),
        Some("[E] Sebrat předmět")
    );
    let input = GameplayInputState {
        enter_exit_car_pressed: true,
        ..Default::default()
    };
    session.tick_gameplay(16, &input).unwrap();
    assert!(session.world_item(id).is_none());
    assert!(session.arena.frame(frame).is_err());
    assert_eq!(
        world(&session)
            .human(player)
            .unwrap()
            .inventory()
            .right_hand(),
        &GameItem::new(9, 7, 10)
    );
    assert!(session.gameplay_tick.interaction_prompt().is_none());
    session.release_gameplay_tick_host().unwrap();
    session.definition_tables.unload().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn throw_item_consumes_only_this_commands_tail_and_hands_the_live_model_to_rest() {
    let (_fixture, mut session, mut scripts, player) = drop_scene(
        "weapon-throw",
        b"commandblock 1\ndim_act 3\ngetactiveplayer 0\nhuman_addweapon 0,9,-2,99\n\
          human_throwitem 0,65545\nhuman_throwitem 0,9\ncommandblock 0\n\
          commandblock 1\nfindactor 1,\"airborne\"\nfindactor 2,\"airborne\"\ncommandblock 0",
    );
    let interrupted = GameItem::new(8, 4, 5);
    player_mut(&mut session, player)
        .inventory_mut()
        .script_slots_and_drops()
        .1
        .push(interrupted);
    session.indicators.as_mut().unwrap().add_flags(INDF_THIEF);
    session.game_inline.seed_random(1);
    step(&mut session, &mut scripts, 16);
    let [id]: [_; 1] = ids(&session).try_into().unwrap();
    let record = *session.world_item(id).unwrap();
    let actor = record.actor.unwrap();
    assert_eq!(id, UsingObjectId::DroppedWeapon(actor));
    assert_eq!(record.flags, 0);
    assert!(!record.scripted);
    assert_eq!(record.sector, None);
    assert_eq!(record.pos, [0.0, 1.4, 0.8]);
    assert_eq!(
        (
            record.item.id,
            record.item.ammo_loaded,
            record.item.ammo_spare
        ),
        (9, 7, 21)
    );
    let player_state = world(&session).human(player).unwrap();
    assert_eq!(player_state.inventory().right_hand().id, 0);
    assert_eq!(
        player_state.inventory().pending_script_drops(),
        &[interrupted]
    );
    assert_eq!(player_state.runtime.idle_time, 5041);
    assert_eq!(session.game_inline.random_source().next_raw(), Some(18467));
    assert_eq!(
        session.indicators.as_ref().unwrap().show_flags() & INDF_THIEF,
        0
    );
    let body = world(&session).public_physics(actor).unwrap();
    assert_eq!(body.hit_sound, HITSOUND_PISTOL);
    assert_eq!(body.coll.flags, DYNCOLLF_DROPPED);
    assert_eq!(body.weight, 10.0);
    assert_eq!(body.velocity, [1.0, 0.2, 0.0]);
    assert!(body.coll.in_cell());
    assert!(session.actor_lists.active_actors().contains(&actor));
    assert!(session.physics_clear_statics().0.is_empty());
    let frame = FrameKey(record.frame.unwrap().identity());
    session
        .arena
        .set_frame_name(frame, Some(b"airborne"))
        .unwrap();
    let registers = |s: &MissionLoadSession| {
        let world = world(s);
        let detector = world
            .owned_actor_references()
            .find_map(|a| world.detector(a).ok())
            .unwrap();
        let fields = &detector.program().unwrap().runtime().unwrap().fields;
        [0, 1, 2].map(|i| fields.get_actor_reg(i))
    };
    step(&mut session, &mut scripts, 16);
    assert_eq!(
        registers(&session),
        [Some(player), Some(actor), Some(actor)]
    );
    let [x, y, z] = session.arena.frame_world_position(frame).unwrap();
    assert!(x > 0.0);
    assert_eq!(session.world_item(id).unwrap().pos, [x, y + 0.4, z]);
    assert_eq!(
        world(&session)
            .public_physics(actor)
            .unwrap()
            .hit_sound_time,
        16
    );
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
    step(&mut session, &mut scripts, 16);
    let [rest]: [_; 1] = ids(&session).try_into().unwrap();
    assert_eq!(registers(&session), [Some(player), None, None]);
    assert_eq!(rest, UsingObjectId::ItemFrame(record.frame.unwrap()));
    let stationary = session.world_item(rest).unwrap();
    assert_eq!(stationary.flags, USINGF_DELETE | USINGF_FRAME);
    assert_eq!(stationary.frame, record.frame);
    assert_eq!(stationary.item.using_object, Some(rest));
    assert_eq!(stationary.item.ammo_spare, 21);
    assert!(!stationary.scripted && stationary.actor.is_none() && stationary.sector.is_none());
    assert!(world(&session).state(actor).is_err());
    assert!(!session.actor_lists.active_actors().contains(&actor));
    assert!(session.world_item(id).is_none());
    assert!(session.arena.frame(frame).is_ok());
    finish(session, scripts);
}

#[test]
fn pickup_merges_then_rethrows_only_the_remainder_and_can_retire_a_moving_weapon() {
    let (_fixture, mut session, mut scripts, player) = drop_scene(
        "weapon-remainder",
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"pistol\"\ncreateweaponfromframe 0,9,4,3\ncommandblock 0",
    );
    source_model(&mut session, [0.0, 0.0, 0.8]);
    player_mut(&mut session, player)
        .inventory_mut()
        .set_right_hand(GameItem::new(9, 2, 20));
    step(&mut session, &mut scripts, 16);
    let [id]: [_; 1] = ids(&session).try_into().unwrap();
    let take = |session: &mut MissionLoadSession, id| {
        Pc24PrecisionState::run_owner(
            session,
            |s| &mut s.precision,
            |s| s.pick_up_world_item(player, id),
        )
    };
    take(&mut session, id).unwrap();
    assert!(take(&mut session, id).is_err());
    assert_eq!(
        world(&session)
            .human(player)
            .unwrap()
            .inventory()
            .right_hand(),
        &GameItem::new(9, 2, 21)
    );
    let [dropped]: [_; 1] = ids(&session).try_into().unwrap();
    let record = *session.world_item(dropped).unwrap();
    assert_eq!((record.item.ammo_loaded, record.item.ammo_spare), (0, 6));
    let model = FrameKey(record.frame.unwrap().identity());
    let slide = crate::frame_lookup::find_child_frame(
        &session.arena,
        model,
        Some(b"zaver1"),
        0xffff,
        crate::frame_lookup::MAX_LOOKUP_VISITS,
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        session.arena.frame_local_position(slide).unwrap(),
        [0.0, 0.0, -0.04]
    );
    player_mut(&mut session, player)
        .inventory_mut()
        .set_right_hand(GameItem::default());
    take(&mut session, dropped).unwrap();
    assert_eq!(
        world(&session)
            .human(player)
            .unwrap()
            .inventory()
            .right_hand(),
        &GameItem::new(9, 0, 6)
    );
    assert!(session.arena.frame(model).is_err());
    assert!(world(&session).state(record.actor.unwrap()).is_err());
    assert!(ids(&session).is_empty());
    finish(session, scripts);
}

#[test]
fn clearing_active_drops_then_retiring_both_in_one_tick_only_returns_the_resting_model() {
    let (_fixture, mut session, mut scripts, player) = drop_scene(
        "weapon-clear-active",
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\nhuman_throwitem 0,9\n\
          human_addweapon 0,11,5,6\nhuman_throwitem 0,11\ncommandblock 0",
    );
    let mut pistol = GameItem::new(9, 3, 5);
    pistol.clip_out = 1;
    player_mut(&mut session, player)
        .inventory_mut()
        .set_right_hand(pistol);
    step(&mut session, &mut scripts, 16);
    let [first, second]: [_; 2] = ids(&session).try_into().unwrap();
    let pistol = *session.world_item(first).unwrap();
    let rifle = *session.world_item(second).unwrap();
    assert_eq!(pistol.item.clip_out, 1);
    assert_eq!(rifle.item.clip_out, 0);
    for (record, on) in [(pistol, false), (rifle, true)] {
        let clip = crate::frame_lookup::find_child_frame(
            &session.arena,
            FrameKey(record.frame.unwrap().identity()),
            Some(b"clip"),
            0xffff,
            crate::frame_lookup::MAX_LOOKUP_VISITS,
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            frame_is_on_flag(session.arena.state(clip).unwrap().flags),
            on
        );
    }

    session.clear_using_objects_for_init().unwrap();
    assert!(ids(&session).is_empty());
    assert!(session.has_world_items());
    for (record, state) in [
        (pistol, crate::actor_world::ACTSTATE_NONE),
        (rifle, ACTSTATE_INACTIVE),
    ] {
        let actor = record.actor.unwrap();
        assert!(world(&session)
            .public_physics(actor)
            .unwrap()
            .coll
            .in_cell());
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .set_actor_act_state(
                actor,
                state,
                Some(session.game_inline.act_state_changed_mut()),
            )
            .unwrap();
    }
    step(&mut session, &mut scripts, 16);
    let [rest]: [_; 1] = ids(&session).try_into().unwrap();
    assert_eq!(rest, UsingObjectId::ItemFrame(rifle.frame.unwrap()));
    assert!(session
        .arena
        .frame(FrameKey(pistol.frame.unwrap().identity()))
        .is_err());
    assert!(world(&session)
        .ph_things_holding_game_init_state()
        .is_empty());
    assert!(world(&session).state(pistol.actor.unwrap()).is_err());
    assert!(world(&session).state(rifle.actor.unwrap()).is_err());
    finish(session, scripts);
}

#[test]
fn refused_drop_factory_releases_the_unpublished_model_and_keeps_the_pending_item() {
    let (_fixture, mut session, mut scripts, player) = drop_scene(
        "weapon-no-factory",
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\nhuman_throwitem 0,9\ncommandblock 0",
    );
    let hand = GameItem::new(9, 4, 17);
    player_mut(&mut session, player)
        .inventory_mut()
        .set_right_hand(hand);
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .set_stopped_for_test(true);
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(report.total_isolated_actors, 1);
    assert_eq!(scripts.frontiers[0].opcode, Some(156));
    assert!(scripts.frontiers[0]
        .reason
        .contains("DropOutItems factory unavailable"));
    let target = session.caches.model_open_progress().unwrap().target.root();
    assert!(session.arena.frame(target).is_err());
    assert!(ids(&session).is_empty());
    assert!(world(&session)
        .ph_things_holding_game_init_state()
        .is_empty());
    let inventory = world(&session).human(player).unwrap().inventory();
    assert_eq!(inventory.right_hand().id, 0);
    assert_eq!(inventory.pending_script_drops(), &[hand]);
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .set_stopped_for_test(false);
    finish(session, scripts);
}

#[test]
fn interrupted_pickup_text_cannot_repeat_the_grant_but_terminal_release_still_owns_the_model() {
    let (_fixture, mut session, mut scripts, player) = drop_scene(
        "weapon-text-failure",
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"pistol\"\ncreateweaponfromframe 0,9,3,7\ncommandblock 0",
    );
    source_model(&mut session, [0.0, 0.0, 0.8]);
    step(&mut session, &mut scripts, 16);
    let [id]: [_; 1] = ids(&session).try_into().unwrap();
    let frame = FrameKey(session.world_item(id).unwrap().frame.unwrap().identity());
    // A one-row text table admits the load but not GetText's initial probe.
    let mut bytes = [1u32, 0, 0xd51, 16].map(u32::to_le_bytes).concat();
    bytes.extend_from_slice(b"item\0");
    session
        .menu_draw_resources
        .text_database_mut()
        .load_from_bytes(&bytes)
        .unwrap();
    let take = |s: &mut MissionLoadSession| {
        Pc24PrecisionState::run_owner(
            s,
            |s| &mut s.precision,
            |s| s.pick_up_world_item(player, id),
        )
    };
    assert!(take(&mut session)
        .unwrap_err()
        .contains("native table probe"));
    assert!(session.arena.frame(frame).is_ok());
    assert!(session.world_item(id).is_none());
    assert!(take(&mut session).unwrap_err().contains("interrupted"));
    assert_eq!(
        world(&session)
            .human(player)
            .unwrap()
            .inventory()
            .right_hand(),
        &GameItem::new(9, 3, 7)
    );
    session.menu_draw_resources.text_database_mut().reset();
    finish(session, scripts);
}

#[test]
fn missing_hands_and_empty_model_are_native_drop_refusals_but_missing_definition_stops() {
    let source =
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\nhuman_throwitem 0,8\ncommandblock 0";
    for (tag, hands, valid) in [
        ("weapon-no-hands", false, true),
        ("weapon-no-model", true, true),
        ("weapon-no-table", true, false),
    ] {
        let (_fixture, mut session, mut scripts, player) = drop_scene(tag, source);
        let item = GameItem::new(8, 1, 2);
        let human = player_mut(&mut session, player);
        human.inventory_mut().set_right_hand(item);
        if !hands {
            human.runtime.left_hand = None;
        }
        if !valid {
            session.definition_tables.unload().unwrap();
        }
        session.game_inline.seed_random(1);
        let report = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
        let inventory = world(&session).human(player).unwrap().inventory();
        assert_eq!(inventory.right_hand().id, 0);
        if valid {
            assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
            assert!(inventory.pending_script_drops().is_empty());
        } else {
            assert_eq!(report.total_isolated_actors, 1);
            assert_eq!(scripts.frontiers[0].opcode, Some(156));
            assert!(scripts.frontiers[0]
                .reason
                .contains("missing item definition"));
            assert_eq!(inventory.pending_script_drops(), &[item]);
        }
        assert_eq!(
            session.game_inline.random_source().next_raw(),
            Some(if hands { 18467 } else { 41 })
        );
        assert!(ids(&session).is_empty());
        finish(session, scripts);
    }
}
