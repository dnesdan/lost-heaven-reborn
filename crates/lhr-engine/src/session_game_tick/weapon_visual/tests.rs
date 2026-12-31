use super::*;
use crate::frame_shadow::{ShadowDefData, ShadowPart, UnownedShadowTextures, SHADOW_MEMBER_FLAG};
use crate::game_collision::DynamicCollisionGrid;
use crate::game_definition_tables::{GameDefinitionTables, ITEM_DEFINITION_STRIDE};
use crate::human_actor::HumanState;
use crate::inventory_system::GameItem;
use crate::mission_load_session::game_tick::player_inventory::tests::with_player;
use crate::mission_load_session::game_tick::tests::spawn_dummy_actor;
use crate::mission_load_session::human_player_game_init::tests::attach_human_rig;

fn carrier(session: &mut MissionLoadSession) -> &mut HumanState {
    let player = session.game_inline.get_player().unwrap();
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

fn equip_bat(session: &mut MissionLoadSession) -> (FrameKey, FrameKey) {
    *carrier(session)
        .inventory_mut()
        .system_mut()
        .right_hand_mut() = GameItem::new(4, 0, 0);
    session.refresh_player_inventory().unwrap();
    let visual = &session.gameplay_tick.weapon_visual;
    assert_eq!(visual.attached_item, Some(4));
    (
        visual.weapon_model_frame.unwrap(),
        visual.muzzle_frame.unwrap(),
    )
}

fn init_player_rig(s: &mut MissionLoadSession) -> (ModelKey, FrameKey, FrameKey) {
    let player = s.game_inline.get_player().unwrap();
    let scene = s.scene().unwrap().unwrap();
    s.collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -100.0,
            min_z: -100.0,
            cell_size_x: 10.0,
            cell_size_z: 10.0,
            width: 20,
            height: 20,
        });
    let actor = attach_human_rig(s, scene, player);
    let fallback = s.weapon_child(actor.root(), b"r_hand").unwrap();
    let socket = s.arena.create_dummy_frame().unwrap();
    s.arena.set_frame_name(socket, Some(b"gun1")).unwrap();
    s.arena.link_frame(socket, Some(fallback), 0).unwrap();
    s.arena.add_frame(actor, socket).unwrap();
    s.arena.release(socket).unwrap();
    s.player_game_init_in_session(scene, player).unwrap();
    assert_eq!(carrier(s).runtime.right_hand, Some(socket));
    (carrier(s).runtime.weapon_model.unwrap(), socket, fallback)
}

#[test]
fn game_init_owns_the_only_model_through_projection_and_final_release() {
    with_player(|s| {
        let player = s.game_inline.get_player().unwrap();
        let (model, gun1, _) = init_player_rig(s);
        let other = carrier(s).runtime.weapon_model2.unwrap();
        let empty = carrier(s).runtime.weapon_binding.unwrap();
        assert_eq!(empty.actor, Some(player));
        assert_eq!(empty.primary.root, s.arena.lookup_reference(model.root()));
        assert_eq!(
            empty.secondary.unwrap().root,
            s.arena.lookup_reference(other.root())
        );
        assert_eq!(empty.item, 0);
        assert_eq!(empty.primary.parent, None);
        let (root, mesh) = equip_bat(s);
        assert_eq!(root, model.root());
        assert_eq!(s.arena.links(root).unwrap().parent, Some(gun1));
        assert_eq!(carrier(s).runtime.shot_frame, Some(mesh));
        assert_eq!(s.arena.frame(root).unwrap().references, 1);
        let world = &s.loader.as_ref().unwrap().content.actors.world;
        assert!(world
            .player(player)
            .unwrap()
            .runtime
            .alpha_objects
            .contains(&mesh));

        s.release_gameplay_tick_host().unwrap();
        assert_eq!(s.arena.frame(root).unwrap().references, 1);
        assert_eq!(s.arena.links(root).unwrap().parent, Some(gun1));
        s.gameplay_tick.bind_player_inventory(player);
        assert_eq!(equip_bat(s), (root, mesh));
        s.arena.retain(root).unwrap();
        s.player_game_done_in_session(player).unwrap();
        assert!(s.gameplay_tick.weapon_visual.weapon_model_frame.is_none());
        assert!(carrier(s).runtime.weapon_model.is_none());
        assert!(carrier(s).runtime.weapon_binding.is_none());
        assert!(s.arena.frame(other.root()).is_err());
        assert_eq!(s.arena.frame(root).unwrap().references, 1);
        assert_eq!(s.arena.links(root).unwrap().parent, None);
        assert_eq!(s.arena.links(mesh).unwrap().parent, Some(root));
        s.arena.release(root).unwrap();
        assert!(s.arena.frame(mesh).is_err());
    });
}

