//! Synthetic CProgram, actor, vehicle and scene integration. No installation assets.
use super::super::tests::{open_gameplay_test_session, spawn_dummy_actor, TestFixture};
use super::*;
use crate::car_database::{CarIndexRecord, IndexTable};
use crate::game_collision::DynamicCollisionGrid;
use crate::mission_load_session::{
    GameInitProgramDiagnostic, MissionOwnedCounts, SessionGameDiffPrograms,
    GAME_INIT_PROGRAM_LOCALES,
};
use crate::script_scheduler::DispatchBudget;
use ScriptVehicleCommand::*;

#[path = "vehicle_hits_tests.rs"]
pub(in crate::mission_load_session) mod hits;
#[path = "script_vehicle_light_tests.rs"]
pub(in crate::mission_load_session) mod light_tests;
#[path = "script_vehicle_restore_tests.rs"]
mod restore;

const SEATS: [[f32; 3]; 2] = [[-0.44, 0.63, -0.17], [0.46, 0.62, -0.14]];
const FORWARD: [f32; 3] = [0.0, 0.0, 1.0];

fn world(session: &MissionLoadSession) -> &ActorWorld {
    &session.loader.as_ref().unwrap().content.actors.world
}

fn world_mut(session: &mut MissionLoadSession) -> &mut ActorWorld {
    &mut session.loader.as_mut().unwrap().content.actors.world
}

pub(in crate::mission_load_session) fn install_theft_profile(
    session: &mut MissionLoadSession,
    car: ActorReferenceId,
    steal_time: u32,
) {
    let mut model = CarIndexRecord {
        steal_time,
        steal_mask: 2,
        ..Default::default()
    };
    model.id[..6].copy_from_slice(b"SALOON");
    let mut rows = CarIndexRecord::default().to_bytes().to_vec();
    rows.extend(model.to_bytes());
    session
        .car_database
        .read_index_tables(|path| Ok((path == IndexTable::Cars.path()).then(|| rows.clone())))
        .unwrap();
    session.load_save_progress.steal_cars = 2;
    world_mut(session)
        .car_mut(car)
        .unwrap()
        .set_test_car_model(b"saloon");
    dispatch(session, MustSteal { car, enabled: true }).unwrap();
}

pub(in crate::mission_load_session) fn install_car(
    session: &mut MissionLoadSession,
    scene: SceneKey,
) -> (ActorReferenceId, FrameKey) {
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
    let (car, frame) = spawn_dummy_actor(session, scene, ACTOR_CAR, [12.0, 0.0, 20.0], FORWARD);
    session.arena.set_frame_name(frame, Some(b"sedan")).unwrap();
    let (state, services) = world_mut(session).car_and_services_mut(car).unwrap();
    state.set_test_seats(services, &SEATS);
    let init = session.car_game_init_in_session(scene, car).unwrap();
    assert_eq!(init.seat_using_objects_added, 3);
    assert_eq!(init.dyn_colls_inserted, 2);
    (car, frame)
}

