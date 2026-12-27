use super::super::{
    detector::RegisteredUse,
    human_damage::{MissionHumanDamage, MissionHumanHit},
    player_inventory::tests::with_player,
    script_actions::tests::{remove_car, SEATS},
    tests::spawn_dummy_actor,
    GameplayInputState, Pc24PrecisionState,
};
use super::*;
use crate::actor_shot::ShotHitPart;
use crate::actor_world::{ActorWorld, ACTSTATE_INACTIVE};
use crate::frame_transform::FrameKey;
use crate::game_collision::DynamicCollisionGrid;
use crate::human_actor::{ACTOR_CAR, HUMAN_PROPERTY_ENERGY, HUMAN_PROPERTY_ENERGY_LEG_R};
use crate::inventory_system::{GameItem as Item, InventorySystem, INVENTORY_POCKETS};
use crate::mission_load_session::{
    entity_game_init::register_entity_action_button,
    human_player_game_init::tests::attach_human_rig,
};
use crate::script_scheduler::FrameReferenceId;
use crate::session_hud_overlay::telemetry_from_session_with_text;

#[path = "drop_tests.rs"]
mod drop_tests;

fn world(s: &mut MissionLoadSession) -> &mut ActorWorld {
    &mut s.loader.as_mut().unwrap().content.actors.world
}

fn human(s: &mut MissionLoadSession, actor: ActorReferenceId) -> &mut HumanState {
    world(s).human_mut(actor).unwrap()
}

fn slots(s: &mut MissionLoadSession, actor: ActorReferenceId) -> &mut InventorySystem {
    human(s, actor).inventory_mut().system_mut()
}

fn encounter(
    test: impl FnOnce(&mut MissionLoadSession, ActorReferenceId, ActorReferenceId, FrameKey),
) {
    // The shared fixture uses the real item decoder, a synthetic hand model
    // and asserts zero outstanding owners after terminal disposal.
    with_player(|s| {
        let scene = s.scene().unwrap().unwrap();
        let player = s.game_inline.get_player().unwrap();
        let (target, _) = spawn_dummy_actor(s, scene, ACTOR_ENTITY, [0.0; 3], [0.0, 0.0, 1.0]);
        let root = attach_human_rig(s, scene, target).root();
        s.arena.set_frame_position(root, [0.0, 0.0, 0.8]).unwrap();
        s.arena.update_frame(root).unwrap();
        s.collision
            .install_dynamic_grid_for_test(DynamicCollisionGrid {
                min_x: -100.0,
                min_z: -100.0,
                cell_size_x: 10.0,
                cell_size_z: 10.0,
                width: 20,
                height: 20,
            });
        s.human_game_init_in_session(scene, target, false).unwrap();
        human(s, target).set_dir([0.0, 0.0, 1.0]);
        let actors: Vec<_> = world(s).owned_actor_references().collect();
        s.actor_lists.rebuild_from_mission_actors(&actors);
        for actor in [player, target] {
            world(s).state_mut_inner(actor).unwrap().set_alive(true);
            let owner = human(s, actor);
            owner.set_alive(true);
            owner.set_wingman(-1, 0);
            owner.runtime.car_action_time = -1;
            for property in HUMAN_PROPERTY_ENERGY..=HUMAN_PROPERTY_ENERGY_LEG_R {
                owner
                    .properties
                    .set_component_bits(property, 100f32.to_bits());
                owner
                    .current_properties
                    .set_component_bits(property, 100f32.to_bits());
            }
        }
        test(s, player, target, root);
    });
}

fn kill(s: &mut MissionLoadSession, player: ActorReferenceId, target: ActorReferenceId) {
    let hit = MissionHumanHit::Shot {
        power: 100.0,
        part: ShotHitPart::Body,
        close_range: false,
    };
    assert_eq!(
        s.damage_mission_human(player, target, hit).unwrap(),
        MissionHumanDamage::Killed
    );
}