#[test]
fn same_item_repairs_a_moved_or_reopened_model_without_resetting_a_stable_hand() {
    with_player(|s| {
        let (model, gun1, fallback) = init_player_rig(s);
        let (root, first) = equip_bat(s);
        let epoch = s.arena.lifecycle_epoch(model).unwrap();
        let changes = carrier(s).del_extended_anim_calls();
        carrier(s).apply_do_aimed(true);
        carrier(s).set_fire_held(true);
        s.refresh_player_inventory().unwrap();
        assert_eq!(carrier(s).del_extended_anim_calls(), changes);
        assert!(carrier(s).aimed() && carrier(s).fire_held());
        assert_eq!(s.arena.lifecycle_epoch(model).unwrap(), epoch);

        s.arena.link_frame(root, Some(fallback), 0).unwrap();
        let (repaired, second) = equip_bat(s);
        assert_eq!(repaired, root);
        assert_eq!(s.arena.links(root).unwrap().parent, Some(gun1));
        assert_ne!(first, second);
        assert!(s.arena.frame(first).is_err());
        assert_eq!(carrier(s).del_extended_anim_calls(), changes + 1);
        s.arena.close(model).unwrap();
        assert_eq!(s.arena.links(root).unwrap().parent, Some(gun1));
        let (reopened, third) = equip_bat(s);
        assert_eq!(reopened, root);
        assert_ne!(second, third);
        assert!(s.arena.frame(second).is_err());
        assert_eq!(carrier(s).runtime.shot_frame, Some(third));
        assert_eq!(carrier(s).del_extended_anim_calls(), changes + 2);
        let player = s.game_inline.get_player().unwrap();
        let world = &s.loader.as_ref().unwrap().content.actors.world;
        let alpha = &world.player(player).unwrap().runtime.alpha_objects;
        assert!(alpha.contains(&third));
        assert!(!alpha.contains(&first) && !alpha.contains(&second));
    });
}

#[test]
fn same_item_follows_a_replaced_socket_and_moves_the_hand_target_with_it() {
    with_player(|s| {
        let (model, gun1, fallback) = init_player_rig(s);
        carrier(s)
            .inventory_mut()
            .set_right_hand(GameItem::new(10, 5, 0));
        s.refresh_player_inventory().unwrap();
        let root = model.root();
        let rig = &carrier(s).runtime;
        let right = rig.right_hand_target.unwrap();
        let left = rig.left_hand_target.unwrap();
        assert_eq!(s.arena.links(right).unwrap().parent, Some(gun1));
        assert!(s.arena.target_state(left).unwrap().frames().contains(&root));

        s.arena.link_frame(gun1, None, 0).unwrap();
        s.refresh_player_inventory().unwrap();
        assert_eq!(carrier(s).runtime.right_hand, Some(fallback));
        assert_eq!(s.arena.links(right).unwrap().parent, Some(fallback));
        assert_eq!(s.arena.links(root).unwrap().parent, Some(fallback));
        assert_eq!(s.arena.target_state(left).unwrap().frames(), &[root]);

        s.arena.link_frame(gun1, Some(fallback), 0).unwrap();
        s.refresh_player_inventory().unwrap();
        assert_eq!(s.arena.links(root).unwrap().parent, Some(gun1));
        assert_eq!(s.arena.links(right).unwrap().parent, Some(gun1));
        assert_eq!(s.arena.target_state(left).unwrap().frames(), &[root]);
        carrier(s)
            .inventory_mut()
            .set_right_hand(GameItem::new(0, 0, 0));
        s.refresh_player_inventory().unwrap();
        assert!(s.arena.target_state(left).unwrap().frames().is_empty());
        assert_eq!(s.arena.links(root).unwrap().parent, None);
    });
}

