use super::*;
use crate::frame_transform::FrameKey;
use crate::mission_load_session::game_tick::transition::Request;
use crate::model_loading::ModelKey;

fn live_car(
    session: &mut MissionLoadSession,
    scene: SceneKey,
    file: &[u8],
    pos: [f32; 3],
    police: bool,
) -> (ActorReferenceId, FrameKey) {
    let actor = install_saloon(session, scene);
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    world.base_state_mut_for_test(actor).set_pos(pos);
    let frame = FrameKey(world.state(actor).unwrap().frame.unwrap().identity());
    let car = world.car_mut(actor).unwrap();
    car.set_test_roadworthy_powertrain();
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
    storage.write_word(base + 0x4c4, 0).unwrap();
    storage.write_byte(base + 0x2042, u8::from(police)).unwrap();
    session
        .arena
        .finish_original_model_open(ModelKey(frame), file)
        .unwrap();
    (actor, frame)
}

fn end(session: &mut MissionLoadSession) {
    session.game_inline.set_mission_end(1);
    session.game_inline.set_mission_passed(true);
    session.update_mission_garage().unwrap();
}

#[test]
fn garage_show_collects_the_last_driver_entry_before_change_and_transfers_only_values() {
    use crate::car_database::CarDetailsRecord;

    let (fixture, mut session, scene) = garage_fixture(
        "garage-done-last",
        b"garage_enablesteal b",
        b"commandblock 1\ngarage_show\nchange_mission \"destination\",\"\",0\ncommandblock 0",
    );
    let (car, frame) = live_car(
        &mut session,
        scene,
        b"models\\SALOON02.i3d",
        [120., 0., -4.],
        false,
    );
    session
        .arena
        .set_frame_name(frame, Some(b"nesahat"))
        .unwrap();
    session.arena.set_frame_on(frame, 0).unwrap();
    let mut details = [CarDetailsRecord::default(); 2];
    details[1].color_names = [500, 501, 502, 503, 504];
    let bytes: Vec<_> = details.iter().flat_map(|row| row.to_bytes()).collect();
    fixture.write("tables/carcyclopedia.def", &bytes);
    session.remember_entered_car(car).unwrap();
    assert_eq!(session.load_save_progress().last_stolen, Some(0));
    assert_eq!(session.garage_roster().cars[0], 0);
    let mut scripts = MissionScriptTickState::new();
    let tick = tick_mission_scripts_in_gameplay(&mut session, &mut scripts, 16).unwrap();
    assert_eq!(tick.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    let change = session.capture_mission_change().unwrap().unwrap();
    assert_eq!(change.target(), "destination");
    let diff = session.garage_summary().unwrap();
    // Model variant 2, despite the script car's color 3 and level 7.
    assert_eq!(diff.added, [0x0200_0001]);
    assert_eq!(session.garage_end_name(0), Some((0x0200_0001, 502)));
    assert!(!session.car_database().details_loaded());
    assert!(diff.removed.is_empty());
    assert_eq!(session.garage_roster().shown_cars[0], 0);
    assert_eq!(session.garage_slot_actor(0), None);
    assert_eq!(session.garage_roster().race_cars, 0x11);
    session.update_mission_garage().unwrap();
    assert_eq!(session.garage_summary(), Some(diff));
    session.finish_garage_summary();
    session.update_mission_garage().unwrap();
    session.finish_garage_summary();
    let roster = session.garage_roster();
    assert_eq!(roster.steal_cars, 2);
    assert_eq!(&roster.cars[..2], &[0x0200_0001, 0]);
    assert_eq!(roster.shown_cars, roster.cars);
    assert_eq!(session.garage_result_flags(), GarageResultFlags::default());
    assert_eq!(session.garage_end_name(0), None);
    assert_eq!(session.load_save_progress().last_stolen, None);
    assert!(session.garage_summary().is_none());
    finish(session, scripts);

    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut next = MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
    next.stage_mission_change("destination", change).unwrap();
    next.stage_garage_roster(roster).unwrap();
    next.reset_mission_numbers_for_new_mission().unwrap();
    next.save_game_new_game_for_new_mission().unwrap();
    next.adopt_load_save_profile(ProfileFileIntake::NoProfileFile)
        .unwrap();
    assert_eq!(next.garage_roster(), roster);
    assert_eq!(next.load_save_progress().garage.slots[0].actor, None);
    assert_eq!(next.load_save_progress().last_stolen, None);
    next.discard_terminal().unwrap();
}

#[test]
fn garage_box_uses_actor_xz_and_active_order_and_deduplicates_by_actor() {
    let (_fixture, mut s, scene) = garage_fixture("garage-done-box", b"garage_show", b"");
    let primary = s.arena.scene_primary_sector(scene).unwrap().frame();
    for (name, pos) in [
        (b"watercity.oblast_garaze_a".as_slice(), [4., 0., -2.]),
        (b"oblast_garaze_b".as_slice(), [-3., 0., 1.]),
    ] {
        let marker = s.arena.create_dummy_frame().unwrap();
        s.arena.set_frame_name(marker, Some(name)).unwrap();
        s.arena.set_frame_position(marker, pos).unwrap();
        s.arena.link_frame(marker, Some(primary), 0).unwrap();
        s.arena.scene_add_frame(scene, marker).unwrap();
        s.arena.release(marker).unwrap();
    }
    let file = b"saloon01.i3d";
    let (a, _) = live_car(&mut s, scene, file, [4., 99., -2.], false);
    let (b, _) = live_car(&mut s, scene, b"coupe04.i3d", [-3., -15., 1.], false);
    let (c, _) = live_car(&mut s, scene, file, [0.; 3], false);
    let (outside, _) = live_car(&mut s, scene, file, [4.1, 0., 0.], false);
    let (police, _) = live_car(&mut s, scene, file, [0.; 3], true);
    let (dead, _) = live_car(&mut s, scene, file, [0.; 3], false);
    let (engine, _) = live_car(&mut s, scene, file, [0.; 3], false);
    let (hidden, off) = live_car(&mut s, scene, file, [0.; 3], false);
    let (blocked, name) = live_car(&mut s, scene, file, [0.; 3], false);
    s.arena
        .set_frame_name(name, Some(b"taxi_nesahat_1"))
        .unwrap();
    s.arena.set_frame_on(off, 0).unwrap();
    let world = &mut s.loader.as_mut().unwrap().content.actors.world;
    world.base_state_mut_for_test(dead).set_dead(true);
    world.car_mut(engine).unwrap().set_test_motor_energy(0.);
    s.actor_lists
        .active_actors
        .extend([outside, police, hidden, a, dead]);
    s.actor_lists
        .inactive_actors
        .extend([blocked, engine, b, a, c]);
    s.remember_entered_car(a).unwrap();
    start(&mut s);
    assert!(s.garage_roster().cars.iter().all(|&id| id == 0));
    end(&mut s);
    let roster = s.garage_roster();
    assert_eq!(
        &roster.cars[..4],
        &[0x0100_0001, 0x0400_0002, 0x0100_0001, 0]
    );
    assert_eq!(roster.race_cars, 0x31);
    assert_eq!(s.garage_summary().unwrap().added, &roster.cars[..3]);
    s.finish_garage_summary();
    finish(s, MissionScriptTickState::new());
}

#[test]
fn garage_last_stolen_needs_a_gate_and_a_usable_non_police_car() {
    for (gate, police, dead, expected) in [
        (false, false, false, 0),
        (true, false, false, 1),
        (true, true, false, 0),
        (true, false, true, 0),
    ] {
        let command = if gate {
            b"garage_addlaststolen".as_slice()
        } else {
            b"garage_enablesteal a"
        };
        let (_fixture, mut s, scene) = garage_fixture("garage-done-gate", command, b"");
        let (car, _) = live_car(&mut s, scene, b"saloon00.i3d", [0.1, 0., 0.], police);
        s.actor_lists.active_actors.push(car);
        s.loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(car)
            .set_dead(dead);
        s.remember_entered_car(car).unwrap();
        start(&mut s);
        end(&mut s);
        assert_eq!(s.garage_roster().cars[0], expected);
        assert!(s.garage_summary().is_none());
        assert_eq!(s.garage_roster().shown_cars[0], 0);
        assert_eq!(s.load_save_progress().last_stolen, None);
        assert_eq!(s.garage_result_flags(), GarageResultFlags::default());
        finish(s, MissionScriptTickState::new());
    }
}

#[test]
fn garage_excludes_trucks_from_both_paths_and_racing_bugatti_only_from_last_stolen() {
    let (_fixture, mut s, scene) = garage_fixture("garage-done-index", b"garage_show", b"");
    let mut rows = vec![CarIndexRecord::default(); 0x3e];
    for (index, id) in [
        (0x2b, "RACE"),
        (0x39, "FLAT"),
        (0x3a, "COVER"),
        (0x3d, "TRUCK"),
    ] {
        rows[index].id[..id.len()].copy_from_slice(id.as_bytes());
        rows[index].race_cars = if index == 0x2b { 0x40 } else { 0x80 };
    }
    let bytes: Vec<_> = rows.iter().flat_map(|row| row.to_bytes()).collect();
    s.car_database = crate::car_database::CarDatabase::new();
    s.car_database
        .read_index_tables(|path| Ok((path == IndexTable::Cars.path()).then(|| bytes.clone())))
        .unwrap();
    for file in [
        b"flat00.i3d".as_slice(),
        b"cover00.i3d",
        b"truck00.i3d",
        b"race02.i3d",
    ] {
        let (car, _) = live_car(&mut s, scene, file, [0.; 3], false);
        s.actor_lists.active_actors.push(car);
    }
    let (last, _) = live_car(&mut s, scene, b"race01.i3d", [0.; 3], false);
    s.remember_entered_car(last).unwrap();
    start(&mut s);
    end(&mut s);
    assert_eq!(s.garage_summary().unwrap().added, [0x0200_002b]);
    assert_eq!(s.garage_roster().race_cars, 0x41);
    s.finish_garage_summary();
    finish(s, MissionScriptTickState::new());
}

#[test]
fn garage_bound_cars_detach_and_only_a_replacement_overwrites_an_unusable_descriptor() {
    for (dead, replace, expected) in [
        (false, true, [0x0300_0001, 2]),
        (true, true, [2, 0]),
        (true, false, [0x0300_0001, 0]),
    ] {
        let (_fixture, mut s, scene) = garage_fixture(
            "garage-done-bound",
            b"dim_act 1\nfindactor 0,\"sedan\"\ngarage_addcar 0\ngarage_show",
            b"",
        );
        let (car, _) = live_car(&mut s, scene, b"saloon02.i3d", [0.; 3], false);
        start(&mut s);
        assert_eq!(s.garage_slot_actor(0), Some(car));
        s.load_save_progress.garage.shown_cars[0] = 0x0300_0001;
        s.loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(car)
            .set_dead(dead);
        s.actor_lists.active_actors.extend([car, car]);
        s.actor_lists.inactive_actors.push(car);
        s.remember_entered_car(car).unwrap();
        if replace {
            let (new, _) = live_car(&mut s, scene, b"coupe00.i3d", [0.; 3], false);
            s.actor_lists.inactive_actors.push(new);
        }
        end(&mut s);
        assert_eq!(&s.garage_roster().cars[..2], &expected);
        assert!(s.garage_slot_actor(0).is_none());
        assert!(!s.actor_lists.active_actors().contains(&car));
        assert!(!s.actor_lists.inactive_actors().contains(&car));
        let diff = s.garage_summary().unwrap();
        assert_eq!(diff.added, if replace { vec![2] } else { vec![] });
        assert_eq!(
            diff.removed,
            if dead && replace {
                vec![0x0300_0001]
            } else {
                vec![]
            }
        );
        s.finish_garage_summary();
        finish(s, MissionScriptTickState::new());
    }
}

#[test]
fn garage_failure_waits_for_close_without_summary_or_a_transfer() {
    let (_fixture, mut s, scene) = garage_fixture(
        "garage-done-failure",
        b"garage_show",
        b"commandblock 1\nendofmission 0,987\nchange_mission \"wrong\",\"\",0\ncommandblock 0",
    );
    let (car, _) = live_car(&mut s, scene, b"saloon00.i3d", [12., 0., 0.], false);
    s.remember_entered_car(car).unwrap();
    s.game_initialized = true;
    s.indicators.as_mut().unwrap().fade_in_out(true, 0, 0);
    let mut scripts = MissionScriptTickState::new();
    tick_mission_scripts_in_gameplay(&mut s, &mut scripts, 16).unwrap();
    assert_eq!(s.mission_failure(), Some(987));
    assert!(s.garage_summary().is_none());
    assert_eq!(s.garage_roster().cars[0], 0);
    assert!(s.choose_failure_action(true));
    s.finish_failed_mission_garage().unwrap();
    assert_eq!(s.garage_roster().cars[0], 1);
    assert_eq!(s.garage_roster().shown_cars[0], 0);
    assert_eq!(s.garage_roster().race_cars, 0x11);
    assert!(s.garage_end_request().is_none());
    assert!(s.garage_summary().is_none());
    assert!(s.pending_mission_change().is_none());
    assert!(!s.campaign_finished());
    assert_eq!(s.load_save_progress().last_stolen, None);
    finish(s, scripts);
}

#[test]
fn garage_overflow_waits_for_each_choice_and_keeps_race_bits_for_a_discarded_car() {
    let (_fixture, mut s, scene) = garage_fixture("garage-done-overflow", b"garage_show", b"");
    let mut before = s.garage_roster();
    before.cars[..16].fill(2);
    before.shown_cars = before.cars;
    s.restore_garage_roster(before);
    let (car, _) = live_car(&mut s, scene, b"saloon00.i3d", [0.; 3], false);
    let (other, _) = live_car(&mut s, scene, b"unlisted00.i3d", [0.; 3], false);
    s.actor_lists.active_actors.extend([car, other]);
    start(&mut s);
    end(&mut s);
    // The short model identifies an otherwise nameless menu row only.
    // Race unlocks still use the file lookup's original index zero.
    let request = s.garage_end_request().unwrap();
    assert_eq!(request.cars.len(), 18);
    assert_eq!(request.cars[17].car, 0);
    assert_eq!(s.garage_end_name(17), Some((1, 0)));
    s.discard_garage_car(17).unwrap();
    assert_eq!(s.garage_end_request().unwrap().cars.len(), 17);
    assert_eq!(s.garage_end_name(17), None);
    assert!(!s.campaign_finished());
    assert_eq!(s.garage_roster().race_cars, 0x91);
    assert!(s.discard_garage_car(17).is_err());
    s.discard_garage_car(16).unwrap();
    s.update_mission_garage().unwrap();
    assert_eq!(s.garage_end_request().unwrap().cars.len(), 16);
    assert!(s.garage_summary().is_none());
    s.finish_garage_summary();
    assert!(s.garage_result_flags().show_results);
    s.discard_garage_car(6).unwrap();
    assert!(s.garage_end_request().is_none());
    assert!(s.discard_garage_car(0).is_err());
    assert!(s.campaign_finished());
    let diff = s.garage_summary().unwrap();
    assert_eq!(diff.removed, [2]);
    assert!(diff.added.is_empty());
    assert_eq!(s.garage_roster().cars[6], 0);
    assert_eq!(s.garage_roster().shown_cars[6], 2);
    assert_eq!(s.garage_roster().race_cars, 0x91);
    s.finish_garage_summary();
    assert_eq!(s.garage_roster().shown_cars[6], 0);
    finish(s, MissionScriptTickState::new());
}

fn depart_in_car(s: &mut MissionLoadSession, scene: SceneKey, car: ActorReferenceId) {
    let primary = s.arena.scene_primary_sector(scene).unwrap().frame();
    let model = s.arena.create_model().unwrap();
    let frame = model.root();
    s.arena
        .finish_original_model_open(model, b"player.4ds")
        .unwrap();
    s.arena.set_frame_name(frame, Some(b"player")).unwrap();
    s.arena.link_frame(frame, Some(primary), 0).unwrap();
    s.arena.scene_add_frame(scene, frame).unwrap();
    s.arena.release(frame).unwrap();
    let content = &mut s.loader.as_mut().unwrap().content;
    let player = content.create_mission_actor_for_test(ACTOR_PLAYER);
    let world = &mut content.actors.world;
    world.base_state_mut_for_test(player).frame = Some(s.arena.lookup_reference(frame));
    let (vehicle, services) = world.car_and_services_mut(car).unwrap();
    vehicle.set_test_seats(services, &[[0.; 3]]);
    vehicle.claim_seat(0, player).unwrap();
    assert!(world.human_mut(player).unwrap().apply_intern_use_car(car, 0, 1));
    s.game_inline.set_player(Some(player));
    s.gameplay_tick
        .request_mission_change(
            world,
            &mut s.arena,
            &mut s.game_inline,
            &mut s.mission_counters,
            Some(car),
            Request::new(b"destination", b"entry", 0.).unwrap(),
        )
        .unwrap();
    // CHANGE_MISSION captures the outgoing car before later seat writes.
    assert!(world.human_mut(player).unwrap().apply_intern_from_car(true, true));
    world.car_mut(car).unwrap().release_seat(player);
    s.update_mission_garage().unwrap();
}

fn release_departing_seat(s: &mut MissionLoadSession, car: ActorReferenceId) {
    let world = &mut s.loader.as_mut().unwrap().content.actors.world;
    let (vehicle, services) = world.car_and_services_mut(car).unwrap();
    vehicle.set_test_seats(services, &[]);
}

#[test]
fn garage_carried_actor_keeps_its_slot_and_cannot_be_discarded_even_when_unusable() {
    let (_fixture, mut s, scene) = garage_fixture(
        "garage-done-carry",
        b"dim_act 1\nfindactor 0,\"sedan\"\ngarage_addcar 0\ngarage_show",
        b"",
    );
    let mut before = s.garage_roster();
    before.cars[..15].fill(0x0300_0001);
    s.restore_garage_roster(before);
    let (car, _) = live_car(&mut s, scene, b"saloon02.i3d", [12., 0., 0.], false);
    start(&mut s);
    assert_eq!(s.garage_slot_actor(15), Some(car));
    s.loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .base_state_mut_for_test(car)
        .set_dead(true);
    depart_in_car(&mut s, scene, car);
    let choices = s.garage_end_request().unwrap();
    assert!(s.pending_mission_change().is_none());
    assert!(choices.protected(&choices.cars[15]));
    assert!(!choices.protected(&choices.cars[1]));
    s.discard_garage_car(15).unwrap();
    assert_eq!(s.garage_end_request().unwrap().cars.len(), 16);
    s.discard_garage_car(0).unwrap();
    assert_eq!(s.garage_slot_actor(15), Some(car));
    assert_eq!(s.garage_roster().cars[0], 0);
    s.finish_garage_summary();
    let change = s.capture_mission_change().unwrap().unwrap();
    release_departing_seat(&mut s, car);
    let roster = s.garage_roster();
    finish(s, MissionScriptTickState::new());

    let (_other, mut next, scene) = garage_fixture("garage-done-arrival", b"garage_show", b"");
    let actor = install_saloon(&mut next, scene);
    next.restore_garage_roster(roster);
    let (slot, word) = change.garage_slot().unwrap();
    assert_eq!((slot, word), (15, 0x0300_0001));
    assert!(next.bind_incoming_garage_car(slot, 2, actor).is_err());
    next.bind_incoming_garage_car(slot, word, actor).unwrap();
    assert_eq!(next.garage_slot_actor(15), Some(actor));
    assert!(next.garage_slot_actor(1).is_none());
    assert_eq!(next.load_save_progress().last_stolen, None);
    finish(next, MissionScriptTickState::new());
}

#[test]
fn garage_new_carried_car_fills_the_first_free_slot_with_no_show_menu() {
    let (_fixture, mut s, scene) =
        garage_fixture("garage-done-new-carry", b"garage_addlaststolen", b"");
    let mut before = s.garage_roster();
    before.cars[..16].fill(2);
    before.cars[4] = 0;
    s.restore_garage_roster(before);
    let (car, _) = live_car(&mut s, scene, b"saloon01.i3d", [10., 0., 0.], false);
    s.remember_entered_car(car).unwrap();
    start(&mut s);
    depart_in_car(&mut s, scene, car);
    assert!(s.garage_end_request().is_none());
    assert!(s.garage_summary().is_none());
    assert_eq!(s.garage_slot_actor(4), Some(car));
    assert_eq!(
        s.capture_mission_change().unwrap().unwrap().garage_slot(),
        Some((4, 0x0100_0001))
    );
    release_departing_seat(&mut s, car);
    assert_eq!(s.load_save_progress().last_stolen, None);
    finish(s, MissionScriptTickState::new());
}

#[test]
fn garage_global_end_runs_after_the_menu_continuation_and_before_the_first_tick() {
    let body = chunk(
        0xae50,
        &[
            program_record(b"GameInitStart", b"garage_carmanager\ngarage_show"),
            program_record(b"GameInitEnd", b"change_mission \"destination\",\"\",0"),
        ]
        .concat(),
    );
    let (_fixture, mut s, scene) = open_garage_scene("garage-done-global", &body);
    let (car, _) = live_car(&mut s, scene, b"saloon01.i3d", [10., 0., 0.], false);
    s.remember_entered_car(car).unwrap();
    start(&mut s);
    s.request_game_init_end().unwrap();
    assert!(s.garage_manager_request().is_some());
    assert_eq!(s.garage_roster().cars[0], 0);
    s.close_garage_manager().unwrap();
    assert_eq!(s.pending_mission_change().unwrap().target(), "destination");
    assert_eq!(s.garage_summary().unwrap().added, [0x0100_0001]);
    s.finish_garage_summary();
    finish(s, MissionScriptTickState::new());
}

#[test]
fn garage_end_of_mission_releases_a_bound_car_and_its_live_passenger() {
    use crate::mission_load_session::game_tick::script_actions::tests as scene_actors;

    let (_fixture, mut s, scene) = garage_fixture(
        "garage-done-rider",
        b"dim_act 2\nfindactor 0,\"sedan\"\ngetactiveplayer 1\nhuman_force_settocar 1,0,1\ngarage_show",
        b"commandblock 1\nendofmission 1,0\ncommandblock 0",
    );
    let (car, _) = scene_actors::add_car(&mut s, scene, [8., 0., 0.]);
    let player = scene_actors::add_player(&mut s, scene, [1., 0., 0.]);
    let world = &mut s.loader.as_mut().unwrap().content.actors.world;
    super::super::action_tests::make_live(world, player);
    world.base_state_mut_for_test(car).set_pos([8., 0., 0.]);
    world.car_mut(car).unwrap().set_test_roadworthy_powertrain();
    s.load_save_progress.garage.slots[2].car = 1;
    s.bind_incoming_garage_car(2, 1, car).unwrap();
    start(&mut s);
    assert_eq!(s.gameplay_tick.in_car, Some(car));
    let hud = s.indicators.as_mut().unwrap();
    hud.radar_add_car(Some(car), 0x112233);
    hud.fade_in_out(true, 0, 0);
    let mut scripts = MissionScriptTickState::new();
    let tick = tick_mission_scripts_in_gameplay(&mut s, &mut scripts, 16).unwrap();
    assert_eq!(tick.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    assert!(s.campaign_finished());
    assert!(s.pending_mission_change().is_none());
    let world = &s.loader().unwrap().content.actors.world;
    assert_eq!(world.human(player).unwrap().car(), None);
    assert_eq!(world.car(car).unwrap().seat_owner(1), None);
    assert_eq!(s.gameplay_tick.in_car, None);
    assert_eq!(s.indicators().unwrap().radar_car_count(), 0);
    assert_eq!(s.garage_slot_actor(2), None);
    assert_eq!(s.garage_summary().unwrap().added, [1]);
    s.finish_garage_summary();
    scene_actors::remove_car(&mut s, car);
    finish(s, scripts);
}

#[test]
fn garage_interrupted_collection_keeps_the_unlock_prefix_without_publishing_a_partial_diff() {
    let (_fixture, mut s, scene) = garage_fixture("garage-done-interrupt", b"garage_show", b"");
    let (first, _) = live_car(&mut s, scene, b"saloon00.i3d", [0.; 3], false);
    let (missing, _) = live_car(&mut s, scene, b"coupe00.i3d", [0.; 3], false);
    s.actor_lists.active_actors.extend([first, missing]);
    start(&mut s);
    let world = &mut s.loader.as_mut().unwrap().content.actors.world;
    let frame = world.base_state_mut_for_test(missing).frame.take();
    s.game_inline.set_mission_passed(true);
    s.game_inline.set_mission_end(1);
    let error = s.update_mission_garage().unwrap_err();
    assert!(error.contains("garage mission car has no frame"), "{error}");
    assert!(!s.campaign_finished());
    assert_eq!(s.garage_roster().race_cars, 0x11);
    assert_eq!(s.garage_roster().cars[0], 0);
    assert!(s.garage_summary().is_none());
    s.loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .base_state_mut_for_test(missing)
        .frame = frame;
    assert!(s
        .update_mission_garage()
        .unwrap_err()
        .contains("interrupted GarageGameDone"));
    assert_eq!(s.garage_roster().race_cars, 0x11);
    finish(s, MissionScriptTickState::new());
}
