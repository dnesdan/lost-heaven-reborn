//! Save/load and ordinary player entry over initialized vehicle and seat owners.
use super::*;
use crate::binary_savegame::{load_binary_slot, save_binary_slot, BinaryVehicleSlot};
use crate::combat_gameplay::VehicleCondition;
use crate::traffic_car_actor::TrafficCarElement;

fn press_e(session: &mut MissionLoadSession) -> bool {
    let input = GameplayInputState {
        enter_exit_car_pressed: true,
        ..Default::default()
    };
    session.tick_gameplay(16, &input).unwrap().in_car
}

fn install_driver(
    session: &mut MissionLoadSession,
    scene: SceneKey,
) -> (ActorReferenceId, ActorReferenceId, FrameKey) {
    let (player, _) = spawn_dummy_actor(session, scene, ACTOR_PLAYER, [10.0, 0.0, 20.0], FORWARD);
    session.game_inline.set_player(Some(player));
    let (car, frame) = install_car(session, scene);
    (player, car, frame)
}

fn install_pool_slot(
    session: &mut MissionLoadSession,
    scene: SceneKey,
) -> (ActorReferenceId, ActorReferenceId, FrameKey) {
    let (player, car, frame) = install_driver(session, scene);
    let state = world_mut(session).car_mut(car).unwrap();
    state.set_test_car_model(b"saloon");
    state.set_traffic_car(true).unwrap();
    session.car_set_enter_protect_in_session(car, true).unwrap();
    session.car_deactivate_in_session(car, 0).unwrap();
    session.arena.set_frame_on(frame, 0).unwrap();
    session
        .traffic_car_statics
        .v_elems_external
        .push(TrafficCarElement {
            frame: Some(frame),
            car: Some(car),
            ..Default::default()
        });
    let state = world(session).car(car).unwrap();
    assert!(state.session_handles().pool_entry_protection);
    assert_eq!(state.enter_protect_flag(), Some(true));
    (player, car, frame)
}

#[test]
fn stolen_traffic_car_restores_into_a_fresh_pool_and_allows_ordinary_reentry() {
    let fixture = TestFixture::new("traffic-theft-save");
    let (mut source, scene, _) = open_gameplay_test_session(&fixture);
    let (_, car, frame) = install_pool_slot(&mut source, scene);
    source.deploy_pooled_car_entry(car).unwrap();
    source.arena.set_frame_on(frame, 1).unwrap();
    install_theft_profile(&mut source, car, 2000);
    assert!(!press_e(&mut source));
    assert_eq!(source.gameplay_tick.lockpick.unwrap().duration_ms, 2000);
    for _ in 0..25 {
        source
            .tick_gameplay(83, &GameplayInputState::default())
            .unwrap();
    }
    assert!(source.gameplay_tick.lockpick.is_none());
    assert_eq!(world(&source).car(car).unwrap().must_steal(), Some(false));
    assert!(press_e(&mut source));
    let snapshot = source.capture_binary_save_snapshot("freeride", &[]);
    let saved = &snapshot.extensions.vehicles[0];
    assert_eq!(saved.slot, BinaryVehicleSlot::Traffic(0));
    assert_eq!(saved.condition, VehicleCondition::Running);
    assert!(saved.tracked && saved.unlocked);
    save_binary_slot(&fixture.0, 0, "Test", 1, &snapshot).unwrap();
    let snapshot = load_binary_slot(&fixture.0, 0, 1).unwrap();
    source.traffic_car_statics.v_elems_external.clear();
    finish(source, car);

    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (player, car, frame) = install_pool_slot(&mut session, scene);
    // The new pool starts locked and the profile has no permission to steal.
    world_mut(&mut session)
        .car_mut(car)
        .unwrap()
        .set_must_steal(true)
        .unwrap();
    session.load_save_progress.steal_cars = 0;
    session.apply_binary_save_snapshot(&snapshot).unwrap();
    let state = world(&session).car(car).unwrap();
    assert!(!state.session_handles().pool_entry_protection);
    assert_eq!(state.enter_protect_flag(), Some(false));
    assert_eq!(state.must_steal(), Some(false));
    assert_eq!(state.seat_owner(0), Some(player));
    assert_eq!(
        session.gameplay_tick.city_tick.commandeered_traffic_cars,
        [(0, car, frame)]
    );
    assert!(!press_e(&mut session));
    assert!(press_e(&mut session));
    assert!(session.gameplay_tick.lockpick.is_none());
    assert_eq!(session.script_human_seat(player), Some(0));

    // Repeated materialization must not lift a later scripted prohibition.
    assert!(!press_e(&mut session));
    install_theft_profile(&mut session, car, 2000);
    session.load_save_progress.steal_cars = 0;
    dispatch(
        &mut session,
        EnableUse {
            car,
            enabled: false,
        },
    )
    .unwrap();
    session
        .prepare_saved_traffic(&snapshot.extensions.vehicles, None)
        .unwrap();
    assert!(!press_e(&mut session));
    assert_eq!(
        world(&session).car(car).unwrap().enter_protect_flag(),
        Some(true)
    );
    dispatch(&mut session, EnableUse { car, enabled: true }).unwrap();
    assert_eq!(world(&session).car(car).unwrap().must_steal(), Some(true));
    assert!(!press_e(&mut session));
    assert!(session.gameplay_tick.lockpick.is_none());
    session.traffic_car_statics.v_elems_external.clear();
    finish(session, car);
}