#[test]
fn a_foreign_model_cannot_replace_the_human_creator_reference() {
    with_player(|s| {
        let (model, gun1, _) = init_player_rig(s);
        let (root, mesh) = equip_bat(s);
        let player = s.game_inline.get_player().unwrap();
        let actor_model = ModelKey(s.resolve_live_actor_frame(player).unwrap());
        let epoch = s.arena.lifecycle_epoch(actor_model).unwrap();
        carrier(s).runtime.weapon_model = Some(actor_model);
        assert!(s
            .refresh_player_inventory()
            .unwrap_err()
            .contains("foreign model root"));
        assert_eq!(s.arena.lifecycle_epoch(actor_model).unwrap(), epoch);
        assert_eq!(s.arena.links(root).unwrap().parent, Some(gun1));
        // A different creator's unattached model has no frame-list owner.
        // It still cannot replace the root bound to this human.
        let foreign = s.arena.create_model().unwrap();
        let epoch = s.arena.lifecycle_epoch(foreign).unwrap();
        carrier(s).runtime.weapon_model = Some(foreign);
        assert!(s
            .refresh_player_inventory()
            .unwrap_err()
            .contains("foreign weapon owner"));
        assert_eq!(s.arena.lifecycle_epoch(foreign).unwrap(), epoch);
        assert_eq!(s.arena.links(foreign.root()).unwrap().parent, None);
        carrier(s).runtime.weapon_model = Some(model);
        let second = carrier(s).runtime.weapon_model2.replace(foreign);
        assert!(s
            .refresh_player_inventory()
            .unwrap_err()
            .contains("foreign weapon owner"));
        assert_eq!(s.arena.lifecycle_epoch(foreign).unwrap(), epoch);
        carrier(s).runtime.weapon_model2 = second;
        s.arena.destroy_model(foreign).unwrap();
        assert_eq!(equip_bat(s), (root, mesh));
    });
}

#[test]
fn unavailable_model_unlinks_the_previous_hand_and_leaves_the_cache_usable() {
    with_player(|s| {
        let (model, gun1, _) = init_player_rig(s);
        let (root, previous) = equip_bat(s);
        let mut rows = [[0u8; ITEM_DEFINITION_STRIDE]; 10];
        rows[6][0x24..0x2f].copy_from_slice(b"missing.i3d");
        rows[9][0x24..0x2c].copy_from_slice(b"test.4ds");
        s.definition_tables =
            GameDefinitionTables::with_item_table_for_test(rows.concat(), rows.len());
        for id in [6, 8, 24] {
            carrier(s)
                .inventory_mut()
                .set_right_hand(GameItem::new(id, 1, 0));
            s.refresh_player_inventory().unwrap();
            assert_eq!(carrier(s).runtime.weapon_model, Some(model));
            assert_eq!(s.arena.links(root).unwrap().parent, None);
            assert_eq!(carrier(s).inventory().right_hand().item_id(), id);
            assert!(s.arena.frame(previous).is_err());
            assert!(carrier(s).runtime.shot_frame.is_none());
            assert!(s.gameplay_tick.weapon_visual.weapon_model_frame.is_none());
            assert!(s.gameplay_tick.weapon_visual.attached_item.is_none());
        }
        carrier(s)
            .inventory_mut()
            .set_right_hand(GameItem::new(9, 1, 0));
        s.refresh_player_inventory().unwrap();
        assert_eq!(s.gameplay_tick.weapon_visual.weapon_model_frame, Some(root));
        assert_eq!(s.gameplay_tick.weapon_visual.attached_item, Some(9));
        assert_eq!(s.arena.links(root).unwrap().parent, Some(gun1));
        assert!(s.gameplay_tick.weapon_visual.muzzle_frame.is_some());
        s.definition_tables.unload().unwrap();
        s.refresh_player_inventory().unwrap();
        assert_eq!(carrier(s).inventory().right_hand().item_id(), 9);
        assert_eq!(s.arena.links(root).unwrap().parent, None);
        assert!(s.gameplay_tick.weapon_visual.muzzle_frame.is_none());
        s.definition_tables = GameDefinitionTables::for_player_inventory_test();
        s.refresh_player_inventory().unwrap();
        assert_eq!(s.arena.links(root).unwrap().parent, Some(gun1));
        assert_eq!(s.gameplay_tick.weapon_visual.weapon_model_frame, Some(root));
        assert!(s.gameplay_tick.weapon_visual.muzzle_frame.is_some());
    });
}

