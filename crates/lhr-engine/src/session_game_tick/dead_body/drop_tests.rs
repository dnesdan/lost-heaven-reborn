use super::*;
use crate::actor_world::ActorProgramKind;
use crate::game_collision::DYNCOLLF_DROPPED;

#[test]
fn a_lethal_player_hit_releases_the_hand_model_and_projects_the_empty_slot() {
    encounter(|s, player, _, _| {
        init_player_rig(s, player);
        *slots(s, player).right_hand_mut() = Item::new(6, 2, 5);
        *slots(s, player).pocket_mut(0).unwrap() = Item::new(9, 3, 7);
        s.refresh_player_inventory().unwrap();
        let held = s.gameplay_tick.weapon_visual.weapon_model_frame.unwrap();
        assert_eq!(s.indicators().unwrap().ammo(), (2, 5));
        assert!(s.damage_host_player(100).unwrap());
        assert!(world(s).actor_dead(player).unwrap());
        assert_eq!(slots(s, player).right_hand().id, 0);
        assert_eq!(slots(s, player).pockets()[0], Item::new(9, 3, 7));
        assert!(s.gameplay_tick.weapon_visual.weapon_model_frame.is_none());
        assert_eq!(s.indicators().unwrap().ammo(), (0, 0));
        assert!(world(s).public_physics_actors().is_empty());
        let id = only_drop(s);
        let dropped = s.world_item(id).unwrap();
        assert_ne!(dropped.frame.unwrap().identity(), held.0);
        let item = dropped.item;
        assert_eq!((item.id, item.ammo_loaded, item.ammo_spare), (6, 2, 5));
        assert!(!s.damage_host_player(100).unwrap());
        assert_eq!(only_drop(s), id);
        assert!(probe(s).is_none());
    });
}

#[test]
fn death_handler_sees_an_empty_hand_and_the_same_weapon_in_a_pocket_survives() {
    encounter(|s, player, target, root| {
        s.arena.set_frame_name(root, Some(b"subject")).unwrap();
        let script = b"commandblock 1\ndim_act 1\ndim_flt 2\nfindactor 0,\"subject\"\n\
            human_getiteminrhand 0,0\nlet flt[1] = 0\ncommandblock 0\nwait 10000\nend\n\
            event death\ncommandblock 1\nhuman_getiteminrhand 0,0\n\
            let flt[1] = flt[1] + 1\ncommandblock 0\nreturn";
        let (actors, factory) = s.loader.as_mut().unwrap().content.script_actor_owners();
        actors
            .with_program_dispatch_lease(target, ActorProgramKind::Entity, |_, program| {
                program.set_owner(Some(target)).unwrap();
                program
                    .set_source_code(Some(script), factory.unwrap())
                    .unwrap();
            })
            .unwrap();
        let observed = |s: &mut MissionLoadSession| {
            let fields = &world(s)
                .entity(target)
                .unwrap()
                .program()
                .unwrap()
                .runtime()
                .unwrap()
                .fields;
            [fields.get_float_reg(0), fields.get_float_reg(1)]
        };
        *slots(s, target).right_hand_mut() = Item::new(6, 2, 3);
        *slots(s, target).pocket_mut(0).unwrap() = Item::new(6, 5, 7);
        tick(s, false, false);
        assert_eq!(observed(s), [6.0, 0.0]);
        kill(s, player, target);
        assert_eq!(observed(s), [0.0, 1.0]);
        let id = only_drop(s);
        let drop = s.world_item(id).unwrap();
        assert_eq!((drop.item.ammo_loaded, drop.item.ammo_spare), (2, 3));
        assert_eq!(slots(s, target).pockets()[0], Item::new(6, 5, 7));
        assert_eq!(
            s.damage_mission_human(player, target, MissionHumanHit::Explosion { power: 150.0 })
                .unwrap(),
            MissionHumanDamage::Ignored
        );
        assert_eq!(observed(s), [0.0, 1.0]);
        assert_eq!(only_drop(s), id);
    });
}