#[test]
fn saved_forced_driver_does_not_unlock_traffic_or_deploy_a_mismatched_pool_model() {
    let fixture = TestFixture::new("traffic-forced-save");
    let (mut source, scene, _) = open_gameplay_test_session(&fixture);
    let (player, car, frame) = install_pool_slot(&mut source, scene);
    source.deploy_pooled_car_entry(car).unwrap();
    source.arena.set_frame_on(frame, 1).unwrap();
    dispatch(
        &mut source,
        ForceSeat {
            human: Some(player),
            car: Some(car),
            seat: 0,
        },
    )
    .unwrap();
    assert!(source.gameplay_tick.unlocked_cars.contains(&car));
    assert_eq!(world(&source).car(car).unwrap().must_steal(), Some(true));
    let snapshot = source.capture_binary_save_snapshot("freeride", &[]);
    let saved = &snapshot.extensions.vehicles[0];
    assert!(saved.tracked && !saved.unlocked);
    source.traffic_car_statics.v_elems_external.clear();
    finish(source, car);

    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (player, car, frame) = install_pool_slot(&mut session, scene);
    assert_eq!(world(&session).car(car).unwrap().must_steal(), Some(false));
    let mut mismatched = snapshot.clone();
    mismatched.extensions.vehicles[0].model_name = b"other".to_vec();
    session.apply_binary_save_snapshot(&mismatched).unwrap();
    let state = world(&session).car(car).unwrap();
    assert!(state.session_handles().pool_entry_protection);
    assert_eq!(state.enter_protect_flag(), Some(true));
    assert_eq!(state.seat_owner(0), None);
    assert!(!session.arena.graph.frame_is_on(frame).unwrap());
    assert!(session
        .gameplay_tick
        .city_tick
        .commandeered_traffic_cars
        .is_empty());

    session.apply_binary_save_snapshot(&snapshot).unwrap();
    let state = world(&session).car(car).unwrap();
    assert_eq!(state.seat_owner(0), Some(player));
    assert!(!state.session_handles().pool_entry_protection);
    assert_eq!(state.enter_protect_flag(), Some(false));
    assert_eq!(state.must_steal(), Some(true));
    session.traffic_car_statics.v_elems_external.clear();
    finish(session, car);
}

#[test]
fn driver_limiter_survives_exit_reentry_passenger_transfers_and_saved_reseating() {
    let fixture = TestFixture::new("vehicle-driver-limiter");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (player, car, _) = install_driver(&mut session, scene);
    let f5 = GameplayInputState {
        toggle_speed_limiter: true,
        ..Default::default()
    };
    let check = |session: &MissionLoadSession, preference, active| {
        assert_eq!(
            world(session).human(player).unwrap().speed_limiter(),
            preference
        );
        assert_eq!(session.gameplay_tick.speed_limiter_enabled, active);
        assert_eq!(
            session.indicators().unwrap().is_shown(INDF_SPEED_LIMITER),
            active
        );
        assert_eq!(
            session
                .capture_binary_save_snapshot("freeride", &[])
                .car
                .unwrap()
                .speed_limiter_on,
            preference
        );
    };
    // A profile may establish the preference before the scene's first tick.
    session.set_player_speed_limiter(true);
    check(&session, true, false);
    assert!(press_e(&mut session));
    check(&session, true, true);
    session.tick_gameplay(16, &f5).unwrap();
    check(&session, false, false);
    let off = session.capture_binary_save_snapshot("freeride", &[]);
    assert!(
        session
            .tick_gameplay(16, &f5)
            .unwrap()
            .speed_limiter_enabled
    );
    check(&session, true, true);
    let on = session.capture_binary_save_snapshot("freeride", &[]);
    assert!(!press_e(&mut session));
    check(&session, true, false);
    session.tick_gameplay(16, &f5).unwrap();
    check(&session, true, false);
    assert!(press_e(&mut session));
    check(&session, true, true);

    let force = |seat| ForceSeat {
        human: Some(player),
        car: Some(car),
        seat,
    };
    dispatch(&mut session, force(1)).unwrap();
    assert!(session.player_is_passenger());
    assert!(
        !session
            .tick_gameplay(16, &f5)
            .unwrap()
            .speed_limiter_enabled
    );
    check(&session, true, false);
    dispatch(&mut session, force(0)).unwrap();
    check(&session, true, true);

    // Both directions require a real seat transfer from the opposite preference.
    for (saved, enabled) in [(&off, false), (&on, true)] {
        assert!(!press_e(&mut session));
        check(&session, !enabled, false);
        session.apply_binary_save_snapshot(saved).unwrap();
        assert_eq!(session.script_human_seat(player), Some(0));
        check(&session, enabled, enabled);
        assert!(!press_e(&mut session));
        assert!(press_e(&mut session));
        check(&session, enabled, enabled);
    }
    finish(session, car);
}
