use super::*;
use crate::car_database::{CarIndexRecord, IndexTable};
use crate::game_loadsave_lifecycle::{GarageResultFlags, ProfileFileIntake};
use crate::human_actor::{ACTOR_CAR, ACTOR_PLAYER};
use crate::mission_load_session::garage::GarageRoster;
use crate::mission_load_session::{GameInitProgramDiagnostic, GAME_INIT_DISPATCH_BUDGET};
use crate::vehicle_init::{VehicleComponentTailScratch, VEHICLE_INIT_STACK_BYTES};

fn garage_fixture(
    tag: &str,
    global: &[u8],
    actor: &[u8],
) -> (ScriptTestFixture, MissionLoadSession, SceneKey) {
    let mut body = chunk(0xae50, &program_record(b"GameInitStart", global));
    if !actor.is_empty() {
        body.extend(entity_actor_chunks(b"keeper", b"garage_program", actor));
    }
    open_garage_scene(tag, &body)
}

fn open_garage_scene(tag: &str, body: &[u8]) -> (ScriptTestFixture, MissionLoadSession, SceneKey) {
    let fixture = ScriptTestFixture::new(tag);
    fixture.write_mission(
        "garage_test",
        &four_ds(&[dummy_frame(b"yard")]),
        &scene2(body),
    );
    let (mut session, scene) = open_test_mission(&fixture, "garage_test");
    session
        .adopt_load_save_profile(ProfileFileIntake::NoProfileFile)
        .unwrap();
    let mut rows = Vec::new();
    for (name, race_cars, steal_mask) in [
        ("UNKNOWN", 0x80, 0x04),
        ("SALOON", 0x10, 0x02),
        ("COUPE", 0x20, 0x08),
    ] {
        let mut row = CarIndexRecord {
            race_cars,
            steal_mask,
            ..Default::default()
        };
        row.id[..name.len()].copy_from_slice(name.as_bytes());
        rows.extend(row.to_bytes());
    }
    session
        .car_database
        .read_index_tables(|path| Ok((path == IndexTable::Cars.path()).then(|| rows.clone())))
        .unwrap();
    (fixture, session, scene)
}

fn actor_with_frame(
    session: &mut MissionLoadSession,
    scene: SceneKey,
    kind: u32,
    name: &[u8],
) -> ActorReferenceId {
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    let actor = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .create_mission_actor_for_test(kind);
    let frame = if kind == ACTOR_CAR {
        session.arena.create_model().unwrap().root()
    } else {
        session.arena.create_dummy_frame().unwrap()
    };
    session.arena.set_frame_name(frame, Some(name)).unwrap();
    session.arena.link_frame(frame, Some(primary), 0).unwrap();
    session.arena.scene_add_frame(scene, frame).unwrap();
    session.arena.release(frame).unwrap();
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    world.base_state_mut_for_test(actor).frame = Some(session.arena.lookup_reference(frame));
    actor
}

