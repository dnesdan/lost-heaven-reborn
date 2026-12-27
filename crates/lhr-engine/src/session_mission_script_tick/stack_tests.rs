use super::*;
use crate::game_housekeeping::{HUMAN_PROPERTY_ENERGY, HUMAN_PROPERTY_SPEED};
use crate::inventory_system::GameItem;

fn scene(fixture: &ScriptTestFixture, mission: &str, global: &[u8], script: &[u8]) -> (MissionLoadSession, ActorReferenceId) {
    let mut body = chunk(0xae50, &program_record(b"GameInitStart", global));
    body.extend(entity_actor_chunks(b"guard", b"reader", script));
    fixture.write_mission(mission, &four_ds(&[]), &scene2(&body));
    let (mut session, _) = open_test_mission(fixture, mission);
    session.definition_tables = super::inventory_tests::item_table();
    session.game_inline.game_init_flag_resets();
    let world = &session.loader().unwrap().content.actors.world;
    let actor = world.owned_actor_references().find(|&id| world.entity(id).is_ok()).unwrap();
    (session, actor)
}

fn step(session: &mut MissionLoadSession, state: &mut MissionScriptTickState) {
    let report = tick_mission_scripts_in_gameplay(session, state, 16).unwrap();
    assert_eq!(state.global_init_frontier, None);
    assert!(report.global_init_ran, "{:?}", session.game_init_programs().game_init_start);
    assert!(state.frontiers.is_empty(), "{:?}", state.frontiers);
}

fn close(mut session: MissionLoadSession, mut state: MissionScriptTickState) {
    release_mission_script_tick_state(&mut session, &mut state);
    session.definition_tables.unload().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(session.owned_counts().unwrap(), MissionOwnedCounts::default());
}

#[test]
fn no_entry_scene_change_carries_only_values_and_first_new_push_clears_all_old_stacks() {
    let fixture = ScriptTestFixture::new("stack-scene");
    let (mut first, guard) = scene(&fixture, "first", concat!(
        "commandblock 1\ndim_act 1\nfindactor 0,\"guard\"\n",
        "inventory_push 0\ncharacter_push 0\n",
        "dim_flt 1\nlet flt[0] = 17.5\nfloatreg_push 0\n",
        "let flt[0] = 42\nfloatreg_push 0\ncommandblock 0",
    ).as_bytes(), b"commandblock 1\ndim_flt 1\nchange_mission \"second\", \"\", 0\nlet flt[0] = 63\nfloatreg_push 0\ncommandblock 0");
    let human = first.loader.as_mut().unwrap().content.actors.world.human_mut(guard).unwrap();
    let mut item = GameItem::new(8, 2, 11);
    item.using_object = 123;
    human.inventory_mut().set_right_hand(item);
    let inv = human.inventory_mut().system_mut();
    inv.set_in_car(true, None, &[]);
    *inv.car_item_mut() = GameItem { using_object: 321, ..GameItem::new(11, 5, 15) };
    *inv.pocket_mut(2).unwrap() = GameItem { using_object: 456, ..GameItem::new(7, 9, 0) };
    *inv.big_weapon_mut() = GameItem { using_object: 789, ..GameItem::new(12, 1, 0) };
    inv.replace_carried_items(&[GameItem::new(6, 3, 0)]);
    inv.item_mut(0).unwrap().using_object = 222;
    human.current_properties.set_component_bits(HUMAN_PROPERTY_ENERGY, 77.0_f32.to_bits());
    human.current_properties.set_component_bits(HUMAN_PROPERTY_SPEED, 5.0_f32.to_bits());

    let mut state = MissionScriptTickState::new();
    step(&mut first, &mut state);
    let change = first.capture_mission_change().unwrap().unwrap();
    assert!(change.entry().is_none());
    close(first, state);

    let (mut second, guard) = scene(&fixture, "second", concat!(
        "commandblock 1\ndim_act 1\nfindactor 0,\"guard\"\ninventory_pop 0\n",
        "character_pop 0\ncommandblock 0",
    ).as_bytes(), concat!(
        "commandblock 1\ndim_act 1\ndim_flt 4\nfindactor 0,\"guard\"\n",
        "human_getiteminrhand 0,0\nfloatreg_pop 1\nlet flt[2] = 88\n",
        "inventory_push 0\nfloatreg_pop 2\ninventory_clear 0\ninventory_pop 0\n",
        "human_getiteminrhand 0,3\ncommandblock 0",
    ).as_bytes());
    second.stage_mission_change("second", change).unwrap();
    second.reset_mission_numbers_for_new_mission().unwrap();
    let world = &mut second.loader.as_mut().unwrap().content.actors.world;
    world.set_human_property(guard, HUMAN_PROPERTY_SPEED, 17.).unwrap();
    let mut state = MissionScriptTickState::new();
    step(&mut second, &mut state);
    let world = &second.loader().unwrap().content.actors.world;
    let human = world.human(guard).unwrap();
    assert_eq!(*human.inventory().right_hand(), GameItem::new(8, 2, 11));
    let inv = human.inventory().system();
    assert!(inv.in_car());
    assert_eq!(*inv.car_item(), GameItem::new(11, 5, 15));
    assert_eq!(*inv.pocket(2).unwrap(), GameItem::new(7, 9, 0));
    assert_eq!(*inv.big_weapon(), GameItem::new(12, 1, 0));
    assert_eq!(*inv.item(0).unwrap(), GameItem::new(6, 3, 0));
    assert_eq!(human.current_properties.float_component(HUMAN_PROPERTY_ENERGY), 77.);
    assert_eq!(human.current_properties.float_component(HUMAN_PROPERTY_SPEED), 17.);
    let fields = &world.entity(guard).unwrap().program().unwrap().runtime().unwrap().fields;
    // The target may read the previous scene's stacks up to its first PUSH.
    // The last push (63) followed CHANGE_MISSION in the same command block.
    // A new push discards the older values, so flt[2] keeps its 88.
    assert_eq!(fields.floats.as_deref().unwrap(), &[8., 63., 88., 8.]);
    close(second, state);
}