#[test]
fn the_nearest_of_the_pocket_and_gun_wins_and_the_resting_frame_is_taken_once() {
    encounter(|s, player, target, _| {
        let hand = human(s, target).runtime.right_hand.unwrap();
        s.arena.set_frame_position(hand, [0.5, 0.5, 0.0]).unwrap();
        s.arena.update_frame(hand).unwrap();
        let mut pistol = Item::new(9, 100, -1);
        pistol.clip_out = 1;
        *slots(s, target).right_hand_mut() = pistol;
        *slots(s, target).pocket_mut(0).unwrap() = Item::new(6, 1, 3);
        kill(s, player, target);
        let airborne = only_drop(s);
        let drop = *s.world_item(airborne).unwrap();
        assert_eq!(drop.pos, [0.5, 0.9, 0.8]);
        assert_eq!(
            (
                drop.item.id,
                drop.item.ammo_loaded,
                drop.item.ammo_spare,
                drop.item.clip_out
            ),
            (9, 7, 48, 1)
        );
        assert!(matches!(probe(s), Some(RegisteredUse::Body(_))));
        let frame = s.resolve_live_actor_frame(player).unwrap();
        for (x, y, expected) in [(0.5, 0.0, true), (0.5, 2.0, false), (0.0, 0.0, false)] {
            s.arena.set_frame_position(frame, [x, y, 0.0]).unwrap();
            s.arena.update_frame(frame).unwrap();
            assert_eq!(
                matches!(probe(s), Some(RegisteredUse::Item(_, id)) if id == airborne),
                expected
            );
        }
        let actor = drop.actor.unwrap();
        world(s)
            .set_actor_act_state(actor, ACTSTATE_INACTIVE, Some(&mut false))
            .unwrap();
        tick(s, false, false);
        assert_eq!(
            s.gameplay_tick.interaction_prompt(),
            Some("[E] Sebrat Revolver (1 + 3)")
        );
        let resting = only_drop(s);
        assert_eq!(resting, UsingObjectId::ItemFrame(drop.frame.unwrap()));
        assert!(s.world_item(airborne).is_none());
        assert!(world(s).state(actor).is_err());
        tick(s, true, false);
        assert_eq!(*slots(s, player).right_hand(), Item::new(6, 1, 3));
        assert_eq!(slots(s, target).pockets()[0].id, 0);
        assert_eq!(
            s.gameplay_tick.interaction_prompt(),
            Some("[E] Sebrat Pistol (7 + 48)")
        );
        tick(s, true, false);
        assert!(s.world_item(resting).is_none());
        assert_eq!(slots(s, player).pockets()[0].id, 9);
        assert_eq!(slots(s, player).pockets()[0].ammo_loaded, 7);
        assert_eq!(slots(s, player).pockets()[0].ammo_spare, 48);
        tick(s, true, false);
        assert_eq!(slots(s, player).pockets()[1].id, 0);
        assert!(probe(s).is_none());
    });
}

#[test]
fn an_equally_close_dropped_gun_keeps_priority_over_the_replaced_script_button() {
    encounter(|s, player, target, root| {
        let frame = s.arena.lookup_reference(root);
        let actors = &mut s.loader.as_mut().unwrap().content.actors.world;
        register_entity_action_button(
            actors.entity_mut(target).unwrap(),
            &mut s.using_object,
            target,
            Some(frame),
            777,
        );
        *slots(s, target).right_hand_mut() = Item::new(9, 2, 1);
        *slots(s, target).pocket_mut(0).unwrap() = Item::new(6, 3, 5);
        kill(s, player, target);
        let gun = only_drop(s);
        assert!(matches!(probe(s), Some(RegisteredUse::Item(_, id)) if id == gun));
        tick(s, true, false);
        assert_eq!(*slots(s, player).right_hand(), Item::new(9, 2, 1));
        assert!(matches!(probe(s), Some(RegisteredUse::Body(_))));
        tick(s, true, false);
        assert_eq!(slots(s, player).pockets()[0], Item::new(6, 3, 5));
        assert!(probe(s).is_none());
    });
}

#[test]
fn taking_rounds_from_a_death_drop_rethrows_only_the_excess_even_on_repeated_e() {
    encounter(|s, player, target, _| {
        init_player_rig(s, player);
        let hand = human(s, player).runtime.right_hand.unwrap();
        s.arena.set_frame_position(hand, [0.0, 0.5, 0.8]).unwrap();
        s.arena.update_frame(hand).unwrap();
        *slots(s, player).right_hand_mut() = Item::new(6, 1, 46);
        *slots(s, target).right_hand_mut() = Item::new(6, 3, 5);
        kill(s, player, target);
        let mut old = only_drop(s);
        tick(s, false, false);
        assert_eq!(
            s.gameplay_tick.interaction_prompt(),
            Some("[E] Náboje pro Revolver (+2)")
        );
        for _ in 0..2 {
            tick(s, true, false);
            assert_eq!(*slots(s, player).right_hand(), Item::new(6, 1, 48));
            assert!(s.world_item(old).is_none());
            old = only_drop(s);
            let remainder = s.world_item(old).unwrap().item;
            assert_eq!(
                (remainder.id, remainder.ammo_loaded, remainder.ammo_spare),
                (6, 0, 6)
            );
            assert_eq!(
                s.gameplay_tick.interaction_prompt(),
                Some("[E] Odhodit Revolver (plno)")
            );
        }
        assert_eq!(slots(s, target).right_hand().id, 0);
    });
}

