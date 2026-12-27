use super::*;
use crate::game_definition_tables::GameDefinitionTables;
use crate::human_actor::ACTOR_PLAYER;
use crate::inventory_system::GameItem;
use crate::mission_load_session::game_tick::tests::spawn_dummy_actor;
use crate::mission_load_session::gun_shop::{GunShopAction, GunShopFeedback};

fn with_scripts<T>(
    mission: &str,
    global: &[u8],
    live: &[u8],
    test: impl FnOnce(&mut MissionLoadSession, ActorReferenceId) -> T,
) -> T {
    let fixture = ScriptTestFixture::new("player-inventory");
    fixture.write("Models/test.4ds", &four_ds(&[dummy_frame(b"muzzle")]));
    let mut body = chunk(0xae50, &program_record(b"GameInitStart", global));
    if !live.is_empty() {
        body.extend(detector_actor_chunk(b"observer", b"observer_script", live));
    }
    fixture.write_mission(
        mission,
        &four_ds(&[dummy_frame(b"observer")]),
        &scene2(&body),
    );
    let (mut session, scene) = open_test_mission(&fixture, mission);
    session.definition_tables = GameDefinitionTables::for_player_inventory_test();
    let (player, _) =
        spawn_dummy_actor(&mut session, scene, ACTOR_PLAYER, [0.0; 3], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    world.human_mut(player).unwrap().set_alive(true);
    world.state_mut_inner(player).unwrap().set_alive(true);
    let result = test(&mut session, player);
    session.release_gameplay_tick_host().unwrap();
    session.definition_tables.unload().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
    result
}

fn step(session: &mut MissionLoadSession, input: GameplayInputState) {
    session.tick_gameplay(16, &input).unwrap();
    let scripts = &session.gameplay_tick.mission_scripts;
    assert_eq!(scripts.global_init_frontier, None);
    assert!(scripts.frontiers.is_empty(), "{:?}", scripts.frontiers);
}

fn hand(session: &MissionLoadSession, player: ActorReferenceId) -> &GameItem {
    session
        .loader()
        .unwrap()
        .content
        .actors
        .world
        .human(player)
        .unwrap()
        .inventory()
        .right_hand()
}

#[test]
fn game_init_give_key_one_shot_live_switch_delete_clear_and_pop_share_one_hand() {
    with_scripts(
        "mise01",
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\nhuman_addweapon 0,6,6,0\nhuman_holster 0\ncommandblock 0",
        b"commandblock 1\ndim_act 1\ndim_flt 1\ngetactiveplayer 0\nhuman_anyweaponininventory 0,0\ncommandblock 0\n\
          commandblock 1\ninventory_push 0\nhuman_addweapon 0,9,7,14\nhuman_activateweapon 0,9\n\
          human_addweapon 0,16,0,0\nhuman_addweapon 0,22,0,0\ncommandblock 0\n\
          commandblock 1\nhuman_delweapon 0,9\nhuman_activateweapon 0,6\ncommandblock 0\n\
          commandblock 1\ninventory_clear 0\ncommandblock 0\n\
          commandblock 1\ninventory_pop 0\ncommandblock 0",
        |s, player| {
            step(s, Default::default());
            assert_eq!(s.gameplay_tick.weapon_visual.inventory_owner, Some(player));
            assert!(s.gameplay_tick.weapons.holstered);
            assert_eq!(s.player_quick_weapon().unwrap().item_id, 6);
            step(s, GameplayInputState { select_weapon_slot: Some(1), fire_weapon: true, ..Default::default() });
            assert_eq!(s.gameplay_tick.combat.shots_fired, 1);
            assert_eq!(hand(s, player), &GameItem::new(9, 7, 14));
            assert_eq!(s.indicators().unwrap().ammo(), (7, 14));
            assert_eq!(s.gameplay_tick.weapon_visual.attached_item, Some(9));
            let inv = s.loader().unwrap().content.actors.world.human(player).unwrap().inventory();
            assert_eq!(inv.items().iter().map(|item| item.id).collect::<Vec<_>>(), [16, 22]);
            assert_eq!(s.gameplay_tick.weapons.inventory_items, [Some(9), None, None, None, None, None]);
            step(s, Default::default());
            assert_eq!(hand(s, player), &GameItem::new(6, 5, 0));
            assert_eq!(s.gameplay_tick.weapon_visual.attached_item, Some(6));
            step(s, Default::default());
            assert!(s.player_quick_weapon().is_none());
            assert_eq!(s.gameplay_tick.weapon_visual.attached_item, None);
            assert_eq!(s.indicators().unwrap().ammo(), (0, 0));
            step(s, Default::default());
            assert_eq!(hand(s, player), &GameItem::new(6, 5, 0));
            assert_eq!(s.gameplay_tick.weapon_visual.attached_item, Some(6));
            assert_eq!(s.indicators().unwrap().ammo(), (5, 0));
        },
    );
}

#[test]
fn queries_and_capacity_cannot_grant_host_weapons_before_the_first_script_give() {
    for (mission, host) in [("mise01", false), ("free_day", true)] {
        with_scripts(
            mission,
            b"commandblock 1\ndim_act 1\ndim_flt 1\ngetactiveplayer 0\nhuman_set8slot 0,1\nhuman_anyweaponinhand 0,0\ncommandblock 0",
            b"commandblock 1\ndim_act 1\ngetactiveplayer 0\ncommandblock 0\n\
              commandblock 1\nhuman_addweapon 0,4,0,0\ncommandblock 0",
            |s, player| {
                step(s, GameplayInputState { select_weapon_slot: Some(1), fire_weapon: true, ..Default::default() });
                assert_eq!(s.gameplay_tick.weapon_visual.inventory_owner, (!host).then_some(player));
                assert_eq!(s.gameplay_tick.combat.shots_fired, u32::from(host));
                assert_eq!(s.gameplay_tick.weapons.active().loaded, if host { 6 } else { 0 });
                assert_eq!(hand(s, player).id, 0);
                step(s, Default::default());
                assert_eq!(s.gameplay_tick.weapon_visual.inventory_owner, Some(player));
                assert_eq!(hand(s, player).id, 4);
                assert_eq!(s.gameplay_tick.weapons.active_slot, 3);
                assert_eq!(s.gameplay_tick.weapons.slots[0].loaded, 0);
                assert_eq!(s.gameplay_tick.weapon_visual.attached_item, Some(4));
            },
        );
    }
}

#[test]
fn no_entry_transition_starts_empty_until_the_new_script_gives_a_throwable() {
    let transfer = with_scripts(
        "mise01",
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\nhuman_addweapon 0,6,6,0\ncommandblock 0",
        b"commandblock 1\nchange_mission \"mise03-morello\",\"\",0\ncommandblock 0",
        |s, player| {
            // Open alone leaves the caught countdown at zero, which holds CHANGE_MISSION.
            s.police_begin_shift_for_init().unwrap();
            step(s, Default::default());
            assert_eq!(hand(s, player), &GameItem::new(6, 6, 0));
            s.capture_mission_change().unwrap().unwrap()
        },
    );
    assert!(transfer.entry().is_none());
    with_scripts(
        "mise03-morello",
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\nhuman_set8slot 0,1\ncommandblock 0",
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\nhuman_addweapon 0,5,0,0\ncommandblock 0\nwait 2000",
        |s, player| {
            s.stage_mission_change("mise03-morello", transfer).unwrap();
            s.reset_mission_numbers_for_new_mission().unwrap();
            s.global_program_start_for_init().unwrap();
            s.mark_game_initialized_for_init().unwrap();
            s.enable_mise01_mission("mise03-morello", [0.0; 3], 0.0);
            s.finish_incoming_transition().unwrap();
            assert_eq!(s.gameplay_tick.weapon_visual.inventory_owner, Some(player));
            assert!(s.player_quick_weapon().is_none());
            assert_eq!(hand(s, player).id, 0);
            let throw = GameplayInputState {
                select_weapon_slot: Some(5),
                fire_weapon: true,
                ..Default::default()
            };
            step(s, throw.clone());
            assert!(s.gameplay_tick.grenade_explosions.projectiles.is_empty());
            assert_eq!(hand(s, player).id, 5);
            assert_eq!(s.gameplay_tick.weapons.active().loaded, 1);
            step(s, throw);
            assert_eq!(s.gameplay_tick.grenade_explosions.projectiles.len(), 1);
            assert_eq!(hand(s, player).id, 0);
            assert!(s.player_quick_weapon().is_none());
            assert_eq!(s.gameplay_tick.combat.shots_fired, 0);
        },
    );
}

#[test]
fn replacement_by_the_same_id_does_not_inherit_the_reloading_magazine() {
    with_scripts(
        "mise01",
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\nhuman_addweapon 0,9,2,12\ncommandblock 0",
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\ncommandblock 0\n\
          commandblock 1\nhuman_delweapon 0,9\nhuman_addweapon 0,9,1,8\ncommandblock 0",
        |s, player| {
            step(s, Default::default());
            assert_eq!(hand(s, player), &GameItem::new(9, 2, 12));
            step(
                s,
                GameplayInputState {
                    reload_weapon: true,
                    ..Default::default()
                },
            );
            assert_eq!(hand(s, player), &GameItem::new(9, 1, 8));
            assert!(!s.gameplay_tick.combat.is_reloading());
            for _ in 0..8 {
                step(s, Default::default());
            }
            assert_eq!(hand(s, player), &GameItem::new(9, 1, 8));
            assert_eq!(s.indicators().unwrap().ammo(), (1, 8));
        },
    );
}

#[test]
fn gun_shop_actor_consumes_the_reply_before_fire_can_redirect_its_program() {
    with_scripts(
        "mise01",
        b"commandblock 0",
        b"commandblock 1\ndim_act 1\nfindactor 0,\"observer\"\nsetplayerfireevent 0,60001\n\
          gunshop_menu\ndetector_setsignal -1,1\ncommandblock 0\nwait 30000\n\
          event 60001\nmission_objectives 1960001\nreturn",
        |s, player| {
            step(s, Default::default());
            let owner = s.gun_shop_request().unwrap().owner.unwrap();
            assert_eq!(
                s.gun_shop_action(GunShopAction::Take(6)),
                Ok(GunShopFeedback::Updated)
            );
            s.close_gun_shop().unwrap();
            let fire = GameplayInputState {
                fire_weapon: true,
                ..Default::default()
            };
            step(s, fire.clone());
            assert_eq!(s.gameplay_tick.combat.shots_fired, 0);
            assert_eq!(hand(s, player), &GameItem::new(6, 6, 48));
            let world = &s.loader().unwrap().content.actors.world;
            assert!(world.detector_signal(owner).unwrap());
            assert!(s.game_state().objectives().is_empty());

            step(s, fire);
            assert_eq!(s.gameplay_tick.combat.shots_fired, 1);
            assert_eq!(hand(s, player), &GameItem::new(6, 5, 48));
            step(s, Default::default());
            assert_eq!(s.game_state().objectives().len(), 1);
        },
    );
}

#[test]
fn shop_return_publishes_the_purchased_item_before_the_next_gameplay_tick() {
    with_scripts("mise01", b"gunshop_menu", b"", |s, player| {
        step(s, Default::default());
        for id in [6, 9] {
            assert_eq!(
                s.gun_shop_action(GunShopAction::Take(id)),
                Ok(GunShopFeedback::Updated)
            );
        }
        s.close_gun_shop().unwrap();
        assert_eq!(s.gameplay_tick.weapon_visual.inventory_owner, Some(player));
        assert_eq!(s.gameplay_tick.weapon_visual.attached_item, Some(6));
        assert_eq!(s.gameplay_tick.weapons.active().loaded, 6);
        assert_eq!(s.indicators().unwrap().ammo(), (6, 48));
        step(
            s,
            GameplayInputState {
                fire_weapon: true,
                ..Default::default()
            },
        );
        assert_eq!(hand(s, player), &GameItem::new(6, 5, 48));
        assert_eq!(s.indicators().unwrap().ammo(), (5, 48));
        let cycle = GameplayInputState {
            select_weapon_slot: Some(1),
            ..Default::default()
        };
        step(s, cycle.clone());
        assert_eq!(hand(s, player), &GameItem::new(9, 7, 48));
        assert_eq!(s.gameplay_tick.weapon_visual.attached_item, Some(9));
        assert_eq!(s.indicators().unwrap().ammo(), (7, 48));
        step(s, cycle);
        assert_eq!(hand(s, player), &GameItem::new(6, 5, 48));
        assert_eq!(s.gameplay_tick.weapon_visual.attached_item, Some(6));
        assert_eq!(s.indicators().unwrap().ammo(), (5, 48));
    });
}