#[test]
fn same_item_follows_the_selected_actor_and_rejects_a_foreign_frame_generation() {
    with_player(|s| {
        let (model, gun1, _) = init_player_rig(s);
        let (root, original_mesh) = equip_bat(s);
        let actor = s.game_inline.get_player().unwrap();
        let world = &mut s.loader.as_mut().unwrap().content.actors.world;
        let frame = world.state(actor).unwrap().frame_id().unwrap();
        *world.actor_frame_mut(actor).unwrap() =
            Some(FrameReferenceId::from_existing(frame.identity()));
        assert!(s
            .refresh_player_inventory()
            .unwrap_err()
            .contains("stale actor frame"));
        let world = &mut s.loader.as_mut().unwrap().content.actors.world;
        *world.actor_frame_mut(actor).unwrap() = Some(frame);
        assert_eq!(s.arena.links(root).unwrap().parent, Some(gun1));
        assert_eq!(equip_bat(s), (model.root(), original_mesh));

        let scene = s.scene().unwrap().unwrap();
        let (next, parent) = spawn_dummy_actor(s, scene, ACTOR_PLAYER, [0.0; 3], [0.0, 0.0, 1.0]);
        s.game_inline.set_player(Some(next));
        s.gameplay_tick.bind_player_inventory(next);
        let (another, _) = equip_bat(s);
        assert_ne!(another, root);
        assert_eq!(s.arena.links(another).unwrap().parent, Some(parent));
        assert_eq!(s.arena.links(root).unwrap().parent, Some(gun1));
        s.game_inline.set_player(Some(actor));
        s.gameplay_tick.bind_player_inventory(actor);
        assert_eq!(equip_bat(s), (root, original_mesh));
        assert!(s.arena.frame(another).is_err());
    });
}

#[test]
fn host_projection_cannot_keep_a_same_id_mesh_after_table_unload() {
    with_player(|s| {
        let (root, mesh) = equip_bat(s);
        s.definition_tables.unload().unwrap();
        s.refresh_player_inventory().unwrap();
        assert_eq!(carrier(s).inventory().right_hand().item_id(), 4);
        assert!(s.gameplay_tick.weapon_visual.attachment.is_none());
        assert!(s.arena.frame(root).is_err());
        assert!(s.arena.frame(mesh).is_err());
        s.definition_tables = GameDefinitionTables::for_player_inventory_test();
        assert_ne!(equip_bat(s).0, root);
    });
}

