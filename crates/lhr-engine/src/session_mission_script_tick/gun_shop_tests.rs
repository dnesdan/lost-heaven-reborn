use super::*;
use crate::game_definition_tables::{GameDefinitionTables, ITEM_DEFINITION_STRIDE};
use crate::human_actor::ACTOR_PLAYER;
use crate::inventory_system::{
    GameItem, ITEMF_BIG, ITEMF_NOT_IN_HAND, ITEMF_NOT_SOLD, ITEMF_NO_MERGE, ITEMF_WEAPON,
};
use crate::mission_load_session::gun_shop::{GunShopAction::*, GunShopFeedback::*};
use crate::mission_load_session::{GameInitProgramDiagnostic, GAME_INIT_DISPATCH_BUDGET};

fn shop_items() -> GameDefinitionTables {
    let rows = [
        0,
        0,
        ITEMF_WEAPON,
        ITEMF_NOT_SOLD,
        ITEMF_WEAPON | ITEMF_NO_MERGE,
        ITEMF_WEAPON | ITEMF_BIG,
        ITEMF_NOT_IN_HAND,
        ITEMF_WEAPON,
        ITEMF_NOT_IN_HAND,
    ];
    let mut bytes = vec![0; ITEM_DEFINITION_STRIDE * rows.len()];
    for (record, flags) in bytes.as_chunks_mut::<ITEM_DEFINITION_STRIDE>().0.iter_mut().zip(rows) {
        record[0x20..0x24].copy_from_slice(&flags.to_le_bytes());
        record[0x60..0x64].copy_from_slice(&6u32.to_le_bytes());
        record[0x64..0x68].copy_from_slice(&24u32.to_le_bytes());
    }
    GameDefinitionTables::with_item_table_for_test(bytes, rows.len())
}

fn shop_session(tag: &str, body: &[u8]) -> (ScriptTestFixture, MissionLoadSession) {
    let fixture = ScriptTestFixture::new(tag);
    fixture.write_mission("shop", &four_ds(&[dummy_frame(b"watcher")]), &scene2(body));
    let (mut session, _) = open_test_mission(&fixture, "shop");
    session
        .indicators
        .as_mut()
        .unwrap()
        .console_add_text(Some(b"before"), 1);
    (fixture, session)
}

fn add_player(session: &mut MissionLoadSession) -> ActorReferenceId {
    let player = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .create_mission_actor_for_test(ACTOR_PLAYER);
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .human_mut(player)
        .unwrap()
        .set_alive(true);
    session.game_inline.set_player(Some(player));
    player
}

fn start(session: &mut MissionLoadSession) {
    session
        .run_global_program_start(
            &mut DispatchBudget::new(GAME_INIT_DISPATCH_BUDGET).unwrap(),
            &mut GameInitProgramDiagnostic,
        )
        .unwrap();
}

fn finish(mut session: MissionLoadSession, mut scripts: MissionScriptTickState) {
    release_mission_script_tick_state(&mut session, &mut scripts);
    session.definition_tables.unload().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn gun_shop_missing_player_is_the_guarded_skip_even_without_definitions() {
    let global = program_record(
        b"GameInitStart",
        b"gunshop_menu 7,9\ndim_flt 1\nlet flt[0] = 4",
    );
    let (_fixture, mut session) = shop_session("shop-no-player", &chunk(0xae50, &global));
    start(&mut session);
    let runtime = session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap();
    assert_eq!(runtime.fields.program_counter(), 3);
    assert_eq!(runtime.fields.floats.as_deref().unwrap(), &[4.0]);
    assert_eq!(session.indicators().unwrap().console_count(), 1);
    assert!(session.gun_shop_request().is_none());
    assert!(session.close_gun_shop().is_err());
    assert!(session.gun_shop_inventory().is_err());
    assert!(session.gun_shop_action(Take(2)).is_err());
    finish(session, MissionScriptTickState::new());
}

#[test]
fn gun_shop_unavailable_table_stops_at_the_reached_instruction() {
    let global = program_record(
        b"GameInitStart",
        b"dim_flt 1\nlet flt[0] = 5\ngunshop_menu\nlet flt[0] = 0",
    );
    let (_fixture, mut session) = shop_session("shop-no-items", &chunk(0xae50, &global));
    add_player(&mut session);
    let error = session
        .run_global_program_start(
            &mut DispatchBudget::new(GAME_INIT_DISPATCH_BUDGET).unwrap(),
            &mut GameInitProgramDiagnostic,
        )
        .unwrap_err();
    assert!(
        error.contains("gun shop item definitions unavailable"),
        "{error}"
    );
    let runtime = session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap();
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.program_counter(), 2);
    assert_eq!(runtime.fields.floats.as_deref().unwrap(), &[5.0]);
    assert_eq!(session.indicators().unwrap().console_count(), 1);
    assert!(session.gun_shop_request().is_none());
    finish(session, MissionScriptTickState::new());
}

