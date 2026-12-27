use super::*;
use crate::game_definition_tables::{GameDefinitionTables, ITEM_DEFINITION_STRIDE};
use crate::inventory_system::{GameItem, ITEMF_BIG, ITEMF_WEAPON};

pub(super) fn item_table() -> GameDefinitionTables {
    let count = 13;
    let mut bytes = vec![0; ITEM_DEFINITION_STRIDE * count];
    for id in [7, 8, 11, 12] {
        let start = id * ITEM_DEFINITION_STRIDE;
        let flags = ITEMF_WEAPON | if id >= 11 { ITEMF_BIG } else { 0 };
        bytes[start + 0x20..start + 0x24].copy_from_slice(&flags.to_le_bytes());
        bytes[start + 0x64..start + 0x68].copy_from_slice(&18_u32.to_le_bytes());
    }
    GameDefinitionTables::with_item_table_for_test(bytes, count)
}

fn finish(mut session: MissionLoadSession, mut state: MissionScriptTickState) {
    release_mission_script_tick_state(&mut session, &mut state);
    session.definition_tables.unload().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn game_init_and_live_scripts_share_one_inventory_with_immediate_readback() {
    let fixture = ScriptTestFixture::new("inventory-game-init-live");
    let mut body = chunk(
        0xae50,
        &program_record(
            b"GameInitStart",
            b"commandblock 1\ndim_act 1\nfindactor 0,\"guard\"\n\
              human_addweapon 0,7,4,10\nhuman_addweapon 0,7,2,7\n\
              human_addweapon 0,8,2,8\nhuman_activateweapon 0,8\n\
              human_holster 0\ncommandblock 0",
        ),
    );
    // The guard must run before the observer on the reversed active list.
    let guard = entity_actor_chunks(
        b"guard",
        b"guard_script",
        b"commandblock 1\ndim_act 1\ndim_flt 5\nfindactor 0,\"guard\"\n\
          human_getiteminrhand 0,0\nhuman_anyweaponinhand 0,1\n\
          human_anyweaponininventory 0,2\nhuman_isweapon 0,3,7\n\
          human_activateweapon 0,7\nhuman_addweapon 0,11,5,12\n\
          human_getiteminrhand 0,4\ncommandblock 0",
    );
    body.extend(detector_actor_chunk(
        b"observer",
        b"observer_script",
        b"commandblock 1\ndim_act 1\ndim_flt 7\nfindactor 0,\"guard\"\n\
          human_getiteminrhand 0,0\nhuman_activateweapon 0,11\n\
          human_getiteminrhand 0,1\nhuman_anyweaponinhand 0,2\n\
          human_set8slot 0,0\nhuman_canaddweapon 0,12,3\n\
          human_delweapon 0,11\nhuman_isweapon 0,4,11\n\
          human_activateweapon 0,7\nhuman_delweapon 0,8\n\
          human_getiteminrhand 0,5\nhuman_isweapon 0,6,8\ncommandblock 0\n\
          commandblock 1\nhuman_set8slot 0,0\ninventory_clear 0\n\
          human_getiteminrhand 0,5\nhuman_anyweaponininventory 0,2\ncommandblock 0",
    ));
    body.extend(guard);
    fixture.write_mission(
        "mise01",
        &four_ds(&[dummy_frame(b"observer")]),
        &scene2(&body),
    );
    let (mut session, _) = open_test_mission(&fixture, "mise01");
    session.definition_tables = item_table();
    let mut state = MissionScriptTickState::new();
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut state, 16).unwrap();
    assert_eq!(state.global_init_frontier, None);
    assert!(report.global_init_ran);
    assert!(state.frontiers.is_empty(), "{:?}", state.frontiers);
    assert_eq!(
        (
            report.entity_programs_ticked,
            report.detector_programs_ticked
        ),
        (1, 1)
    );
    let world = &session.loader().unwrap().content.actors.world;
    let guard = world
        .owned_actor_references()
        .find(|&id| world.entity(id).is_ok())
        .unwrap();
    let observer = world
        .owned_actor_references()
        .find(|&id| world.detector(id).is_ok())
        .unwrap();
    let entity = world
        .entity(guard)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap();
    assert_eq!(
        entity.fields.floats.as_deref().unwrap(),
        &[0.0, 0.0, 1.0, 1.0, 7.0]
    );
    let detector = world
        .detector(observer)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap();
    assert_eq!(
        detector.fields.floats.as_deref().unwrap(),
        &[7.0, 11.0, 1.0, 0.0, 0.0, 7.0, 0.0]
    );
    let inventory = world.human(guard).unwrap().inventory();
    assert_eq!(inventory.right_hand(), &GameItem::new(7, 4, 18));
    assert!(inventory.pockets().iter().all(|slot| slot.id == 0));
    assert_eq!(inventory.big_weapon().id, 0);
    assert!(inventory.items().is_empty());
    assert!(!inventory.can_have_big_weapon());
    assert!(inventory.pending_script_drops().is_empty());

    let report = tick_mission_scripts_in_gameplay(&mut session, &mut state, 16).unwrap();
    assert!(!report.global_init_ran);
    assert!(state.frontiers.is_empty(), "{:?}", state.frontiers);
    let world = &session.loader().unwrap().content.actors.world;
    let inventory = world.human(guard).unwrap().inventory();
    assert_eq!(inventory.right_hand(), &GameItem::default());
    // INVENTORY_CLEAR must win over the preceding SET8SLOT, even at tick end.
    assert!(inventory.can_have_big_weapon());
    let detector = world
        .detector(observer)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap();
    let floats = detector.fields.floats.as_deref().unwrap();
    assert_eq!((floats[2], floats[5]), (0.0, 0.0));
    finish(session, state);
}

#[test]
fn missing_item_table_interrupts_only_the_reached_inventory_writer() {
    let fixture = ScriptTestFixture::new("inventory-missing-table");
    let mut body = entity_actor_chunks(
        b"guard",
        b"guard_script",
        b"commandblock 1\ndim_act 1\nfindactor 0,\"guard\"\n\
          human_set8slot 0,0\nhuman_addweapon 0,7,4,10\ninventory_clear 0\ncommandblock 0",
    );
    body.extend(detector_actor_chunk(
        b"observer",
        b"observer_script",
        b"commandblock 1\ndim_act 1\ndim_flt 1\nfindactor 0,\"guard\"\n\
          let flt[0] = 123\nhuman_getiteminrhand 0,0\ncommandblock 0",
    ));
    fixture.write_mission(
        "mise01",
        &four_ds(&[dummy_frame(b"observer")]),
        &scene2(&body),
    );
    let (mut session, _) = open_test_mission(&fixture, "mise01");
    let mut state = MissionScriptTickState::new();
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut state, 16).unwrap();
    assert_eq!(report.newly_isolated_actors, 1);
    assert_eq!(report.detector_programs_ticked, 1);
    let frontier = &state.frontiers[0];
    assert_eq!(frontier.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(frontier.opcode, Some(59));
    assert!(
        frontier
            .reason
            .contains("inventory item definitions unavailable"),
        "{frontier:?}"
    );
    let world = &session.loader().unwrap().content.actors.world;
    let inventory = world.human(frontier.actor).unwrap().inventory();
    assert_eq!(inventory.right_hand().id, 0);
    assert!(!inventory.can_have_big_weapon());
    let observer = world
        .owned_actor_references()
        .find(|&id| world.detector(id).is_ok())
        .unwrap();
    let detector = world
        .detector(observer)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap();
    assert_eq!(detector.fields.floats.as_deref().unwrap(), &[0.0]);
    finish(session, state);
}