fn tick(s: &mut MissionLoadSession, use_key: bool, fire: bool) {
    s.tick_gameplay(
        80,
        &GameplayInputState {
            enter_exit_car_pressed: use_key,
            fire_weapon: fire,
            ..Default::default()
        },
    )
    .unwrap();
}

fn probe(s: &mut MissionLoadSession) -> Option<RegisteredUse> {
    Pc24PrecisionState::run_owner(s, |s| &mut s.precision, |s| s.registered_use_target())
}

fn only_drop(s: &MissionLoadSession) -> UsingObjectId {
    let mut ids = s
        .using_object
        .objects()
        .iter()
        .map(|entry| entry.object)
        .filter(|&id| s.world_item(id).is_some());
    let drop = ids.next().expect("expected one physical item");
    assert!(ids.next().is_none());
    drop
}

#[test]
fn lethal_hit_then_e_equips_the_actual_weapon_and_fires_only_its_remaining_rounds() {
    struct Names;
    impl HudTextLookup for Names {
        fn lookup_hud_text(&self, id: u32) -> Option<String> {
            (id == crate::game_mission_particles::TEXT_ITEM_NAMES + 6)
                .then(|| "Localized revolver".into())
        }
    }
    encounter(|s, player, target, root| {
        *slots(s, target).right_hand_mut() = Item::new(6, 2, 0);
        tick(s, true, false);
        assert_eq!(slots(s, player).right_hand().id, 0);
        assert_eq!(slots(s, target).right_hand().id, 6);
        kill(s, player, target);
        assert_eq!(slots(s, target).right_hand().id, 0);
        let id = only_drop(s);
        let UsingObjectId::DroppedWeapon(actor) = id else {
            panic!("weapon did not enter the world")
        };
        let drop = *s.world_item(id).unwrap();
        assert_eq!(
            (drop.item.id, drop.item.ammo_loaded, drop.item.ammo_spare),
            (6, 2, 0)
        );
        assert_eq!(
            world(s).public_physics(actor).unwrap().velocity,
            [1.0, 0.2, 0.0]
        );
        assert_eq!(
            s.damage_mission_human(player, target, MissionHumanHit::Stroke { power: 100.0 })
                .unwrap(),
            MissionHumanDamage::Ignored
        );
        assert_eq!(only_drop(s), id);
        assert!(
            matches!(probe(s), Some(RegisteredUse::Item(owner, found)) if owner == player && found == id)
        );
        tick(s, false, false);
        assert_eq!(
            s.gameplay_tick.interaction_prompt(),
            Some("[E] Sebrat Revolver (2 + 0)")
        );
        let hud = telemetry_from_session_with_text(
            s,
            Some(&Names),
            false,
            0.0,
            0,
            0.0,
            [0.0; 3],
            0.0,
            "test",
            "test",
            0,
        );
        assert_eq!(
            hud.interaction_prompt.as_deref(),
            Some("[E] Sebrat Localized revolver (2 + 0)")
        );
        tick(s, true, false);
        assert_eq!(slots(s, target).right_hand().id, 0);
        assert_eq!(*slots(s, player).right_hand(), Item::new(6, 2, 0));
        assert_eq!(s.gameplay_tick.weapon_visual.attached_item, Some(6));
        assert!(s.gameplay_tick.weapon_visual.weapon_model_frame.is_some());
        assert_eq!(s.indicators().unwrap().ammo(), (2, 0));
        assert!(s.gameplay_tick.interaction_prompt().is_none());
        assert!(s.gameplay_tick.dropped_weapons.is_empty());
        assert!(!s.has_world_items());
        assert!(world(s).state(actor).is_err());
        assert!(s.world_item(id).is_none());
        assert!(!s.actor_lists.active_actors().contains(&actor));
        tick(s, true, false);
        assert_eq!(*slots(s, player).right_hand(), Item::new(6, 2, 0));
        for remaining in [1, 0, 0] {
            tick(s, false, true);
            assert_eq!(slots(s, player).right_hand().ammo_loaded, remaining);
        }
        tick(s, true, false);
        assert_eq!(s.gameplay_tick.combat.shots_fired, 2);
        assert_eq!(s.indicators().unwrap().ammo(), (0, 0));
        assert!(world(s).actor_dead(target).unwrap());
        assert_eq!(s.resolve_live_actor_frame(target), Some(root));
        s.human_game_done_in_session(target).unwrap();
        assert!(s.using_object.objects().is_empty());
    });
}