#[test]
fn gun_shop_clicks_use_live_slots_partial_merges_and_packed_removal() {
    let global = program_record(b"GameInitStart", b"gunshop_menu");
    let (_fixture, mut session) = shop_session("shop-actions", &chunk(0xae50, &global));
    session.definition_tables = shop_items();
    let player = add_player(&mut session);
    start(&mut session);
    let request = session.gun_shop_request().unwrap().clone();
    assert_eq!(
        (request.owner, request.pc, request.player),
        (None, 0, player)
    );
    assert_eq!(request.weapons, [2, 4, 5, 6, 7, 8]);
    assert!(session.gun_shop_action(Take(3)).is_err());
    assert!(session.gun_shop_action(Take(1)).is_err());
    assert!(session.gun_shop_action(DropPocket(usize::MAX)).is_err());
    assert!(session.gun_shop_action(DropHand).is_err());
    assert_eq!(session.gun_shop_action(Take(2)), Ok(Updated));
    assert_eq!(
        session.gun_shop_inventory().unwrap().right_hand(),
        &GameItem::new(2, 6, 24)
    );
    let human = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .human_mut(player)
        .unwrap();
    human
        .inventory_mut()
        .system_mut()
        .right_hand_mut()
        .set_ammo(1, 3);
    assert_eq!(session.gun_shop_action(Take(2)), Ok(AlreadyHaveWeapon));
    assert_eq!(
        session.gun_shop_inventory().unwrap().right_hand(),
        &GameItem::new(2, 1, 24)
    );
    for id in [5, 6, 8, 4, 4, 4, 4, 4] {
        assert_eq!(session.gun_shop_action(Take(id)), Ok(Updated), "{id}");
    }
    assert_eq!(session.gun_shop_action(Take(7)), Ok(NoRoom));
    assert_eq!(session.gun_shop_inventory().unwrap().big_weapon().id, 5);
    assert_eq!(session.gun_shop_action(DropPocket(1)), Ok(Updated));
    assert_eq!(session.gun_shop_action(Take(7)), Ok(Updated));
    assert_eq!(
        session
            .gun_shop_inventory()
            .unwrap()
            .pockets()
            .map(|item| item.id),
        [4, 4, 4, 4, 7]
    );
    assert_eq!(session.gun_shop_action(DropItem(0)), Ok(Updated));
    let inventory = session.gun_shop_inventory().unwrap();
    assert_eq!(inventory.num_items(), 1);
    assert_eq!(inventory.item(0).unwrap().id, 8);
    assert!(session.gun_shop_action(DropItem(1)).is_err());
    assert_eq!(session.gun_shop_action(DropHand), Ok(Updated));
    assert_eq!(session.gun_shop_action(DropCoat), Ok(Updated));
    let inventory = session.gun_shop_inventory().unwrap();
    assert_eq!(
        (inventory.right_hand().id, inventory.big_weapon().id),
        (0, 0)
    );
    assert_eq!(session.gun_shop_request(), Some(&request));
    assert_eq!(session.indicators().unwrap().console_count(), 1);
    let mut state = MissionScriptTickState::new();
    release_mission_script_tick_state(&mut session, &mut state);
    assert!(session.gun_shop_request().is_none());
    assert!(session.close_gun_shop().is_err());
    assert_eq!(session.indicators().unwrap().console_count(), 1);
    finish(session, state);
}