#[test]
fn seated_inventory_is_consumed_before_reinserting_the_car_item() {
    for available in [true, false] {
        let fixture = ScriptTestFixture::new("stack-car-seat");
        let (mut session, guard) = scene(
            &fixture,
            "first",
            b"commandblock 1\ndim_act 1\nfindactor 0,\"guard\"\ninventory_push 0\ncommandblock 0",
            b"commandblock 1\ndim_act 1\nfindactor 0,\"guard\"\ninventory_clear 0\ninventory_pop 0\ncommandblock 0",
        );
        session.game_inline.set_player(Some(guard));
        let world = &mut session.loader.as_mut().unwrap().content.actors.world;
        let inv = world.human_mut(guard).unwrap().inventory_mut().system_mut();
        inv.set_in_car(true, None, &[]);
        let item = GameItem::new(8, 4, 15);
        *inv.car_item_mut() = item;
        if !available {
            session.definition_tables.unload().unwrap();
        }
        let mut state = MissionScriptTickState::new();
        tick_mission_scripts_in_gameplay(&mut session, &mut state, 16).unwrap();
        assert_eq!(state.global_init_frontier, None);
        let world = &session.loader().unwrap().content.actors.world;
        let inv = world.human(guard).unwrap().inventory().system();
        assert_eq!(session.gameplay_tick_state().inventory_stack_depth(), 0);
        if available {
            assert!(state.frontiers.is_empty(), "{:?}", state.frontiers);
            assert!(!inv.in_car());
            assert_eq!(*inv.right_hand(), item);
        } else {
            assert_eq!(state.frontiers.len(), 1);
            assert!(state.frontiers[0].reason.contains("stack item table unavailable"), "{:?}", state.frontiers);
            assert!(inv.in_car());
            assert_eq!(*inv.car_item(), item);
            assert_eq!(inv.right_hand().id, 0);
        }
        close(session, state);
    }
}

#[test]
fn inventory_pop_is_lifo_and_missing_register_does_not_consume_a_value() {
    let fixture = ScriptTestFixture::new("stack-lifo");
    let (mut session, actor) = scene(&fixture, "first", concat!(
        "commandblock 1\ndim_act 1\nfindactor 0,\"guard\"\n",
        "human_addweapon 0,7,3,5\nhuman_activateweapon 0,7\ninventory_push 0\n",
        "inventory_clear 0\ninventory_push 0\ncommandblock 0",
    ).as_bytes(), concat!(
        "commandblock 1\ndim_act 1\ndim_flt 3\nfindactor 0,\"guard\"\n",
        "inventory_pop 5\ninventory_pop 0\nhuman_getiteminrhand 0,0\n",
        "inventory_pop 0\nhuman_getiteminrhand 0,1\n",
        "inventory_pop 0\nhuman_getiteminrhand 0,2\ncommandblock 0",
    ).as_bytes());
    let mut state = MissionScriptTickState::new();
    step(&mut session, &mut state);
    let world = &session.loader().unwrap().content.actors.world;
    let fields = &world.entity(actor).unwrap().program().unwrap().runtime().unwrap().fields;
    assert_eq!(fields.floats.as_deref().unwrap(), &[0., 7., 7.]);
    assert_eq!(world.human(actor).unwrap().inventory().get_ammo(), (3, 5));
    close(session, state);
}