#[test]
fn e_resolves_one_live_slot_at_a_time_in_enemy_list_order() {
    encounter(|s, player, target, _| {
        let source = slots(s, target);
        *source.pocket_mut(0).unwrap() = Item::new(6, 100, -1);
        *source.pocket_mut(1).unwrap() = Item::new(9, 4, 1);
        *source.pocket_mut(2).unwrap() = Item::new(9, 1, 1);
        *source.pocket_mut(3).unwrap() = Item::new(2, 0, 0);
        *source.big_weapon_mut() = Item::new(10, 4, 13);
        *source.car_item_mut() = Item::new(13, 1, 3);
        kill(s, player, target);
        assert!(!s.has_world_items());
        tick(s, true, false);
        assert_eq!(*slots(s, player).right_hand(), Item::new(6, 6, 48));
        assert_eq!(
            s.gameplay_tick.interaction_prompt(),
            Some("[E] Sebrat Pistol (4 + 1)")
        );
        slots(s, target).pocket_mut(0).unwrap().set_ammo(2, 1);
        tick(s, true, false);
        assert_eq!(slots(s, player).pockets()[0], Item::new(9, 2, 1));
        assert_eq!(slots(s, target).pockets()[0], Item::new(9, 1, 1));
        assert_eq!(
            s.gameplay_tick.interaction_prompt(),
            Some("[E] Náboje pro Pistol (+2)")
        );
        tick(s, true, false);
        assert_eq!(slots(s, player).pockets()[0], Item::new(9, 2, 3));
        assert_eq!(
            s.gameplay_tick.interaction_prompt(),
            Some("[E] Sebrat Automatic (4 + 13)")
        );
        tick(s, true, false);
        assert_eq!(*slots(s, player).right_hand(), Item::new(10, 4, 13));
        assert_eq!(slots(s, target).big_weapon().id, 0);
        assert_eq!(slots(s, target).pockets()[0], Item::new(2, 0, 0));
        assert_eq!(*slots(s, target).car_item(), Item::new(13, 1, 3));
        assert!(probe(s).is_none());
        assert!(slots(s, target).console_messages().is_empty());
    });
}

#[test]
fn partial_merge_full_reserve_and_full_pockets_consume_the_selected_slot_once() {
    encounter(|s, player, target, _| {
        let destination = slots(s, player);
        *destination.right_hand_mut() = Item::new(6, 2, 46);
        for i in 0..INVENTORY_POCKETS {
            *destination.pocket_mut(i).unwrap() = Item::new(15, 0, 0);
        }
        let source = slots(s, target);
        *source.pocket_mut(0).unwrap() = Item::new(6, 3, 5);
        *source.pocket_mut(1).unwrap() = Item::new(6, 4, 0);
        *source.pocket_mut(2).unwrap() = Item::new(9, 1, 5);
        kill(s, player, target);
        tick(s, false, false);
        assert_eq!(
            s.gameplay_tick.interaction_prompt(),
            Some("[E] Náboje pro Revolver (+2)")
        );
        tick(s, true, false);
        assert_eq!(*slots(s, player).right_hand(), Item::new(6, 2, 48));
        // RemoveByPtr compacts the next pocket into this one. Unlike a
        // world pickup there is no new ground item for the six extra rounds.
        assert_eq!(slots(s, target).pockets()[0], Item::new(6, 4, 0));
        assert!(!s.has_world_items());
        assert_eq!(
            s.gameplay_tick.interaction_prompt(),
            Some("[E] Odebrat Revolver (plno)")
        );
        tick(s, true, false);
        assert_eq!(
            s.gameplay_tick.interaction_prompt(),
            Some("[E] Odebrat Pistol (plno)")
        );
        tick(s, true, false);
        assert_eq!(*slots(s, player).right_hand(), Item::new(6, 2, 48));
        assert!(slots(s, player).pockets().iter().all(|i| i.id == 15));
        assert!(slots(s, target).pockets().iter().all(|i| i.id == 0));
        assert!(s.gameplay_tick.interaction_prompt().is_none());
        assert!(human(s, player)
            .inventory()
            .pending_script_drops()
            .is_empty());
        assert!(!s.has_world_items());
    });
}