#[test]
fn gun_shop_global_resumes_leaf_then_garage_with_one_budget_and_live_readback() {
    let globals = [
        program_record(
            b"GameInitStart",
            b"dim_act 1\ndim_flt 2\ngetactiveplayer 0\ncallsubroutine \"supply\"\n\
              human_getiteminrhand 0,0\ngarage_carmanager\nhuman_isweapon 0,1,2",
        ),
        program_record(
            b"supply",
            b"dim_act 1\ndim_flt 1\ngetactiveplayer 0\ngunshop_menu\nhuman_getiteminrhand 0,0",
        ),
    ]
    .concat();
    let (_fixture, mut session) = shop_session("shop-nested", &chunk(0xae50, &globals));
    session.definition_tables = shop_items();
    let player = add_player(&mut session);
    start(&mut session);
    assert!(session.game_init_programs().game_init_start.is_none());
    assert_eq!(
        session.game_init_programs().budget_remaining,
        Some(GAME_INIT_DISPATCH_BUDGET - 8)
    );
    assert_eq!(session.gun_shop_request().unwrap().pc, 3);
    assert!(session.close_garage_manager().is_err());
    let mut scripts = MissionScriptTickState::new();
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 27).unwrap();
    assert_eq!(scripts.tick_count, 0);
    let replacement = add_player(&mut session);
    assert_eq!(session.gun_shop_action(Take(2)), Ok(Updated));
    let mut refreshed = None;
    session
        .close_gun_shop_with(|session, target| {
            refreshed = Some(target);
            assert_eq!(session.indicators().unwrap().console_count(), 0);
            assert!(session.gun_shop_request().is_none());
            let content = &session.loader().unwrap().content;
            let world = &content.actors.world;
            assert_eq!(world.human(player).unwrap().inventory().right_hand().id, 2);
            assert_eq!(world.human(target).unwrap().inventory().right_hand().id, 0);
            let leaf = content.programs()[1].runtime().unwrap();
            assert_eq!(leaf.fields.program_counter(), 3);
            assert_eq!(leaf.fields.floats.as_deref().unwrap(), &[0.0]);
            Ok(())
        })
        .unwrap();
    assert_eq!(refreshed, Some(replacement));
    assert!(session.close_gun_shop().is_err());
    assert_eq!(session.garage_manager_request().unwrap().pc, 5);
    assert!(session.game_init_programs().game_init_start.is_none());
    assert_eq!(
        session.game_init_programs().budget_remaining,
        Some(GAME_INIT_DISPATCH_BUDGET - 11)
    );
    let programs = session.loader().unwrap().content.programs();
    assert_eq!(
        programs[1]
            .runtime()
            .unwrap()
            .fields
            .floats
            .as_deref()
            .unwrap(),
        &[2.0]
    );
    assert_eq!(
        programs[0]
            .runtime()
            .unwrap()
            .fields
            .floats
            .as_deref()
            .unwrap(),
        &[2.0, 0.0]
    );
    session.close_garage_manager().unwrap();
    assert!(matches!(
        session.game_init_programs().game_init_start,
        Some(Ok(_))
    ));
    assert_eq!(
        session.game_init_programs().budget_remaining,
        Some(GAME_INIT_DISPATCH_BUDGET - 12)
    );
    let fields = &session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap()
        .fields;
    assert_eq!(fields.program_counter(), 7);
    assert_eq!(fields.floats.as_deref().unwrap(), &[2.0, 1.0]);
    finish(session, scripts);
}

#[test]
fn gun_shop_return_failure_preserves_cleared_console_and_never_replays_effects() {
    let global = program_record(b"GameInitStart", b"gunshop_menu\ngarage_enablesteal b");
    let (_fixture, mut session) = shop_session("shop-refresh-failure", &chunk(0xae50, &global));
    session.definition_tables = shop_items();
    add_player(&mut session);
    start(&mut session);
    let mut calls = 0;
    let error = session
        .close_gun_shop_with(|session, _| {
            calls += 1;
            assert_eq!(session.indicators().unwrap().console_count(), 0);
            Err("synthetic model failure".into())
        })
        .unwrap_err();
    assert!(error.contains("synthetic model failure"), "{error}");
    assert_eq!(calls, 1);
    assert!(session.gun_shop_request().is_none());
    assert!(session.close_gun_shop().is_err());
    assert_eq!(session.garage_roster().steal_cars, 0);
    assert!(matches!(
        session.game_init_programs().game_init_start,
        Some(Err(_))
    ));
    let runtime = session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap();
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.program_counter(), 0);
    finish(session, MissionScriptTickState::new());
}