pub(in crate::mission_load_session) fn finish(
    mut session: MissionLoadSession,
    car: ActorReferenceId,
) {
    session.release_gameplay_tick_host().unwrap();
    let vehicle = world(&session).car(car).unwrap();
    assert!((0..vehicle.num_seats()).all(|index| vehicle.seat_owner(index).is_none()));
    session.car_game_done_in_session(car).unwrap();
    let (state, services) = world_mut(&mut session).car_and_services_mut(car).unwrap();
    state.set_test_seats(services, &[]);
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

fn dispatch(session: &mut MissionLoadSession, command: ScriptVehicleCommand) -> Result<(), String> {
    if let Explosion { car } = command {
        return session.with_human_hit_state(|session, state, report| {
            session.script_car_explosion(state, report, car)
        });
    }
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    borrow_vehicles!(session).execute_with_police(
        world,
        &mut session.arena,
        &mut session.game_inline,
        session.indicators.as_mut(),
        &mut session.police_init,
        &mut borrow_actions!(session),
        command,
    )
}

pub(in crate::mission_load_session) fn exercise_live_seat(
    mut session: MissionLoadSession,
    scene: SceneKey,
) {
    let (player, frame) = spawn_dummy_actor(
        &mut session,
        scene,
        ACTOR_PLAYER,
        [-44.0, 0.0, 3.0],
        FORWARD,
    );
    session
        .arena
        .set_frame_name(frame, Some(b"passenger"))
        .unwrap();
    session.game_inline.set_player(Some(player));
    let (car, car_frame) = install_car(&mut session, scene);
    session.game_inline.set_night_mission(true);
    let lamp = session.arena.create_dummy_frame().unwrap();
    session
        .arena
        .set_frame_name(lamp, Some(b"sedan.LIGHTLI0"))
        .unwrap();
    session.arena.link_frame(lamp, Some(car_frame), 0).unwrap();
    session.arena.set_frame_on(lamp, 0).unwrap();
    session.arena.scene_add_frame(scene, lamp).unwrap();
    session.arena.release(lamp).unwrap();
    let pos = session.arena.frame_world_position(car_frame).unwrap();
    let report = session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert_eq!(report.mission_scripts.total_isolated_actors, 0);
    assert!(report.in_car && session.player_is_passenger());
    assert_eq!(session.player_driven_car(), None);
    let hud = crate::session_hud_overlay::telemetry_from_session(
        &session,
        report.in_car,
        report.car_speed_kmh,
        report.car_gear,
        report.audio_input.car_rpm_norm,
        report.player_pos,
        report.player_yaw,
        "TEST",
        "FOLLOW",
        report.tick_count,
    );
    assert!(hud.in_car);
    assert!(!hud.show_vehicle_instruments());
    assert_eq!(report.city_tick.headlights_lit, 1);
    assert!(session.arena.graph.frame_is_on(lamp).unwrap());
    assert_eq!(report.player_pos, pos);
    assert!((report.camera_pos[0] - pos[0]).abs() < 0.01);
    assert_eq!(session.arena.links(frame).unwrap().parent, Some(car_frame));
    assert_eq!(
        world(&session).car(car).unwrap().seat_owner(1),
        Some(player)
    );
    finish(session, car);
}

// Called from the mission-script fixture that owns the global and entity source.
pub(in crate::mission_load_session) fn exercise_global_and_actor_commands(
    mut session: MissionLoadSession,
    scene: SceneKey,
) {
    let (player, player_frame) = spawn_dummy_actor(
        &mut session,
        scene,
        ACTOR_PLAYER,
        [10.0, 0.0, 20.0],
        FORWARD,
    );
    session
        .arena
        .set_frame_name(player_frame, Some(b"passenger"))
        .unwrap();
    session.game_inline.set_player(Some(player));
    let (car, car_frame) = install_car(&mut session, scene);
    let (wreck, wreck_frame) =
        spawn_dummy_actor(&mut session, scene, ACTOR_CAR, [40.0, 0.0, 50.0], FORWARD);
    session
        .arena
        .set_frame_name(wreck_frame, Some(b"wreck"))
        .unwrap();
    let wreck_state = world_mut(&mut session).car_mut(wreck).unwrap();
    wreck_state.set_test_body_energy(6.0, 8.0);
    world_mut(&mut session).set_actor_dead(wreck, true).unwrap();
    world_mut(&mut session)
        .car_mut(car)
        .unwrap()
        .set_test_body_energy(3.0, 8.0);
    let actor = world(&session)
        .owned_actor_references()
        .find(|&a| world(&session).entity(a).is_ok())
        .unwrap();
    let mut budget = DispatchBudget::new(100).unwrap();
    session.police_init.apply_set_active(true, 0, false);
    session.police_init.add_person(actor.identity(), None);
    session.police_init.add_person(player.identity(), None);
    session
        .run_global_program_start(&mut budget, &mut GameInitProgramDiagnostic)
        .unwrap();
    session
        .run_owned_global_program_in_world(
            b"GameInitEnd",
            &mut SessionGameDiffPrograms,
            &mut budget,
            &mut GameInitProgramDiagnostic,
            GAME_INIT_PROGRAM_LOCALES,
        )
        .unwrap();
    let state = world(&session).car(car).unwrap();
    assert_eq!(state.seat_owner(1), Some(player));
    assert_eq!(state.seat_owner(0), None);
    assert_eq!(state.must_steal(), Some(true));
    assert_eq!(state.is_show_damage(), Ok(true));
    assert_eq!(state.show_energy_selector(), Ok(-65534));
    let global = session.loader().unwrap().content.programs()[0]
        .runtime()
        .unwrap();
    assert_eq!(global.fields.floats.as_deref().unwrap(), &[1.0]);
    assert!(world(&session)
        .human(player)
        .unwrap()
        .inventory()
        .system()
        .in_car());
    assert_eq!(session.load_save_progress.last_stolen, None);
    assert_eq!(state.car_lock_count(), Some(1));
    assert!(
        state.destroy_motor(),
        "HUMAN_GETOWNER must see the seat before NextCommand"
    );
    assert!(!state.invisible());
    assert!(state.dynamic_colls_on());
    assert_eq!(state.enter_protect_flag(), Some(true));
    assert!(session.arena.graph.frame_is_on(car_frame).unwrap());
    assert_eq!(
        session.arena.links(player_frame).unwrap().parent,
        Some(car_frame)
    );
    assert_eq!(
        session.arena.frame_local_position(player_frame).unwrap(),
        SEATS[1]
    );
    assert!(session.player_is_passenger());
    assert!(!session.police_init.has_car_for_human(player.identity()));
    assert_eq!(session.camera_runtime.car_frame(), Some(car_frame));

    let held = GameplayInputState {
        forward: 1.0,
        left: 1.0,
        ..Default::default()
    };
    let before = session.arena.frame_world_position(car_frame).unwrap();
    let tick = session.tick_gameplay(50, &held).unwrap();
    assert_eq!(
        tick.mission_scripts.total_isolated_actors, 0,
        "{:?}",
        session.gameplay_tick.mission_scripts.frontiers
    );
    assert_eq!(tick.mission_scripts.entity_programs_ticked, 1);
    let vehicle = world(&session).car(car).unwrap();
    let driver = world(&session).human(actor).unwrap();
    let entity = world(&session)
        .entity(actor)
        .unwrap()
        .program()
        .unwrap()
        .runtime()
        .unwrap();
    assert_eq!(
        entity.fields.actors.as_deref().unwrap()[3].reference(),
        Ok(Some(&wreck))
    );
    assert_eq!(
        entity.fields.floats.as_deref().unwrap(),
        &[0.375, 0.0, 0.0, 0.0]
    );
    assert_eq!(vehicle.must_steal(), Some(false));
    assert_eq!(vehicle.is_show_damage(), Ok(false));
    assert_eq!(vehicle.show_energy_selector(), Ok(2));
    assert!(driver.inventory().system().in_car());
    assert_eq!(driver.car(), Some(car));
    assert_eq!(driver.seat(), 0);
    assert_eq!(driver.action_state(), HUMAN_ACTION_CAR);
    assert_eq!(driver.runtime.last_car, Some(car));
    assert_eq!(driver.runtime.locked_car, Some(car));
    assert_eq!(driver.runtime.locked_vehicle, Some(car));
    assert_eq!(vehicle.seat_owner(0), Some(actor));
    assert_eq!(session.script_human_seat(actor), Some(0));
    assert_eq!(
        session.police_init.car_for_human(actor.identity()),
        Some(car.identity())
    );
    assert_eq!(vehicle.seat_owner(1), Some(player));
    assert_eq!(vehicle.car_lock_count(), Some(2));
    assert_eq!(vehicle.vehicle_lock_count(), Some(1));
    assert!(vehicle.vehicle_locked());
    assert!(!vehicle.seat_enabled(0));
    assert_eq!(vehicle.enter_protect_flag(), Some(false));
    assert_eq!(
        session.arena.frame_local_position(player_frame).unwrap(),
        SEATS[1]
    );
    assert_eq!(
        session.arena.frame_world_position(car_frame).unwrap(),
        before
    );
    assert_eq!(tick.car_gear, 0);
    assert!(!session.indicators().unwrap().is_shown(INDF_TACHOMETR));
    assert_eq!(session.indicators().unwrap().radar_player_car(), None);
    assert_eq!(session.gameplay_tick.in_car, Some(car));
    assert!(session.player_is_passenger());
    assert_eq!(
        session.gameplay_tick.mission_scripts.forced_car_seats,
        [(actor, Some(car), 0)]
    );
    let exit = GameplayInputState {
        enter_exit_car_pressed: true,
        ..Default::default()
    };
    assert!(!session.tick_gameplay(16, &exit).unwrap().in_car);
    assert_eq!(world(&session).human(player).unwrap().car(), None);
    assert!(!world(&session)
        .human(player)
        .unwrap()
        .inventory()
        .system()
        .in_car());
    assert_eq!(world(&session).car(car).unwrap().seat_owner(1), None);
    assert_eq!(world(&session).car(car).unwrap().seat_owner(0), Some(actor));
    assert!(!session.script_allows_boarding(car));
    finish(session, car);
}

#[test]
fn deploying_traffic_lifts_the_pool_gate_once_and_obeys_later_script_commands() {
    let fixture = TestFixture::new("vehicle-pool");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (car, _) = install_car(&mut session, scene);
    world_mut(&mut session)
        .car_mut(car)
        .unwrap()
        .set_traffic_car(true)
        .unwrap();
    session.car_set_enter_protect_in_session(car, true).unwrap();
    session.car_deactivate_in_session(car, 0).unwrap();
    assert!(!session.script_allows_boarding(car));
    session.deploy_pooled_car_entry(car).unwrap();
    assert!(session.script_allows_boarding(car));
    assert_eq!(world(&session).car(car).unwrap().must_steal(), Some(true));
    dispatch(
        &mut session,
        MustSteal {
            car,
            enabled: false,
        },
    )
    .unwrap();
    assert!(session.using_object.objects().is_empty());
    dispatch(
        &mut session,
        EnableUse {
            car,
            enabled: false,
        },
    )
    .unwrap();
    session.deploy_pooled_car_entry(car).unwrap();
    assert!(!session.script_allows_boarding(car));
    assert_eq!(world(&session).car(car).unwrap().must_steal(), Some(false));
    dispatch(&mut session, DestroyMotor { car, enabled: true }).unwrap();
    assert_eq!(
        session.traffic_car_brakes(Some(car), 5.0).unwrap(),
        Some(true)
    );
    assert_eq!(
        session.traffic_car_brakes(Some(car), 0.9).unwrap(),
        Some(false)
    );
    dispatch(&mut session, Invisible { car, hidden: true }).unwrap();
    assert!(session.traffic_car_hidden(car));
    assert_eq!(session.traffic_car_brakes(Some(car), 5.0).unwrap(), None);
    finish(session, car);
}

#[test]
fn visibility_protection_seat_bits_and_nested_locks_gate_entry_and_cancel_lockpicking() {
    let fixture = TestFixture::new("vehicle-gates");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (player, _) = spawn_dummy_actor(
        &mut session,
        scene,
        ACTOR_PLAYER,
        [10.0, 0.0, 20.0],
        FORWARD,
    );
    session.game_inline.set_player(Some(player));
    let (car, frame) = install_car(&mut session, scene);
    let nearby = [10.0, 0.0, 20.0];
    assert_eq!(
        session.find_nearest_boardable_car(nearby),
        Some((car, frame))
    );
    let keys = world(&session)
        .car(car)
        .unwrap()
        .session_handles()
        .dyn_colls
        .clone();

    dispatch(&mut session, Invisible { car, hidden: true }).unwrap();
    assert!(!session.arena.graph.frame_is_on(frame).unwrap());
    let state = world(&session).car(car).unwrap();
    assert!(state.invisible() && !state.dynamic_colls_on());
    assert!(state.session_handles().dyn_colls.is_empty());
    assert!(state
        .session_handles()
        .dyn_coll_objects
        .iter()
        .all(|o| !o.in_cell()));
    assert!(session.using_object.objects().is_empty());
    assert_eq!(session.find_nearest_boardable_car(nearby), None);
    dispatch(
        &mut session,
        SetSeatUse {
            car,
            seat: 0,
            enabled: false,
        },
    )
    .unwrap();
    for _ in 0..2 {
        dispatch(&mut session, Invisible { car, hidden: false }).unwrap();
    }
    assert!(session.arena.graph.frame_is_on(frame).unwrap());
    assert_eq!(
        world(&session)
            .car(car)
            .unwrap()
            .session_handles()
            .dyn_colls,
        keys
    );
    assert_eq!(session.using_object.objects().len(), 2);
    assert_eq!(session.find_nearest_boardable_car(nearby), None);
    dispatch(
        &mut session,
        EnableUse {
            car,
            enabled: false,
        },
    )
    .unwrap();
    assert!(session.using_object.objects().is_empty());
    dispatch(
        &mut session,
        SetSeatUse {
            car,
            seat: 0,
            enabled: true,
        },
    )
    .unwrap();
    assert!(session.using_object.objects().is_empty());
    dispatch(&mut session, EnableUse { car, enabled: true }).unwrap();
    let restored: Vec<_> = session
        .using_object
        .objects()
        .iter()
        .map(|entry| entry.object)
        .collect();
    let entry = |seat, as_driver| crate::using_object::UsingObjectId::CarSeat {
        actor: car,
        seat,
        as_driver,
    };
    assert_eq!(restored, [entry(1, false), entry(1, true), entry(0, false)]);

    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    install_theft_profile(&mut session, car, 2200);
    let interact = GameplayInputState {
        enter_exit_car_pressed: true,
        ..Default::default()
    };
    session.tick_gameplay(16, &interact).unwrap();
    assert!(session.gameplay_tick.lockpick.is_some());
    let lock = |all, lock| Lock {
        car,
        owner: None,
        all,
        lock,
    };
    dispatch(&mut session, lock(false, true)).unwrap();
    assert!(session.gameplay_tick.lockpick.is_none());
    assert!(!session.indicators().unwrap().is_shown(INDF_THIEF));
    dispatch(&mut session, lock(false, true)).unwrap();
    dispatch(&mut session, lock(true, true)).unwrap();
    dispatch(
        &mut session,
        MustSteal {
            car,
            enabled: false,
        },
    )
    .unwrap();
    let locked = world(&session).car(car).unwrap();
    assert_eq!(locked.car_lock_count(), Some(2));
    assert_eq!(locked.vehicle_lock_count(), Some(1));
    assert!(locked.vehicle_locked());
    assert_eq!(session.car_entry_prompt(car), None);
    assert!(!session.tick_gameplay(16, &interact).unwrap().in_car);
    assert!(session.gameplay_tick.lockpick.is_none());
    dispatch(&mut session, MustSteal { car, enabled: true }).unwrap();
    dispatch(&mut session, lock(false, false)).unwrap();
    dispatch(&mut session, lock(true, false)).unwrap();
    assert!(!world(&session).car(car).unwrap().vehicle_locked());
    assert_eq!(session.find_nearest_boardable_car(nearby), None);
    dispatch(&mut session, lock(false, false)).unwrap();
    assert_eq!(
        session.find_nearest_boardable_car(nearby),
        Some((car, frame))
    );

    assert_eq!(world(&session).car(car).unwrap().must_steal(), Some(true));
    dispatch(
        &mut session,
        MustSteal {
            car,
            enabled: false,
        },
    )
    .unwrap();
    assert!(session.tick_gameplay(16, &interact).unwrap().in_car);
    assert!(world(&session)
        .human(player)
        .unwrap()
        .inventory()
        .system()
        .in_car());
    assert_eq!(session.load_save_progress.last_stolen, Some(0));
    assert_eq!(
        world(&session).car(car).unwrap().seat_owner(0),
        Some(player)
    );
    assert_eq!(world(&session).human(player).unwrap().seat(), 0);
    assert_eq!(session.using_object.objects().len(), 2);
    assert!(!session.tick_gameplay(16, &interact).unwrap().in_car);
    assert!(!world(&session)
        .human(player)
        .unwrap()
        .inventory()
        .system()
        .in_car());
    assert_eq!(world(&session).car(car).unwrap().seat_owner(0), None);
    assert_eq!(session.using_object.objects().len(), 3);
    finish(session, car);
}

#[test]
fn car_entry_uses_live_steal_permission_and_never_treats_saved_history_as_a_key() {
    use crate::human_actor::{HUMAN_ACTION_STAND, HUMAN_ACTION_STEAL};
    let fixture = TestFixture::new("vehicle-live-theft");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let pos = [10.0, 0.0, 20.0];
    let (player, player_frame) = spawn_dummy_actor(&mut session, scene, ACTOR_PLAYER, pos, FORWARD);
    session.game_inline.set_player(Some(player));
    let (car, frame) = install_car(&mut session, scene);
    let interact = GameplayInputState {
        enter_exit_car_pressed: true,
        ..Default::default()
    };
    assert_eq!(session.car_entry_prompt(car), Some("[E] Nastoupit do vozu"));
    // Even the first nearby car needs permission if a script sets its flag.
    dispatch(&mut session, MustSteal { car, enabled: true }).unwrap();
    assert!(session
        .interact_with_car(car, frame, Some(player), player_frame)
        .unwrap_err()
        .contains("database unavailable"));
    assert!(session.gameplay_tick.lockpick.is_none());
    install_theft_profile(&mut session, car, 4523);
    session.load_save_progress.steal_cars = 4;
    session.game_inline.set_cheats(0x40);
    session.police_init.apply_set_active(true, 0, false);
    session.police_init.add_person(player.identity(), None);
    session.gameplay_tick.unlocked_cars.push(car);
    assert!(!session.tick_gameplay(16, &interact).unwrap().in_car);
    assert!(session.gameplay_tick.interaction_prompt().is_none());
    assert!(session.gameplay_tick.lockpick.is_none());
    assert!(!session.indicators().unwrap().is_shown(INDF_THIEF));
    assert!(!session
        .police_init
        .has_car_steal_flag_for_human(player.identity()));
    assert_eq!(session.load_save_progress.last_stolen, None);
    assert_eq!(world(&session).car(car).unwrap().must_steal(), Some(true));

    session
        .game_inline
        .set_cheats(crate::game_mission_core::GAMEF_STEAL_ALL);
    assert!(!session.tick_gameplay(16, &interact).unwrap().in_car);
    assert_eq!(session.gameplay_tick.lockpick.unwrap().duration_ms, 4523);
    let actor = world(&session).human(player).unwrap();
    assert_eq!(actor.action_state(), HUMAN_ACTION_STEAL);
    assert_eq!(actor.runtime.stealing_car, Some(car));
    assert_eq!(actor.runtime.action_time, 4507);
    assert!(!actor.inventory().system().in_car());
    assert!(session
        .police_init
        .has_car_steal_flag_for_human(player.identity()));
    assert_eq!(
        session
            .police_init
            .car_steal_time_for_human(player.identity()),
        0
    );
    let progress = 1.0_f32 - 4507.0_f32 / 4523.0_f32;
    assert_eq!(session.gameplay_tick.lockpick_progress(), Some(progress));
    assert_eq!(session.load_save_progress.steal_cars, 4);
    dispatch(&mut session, ShowDamage { car, show: true }).unwrap();
    dispatch(&mut session, SwitchShowEnergy { car, selector: 2 }).unwrap();
    assert_eq!(session.gameplay_tick.lockpick_progress(), Some(progress));
    assert!(session.indicators().unwrap().is_shown(INDF_THIEF));

    // An intervening script can unlock the same door. It cancels the human
    // action without entering or clearing an unrelated lock owner.
    dispatch(
        &mut session,
        MustSteal {
            car,
            enabled: false,
        },
    )
    .unwrap();
    assert!(session.gameplay_tick.lockpick.is_none());
    assert!(!session.indicators().unwrap().is_shown(INDF_THIEF));
    assert!(!session
        .police_init
        .has_car_steal_flag_for_human(player.identity()));
    let actor = world(&session).human(player).unwrap();
    assert_eq!(actor.action_state(), HUMAN_ACTION_STAND);
    assert_eq!(actor.runtime.stealing_car, None);
    assert_eq!(actor.car(), None);
    session.game_inline.set_cheats(0);
    session.car_database.close();
    assert!(session.tick_gameplay(16, &interact).unwrap().in_car);
    assert_eq!(session.load_save_progress.last_stolen, Some(0));
    finish(session, car);
}

#[test]
fn muststeal_checks_actor_identity_and_requires_a_real_seat_even_with_steal_all() {
    let fixture = TestFixture::new("vehicle-theft-no-seat");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let pos = [0.0, 0.0, 0.0];
    let (player, player_frame) = spawn_dummy_actor(&mut session, scene, ACTOR_PLAYER, pos, FORWARD);
    let (car, frame) = spawn_dummy_actor(&mut session, scene, ACTOR_CAR, [1.0, 0.0, 0.0], FORWARD);
    session.game_inline.set_player(Some(player));
    dispatch(
        &mut session,
        MustSteal {
            car: player,
            enabled: true,
        },
    )
    .unwrap();
    let stale = ActorReferenceId::from_existing(car.identity());
    assert!(dispatch(
        &mut session,
        MustSteal {
            car: stale,
            enabled: true
        }
    )
    .unwrap_err()
    .contains("StaleActor"));
    assert_eq!(world(&session).car(car).unwrap().must_steal(), Some(false));
    install_theft_profile(&mut session, car, 2200);
    session
        .game_inline
        .set_cheats(crate::game_mission_core::GAMEF_STEAL_ALL);
    assert_eq!(session.car_entry_prompt(car), None);
    assert!(!session
        .interact_with_car(car, frame, Some(player), player_frame)
        .unwrap());
    assert!(session.gameplay_tick.lockpick.is_none());
    assert_eq!(session.gameplay_tick.in_car, None);
    assert_eq!(world(&session).car(car).unwrap().must_steal(), Some(true));
    assert_eq!(
        world(&session).human(player).unwrap().runtime.stealing_car,
        None
    );
    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn car_theft_uses_signed_database_times_and_cancels_when_the_target_frame_changes() {
    let fixture = TestFixture::new("vehicle-theft-time");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (player, player_frame) = spawn_dummy_actor(
        &mut session,
        scene,
        ACTOR_PLAYER,
        [10.0, 0.0, 20.0],
        FORWARD,
    );
    session.game_inline.set_player(Some(player));
    let (car, frame) = install_car(&mut session, scene);
    for (time, duration) in [(0, 2000), (2001, 2001), (30001, 30000), (u32::MAX, 2000)] {
        install_theft_profile(&mut session, car, time);
        assert!(!session
            .interact_with_car(car, frame, Some(player), player_frame)
            .unwrap());
        assert_eq!(
            session.gameplay_tick.lockpick.unwrap().duration_ms,
            duration
        );
        session.cancel_lockpick();
        assert_eq!(world(&session).car(car).unwrap().must_steal(), Some(true));
        session.car_database.close();
    }
    install_theft_profile(&mut session, car, 2000);
    assert!(!session
        .interact_with_car(car, frame, Some(player), player_frame)
        .unwrap());
    let original = world(&session).state(car).unwrap().frame;
    let other = world(&session).state(player).unwrap().frame;
    world_mut(&mut session).base_state_mut_for_test(car).frame = other;
    let health = session.gameplay_tick.combat.player_health;
    session
        .tick_lockpick(
            2000,
            &GameplayInputState::default(),
            Some(player),
            Some(player_frame),
            health,
        )
        .unwrap();
    assert!(session.gameplay_tick.lockpick.is_none());
    assert_eq!(
        world(&session).human(player).unwrap().runtime.stealing_car,
        None
    );
    assert_eq!(world(&session).car(car).unwrap().must_steal(), Some(true));
    world_mut(&mut session).base_state_mut_for_test(car).frame = original;
    world_mut(&mut session).set_actor_dead(car, true).unwrap();
    assert!(!session.script_allows_boarding(car));
    assert_eq!(session.find_nearest_boardable_car([10.0, 0.0, 20.0]), None);
    finish(session, car);
}

#[test]
fn forced_seat_interrupts_theft_without_unlocking_or_recording_entry() {
    let fixture = TestFixture::new("vehicle-steal-force");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (player, player_frame) = spawn_dummy_actor(
        &mut session,
        scene,
        ACTOR_PLAYER,
        [10.0, 0.0, 20.0],
        FORWARD,
    );
    session.game_inline.set_player(Some(player));
    session.police_init.apply_set_active(true, 0, false);
    session.police_init.add_person(player.identity(), None);
    let (car, frame) = install_car(&mut session, scene);
    install_theft_profile(&mut session, car, 2200);
    session
        .interact_with_car(car, frame, Some(player), player_frame)
        .unwrap();
    assert!(session.gameplay_tick.lockpick.is_some());
    dispatch(
        &mut session,
        ForceSeat {
            human: Some(player),
            car: Some(car),
            seat: 0,
        },
    )
    .unwrap();
    let owner = world(&session).human(player).unwrap();
    assert_eq!(owner.runtime.stealing_car, None);
    assert_eq!(owner.action_state(), HUMAN_ACTION_CAR);
    assert!(owner.inventory().system().in_car());
    assert_eq!(world(&session).car(car).unwrap().must_steal(), Some(true));
    assert_eq!(session.load_save_progress.last_stolen, None);
    assert!(session.gameplay_tick.lockpick.is_none());
    assert!(!session.indicators().unwrap().is_shown(INDF_THIEF));
    assert!(!session
        .police_init
        .has_car_steal_flag_for_human(player.identity()));
    finish(session, car);
}

#[test]
fn car_inventory_exit_reinserts_the_car_slot_and_preserves_earlier_pending_drops() {
    use crate::game_definition_tables::{GameDefinitionTables, ITEM_DEFINITION_STRIDE};
    use crate::inventory_system::{GameItem, INVENTORY_POCKETS, ITEMF_NO_MERGE, ITEMF_WEAPON};
    let fixture = TestFixture::new("vehicle-inventory-exit");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (player, _) = spawn_dummy_actor(
        &mut session,
        scene,
        ACTOR_PLAYER,
        [10.0, 0.0, 20.0],
        FORWARD,
    );
    session.game_inline.set_player(Some(player));
    let (car, _) = install_car(&mut session, scene);
    let force = ForceSeat {
        human: Some(player),
        car: Some(car),
        seat: 0,
    };
    dispatch(&mut session, force).unwrap();
    let weapon = GameItem::new(1, 4, 7);
    *world_mut(&mut session)
        .human_mut(player)
        .unwrap()
        .inventory_mut()
        .system_mut()
        .car_item_mut() = weapon;
    let error = session.leave_car_inventory(player).unwrap_err();
    assert!(error.contains("item table unavailable"));
    let inventory = world(&session).human(player).unwrap().inventory().system();
    assert!(inventory.in_car());
    assert_eq!(inventory.car_item(), &weapon);
    let mut records = vec![0; ITEM_DEFINITION_STRIDE * 3];
    for index in 1..=2 {
        let pos = index * ITEM_DEFINITION_STRIDE + 0x20;
        records[pos..pos + 4].copy_from_slice(&(ITEMF_WEAPON | ITEMF_NO_MERGE).to_le_bytes());
    }
    session.definition_tables = GameDefinitionTables::with_item_table_for_test(records, 3);
    let pending = GameItem::new(2, 1, 0);
    let (inventory, drops) = world_mut(&mut session)
        .human_mut(player)
        .unwrap()
        .inventory_mut()
        .script_slots_and_drops();
    drops.push(pending);
    *inventory.right_hand_mut() = GameItem::new(2, 2, 0);
    for index in 0..INVENTORY_POCKETS {
        *inventory.pocket_mut(index).unwrap() = GameItem::new(2, 3, 0);
    }
    session.leave_gameplay_seat(Some(player)).unwrap();
    let owner = world(&session).human(player).unwrap().inventory();
    assert!(!owner.system().in_car());
    assert_eq!(owner.system().right_hand(), &weapon);
    assert_eq!(owner.pending_script_drops(), &[pending]);
    dispatch(&mut session, force).unwrap();
    let owner = world(&session).human(player).unwrap().inventory();
    assert_eq!(owner.system().car_item().id, 0);
    assert_eq!(owner.system().right_hand(), &weapon);
    assert_eq!(owner.pending_script_drops(), &[pending]);
    session.definition_tables.unload().unwrap();
    finish(session, car);
}

#[test]
fn horn_brakes_and_headlights_follow_the_live_driver_and_input_lock() {
    let fixture = TestFixture::new("vehicle-driver-controls");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (player, _) = spawn_dummy_actor(
        &mut session,
        scene,
        ACTOR_PLAYER,
        [10.0, 0.0, 20.0],
        FORWARD,
    );
    session.game_inline.set_player(Some(player));
    session.game_inline.set_night_mission(false);
    let (car, _) = install_car(&mut session, scene);
    let force = |seat| ForceSeat {
        human: Some(player),
        car: Some(car),
        seat,
    };
    let input = GameplayInputState {
        horn_pressed: true,
        toggle_headlights: true,
        handbrake: true,
        backward: 0.875,
        ..Default::default()
    };
    let mut window = GameplayAudioBridge::default();
    let mut press = |session: &mut MissionLoadSession, accepted: bool| {
        let report = session.tick_gameplay(16, &input).unwrap();
        assert!(report.in_car && report.audio_input.in_car);
        assert_eq!(
            world(session).player(player).unwrap().runtime.horn,
            accepted
        );
        assert_eq!(report.audio_input.horn_pressed, accepted);
        assert_eq!(report.audio_input.handbrake, accepted);
        assert_eq!(
            report.audio_input.brake_input,
            if accepted { input.backward } else { 0.0 }
        );
        let cues = window.evaluate_cues(&report.audio_input);
        assert_eq!(cues.horn_active, accepted);
        assert_eq!(cues.horn_gain > 0.0, accepted);
        report
    };

    dispatch(&mut session, force(1)).unwrap();
    let passenger = press(&mut session, false);
    assert!(!passenger.audio_input.engine_running);
    assert_eq!(session.player_driven_car(), None);
    assert!(!session.headlights_active());
    dispatch(&mut session, force(0)).unwrap();
    let driver = press(&mut session, true);
    assert!(driver.audio_input.engine_running);
    assert_eq!(session.player_driven_car(), Some(car));
    assert!(session.headlights_active());
    let saved = session.capture_binary_save_snapshot("freeride", &[]);
    assert!(saved.car.unwrap().headlights_on);

    let vehicle_lock = |lock| Lock {
        car,
        owner: None,
        all: true,
        lock,
    };
    dispatch(&mut session, vehicle_lock(true)).unwrap();
    assert!(!press(&mut session, false).audio_input.engine_running);
    assert_eq!(session.player_driven_car(), Some(car));
    assert!(session.headlights_active());
    dispatch(&mut session, vehicle_lock(false)).unwrap();

    world_mut(&mut session)
        .player_mut(player)
        .unwrap()
        .set_controls_locked(true);
    press(&mut session, false);
    assert!(session.headlights_active());
    world_mut(&mut session)
        .player_mut(player)
        .unwrap()
        .set_controls_locked(false);
    press(&mut session, true);
    assert!(!session.headlights_active());
    session.apply_binary_save_snapshot(&saved).unwrap();
    assert_eq!(session.player_driven_car(), Some(car));
    assert!(session.headlights_active());

    // A seat transfer revokes the old manual setting even in the same car.
    dispatch(&mut session, force(1)).unwrap();
    assert!(!session.headlights_active());
    assert!(session
        .gameplay_tick
        .city_tick
        .headlights_override
        .is_none());
    press(&mut session, false);
    assert!(session
        .gameplay_tick
        .city_tick
        .headlights_override
        .is_none());
    dispatch(&mut session, force(0)).unwrap();
    assert!(!session.headlights_active());
    press(&mut session, true);
    assert!(session.headlights_active());

    // Neither a one-sided claim nor a recycled actor identity grants control.
    world_mut(&mut session)
        .car_mut(car)
        .unwrap()
        .release_seat(player);
    assert_eq!(session.player_driven_car(), None);
    assert!(!session.headlights_active());
    dispatch(&mut session, force(0)).unwrap();
    let stale = ActorReferenceId::from_existing(car.identity());
    session.gameplay_tick.city_tick.headlights_override = Some((stale, true));
    assert!(!session.headlights_active());
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert!(session
        .gameplay_tick
        .city_tick
        .headlights_override
        .is_none());
    finish(session, car);
}

#[test]
fn forced_driver_respects_carry_and_seat_guards_and_releases_a_previous_claim() {
    let fixture = TestFixture::new("vehicle-driver");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (player, frame) = spawn_dummy_actor(
        &mut session,
        scene,
        ACTOR_PLAYER,
        [10.0, 0.0, 20.0],
        FORWARD,
    );
    let (other, _) = spawn_dummy_actor(
        &mut session,
        scene,
        ACTOR_ENTITY,
        [10.0, 0.0, 21.0],
        FORWARD,
    );
    session.game_inline.set_player(Some(player));
    let (car, car_frame) = install_car(&mut session, scene);
    let force = |human, seat| ForceSeat {
        human: Some(human),
        car: Some(car),
        seat,
    };
    for seat in [-1, 2] {
        dispatch(&mut session, force(player, seat)).unwrap();
    }
    world_mut(&mut session)
        .human_mut(player)
        .unwrap()
        .set_carrying_box(true);
    assert!(!session.script_allows_boarding(car));
    dispatch(&mut session, force(player, 0)).unwrap();
    world_mut(&mut session)
        .human_mut(player)
        .unwrap()
        .set_carrying_box(false);
    assert_eq!(session.gameplay_tick.in_car, None);
    assert_eq!(world(&session).car(car).unwrap().seat_owner(0), None);
    assert!(!world(&session)
        .human(player)
        .unwrap()
        .inventory()
        .system()
        .in_car());
    dispatch(&mut session, force(player, 1)).unwrap();
    assert!(world(&session)
        .human(player)
        .unwrap()
        .inventory()
        .system()
        .in_car());
    dispatch(&mut session, force(player, 0)).unwrap();
    assert!(dispatch(&mut session, force(other, 0)).is_err());
    assert_eq!(world(&session).human(other).unwrap().car(), None);
    assert_eq!(world(&session).car(car).unwrap().seat_owner(1), None);
    assert_eq!(
        world(&session).car(car).unwrap().seat_owner(0),
        Some(player)
    );
    assert_eq!(session.arena.frame_local_position(frame).unwrap(), SEATS[0]);
    assert_eq!(session.indicators().unwrap().radar_player_car(), Some(car));

    let drive = GameplayInputState {
        forward: 1.0,
        ..Default::default()
    };
    for _ in 0..25 {
        session.tick_gameplay(50, &drive).unwrap();
    }
    let speed = session.gameplay_tick.car_speed_mps;
    assert!(speed > 4.0, "driver speed {speed}");
    assert_eq!(world(&session).car_speed(car).unwrap(), Some(speed));
    dispatch(&mut session, DestroyMotor { car, enabled: true }).unwrap();
    session.tick_gameplay(50, &drive).unwrap();
    assert!(session.gameplay_tick.car_speed_mps < speed);
    let state = world_mut(&mut session).car_mut(car).unwrap();
    assert!(state.destroy_motor_brakes(1.0).unwrap());
    assert!(!state.destroy_motor_brakes(0.99).unwrap());
    assert!(!state.destroy_motor_brakes(4.0).unwrap());
    assert!(state.destroy_motor_brakes(4.01).unwrap());
    dispatch(
        &mut session,
        Lock {
            car,
            owner: None,
            all: true,
            lock: true,
        },
    )
    .unwrap();
    let position = session.arena.frame_world_position(car_frame).unwrap();
    session.tick_gameplay(50, &drive).unwrap();
    assert_eq!(
        session.arena.frame_world_position(car_frame).unwrap(),
        position
    );
    assert_eq!(world(&session).car_speed(car).unwrap(), Some(0.0));
    finish(session, car);
}

#[test]
fn forced_seat_transfer_stops_only_the_car_that_lost_its_driver() {
    let fixture = TestFixture::new("vehicle-driver-transfer");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (player, _) = spawn_dummy_actor(&mut session, scene, ACTOR_PLAYER, [0.; 3], FORWARD);
    let (driver, _) = spawn_dummy_actor(&mut session, scene, ACTOR_ENTITY, [2., 0., 0.], FORWARD);
    session.game_inline.set_player(Some(player));
    let (first, _) = install_car(&mut session, scene);
    let (second, _) = spawn_dummy_actor(&mut session, scene, ACTOR_CAR, [40., 0., 20.], FORWARD);
    let (vehicle, services) = world_mut(&mut session)
        .car_and_services_mut(second)
        .unwrap();
    vehicle.set_test_seats(services, &SEATS);
    session.car_game_init_in_session(scene, second).unwrap();
    let force = |human, car, seat| ForceSeat {
        human: Some(human),
        car: Some(car),
        seat,
    };
    for (car, speed, power) in [(first, -4., -0.75), (second, 7., 0.5)] {
        let vehicle = world_mut(&mut session).car_mut(car).unwrap();
        vehicle.set_drive_motion(speed, FORWARD).unwrap();
        vehicle.publish_drive_power(power).unwrap();
    }
    dispatch(&mut session, force(player, first, 0)).unwrap();
    dispatch(&mut session, force(driver, second, 0)).unwrap();
    // Reasserting the current seat or refusing an occupied destination
    // must not release the source or change either drivetrain.
    dispatch(&mut session, force(player, first, 0)).unwrap();
    assert!(dispatch(&mut session, force(player, second, 0)).is_err());
    assert_eq!(session.player_driven_car(), Some(first));
    let source = world(&session).car(first).unwrap();
    assert_eq!(source.script_speed_mps(), -4.);
    assert_eq!(source.test_applied_throttles(), [0., 0.75]);

    dispatch(&mut session, force(player, second, 1)).unwrap();
    assert!(session.player_is_passenger());
    assert_eq!(session.gameplay_tick.car_speed_mps, 7.);
    let source = world(&session).car(first).unwrap();
    assert_eq!(source.seat_owner(0), None);
    assert_eq!(source.script_speed_mps(), 0.);
    assert_eq!(source.test_applied_throttles(), [0.; 2]);
    dispatch(&mut session, force(player, first, 0)).unwrap();
    let occupied = world(&session).car(second).unwrap();
    assert_eq!(occupied.seat_owner(0), Some(driver));
    assert_eq!(occupied.seat_owner(1), None);
    assert_eq!(occupied.script_speed_mps(), 7.);
    assert_eq!(occupied.test_applied_throttles(), [0.5, 0.]);

    // Moving to a passenger seat in the same car also gives up the wheel.
    let drive = GameplayInputState {
        forward: 1.,
        ..Default::default()
    };
    session.tick_gameplay(50, &drive).unwrap();
    assert!(session.gameplay_tick.car_speed_mps > 0.);
    assert!(world(&session)
        .car(first)
        .unwrap()
        .drive_power_applied()
        .unwrap());
    dispatch(&mut session, force(player, first, 1)).unwrap();
    assert_eq!(session.script_human_seat(player), Some(1));
    assert_eq!(session.gameplay_tick.car_speed_mps, 0.);
    assert_eq!(session.gameplay_tick.vehicle_drive.speed_mps, 0.);
    let source = world(&session).car(first).unwrap();
    assert_eq!(source.script_speed_mps(), 0.);
    assert_eq!(source.test_applied_throttles(), [0.; 2]);
    session.release_gameplay_tick_host().unwrap();
    assert_eq!(world(&session).car(second).unwrap().seat_owner(0), None);
    session.car_game_done_in_session(second).unwrap();
    let (vehicle, services) = world_mut(&mut session)
        .car_and_services_mut(second)
        .unwrap();
    vehicle.set_test_seats(services, &[]);
    finish(session, first);
}

#[test]
fn set_axis_replaces_the_car_override_without_changing_live_detail_flags() {
    let fixture = TestFixture::new("vehicle-axis");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (player, _) = spawn_dummy_actor(&mut session, scene, ACTOR_PLAYER, [0.0; 3], FORWARD);
    let (car, _) = install_car(&mut session, scene);
    let state = world_mut(&mut session).car_mut(car).unwrap();
    state.set_axis(-1).unwrap();
    state.set_detail_flags(0x800).unwrap();
    dispatch(&mut session, SetAxis { car: player }).unwrap();
    let stale = ActorReferenceId::from_existing(car.identity());
    assert!(dispatch(&mut session, SetAxis { car: stale })
        .unwrap_err()
        .contains("StaleActor"));
    assert_eq!(world(&session).car(car).unwrap().axis(), Some(-1));
    dispatch(&mut session, SetAxis { car }).unwrap();
    let state = world(&session).car(car).unwrap();
    assert_eq!(state.axis(), Some(1));
    assert_eq!(state.detail_flags(), Some(0x800));
    finish(session, car);
}

#[test]
fn display_commands_distinguish_wrong_type_stale_and_dead_cars() {
    let fixture = TestFixture::new("vehicle-display");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (player, _) = spawn_dummy_actor(&mut session, scene, ACTOR_PLAYER, [0.0; 3], FORWARD);
    let (car, _) = install_car(&mut session, scene);
    let commands = |car| {
        [
            ShowDamage { car, show: true },
            SwitchShowEnergy {
                car,
                selector: i32::MIN,
            },
        ]
    };
    for command in commands(player) {
        dispatch(&mut session, command).unwrap();
    }
    for command in commands(ActorReferenceId::from_existing(car.identity())) {
        assert!(dispatch(&mut session, command)
            .unwrap_err()
            .contains("StaleActor"));
    }
    let state = world(&session).car(car).unwrap();
    assert_eq!(state.is_show_damage(), Ok(false));
    assert_eq!(state.show_energy_selector(), Ok(3));
    world_mut(&mut session).set_actor_dead(car, true).unwrap();
    for command in commands(car) {
        dispatch(&mut session, command).unwrap();
    }
    let (state, services) = world_mut(&mut session).car_and_services_mut(car).unwrap();
    assert_eq!(state.is_show_damage(), Ok(true));
    assert_eq!(state.show_energy_selector(), Ok(i32::MIN));
    assert_eq!(state.show_car_energy(services, true), Ok(0.0));
    assert_eq!(state.show_car_energy(services, false), Ok(1.0));
    assert!(!session
        .indicators()
        .unwrap()
        .is_shown(crate::indicators::INDF_CAR_DAMAGE));
    finish(session, car);
}

#[test]
fn net_direct_car_explosion_keeps_the_effects_without_a_damage_event() {
    let fixture = TestFixture::new("vehicle-direct-explosion");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (car, frame) = install_car(&mut session, scene);
    let center = session.arena.frame_world_position(frame).unwrap();
    session.game_inline.set_player_pos(center);
    let before = session.gameplay_tick.combat.player_health;
    session
        .gameplay_tick
        .combat_targets
        .push(crate::combat_gameplay::CombatTarget {
            id: 17,
            pos_xz: [center[0], center[2]],
            radius_m: 0.3,
            health: 100,
        });
    world_mut(&mut session)
        .state_mut_inner(car)
        .unwrap()
        .set_net_direct(true);
    dispatch(&mut session, Explosion { car }).unwrap();
    assert!(world(&session).state(car).unwrap().get_dead());
    assert_eq!(session.gameplay_tick.vehicle_health(frame), 0.0);
    // The later change must not reissue the blast when the script repeats.
    assert!(!session.take_script_blast_alert());
    world_mut(&mut session)
        .state_mut_inner(car)
        .unwrap()
        .set_net_direct(false);
    dispatch(&mut session, Explosion { car }).unwrap();
    assert_eq!(session.take_vehicle_explosion_audio_trigger(), Some(center));
    assert_eq!(session.take_vehicle_explosion_audio_trigger(), None);
    let fx = &session.gameplay_tick.grenade_explosions;
    assert_eq!(fx.explosions.len(), 1);
    assert_eq!(fx.explosions[0].pos, center);
    assert_eq!(
        (fx.explosions[0].radius_m, fx.explosions[0].power),
        (10.0, 200.0)
    );
    assert!(!fx.smoke_trails.is_empty());
    let mut events = Vec::new();
    for _ in 0..2 {
        session
            .tick_vehicle_damage(16, center, &mut events)
            .unwrap();
        assert!(events.is_empty());
        assert_eq!(session.gameplay_tick.combat.player_health, before);
        assert_eq!(session.gameplay_tick.combat_targets[0].health, 100);
    }
    finish(session, car);
}

#[test]
fn explosion_disables_the_correct_car_and_publishes_one_alert_without_a_second_hit() {
    let fixture = TestFixture::new("vehicle-explosion");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (car, frame) = install_car(&mut session, scene);
    let center = session.arena.frame_world_position(frame).unwrap();
    session.game_inline.set_player_pos(center);
    let before = session.gameplay_tick.combat.player_health;
    dispatch(&mut session, Explosion { car }).unwrap();
    let health = session.gameplay_tick.combat.player_health;
    assert!(health < before);
    assert!(world(&session).state(car).unwrap().get_dead());
    assert_eq!(session.gameplay_tick.vehicle_health(frame), 0.0);
    assert!(session.gameplay_tick.vehicle_disabled(frame));
    assert!(session.using_object.objects().is_empty());
    assert_eq!(session.find_nearest_boardable_car(center), None);
    dispatch(&mut session, Explosion { car }).unwrap();
    assert_eq!(session.gameplay_tick.combat.player_health, health);
    assert_eq!(session.take_vehicle_explosion_audio_trigger(), Some(center));
    assert_eq!(session.take_vehicle_explosion_audio_trigger(), None);
    let mut events = Vec::new();
    session
        .tick_vehicle_damage(16, center, &mut events)
        .unwrap();
    session
        .tick_vehicle_damage(16, center, &mut events)
        .unwrap();
    assert!(events.is_empty());
    assert!(session.take_script_blast_alert());
    assert!(!session.take_script_blast_alert());
    assert_eq!(
        session.gameplay_tick.grenade_explosions.explosions[0].pos,
        center
    );
    assert_eq!(session.gameplay_tick.combat.player_health, health);
    finish(session, car);
}