fn init_player_rig(s: &mut MissionLoadSession, player: ActorReferenceId) {
    let scene = s.scene().unwrap().unwrap();
    let model = attach_human_rig(s, scene, player);
    s.arena.set_frame_position(model.root(), [0.0; 3]).unwrap();
    s.arena.update_frame(model.root()).unwrap();
    s.human_game_init_in_session(scene, player, true).unwrap();
    human(s, player).set_dir([0.0, 0.0, 1.0]);
    let actors: Vec<_> = world(s).owned_actor_references().collect();
    s.actor_lists.rebuild_from_mission_actors(&actors);
}

#[test]
fn displacing_the_players_hand_publishes_only_that_weapon_as_a_real_drop() {
    encounter(|s, player, target, _| {
        init_player_rig(s, player);
        *slots(s, player).right_hand_mut() = Item::new(10, 3, 7);
        *slots(s, player).big_weapon_mut() = Item::new(13, 5, 2);
        *slots(s, target).big_weapon_mut() = Item::new(11, 2, 5);
        kill(s, player, target);
        tick(s, true, false);
        assert_eq!(*slots(s, player).right_hand(), Item::new(11, 2, 5));
        assert_eq!(*slots(s, player).big_weapon(), Item::new(13, 5, 2));
        assert_eq!(slots(s, target).big_weapon().id, 0);
        assert!(human(s, player)
            .inventory()
            .pending_script_drops()
            .is_empty());
        assert!(s.gameplay_tick.dropped_weapons.is_empty());
        let mut drops = s
            .using_object
            .objects()
            .iter()
            .filter_map(|entry| s.world_item(entry.object));
        let dropped = drops.next().unwrap();
        assert_eq!(
            (
                dropped.item.id,
                dropped.item.ammo_loaded,
                dropped.item.ammo_spare
            ),
            (10, 3, 7)
        );
        assert!(drops.next().is_none());
    });
}

#[test]
fn an_interrupted_notice_cannot_grant_the_same_weapon_twice() {
    encounter(|s, player, target, _| {
        *slots(s, target).pocket_mut(0).unwrap() = Item::new(6, 2, 3);
        kill(s, player, target);
        let Some(RegisteredUse::Body(offer)) = probe(s) else {
            panic!("no body offer")
        };
        // A single row cannot satisfy the menu database's initial probe.
        let mut bytes = [1u32, 0, 0xd4e, 16].map(u32::to_le_bytes).concat();
        bytes.extend_from_slice(b"item\0");
        s.menu_draw_resources
            .text_database_mut()
            .load_from_bytes(&bytes)
            .unwrap();
        assert!(s
            .take_body_weapon(offer)
            .unwrap_err()
            .contains("native table probe"));
        assert!(s.take_body_weapon(offer).is_err());
        assert!(probe(s).is_none());
        assert_eq!(*slots(s, player).right_hand(), Item::new(6, 2, 3));
        assert_eq!(slots(s, target).pockets()[0].id, 0);
        s.menu_draw_resources.text_database_mut().reset();
    });
}