#[test]
fn gun_shop_timeout_waits_for_the_clerk_to_consume_the_reply() {
    fn fields(
        session: &MissionLoadSession,
        clerk: ActorReferenceId,
    ) -> &crate::original_program::RuntimeFields {
        let world = &session.loader().unwrap().content.actors.world;
        &actor_embedded_program(world, clerk, ActorProgramKind::Entity)
            .unwrap()
            .runtime()
            .unwrap()
            .fields
    }

    let body = entity_actor_chunks(
        b"clerk",
        b"sales",
        b"commandblock 1\ndim_act 1\nfindactor 0,\"clerk\"\ndim_flt 2\ntimeron 9,59,59,1\n\
          settimeoutevent 0,60001\ncommandblock 0\nwait 913\ngunshop_menu\n\
          let flt[0] = 7\nwait 30000\nevent 60001\nlet flt[1] = flt[1] + 1\nreturn",
    );
    let (_fixture, mut session) = shop_session("shop-timeout", &body);
    session.definition_tables = shop_items();
    add_player(&mut session);
    let mut scripts = MissionScriptTickState::new();
    // The first pass arms the clock. Eleven more passes finish WAIT.
    for _ in 0..12 {
        tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 83).unwrap();
        assert!(session.gun_shop_request().is_none());
    }
    assert_eq!(session.indicators().unwrap().timer_interval_ms(), 4);
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 4).unwrap();
    let clerk = session.gun_shop_request().unwrap().owner.unwrap();
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 83).unwrap();
    assert_eq!(fields(&session, clerk).program_counter(), 8);
    assert!(fields(&session, clerk).gosub_stack.is_empty());
    assert_eq!(session.indicators().unwrap().timer_interval_ms(), 4);

    session.close_gun_shop().unwrap();
    assert_eq!(fields(&session, clerk).program_counter(), 8);
    // The opening frame's 4 ms are still due even on a shorter resume tick.
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 1).unwrap();
    assert_eq!(session.indicators().unwrap().timer_interval_ms(), 0);
    assert_eq!(fields(&session, clerk).program_counter(), 11);
    assert_eq!(fields(&session, clerk).gosub_stack, [0xc009]);
    for _ in 0..6 {
        tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    }
    assert!(scripts.frontiers.is_empty(), "{:?}", scripts.frontiers);
    assert!(session.gun_shop_request().is_none());
    assert_eq!(fields(&session, clerk).floats.as_deref().unwrap(), [7., 1.]);
    assert!(fields(&session, clerk).gosub_stack.is_empty());
    finish(session, scripts);
}

// The clerk opens the menu before the watcher gets its turn. Init appends
// the mission actors to the active list from the last slot to the first.
fn clerk_before_watcher(clerk: &[u8], watcher: &[u8]) -> Vec<u8> {
    let mut body = detector_actor_chunk(b"watcher", b"next", watcher);
    body.extend(entity_actor_chunks(b"clerk", b"sales", clerk));
    body
}