#[test]
fn each_lethal_on_foot_hit_drops_only_the_new_tail_and_preserves_a_wound() {
    for hit in [
        MissionHumanHit::Stroke { power: 120.0 },
        MissionHumanHit::Explosion { power: 120.0 },
        MissionHumanHit::Fire { power: 120.0 },
        MissionHumanHit::Landing { power: 120.0 },
    ] {
        encounter(|s, player, target, _| {
            let earlier = Item::new(10, 4, 7);
            human(s, target)
                .inventory_mut()
                .script_slots_and_drops()
                .1
                .push(earlier);
            *slots(s, target).right_hand_mut() = Item::new(6, 1, 5);
            assert_eq!(
                s.damage_mission_human(player, target, MissionHumanHit::Stroke { power: 1.0 })
                    .unwrap(),
                MissionHumanDamage::Wounded
            );
            assert!(!s.has_world_items());
            assert_eq!(*slots(s, target).right_hand(), Item::new(6, 1, 5));
            assert_eq!(
                s.damage_mission_human(player, target, hit).unwrap(),
                MissionHumanDamage::Killed
            );
            assert_eq!(slots(s, target).right_hand().id, 0);
            let drop = s.world_item(only_drop(s)).unwrap();
            assert_eq!(
                (drop.item.id, drop.item.ammo_loaded, drop.item.ammo_spare),
                (6, 1, 5)
            );
            assert_eq!(
                human(s, target).inventory().pending_script_drops(),
                &[earlier]
            );
        });
    }
}

#[test]
fn free_hand_detaches_only_independent_models_and_never_grants_a_second_gun() {
    encounter(|s, player, target, _| {
        let scene = s.scene().unwrap().unwrap();
        let rig = &human(s, target).runtime;
        let hands = [rig.left_hand.unwrap(), rig.right_hand.unwrap()];
        let props = hands.map(|hand| {
            let root = s
                .driver
                .create_model_frame(&mut s.arena, &s.resources, scene)
                .unwrap()
                .root();
            s.arena.link_frame(root, Some(hand), 0).unwrap();
            s.arena.scene_add_frame(scene, root).unwrap();
            s.arena.update_frame(root).unwrap();
            s.arena.release(root).unwrap();
            s.arena.set_hr_bounds_for_test(root, [[-0.1; 3], [0.1; 3]]);
            s.arena.lookup_reference(root)
        });
        *slots(s, target).right_hand_mut() = Item::new(6, 1, 2);
        Pc24PrecisionState::run_owner(
            s,
            |s| &mut s.precision,
            |s| s.refresh_human_weapon_model(target, false),
        )
        .unwrap();
        let held = human(s, target).runtime.weapon_model.unwrap().root();
        assert_eq!(s.arena.links(held).unwrap().parent, Some(hands[1]));
        assert!(human(s, target).runtime.shot_frame.is_some());
        kill(s, player, target);
        assert_eq!(s.arena.links(held).unwrap().parent, None);
        assert!(human(s, target).runtime.shot_frame.is_none());
        let physical = world(s).public_physics_actors();
        assert_eq!(physical.len(), 2);
        for (actor, prop) in physical.into_iter().zip(props) {
            assert_eq!(world(s).state(actor).unwrap().frame, Some(prop));
            let body = world(s).public_physics(actor).unwrap();
            assert_eq!(
                (body.weight, body.velocity, body.friction),
                (5.0, [0.0, -0.1, 0.0], 0.45)
            );
            assert_eq!(body.coll.flags, DYNCOLLF_DROPPED);
            let parent = s
                .arena
                .links(FrameKey(prop.identity()))
                .unwrap()
                .parent
                .unwrap();
            assert!(!hands.contains(&parent));
            assert!(s
                .game_lists
                .frame_placements
                .iter()
                .any(|entry| entry.frame() == prop));
        }
        let weapon = only_drop(s);
        assert_ne!(
            s.world_item(weapon).unwrap().frame.unwrap().identity(),
            held.0
        );
        assert_eq!(s.world_item(weapon).unwrap().item.id, 6);
        assert_eq!(slots(s, target).right_hand().id, 0);
    });
}