#[test]
fn a_missing_back1_never_fabricates_a_search_at_the_actor_origin() {
    encounter(|s, player, target, root| {
        let back = find_child_frame(&s.arena, root, Some(b"back1"), ENUMF_ALL, MAX_LOOKUP_VISITS)
            .unwrap()
            .unwrap();
        s.arena.set_frame_name(back, Some(b"other")).unwrap();
        *slots(s, target).pocket_mut(0).unwrap() = Item::new(6, 2, 0);
        kill(s, player, target);
        tick(s, true, false);
        assert!(human(s, target).runtime.using_objects[0].is_none());
        assert_eq!(slots(s, target).pockets()[0], Item::new(6, 2, 0));
        assert_eq!(slots(s, player).right_hand().id, 0);
    });
}

#[test]
fn scripted_buttons_never_become_body_actions_and_the_search_uses_back1() {
    encounter(|s, player, target, root| {
        let model = s.arena.lookup_reference(root);
        *slots(s, target).pocket_mut(0).unwrap() = Item::new(6, 2, 0);
        for action in [
            USING_ACTION_SEARCH_DEAD_BODY,
            crate::using_object::USING_ACTION_MOVE_DEAD_BODY,
            777,
        ] {
            let entity = s
                .loader
                .as_mut()
                .unwrap()
                .content
                .actors
                .world
                .entity_mut(target)
                .unwrap();
            register_entity_action_button(entity, &mut s.using_object, target, Some(model), action);
            match action {
                777 => assert!(
                    matches!(probe(s), Some(RegisteredUse::Entity(owner, 777)) if owner == target)
                ),
                _ => assert!(probe(s).is_none()),
            }
        }
        let back = find_child_frame(&s.arena, root, Some(b"back1"), ENUMF_ALL, MAX_LOOKUP_VISITS)
            .unwrap()
            .unwrap();
        s.arena.set_frame_position(root, [2.0, 0.0, 0.8]).unwrap();
        s.arena.set_frame_position(back, [-2.0, 0.4, 0.0]).unwrap();
        s.arena.update_frame(root).unwrap();
        kill(s, player, target);
        assert_eq!(
            s.using_object.objects(),
            &[UsingObjectEntry {
                object: UsingObjectId::DeadBodySearch {
                    actor: target,
                    model
                },
                frame: None,
                flags: 0,
            }]
        );
        let action = human(s, target).runtime.using_objects[0].unwrap();
        assert_eq!(action.pos, [0.0, 0.9, 0.8]);
        assert_eq!(action.radius_sq, 0.7);
        let pframe = s.resolve_live_actor_frame(player).unwrap();
        for (x, y, reachable) in [
            (0.84, 0.0, false),
            (0.83, 0.0, true),
            (0.0, 1.5, false),
            (0.0, -3.0, false),
            (0.0, 0.0, true),
        ] {
            s.arena.set_frame_position(pframe, [x, y, 0.0]).unwrap();
            s.arena.update_frame(pframe).unwrap();
            assert_eq!(matches!(probe(s), Some(RegisteredUse::Body(_))), reachable);
        }
        s.using_object
            .set_action_invalid(USING_ACTION_SEARCH_DEAD_BODY as u32, true);
        assert!(probe(s).is_none());
        s.using_object
            .set_action_invalid(USING_ACTION_SEARCH_DEAD_BODY as u32, false);
        assert!(matches!(probe(s), Some(RegisteredUse::Body(_))));
        s.arena.set_frame_on(root, 0).unwrap();
        assert!(probe(s).is_none());
        s.arena.set_frame_on(root, 1).unwrap();
        tick(s, false, false);
        assert!(matches!(
            s.gameplay_tick.pickup_prompt,
            Some(PickupPrompt::Body(_))
        ));
        s.entity_game_done_in_session(target).unwrap();
        assert!(s.gameplay_tick.interaction_prompt().is_none());
        assert!(s.using_object.objects().is_empty());
    });
}