#[test]
fn gun_shop_actor_holds_controls_pc_clocks_and_detector_until_return() {
    let body = clerk_before_watcher(
        b"commandblock 1\ndim_act 2\ndim_flt 2\ngetactiveplayer 0\nfindactor 1,\"watcher\"\n\
          player_lockcontrols 1\ngunshop_menu\nhuman_getiteminrhand 0,0\nhuman_isweapon 0,1,7\n\
          player_lockcontrols 0\ndetector_setsignal 1,1\ncommandblock 0",
        b"commandblock 1\ndim_act 1\ngetactiveplayer 0\ndim_flt 1\ngunshop_menu\n\
          human_getiteminrhand 0,0\ncommandblock 0",
    );
    let (_fixture, mut session) = shop_session("shop-actors", &body);
    session.definition_tables = shop_items();
    let other = add_player(&mut session);
    let player = add_player(&mut session);
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    world.players[0] = Some(other);
    let clerk = world
        .owned_actor_references()
        .find(|&actor| world.entity(actor).is_ok())
        .unwrap();
    let detector = world
        .owned_actor_references()
        .find(|&actor| world.detector(actor).is_ok())
        .unwrap();
    let mut scripts = MissionScriptTickState::new();
    let first = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert!(scripts.frontiers.is_empty(), "{:?}", scripts.frontiers);
    assert_eq!(
        (first.entity_programs_ticked, first.detector_programs_ticked),
        (1, 0)
    );
    let request = session.gun_shop_request().unwrap().clone();
    assert_eq!(
        (request.owner, request.pc, request.player),
        (Some(clerk), 6, player)
    );
    assert!(session.player_controls_locked().unwrap());
    assert_eq!(session.gun_shop_action(Take(2)), Ok(Updated));
    assert_eq!(session.gun_shop_action(Take(7)), Ok(Updated));
    let held = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 37).unwrap();
    assert_eq!(held.game_time_ms, first.game_time_ms);
    assert_eq!(
        (held.entity_programs_ticked, held.detector_programs_ticked),
        (0, 0)
    );
    assert_eq!(session.gun_shop_request(), Some(&request));
    let world = &session.loader().unwrap().content.actors.world;
    assert!(!world.player(other).unwrap().controls_locked());
    assert!(!world.detector_signal(detector).unwrap());
    let fields = &world
        .entity(clerk)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap()
        .fields;
    assert_eq!((fields.last_pc, fields.program_counter()), (5, 6));
    assert_eq!((fields.elapsed, fields.command_time), (16, 16));
    assert!(fields.continuation());
    session
        .close_gun_shop_with(|session, target| {
            assert_eq!(target, player);
            assert!(session.player_controls_locked()?);
            assert_eq!(session.indicators().unwrap().console_count(), 0);
            Ok(())
        })
        .unwrap();
    assert!(session.close_gun_shop().is_err());
    let second = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 24).unwrap();
    assert!(scripts.frontiers.is_empty(), "{:?}", scripts.frontiers);
    assert_eq!(
        (
            second.entity_programs_ticked,
            second.detector_programs_ticked
        ),
        (1, 1)
    );
    assert!(!session.player_controls_locked().unwrap());
    let world = &session.loader().unwrap().content.actors.world;
    assert!(world.detector_signal(detector).unwrap());
    let fields = &world
        .entity(clerk)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap()
        .fields;
    assert_eq!(fields.floats.as_deref().unwrap(), &[2.0, 1.0]);
    let next = session.gun_shop_request().unwrap();
    assert_eq!((next.owner, next.pc), (Some(detector), 4));
    assert_eq!(session.gun_shop_action(DropHand), Ok(Updated));
    // The real model owner can release an empty hand without an asset fixture.
    session.close_gun_shop().unwrap();
    let last = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 11).unwrap();
    assert_eq!(
        (last.entity_programs_ticked, last.detector_programs_ticked),
        (0, 1)
    );
    assert!(session.gun_shop_request().is_none());
    let world = &session.loader().unwrap().content.actors.world;
    let fields = &world
        .detector(detector)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap()
        .fields;
    assert_eq!(fields.program_counter(), 7);
    assert_eq!(fields.floats.as_deref().unwrap(), &[0.0]);
    finish(session, scripts);
}