#[test]
fn box_pickup_retires_only_the_equipped_member_of_the_player_shadow() {
    with_player(|s| {
        let (weapon, mesh) = equip_bat(s);
        let hand = s.arena.links(weapon).unwrap().parent.unwrap();
        // A script prop with the same mesh name shares the hand and shadow,
        // but has its own creator reference and model membership.
        let prop = s.arena.create_model().unwrap();
        let content = s
            .arena
            .open_original_static_model(prop, &s.installation, "models/test.i3d")
            .unwrap();
        let prop_mesh = content.frames()[0];
        s.arena.link_frame(prop.root(), Some(hand), 0).unwrap();
        let held = s.arena.lookup_reference(prop.root());
        carrier(s).set_carried_box_frame(Some(held));
        let shadow = s
            .arena
            .create_shadow_frame(s.driver.shadow_visuals_mut())
            .unwrap();
        s.arena
            .set_shadow_def(
                shadow,
                Some(
                    ShadowDefData {
                        parts: vec![ShadowPart {
                            name: b"muzzle".to_vec(),
                            num_verts: 3,
                            num_faces: 1,
                        }],
                        verts: vec![[0.0; 3]; 3],
                        faces: vec![0, 1, 2],
                    }
                    .into(),
                ),
            )
            .unwrap();
        s.arena
            .set_shadow_to(shadow, Some(hand), s.driver.shadow_visuals_mut())
            .unwrap();
        for key in [mesh, prop_mesh] {
            assert!(frame_is_shadow_frame(s.arena.state(key).unwrap().flags));
        }

        s.refresh_player_inventory().unwrap();
        assert!(s.gameplay_tick.weapon_visual.weapon_model_frame.is_none());
        assert!(s.arena.frame(weapon).is_err());
        assert!(s.arena.frame(mesh).is_err());
        let members = &s.arena.shadow(shadow).unwrap().members;
        assert!(members.iter().any(|m| m.frame == Some(prop_mesh)));
        assert!(members.iter().all(|m| m.frame != Some(mesh)));
        assert_eq!(s.arena.links(prop.root()).unwrap().parent, Some(hand));
        assert_eq!(carrier(s).inventory().right_hand().item_id(), 4);

        s.arena
            .release_shadow_frame(
                shadow,
                s.driver.shadow_visuals_mut(),
                &mut UnownedShadowTextures,
            )
            .unwrap();
        carrier(s).set_carried_box_frame(None);
        s.arena.destroy_model(prop).unwrap();
        s.refresh_player_inventory().unwrap();
        let next = s.gameplay_tick.weapon_visual.weapon_model_frame.unwrap();
        assert_ne!(next, weapon);
        assert_eq!(s.arena.links(next).unwrap().parent, Some(hand));
    });
}

#[test]
fn detach_drops_only_the_equipped_reference_to_a_shared_model() {
    with_player(|s| {
        let (root, mesh) = equip_bat(s);
        s.arena.retain(root).unwrap();
        s.detach_equipped_weapon_mesh().unwrap();
        assert_eq!(s.arena.frame(root).unwrap().references, 1);
        assert_eq!(s.arena.links(mesh).unwrap().parent, Some(root));
        assert!(s
            .arena
            .model(ModelKey(root))
            .unwrap()
            .frames
            .contains(&mesh));
        s.arena.release(root).unwrap();
        assert!(s.arena.frame(mesh).is_err());
    });
}

#[test]
fn refused_release_keeps_the_equipped_owner_and_stops_replacement() {
    with_player(|s| {
        let (root, mesh) = equip_bat(s);
        // Missing registration owner. Deleting real shadow memberships
        // must never clear a flag by force or hide an arena refusal.
        s.arena
            .graph
            .change_flags(mesh, 0, SHADOW_MEMBER_FLAG)
            .unwrap();
        *carrier(s).inventory_mut().system_mut().right_hand_mut() = GameItem::new(6, 5, 0);
        let error = s.refresh_player_inventory().unwrap_err();
        assert!(error.contains("UnsupportedDestructionRegistrations"));
        let visual = &s.gameplay_tick.weapon_visual;
        assert_eq!(visual.weapon_model_frame, Some(root));
        assert_eq!(visual.attached_item, Some(4));
        assert_eq!(s.arena.frame(root).unwrap().references, 1);
        s.arena
            .graph
            .change_flags(mesh, SHADOW_MEMBER_FLAG, 0)
            .unwrap();
        s.detach_equipped_weapon_mesh().unwrap();
        assert!(s.arena.frame(root).is_err());
    });
}