#[test]
fn carry_vehicle_liveness_and_generation_guards_leave_the_inventory_untouched() {
    encounter(|s, player, target, root| {
        *slots(s, target).pocket_mut(0).unwrap() = Item::new(6, 1, 0);
        kill(s, player, target);
        let original = s.using_object.objects()[0];
        let model = s.arena.lookup_reference(root);
        assert!(matches!(probe(s), Some(RegisteredUse::Body(_))));
        for actor in [player, target] {
            human(s, actor).set_carrying_box(true);
            assert!(probe(s).is_none());
            human(s, actor).set_carrying_box(false);
            human(s, actor).set_carrying_dead_body(true);
            assert!(probe(s).is_none());
            human(s, actor).set_carrying_dead_body(false);
            human(s, actor).set_using_car(Some(player));
            assert!(probe(s).is_none());
            human(s, actor).set_using_car(None);
        }
        human(s, target).set_alive(true);
        assert!(probe(s).is_none());
        human(s, target).set_alive(false);
        world(s).set_actor_dead(target, false).unwrap();
        assert!(probe(s).is_none());
        world(s).set_actor_dead(target, true).unwrap();
        world(s)
            .set_actor_act_state(player, ACTSTATE_INACTIVE, Some(&mut false))
            .unwrap();
        assert!(probe(s).is_none());
        world(s)
            .set_actor_act_state(player, ACTSTATE_ACTIVE, Some(&mut false))
            .unwrap();
        assert!(s.using_object.del_object(original.object).unwrap());
        for (actor, model) in [
            (target, FrameReferenceId::from_existing(model.identity())),
            (ActorReferenceId::from_existing(target.identity()), model),
        ] {
            let stale = UsingObjectId::DeadBodySearch { actor, model };
            s.using_object.add_object(UsingObjectEntry {
                object: stale,
                ..original
            });
            assert!(probe(s).is_none());
            assert!(s.using_object.del_object(stale).unwrap());
        }
        s.using_object.add_object(original);
        assert!(matches!(probe(s), Some(RegisteredUse::Body(_))));
        assert_eq!(slots(s, target).pockets()[0], Item::new(6, 1, 0));
        assert_eq!(slots(s, player).right_hand().id, 0);
    });
}

#[test]
fn a_seated_victim_has_no_on_foot_search_registration() {
    encounter(|s, player, target, _| {
        let scene = s.scene().unwrap().unwrap();
        // Use the grid that already owns the victim's collision spheres.
        let (car, _) = spawn_dummy_actor(s, scene, ACTOR_CAR, [0.0; 3], [0.0, 0.0, 1.0]);
        let (vehicle, services) = world(s).car_and_services_mut(car).unwrap();
        vehicle.set_test_seats(services, &SEATS);
        s.car_game_init_in_session(scene, car).unwrap();
        let rider = human(s, player);
        assert!(rider.apply_intern_use_car(car, 0, 3));
        assert!(!on_foot(rider));
        assert!(rider.apply_intern_from_car(true, true));
        assert_eq!(rider.seat(), 0);
        assert!(on_foot(rider));
        world(s)
            .car_mut(car)
            .unwrap()
            .claim_seat(1, target)
            .unwrap();
        assert!(human(s, target).apply_intern_use_car(car, 1, 3));
        *slots(s, target).right_hand_mut() = Item::new(6, 1, 3);
        kill(s, player, target);
        assert_eq!(*slots(s, target).right_hand(), Item::new(6, 1, 3));
        assert!(!s.has_world_items());
        assert!(human(s, target).runtime.using_objects[0].is_none());
        assert!(!s
            .using_object
            .objects()
            .iter()
            .any(|entry| matches!(entry.object, UsingObjectId::DeadBodySearch { .. })));
        world(s).car_mut(car).unwrap().release_seat(target);
        assert!(human(s, target).apply_intern_from_car(true, true));
        remove_car(s, car);
    });
}