// Synthetic C_car storage, including a nonzero level that must never travel
// in the portable descriptor. All writes happen in the test fixture only.
fn install_saloon(session: &mut MissionLoadSession, scene: SceneKey) -> ActorReferenceId {
    let actor = actor_with_frame(session, scene, ACTOR_CAR, b"sedan");
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    let car = world.car_mut(actor).unwrap();
    let mut scratch = VehicleComponentTailScratch {
        address: 0x007f_c000,
        bytes: [0; VEHICLE_INIT_STACK_BYTES],
    };
    let mut storage = car
        .vehicle_state_mut()
        .unwrap()
        .car_live_memory(&mut scratch)
        .unwrap();
    let base = storage.vehicle_address();
    storage.write_word(base + 0x20ac, 3).unwrap();
    storage.write_word(base + 0x213c, 7).unwrap();
    let mut name = [0; 32];
    name[..6].copy_from_slice(b"saloon");
    for (i, &byte) in name.iter().enumerate() {
        storage.write_byte(base + 0x211c + i as u32, byte).unwrap();
    }
    actor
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
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn garage_global_and_live_actor_share_car_identity_and_steal_bits() {
    let (_fixture, mut session, scene) = garage_fixture(
        "garage-shared",
        b"commandblock 1\ndim_act 1\ndim_flt 2\nfindactor 0,\"sedan\"\n\
          let flt[0] = 9\ngarage_cansteal 0,0\ngarage_enablesteal bEta\ngarage_cansteal 0,1\n\
          garage_addcar 0\ngarage_addcar 0\ngarage_addcaridx 2,4,9\ngarage_nezahazuj 0\n\
          garage_addlaststolen\ngarage_show\ncommandblock 0",
        b"commandblock 1\ndim_act 2\ndim_flt 3\nfindactor 0,\"sedan\"\n\
          findactor 1,\"keeper\"\nlet flt[1] = 8\nlet flt[2] = 9\n\
          garage_cansteal 0,0\ngarage_cansteal 1,1\ngarage_cansteal -1,2\n\
          garage_delcar 0\ngarage_addcaridx 2\ngarage_enablesteal z\ncommandblock 0",
    );
    let car = install_saloon(&mut session, scene);
    start(&mut session);
    let global = session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap();
    assert_eq!(global.fields.floats.as_deref().unwrap(), &[0.0, 1.0]);
    assert_eq!(global.fields.program_counter(), 15);
    assert_eq!(session.garage_slot_actor(0), Some(car));
    let roster = session.garage_roster();
    assert_eq!(&roster.cars[..3], &[0x0300_0001, 0x0400_0002, 0]);
    assert_eq!(roster.race_cars, 0x31);
    assert_eq!(roster.steal_cars, 2);
    assert_eq!(
        session.garage_result_flags(),
        GarageResultFlags {
            show_results: true,
            add_last_stolen: true
        }
    );
    assert!(session.garage_manager_request().is_none());
    assert_eq!(session.garage_summary().unwrap().added, &roster.cars[..2]);
    session.finish_garage_summary();
    assert!(session.garage_summary().is_none());
    assert_eq!(session.garage_roster().shown_cars, roster.cars);
    let mut scripts = MissionScriptTickState::new();
    let tick = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(tick.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    assert_eq!(tick.entity_programs_ticked, 1);
    let world = &session.loader().unwrap().content.actors.world;
    let entity = world
        .owned_actor_references()
        .find_map(|actor| world.entity(actor).ok())
        .unwrap();
    let fields = &entity.program().unwrap().runtime().unwrap().fields;
    assert_eq!(fields.floats.as_deref().unwrap(), &[1.0, 8.0, 9.0]);
    assert_eq!(session.garage_slot_actor(0), None);
    let after = session.garage_roster();
    assert_eq!(&after.cars[..3], &[2, 0x0400_0002, 0]);
    assert_eq!(after.steal_cars, 2 | (1 << 25));
    assert_eq!(after.race_cars, 0x31);
    finish(session, scripts);
}

#[test]
fn garage_only_invalid_actor_registers_fall_back_to_the_current_players_car() {
    let (_fixture, mut session, scene) = garage_fixture(
        "garage-player",
        b"commandblock 1\ndim_act 2\ngetactiveplayer 0\ngarage_addcar 0\ngarage_addcar 1\n\
          garage_addcaridx 2\ngarage_addcar -1\ngarage_delcar 1\ncommandblock 0",
        b"commandblock 1\ndim_act 1\ngarage_delcar 1\ngarage_enablesteal !\ncommandblock 0",
    );
    let car = install_saloon(&mut session, scene);
    let player = actor_with_frame(&mut session, scene, ACTOR_PLAYER, b"player");
    session.game_inline.set_player(Some(player));
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .set_human_car(player, Some(car))
        .unwrap();
    start(&mut session);
    assert_eq!(&session.garage_roster().cars[..3], &[2, 0x0300_0001, 0]);
    assert_eq!(session.garage_slot_actor(1), Some(car));
    let mut scripts = MissionScriptTickState::new();
    let tick = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(tick.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    assert_eq!(&session.garage_roster().cars[..3], &[2, 0, 0]);
    assert_eq!(session.garage_roster().steal_cars, 1);
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .set_human_car(player, None)
        .unwrap();
    finish(session, scripts);
}

#[test]
fn garage_zero_actor_bank_and_freeride_setup_feed_the_next_script_branch() {
    let (_fixture, mut session, scene) = garage_fixture(
        "garage-known-cars",
        b"garage_addcar 2\ngarage_enablesteal b",
        b"commandblock 1\ndim_act 2\ndim_flt 1\nfindactor 1,\"sedan\"\n\
          garage_cansteal 1,0\nif flt[0] = 1, known, failed\n\
          label known\nfreeride_traffsetup\ngarage_cansteal 1,0\n\
          if flt[0] = 0, changed, failed\nlabel failed\ngarage_addlaststolen\n\
          label changed\ngarage_show\ncommandblock 0",
    );
    let car = install_saloon(&mut session, scene);
    let player = actor_with_frame(&mut session, scene, ACTOR_PLAYER, b"player");
    session.game_inline.set_player(Some(player));
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .set_human_car(player, Some(car))
        .unwrap();
    start(&mut session);
    assert_eq!(session.garage_slot_actor(0), Some(car));
    let before = session.garage_roster();
    assert_eq!((before.race_cars, before.steal_cars), (0x11, 0x02));
    let mut scripts = MissionScriptTickState::new();
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    assert_eq!(session.garage_roster().steal_cars, before.race_cars);
    assert_eq!(
        session.garage_result_flags(),
        GarageResultFlags {
            add_last_stolen: false,
            show_results: true,
        }
    );
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .set_human_car(player, None)
        .unwrap();
    finish(session, scripts);
}

#[test]
fn garage_manager_waits_for_a_real_close_then_continues_the_same_actor_block() {
    let (_fixture, mut session, scene) = garage_fixture(
        "garage-modal",
        b"commandblock 1\ndim_act 1\nfindactor 0,\"sedan\"\ngarage_addcar 0\n\
          garage_nezahazuj 0\ncommandblock 0",
        b"commandblock 1\ngarage_addcaridx 2,1\ngarage_carmanager\ngarage_enablesteal c\n\
          garage_carmanager\ngarage_enablesteal d\ncommandblock 0",
    );
    let car = install_saloon(&mut session, scene);
    let mut scripts = MissionScriptTickState::new();
    assert!(session.close_garage_manager().is_err());
    let first = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(first.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    let menu = session.garage_manager_request().unwrap().clone();
    assert_eq!(menu.pc, 2);
    assert_eq!(menu.protected_car, Some(car));
    assert_eq!(menu.cars.len(), 2);
    assert_eq!(menu.cars[0].actor, Some(car));
    assert_eq!(menu.cars[0].slot, Some(0));
    assert_eq!(menu.cars[1].car, 0x0100_0002);
    assert_eq!(session.garage_roster().steal_cars, 0);
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 30).unwrap();
    assert_eq!(session.garage_manager_request(), Some(&menu));
    let world = &session.loader().unwrap().content.actors.world;
    let entity = world
        .owned_actor_references()
        .find_map(|actor| world.entity(actor).ok())
        .unwrap();
    let fields = &entity.program().unwrap().runtime().unwrap().fields;
    assert_eq!(fields.program_counter(), 2);
    assert_eq!(fields.command_time, 16);
    assert!(fields.continuation());
    session.close_garage_manager().unwrap();
    assert!(session.close_garage_manager().is_err());
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(session.garage_manager_request().unwrap().pc, 4);
    assert_eq!(session.garage_roster().steal_cars, 4);
    session.close_garage_manager().unwrap();
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(session.garage_roster().steal_cars, 12);
    assert!(session.garage_manager_request().is_none());
    assert_eq!(session.garage_roster().cars[2], 0);
    finish(session, scripts);
}

#[test]
fn garage_stops_on_the_first_live_database_read_and_retains_prior_effects() {
    let (_fixture, mut session, scene) = garage_fixture(
        "garage-database",
        b"dim_act 1\ndim_flt 1\nfindactor 0,\"sedan\"\nlet flt[0] = 9\ngarage_enablesteal b\n\
          garage_cansteal 0,-1\ngarage_cansteal 0,1\ngarage_cansteal 0,0\ngarage_show",
        b"",
    );
    install_saloon(&mut session, scene);
    session.car_database = crate::car_database::CarDatabase::new();
    let error = session
        .run_global_program_start(
            &mut DispatchBudget::new(GAME_INIT_DISPATCH_BUDGET).unwrap(),
            &mut GameInitProgramDiagnostic,
        )
        .unwrap_err();
    assert!(error.contains("garage car database unavailable"), "{error}");
    let runtime = session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap();
    assert_eq!(
        runtime.stage,
        crate::original_program::RuntimeStage::ProcessInterrupted
    );
    assert_eq!(runtime.fields.program_counter(), 7);
    assert_eq!(runtime.fields.last_pc, 6);
    assert_eq!(runtime.fields.floats.as_deref().unwrap(), &[9.0]);
    assert_eq!(session.garage_roster().steal_cars, 2);
    assert!(session.garage_summary().is_none());
    finish(session, MissionScriptTickState::new());
}

#[test]
fn garage_discard_drops_the_outstanding_menu_without_completing_its_caller() {
    let (_fixture, mut session, _) = garage_fixture(
        "garage-discard",
        b"garage_addcaridx 2\ngarage_carmanager\ngarage_enablesteal c",
        b"",
    );
    start(&mut session);
    assert_eq!(session.garage_manager_request().unwrap().pc, 1);
    let mut scripts = MissionScriptTickState::new();
    release_mission_script_tick_state(&mut session, &mut scripts);
    assert!(session.garage_manager_request().is_none());
    assert!(session.close_garage_manager().is_err());
    assert_eq!(session.garage_roster().cars[0], 2);
    assert_eq!(session.garage_roster().steal_cars, 0);
    finish(session, scripts);
}

#[test]
fn garage_manager_filters_the_live_actor_lists_without_adding_mission_cars() {
    let (_fixture, mut session, scene) = garage_fixture(
        "garage-area",
        b"garage_addcaridx 2\ngarage_carmanager\ngarage_show",
        b"",
    );
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    for (name, pos) in [
        (b"watercity.oblast_garaze_a".as_slice(), [4.0, 0.0, -2.0]),
        (b"oblast_garaze_b".as_slice(), [-3.0, 0.0, 1.0]),
    ] {
        let frame = session.arena.create_dummy_frame().unwrap();
        session.arena.set_frame_name(frame, Some(name)).unwrap();
        session.arena.set_frame_position(frame, pos).unwrap();
        session.arena.link_frame(frame, Some(primary), 0).unwrap();
        session.arena.scene_add_frame(scene, frame).unwrap();
        session.arena.release(frame).unwrap();
    }
    let active = install_saloon(&mut session, scene);
    let inactive = install_saloon(&mut session, scene);
    let outside = actor_with_frame(&mut session, scene, ACTOR_CAR, b"outside");
    let dead = actor_with_frame(&mut session, scene, ACTOR_CAR, b"wreck");
    let hidden = actor_with_frame(&mut session, scene, ACTOR_CAR, b"hidden");
    let reserved = actor_with_frame(&mut session, scene, ACTOR_CAR, b"taxi_nesahat_1");
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    world
        .base_state_mut_for_test(active)
        .set_pos([4.0, 9.0, -2.0]);
    world
        .base_state_mut_for_test(outside)
        .set_pos([0.0, 0.0, 1.5]);
    world.base_state_mut_for_test(dead).set_dead(true);
    let frame = world.state(hidden).unwrap().frame.unwrap();
    session
        .arena
        .set_frame_on(crate::frame_transform::FrameKey(frame.identity()), 0)
        .unwrap();
    session
        .actor_lists
        .active_actors
        .extend([outside, active, dead, hidden]);
    session
        .actor_lists
        .inactive_actors
        .extend([reserved, active, inactive]);
    start(&mut session);
    let request = session.garage_manager_request().unwrap();
    let entries: Vec<_> = request
        .cars
        .iter()
        .map(|car| (car.slot, car.actor))
        .collect();
    assert_eq!(
        entries,
        [
            (Some(0), None),
            (None, Some(active)),
            (None, Some(inactive))
        ]
    );
    assert_eq!(&session.garage_roster().cars[..2], &[2, 0]);
    assert!(session.garage_summary().is_none());
    session.close_garage_manager().unwrap();
    assert_eq!(session.garage_summary().unwrap().added, [2]);
    finish(session, MissionScriptTickState::new());
}

#[test]
fn garage_close_cannot_reset_an_exhausted_global_dispatch_budget() {
    let (_fixture, mut session, _) =
        garage_fixture("garage-budget", b"garage_carmanager\ngarage_show", b"");
    let mut budget = DispatchBudget::new(1).unwrap();
    session
        .run_global_program_start(&mut budget, &mut GameInitProgramDiagnostic)
        .unwrap();
    assert_eq!(budget.remaining(), 0);
    assert!(session.game_init_programs().game_init_start.is_none());
    let error = session.close_garage_manager().unwrap_err();
    assert!(error.contains("BudgetExhausted"), "{error}");
    assert!(matches!(
        session.game_init_programs().game_init_start,
        Some(Err(_))
    ));
    assert_eq!(session.game_init_programs().budget_remaining, Some(0));
    let fields = &session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap()
        .fields;
    assert_eq!((fields.last_pc, fields.program_counter()), (0, 1));
    assert!(session.garage_manager_request().is_none());
    assert!(session.garage_summary().is_none());
    finish(session, MissionScriptTickState::new());
}

#[test]
fn garage_manager_resumes_a_nested_global_once_in_return_order() {
    use crate::original_program::RuntimeStage;

    let body = chunk(
        0xae50,
        &[
            program_record(
                b"GameInitStart",
                b"garage_addcaridx 1,1\ncallsubroutine \"middle\"\ngarage_addcaridx 1,6",
            ),
            program_record(
                b"middle",
                b"garage_addcaridx 1,2\ncallsubroutine \"leaf\"\ngarage_addcaridx 1,5\ngarage_carmanager",
            ),
            program_record(
                b"leaf",
                b"garage_addcaridx 1,3\ngarage_carmanager\ngarage_addcaridx 1,4",
            ),
        ]
        .concat(),
    );
    let (_fixture, mut session, _) = open_garage_scene("garage-global", &body);
    start(&mut session);
    let first = session.garage_manager_request().unwrap().clone();
    assert_eq!(first.owner, None);
    assert_eq!(first.pc, 1);
    assert_eq!(first.cars.len(), 3);
    assert!(session.game_init_programs().game_init_start.is_none());
    assert_eq!(
        session.game_init_programs().budget_remaining,
        Some(GAME_INIT_DISPATCH_BUDGET - 6)
    );
    let programs = session.loader().unwrap().content.programs();
    for program in &programs[..2] {
        let runtime = program.runtime().unwrap();
        assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
        assert_eq!(runtime.fields.program_counter(), 1);
    }
    let mut scripts = MissionScriptTickState::new();
    tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 22).unwrap();
    assert_eq!(session.garage_manager_request(), Some(&first));
    session.close_garage_manager().unwrap();
    let second = session.garage_manager_request().unwrap();
    assert_eq!(second.pc, 3);
    assert_eq!(second.cars.len(), 5);
    assert!(session.game_init_programs().game_init_start.is_none());
    assert_eq!(
        session.game_init_programs().budget_remaining,
        Some(GAME_INIT_DISPATCH_BUDGET - 9)
    );
    session.close_garage_manager().unwrap();
    assert!(session.garage_manager_request().is_none());
    assert!(matches!(
        session.game_init_programs().game_init_start,
        Some(Ok(_))
    ));
    assert_eq!(
        session.game_init_programs().budget_remaining,
        Some(GAME_INIT_DISPATCH_BUDGET - 10)
    );
    let roster = session.garage_roster();
    assert_eq!(
        &roster.cars[..7],
        &[0x01000001, 0x02000001, 0x03000001, 0x04000001, 0x05000001, 0x06000001, 0],
    );
    for (program, pc) in session
        .loader()
        .unwrap()
        .content
        .programs()
        .iter()
        .zip([3, 4, 3])
    {
        let runtime = program.runtime().unwrap();
        assert_eq!(runtime.stage, RuntimeStage::Ready);
        assert_eq!(runtime.fields.program_counter(), pc);
        assert_eq!(runtime.fields.last_pc, pc - 1);
    }
    finish(session, scripts);
}

#[test]
fn game_init_end_waits_for_the_start_menu_then_resumes_its_own_ticket_once() {
    let body = chunk(
        0xae50,
        &[
            program_record(b"GameInitStart", b"garage_carmanager\ngarage_addcaridx 1,1"),
            program_record(
                b"GameInitEnd",
                b"garage_addcaridx 1,2\ngarage_carmanager\ngarage_addcaridx 1,3",
            ),
        ]
        .concat(),
    );
    let (_fixture, mut session, _) = open_garage_scene("garage-init-order", &body);
    start(&mut session);
    session.request_game_init_end().unwrap();
    assert!(session.request_game_init_end().is_err());
    assert!(session.garage_manager_request().unwrap().cars.is_empty());
    assert!(session.game_init_programs().game_init_start.is_none());
    assert!(session.game_init_programs().game_init_end.is_none());
    session.close_garage_manager().unwrap();
    assert_eq!(session.garage_manager_request().unwrap().cars.len(), 2);
    assert!(matches!(
        session.game_init_programs().game_init_start,
        Some(Ok(_))
    ));
    assert!(session.game_init_programs().game_init_end.is_none());
    session.close_garage_manager().unwrap();
    assert!(matches!(
        session.game_init_programs().game_init_end,
        Some(Ok(_))
    ));
    assert!(session.garage_manager_request().is_none());
    assert!(session.request_game_init_end().is_err());
    assert_eq!(
        &session.garage_roster().cars[..4],
        &[0x01000001, 0x02000001, 0x03000001, 0]
    );
    finish(session, MissionScriptTickState::new());
}

#[test]
fn game_init_end_distinguishes_absence_from_failure_after_a_menu() {
    use crate::mission_content_loading::NamedGlobalProgramOutcome;
    let (_fixture, mut session, _) = garage_fixture("garage-no-end", b"garage_show", b"");
    start(&mut session);
    session.request_game_init_end().unwrap();
    assert!(matches!(
        session.game_init_programs().game_init_end,
        Some(Ok(NamedGlobalProgramOutcome::NoMatch))
    ));
    finish(session, MissionScriptTickState::new());

    for permissive in [false, true] {
        let body = chunk(0xae50, &[
            program_record(b"GameInitStart", b"garage_show"),
            program_record(b"GameInitEnd", b"garage_carmanager\ndim_act 1\ndim_flt 1\nfindactor 0,\"sedan\"\ngarage_cansteal 0,0"),
        ].concat());
        let (_fixture, mut session, scene) = open_garage_scene("garage-error-end", &body);
        install_saloon(&mut session, scene);
        start(&mut session);
        session.set_permissive_original_data(permissive);
        session.request_game_init_end().unwrap();
        session.car_database = crate::car_database::CarDatabase::new();
        let reply = session.close_garage_manager();
        assert_eq!(reply.is_ok(), permissive, "{reply:?}");
        let failure = session
            .game_init_programs()
            .game_init_end
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap_err();
        assert!(
            failure.contains("garage car database unavailable"),
            "{failure}"
        );
        assert_eq!(
            session
                .gameplay_tick
                .mission_scripts
                .global_init_frontier
                .as_ref(),
            permissive.then_some(failure)
        );
        assert!(session.request_game_init_end().is_err());
        finish(session, MissionScriptTickState::new());
    }
}

#[test]
fn setfreeride_updates_the_live_profile_without_changing_the_selected_area() {
    let (_fixture, mut session, _) = garage_fixture(
        "freeride-global-actor",
        b"setfreeride 3\nfreeride_enablecar cAr\nfreeride_enablecar z",
        b"commandblock 1\nsetfreeride 1\nfreeride_enablecar !\nfreeride_enablecar c\ngarage_show\ncommandblock 0",
    );
    let area = session.freeride().location;
    start(&mut session);
    assert_eq!(session.garage_roster().freeride_enabled, 3);
    assert_eq!(session.garage_roster().freeride_cars, (1 << 25) | 4);
    let mut scripts = MissionScriptTickState::new();
    let report = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    assert!(session.garage_result_flags().show_results);
    assert_eq!(session.garage_roster().freeride_enabled, 1);
    assert_eq!(session.garage_roster().freeride_cars, (1 << 25) | 5);
    assert_eq!(session.garage_roster().steal_cars, 0);
    assert_eq!(session.garage_roster().race_cars, 1);
    assert_eq!(session.freeride().location, area);
    finish(session, scripts);
}

#[test]
fn garage_staged_values_survive_once_without_importing_old_actor_handles() {
    let fixture = ScriptTestFixture::new("garage-transfer");
    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut session =
        MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
    let mut roster = GarageRoster {
        steal_cars: 0x08,
        race_cars: 0x21,
        freeride_cars: 0x09,
        freeride_enabled: 3,
        ..Default::default()
    };
    roster.cars[4] = 0x0300_0001;
    roster.cars[24] = 0x0300_0001;
    roster.shown_cars[12] = 2;
    session.stage_garage_roster(roster).unwrap();
    assert!(session
        .stage_garage_roster(GarageRoster::default())
        .is_err());
    assert_eq!(session.garage_roster(), GarageRoster::default());
    session.save_game_new_game_for_new_mission().unwrap();
    assert_eq!(session.garage_roster(), roster);
    session
        .adopt_load_save_profile(ProfileFileIntake::NoProfileFile)
        .unwrap();
    assert_eq!(session.garage_roster(), roster);
    assert!(session
        .load_save_progress()
        .garage
        .slots
        .iter()
        .all(|slot| slot.actor.is_none()));
    session.save_game_new_game_for_new_mission().unwrap();
    assert_eq!(
        session.garage_roster(),
        GarageRoster {
            race_cars: 0x21,
            freeride_cars: 0x09,
            freeride_enabled: 3,
            ..Default::default()
        }
    );
    session.discard_terminal().unwrap();
}