#[test]
fn freeride_host_weapons_attach_loaded_visual_model_on_game_init_player_with_zero_leaks() {
    use crate::frame_transform::{frame_is_on_flag, FrameKind};
    use crate::mission_load_session::game_tick::tests::{
        four_ds_with_material, mesh_frame_bytes, open_gameplay_test_session, TestFixture,
    };
    use crate::mission_load_session::MissionOwnedCounts;

    let fixture = TestFixture::new("freeride-host-weapon-visual");
    let weapon_4ds = four_ds_with_material(&[mesh_frame_bytes(
        0,
        [0.0; 3],
        b"muzzle",
        &[[0.0; 3], [0.25, 0.0, 0.0], [0.0, 0.12, 0.65]],
        &[[0, 1, 2]],
        None,
    )]);
    fixture.write("Models/colt1911.4ds", &weapon_4ds);
    fixture.write("Models/thompson.4ds", &weapon_4ds);

    let (mut s, scene, _) = open_gameplay_test_session(&fixture);
    s.definition_tables = GameDefinitionTables::for_player_inventory_test();
    s.definition_tables.weapon_catalog().unwrap();
    let (player, _) = spawn_dummy_actor(
        &mut s,
        scene,
        crate::human_actor::ACTOR_PLAYER,
        [0.0; 3],
        [0.0, 0.0, 1.0],
    );
    s.game_inline.set_player(Some(player));
    // Run full Player::GameInit (just like Freeride) while keeping
    // `inventory_owner == None` (`uses_host_weapons() == true`).
    let (_human_model, gun1, _r_hand) = init_player_rig(&mut s);
    assert!(s.uses_host_weapons());
    assert!(s.gameplay_tick.weapon_visual.inventory_owner.is_none());
    assert!(carrier(&mut s).runtime.weapon_model.is_some());
    assert!(carrier(&mut s).runtime.game_init_entered);

    // Select Thompson 1928 (slot 2 / item 10): must attach a live 3D weapon
    // model to `gun1` with loaded plain visual resources and visible mesh.
    s.tick_gameplay(
        16,
        &GameplayInputState {
            select_weapon_slot: Some(2),
            aim_held: true,
            ..GameplayInputState::default()
        },
    )
    .unwrap();
    let thompson_root = s
        .gameplay_tick
        .weapon_visual
        .weapon_model_frame
        .expect("Thompson 1928 3D model must attach in Freeride host-weapon mode");
    assert_eq!(
        s.gameplay_tick.weapon_visual.attached_item,
        Some(weapon_models::GAMEITEM_THOMPSON as u16)
    );
    assert_eq!(s.arena.links(thompson_root).unwrap().parent, Some(gun1));
    assert!(frame_is_on_flag(s.arena.state(thompson_root).unwrap().flags));
    let thompson_members = &s.arena.model(ModelKey(thompson_root)).unwrap().frames;
    let visible_meshes: Vec<FrameKey> = thompson_members
        .iter()
        .copied()
        .filter(|&key| {
            s.arena
                .state(key)
                .is_ok_and(|st| st.kind == FrameKind::Mesh && frame_is_on_flag(st.flags))
                && s.arena
                    .frame(key)
                    .is_ok_and(|fr| fr.object_resources.is_some())
        })
        .collect();
    assert!(
        !visible_meshes.is_empty(),
        "equipped Thompson 1928 must have loaded plain visual resources and visible mesh frame(s)"
    );

    // Switch to Colt 1911 (slot 1 / item 9): Thompson released cleanly, Colt attached.
    s.tick_gameplay(
        16,
        &GameplayInputState {
            select_weapon_slot: Some(1),
            ..GameplayInputState::default()
        },
    )
    .unwrap();
    assert!(
        s.arena.frame(thompson_root).is_err(),
        "previous host weapon model must be released on switch"
    );
    let colt_root = s
        .gameplay_tick
        .weapon_visual
        .weapon_model_frame
        .expect("Colt 1911 3D model must attach");
    assert_eq!(
        s.gameplay_tick.weapon_visual.attached_item,
        Some(weapon_models::GAMEITEM_COLT_1911 as u16)
    );
    assert_eq!(s.arena.links(colt_root).unwrap().parent, Some(gun1));

    // Holster (`Q`): releases Colt cleanly.
    s.tick_gameplay(
        16,
        &GameplayInputState {
            toggle_holster: true,
            ..GameplayInputState::default()
        },
    )
    .unwrap();
    assert!(s.gameplay_tick.weapon_visual.weapon_model_frame.is_none());
    assert!(s.arena.frame(colt_root).is_err());

    // Re-equip Thompson, then tear down player + host + session: zero leaks!
    s.tick_gameplay(
        16,
        &GameplayInputState {
            select_weapon_slot: Some(2),
            ..GameplayInputState::default()
        },
    )
    .unwrap();
    assert!(s.gameplay_tick.weapon_visual.weapon_model_frame.is_some());
    s.release_gameplay_tick_host().unwrap();
    s.player_game_done_in_session(player).unwrap();
    s.discard_terminal().unwrap();
    assert_eq!(s.owned_counts().unwrap(), MissionOwnedCounts::default());
}