#[test]
fn gun_shop_actor_losing_player_on_return_is_isolated_once_before_siblings() {
    let body = clerk_before_watcher(
        b"commandblock 1\ngunshop_menu\ngarage_enablesteal b",
        b"dim_flt 1",
    );
    let (_fixture, mut session) = shop_session("shop-player-lost", &body);
    session.definition_tables = shop_items();
    add_player(&mut session);
    let mut scripts = MissionScriptTickState::new();
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    let owner = session.gun_shop_request().unwrap().owner.unwrap();
    session.game_inline.set_player(None);
    assert_eq!(session.gun_shop_action(Take(2)), Ok(Updated));
    let err = session.close_gun_shop().unwrap_err();
    assert!(err.contains("gun shop return player unavailable"), "{err}");
    assert_eq!(session.indicators().unwrap().console_count(), 0);
    assert!(session.close_gun_shop().is_err());
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 19).unwrap();
    assert_eq!(report.newly_isolated_actors, 1);
    assert_eq!(report.detector_programs_ticked, 1);
    let frontier = &scripts.frontiers[0];
    assert_eq!(frontier.actor, owner);
    assert_eq!(frontier.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!((frontier.program_counter, frontier.opcode), (1, Some(98)));
    assert!(frontier.reason.contains(&err));
    assert_eq!(session.garage_roster().steal_cars, 0);
    let next = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 21).unwrap();
    assert_eq!(next.newly_isolated_actors, 0);
    assert_eq!(next.total_isolated_actors, 1);
    finish(session, scripts);
}

#[test]
fn gun_shop_dead_caller_cannot_leave_other_programs_permanently_blocked() {
    let body = clerk_before_watcher(b"gunshop_menu", b"dim_flt 1");
    let (_fixture, mut session) = shop_session("shop-caller-lost", &body);
    session.definition_tables = shop_items();
    add_player(&mut session);
    let mut scripts = MissionScriptTickState::new();
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    let owner = session.gun_shop_request().unwrap().owner.unwrap();
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    world.set_permissive_original_data(true);
    let mut budget = DispatchBudget::new(4).unwrap();
    assert_eq!(
        session
            .tick_owned_detector_programs(
                17,
                &mut budget,
                &mut GameInitProgramDiagnostic,
                GAME_INIT_PROGRAM_LOCALES,
            )
            .unwrap(),
        0
    );
    assert_eq!(budget.remaining(), 4);
    session.close_gun_shop().unwrap();
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    world.base_state_mut_for_test(owner).set_dead(true);
    let error = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 18).unwrap_err();
    assert!(error.contains("script menu caller unavailable"), "{error}");
    let next = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 19).unwrap();
    assert_eq!(next.detector_programs_ticked, 1);
    assert!(session.gun_shop_request().is_none());
    finish(session, scripts);
}

#[test]
fn player_lockcontrols_global_uses_game_player_for_the_store_map_and_breath() {
    use crate::human_actor::{ANIM_BREATH01A, HUMAN_ACTION_STAND, HUMAN_ACTION_WALK};
    use crate::indicators::INDF_MAP;
    let global = program_record(
        b"GameInitStart",
        b"player_lockcontrols -5\ngunshop_menu\nplayer_lockcontrols 0",
    );
    let (_fixture, mut session) = shop_session("shop-lock", &chunk(0xae50, &global));
    session.definition_tables = shop_items();
    let other = add_player(&mut session);
    let player = add_player(&mut session);
    session.indicators.as_mut().unwrap().add_flags(INDF_MAP);
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    world.players[0] = Some(other);
    let human = world.human_mut(player).unwrap();
    assert!(human.apply_go_front(false, false));
    assert_eq!(human.action_state(), HUMAN_ACTION_WALK);
    human.runtime.velocity_ramp = 0.75;
    start(&mut session);
    assert!(session.player_controls_locked().unwrap());
    assert!(!session.indicators().unwrap().is_shown(INDF_MAP));
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    assert!(!world.player(other).unwrap().controls_locked());
    let human = world.human_mut(player).unwrap();
    assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
    assert_eq!(human.next_anim_id(), ANIM_BREATH01A);
    assert_eq!(human.velocity(), [0.0; 3]);
    assert_eq!(human.runtime.velocity_ramp, 0.0);
    assert!(human.apply_go_front(false, false));
    session.indicators.as_mut().unwrap().add_flags(INDF_MAP);
    session.close_gun_shop().unwrap();
    assert!(!session.player_controls_locked().unwrap());
    assert!(session.indicators().unwrap().is_shown(INDF_MAP));
    let world = &session.loader().unwrap().content.actors.world;
    assert_eq!(
        world.human(player).unwrap().action_state(),
        HUMAN_ACTION_STAND
    );
    finish(session, MissionScriptTickState::new());
}
