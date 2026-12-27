// Real scene, actor, vehicle, menu and VM owners on a synthetic installation.
use super::*;
use crate::actor_world::{get_frame_actor, ACTSTATE_NONE};
use crate::frame_transform::FrameKey;
use crate::game_collision::DynamicCollisionGrid;
use crate::mission_load_session::game_tick::script_actions::tests as scene_actors;
use crate::mission_scene_loading::FrameActorBufferEntry;
use crate::model_loading::ModelKey;

fn marker(s: &mut MissionLoadSession, scene: SceneKey, name: &[u8], pos: [f32; 3]) -> FrameKey {
    let primary = s.arena.scene_primary_sector(scene).unwrap().frame();
    let frame = s.arena.create_dummy_frame().unwrap();
    s.arena.set_frame_name(frame, Some(name)).unwrap();
    s.arena.set_frame_position(frame, pos).unwrap();
    s.arena.link_frame(frame, Some(primary), 0).unwrap();
    s.arena.scene_add_frame(scene, frame).unwrap();
    s.arena.release(frame).unwrap();
    frame
}

fn grid(s: &mut MissionLoadSession) {
    s.collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -100.,
            min_z: -100.,
            cell_size_x: 10.,
            cell_size_z: 10.,
            width: 20,
            height: 20,
        });
}

fn saloon(
    s: &mut MissionLoadSession,
    scene: SceneKey,
    seats: bool,
    body: Option<&ScriptTestFixture>,
) -> (ActorReferenceId, FrameKey) {
    let actor = install_saloon(s, scene);
    let world = &mut s.loader.as_mut().unwrap().content.actors.world;
    let frame = FrameKey(world.state(actor).unwrap().frame.unwrap().identity());
    let (car, services) = world.car_and_services_mut(actor).unwrap();
    if seats {
        car.set_test_seats(services, &scene_actors::SEATS);
    }
    car.set_test_roadworthy_powertrain();
    if let Some(fixture) = body {
        use crate::mission_load_session::game_tick::tests::{
            four_ds_with_material, mesh_frame_bytes,
        };
        // LinkTo and SetOn invalidate cached hierarchy bounds. Give the
        // synthetic vehicle real geometry with local max Z = 2 metres.
        let mesh = mesh_frame_bytes(
            0,
            [0.; 3],
            b"body",
            &[[-1., 0., -1.], [1., 0., -1.], [0., 1., 2.]],
            &[[0, 1, 2]],
            None,
        );
        fixture.write("Models/saloon02.4ds", &four_ds_with_material(&[mesh]));
        s.arena
            .open_original_static_model(ModelKey(frame), &s.installation, "Models\\saloon02.i3d")
            .unwrap();
    } else {
        s.arena
            .finish_original_model_open(ModelKey(frame), b"models\\saloon02.i3d")
            .unwrap();
    }
    s.car_game_init_in_session(scene, actor).unwrap();
    (actor, frame)
}

fn buffer_saloon(
    s: &mut MissionLoadSession,
    scene: SceneKey,
    body: Option<&ScriptTestFixture>,
) -> (ActorReferenceId, FrameKey) {
    let (actor, frame) = saloon(s, scene, true, body);
    let world = &mut s.loader.as_mut().unwrap().content.actors.world;
    assert!(world.unload_actor(Some(actor)));
    world
        .set_actor_act_state(
            actor,
            ACTSTATE_NONE,
            Some(s.game_inline.act_state_changed_mut()),
        )
        .unwrap();
    world.set_actor_dead(actor, true).unwrap();
    let car = world.car_mut(actor).unwrap();
    car.set_script_speed_mps(10.);
    car.start_drive_engine().unwrap();
    car.set_break_motor(true);
    s.arena.set_frame_on(frame, 0).unwrap();
    s.frame_actor_buffer.push(FrameActorBufferEntry {
        actor: Some(FrameKey(actor.identity())),
        frame,
        name: b"SaLoOn02.i3d".to_vec(),
        release_frame: false,
    });
    (actor, frame)
}

#[test]
fn garage_init_parks_sparse_duplicates_after_the_arriving_car_without_a_second_corner() {
    let (fixture, mut s, scene) = garage_fixture(
        "garage-init-buffer",
        b"garage_show\ngarage_addlaststolen",
        b"",
    );
    grid(&mut s);
    let mut roster = GarageRoster::default();
    for index in [1, 4, 9, 23] {
        roster.cars[index] = 0x0200_0001;
    }
    roster.shown_cars[12] = 2;
    s.restore_garage_roster(roster);
    let arriving = install_saloon(&mut s, scene);
    s.bind_incoming_garage_car(1, roster.cars[1], arriving)
        .unwrap();
    s.remember_entered_car(arriving).unwrap();
    let (older, first_frame) = buffer_saloon(&mut s, scene, Some(&fixture));
    let (newer, last_frame) = buffer_saloon(&mut s, scene, Some(&fixture));
    // Find by number, even with holes and reverse creation order. Neither
    // the bound slot nor a missing park marker can shift an occupied car.
    marker(&mut s, scene, b"park25", [25., 0., 0.]);
    marker(&mut s, scene, b"park24", [24., 0., 1.]);
    let turn = marker(&mut s, scene, b"park10", [10., 0., 3.]);
    s.arena.set_frame_direction(turn, [1., 0., 0.], 0.).unwrap();
    marker(&mut s, scene, b"park01", [1., 0., 1.]);
    marker(&mut s, scene, b"watercity.oblast_garaze_a", [0.; 3]);
    start(&mut s);
    assert!(s.garage_result_flags().show_results && s.garage_result_flags().add_last_stolen);
    s.player_hud_for_init().unwrap();
    assert_eq!(s.garage_result_flags(), GarageResultFlags::default());
    assert_eq!(s.load_save_progress().last_stolen, Some(0));
    assert_eq!(s.garage_slot_actor(1), Some(arriving));
    assert_eq!(s.garage_slot_actor(23), None);
    assert!(s.frame_actor_buffer.is_empty());
    assert_eq!(s.garage_roster(), roster);
    for (actor, frame, slot, pos) in [
        (newer, last_frame, 4, [12., 0., 3.]),
        (older, first_frame, 9, [24., 0., 3.]),
    ] {
        assert_eq!(s.garage_slot_actor(slot), Some(actor));
        let world = &s.loader().unwrap().content.actors.world;
        let state = world.state(actor).unwrap();
        assert!(
            state
                .pos()
                .into_iter()
                .zip(pos)
                .all(|(a, b)| (a - b).abs() < 1e-5),
            "{:?}",
            state.pos()
        );
        assert!(!state.get_dead());
        assert_eq!(
            s.arena.frame_name_or_empty(frame).unwrap(),
            format!("g_car_{slot}").as_bytes()
        );
        assert!(s.arena.graph.frame_is_on(frame).unwrap());
        let record = get_frame_actor(&s.arena, frame).unwrap().unwrap();
        assert_eq!(s.arena.actor_data_record(record).unwrap(), Some(actor));
        let car = world.car(actor).unwrap();
        assert!(!car.session_handles().deactivated);
        assert!(car.session_handles().calm_report.is_some());
        assert!(!car.session_handles().using_objects.is_empty());
        assert_eq!(car.enter_protect_flag(), Some(false));
        assert_eq!(car.script_speed_mps(), 0.);
        assert!(!car.break_motor() && !car.drive_engine_on().unwrap());
    }
    s.garage_game_init().unwrap();
    assert_eq!(s.actor_lists.inactive_actors, [newer, older]);
    let radar: Vec<_> = s
        .indicators()
        .unwrap()
        .radar_cars()
        .iter()
        .map(|row| (row.car, row.color))
        .collect();
    assert_eq!(radar, [(newer, 0xffc0_c0c0), (older, 0xffc0_c0c0)]);
    for actor in [older, newer] {
        scene_actors::remove_car(&mut s, actor);
    }
    finish(s, MissionScriptTickState::new());
}

#[test]
fn garage_init_defers_race_unlocks_until_done_and_only_for_live_slots() {
    let (fixture, mut s, scene) = garage_fixture(
        "garage-init-race-unlock",
        b"dim_flt 1",
        b"commandblock 1\ngarage_show\nchange_mission \"destination\",\"\",0\ncommandblock 0",
    );
    grid(&mut s);
    let mut expected = s.garage_roster();
    assert_eq!(expected.race_cars, 1);
    expected.cars[4] = 0x0200_0001;
    expected.cars[5] = 2;
    expected.shown_cars[5] = 2;
    s.restore_garage_roster(expected);
    // Build the mission list before late parking adds the inactive car.
    // Otherwise the first tick sees an existing list without the caller.
    // mafia-re 2a0d9f5 game/mission/game.cpp:575-595,955-959.
    start(&mut s);
    s.rebuild_actor_lists_from_mission().unwrap();
    assert_eq!(s.actor_lists.active_actors.len(), 1);
    let (car, _) = buffer_saloon(&mut s, scene, Some(&fixture));
    marker(&mut s, scene, b"oblast_garaze_a", [0.; 3]);
    marker(&mut s, scene, b"park00", [7., 0., 0.]);
    s.player_hud_for_init().unwrap();
    assert_eq!(s.garage_slot_actor(4), Some(car));
    assert_eq!(s.garage_slot_actor(5), None);
    assert_eq!(s.garage_roster(), expected);
    assert!(s.garage_summary().is_none());
    assert!(s.pending_mission_change().is_none());

    // The test model has no level table to supply the motor and gearbox
    // maxima during Reset. Give only the parked car a usable powertrain.
    let world = &mut s.loader.as_mut().unwrap().content.actors.world;
    world.car_mut(car).unwrap().set_test_roadworthy_powertrain();
    let mut scripts = MissionScriptTickState::new();
    let report = tick_mission_scripts_in_gameplay(&mut s, &mut scripts, 16).unwrap();
    assert_eq!(report.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    assert_eq!(report.entity_programs_ticked, 1);
    assert!(s.game_inline.mission_passed());
    // mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:3150-3173, GAME 0x60ca41.
    // The stored coupe has no parking spot and cannot contribute its 0x20.
    expected.race_cars |= 0x10;
    assert_eq!(s.garage_roster(), expected);
    assert_eq!(s.garage_slot_actor(4), None);
    assert_eq!(s.indicators().unwrap().radar_car_count(), 0);
    let changes = s.garage_summary().unwrap();
    assert_eq!(changes.added, [expected.cars[4]]);
    assert!(changes.removed.is_empty());
    s.finish_garage_summary();
    assert!(s.garage_summary().is_none());
    let change = s.capture_mission_change().unwrap().unwrap();
    assert_eq!(change.target(), "destination");
    expected.shown_cars = expected.cars;
    assert_eq!(s.garage_roster(), expected);
    scene_actors::remove_car(&mut s, car);
    finish(s, scripts);
}

#[test]
fn garage_init_needs_the_first_corner_and_never_replays_an_interrupted_creation() {
    let (fixture, mut s, scene) = garage_fixture("garage-init-error", b"garage_show", b"");
    grid(&mut s);
    let (car, _) = buffer_saloon(&mut s, scene, Some(&fixture));
    s.load_save_progress.garage.slots[2].car = 0x0200_0001;
    s.load_save_progress.garage.slots[3].car = 9;
    marker(&mut s, scene, b"park00", [3., 0., 0.]);
    marker(&mut s, scene, b"park01", [7., 0., 0.]);
    marker(&mut s, scene, b"oblast_garaze_b", [0.; 3]);
    s.garage_game_init().unwrap();
    assert_eq!(s.garage_slot_actor(2), None);
    assert_eq!(s.frame_actor_buffer.len(), 1);
    marker(&mut s, scene, b"oblast_garaze_a", [0.; 3]);
    assert!(s.garage_game_init().unwrap_err().contains("slot 3"));
    assert_eq!(s.garage_slot_actor(2), Some(car));
    assert_eq!(s.garage_slot_actor(3), None);
    assert_eq!(s.garage_roster().cars[3], 9);
    s.load_save_progress.garage.slots[3].car = 0;
    assert_eq!(
        s.garage_game_init().unwrap_err(),
        "interrupted GarageGameInit"
    );
    assert_eq!(s.actor_lists.inactive_actors, [car]);
    assert_eq!(s.indicators().unwrap().radar_car_count(), 1);
    scene_actors::remove_car(&mut s, car);
    finish(s, MissionScriptTickState::new());
}

#[test]
fn garage_init_releases_a_rejected_model_and_consumes_only_its_parking_place() {
    let (fixture, mut s, scene) = garage_fixture("garage-init-rejected", b"garage_show", b"");
    // The first model has no visual bounds. The next has geometry but no
    // vehicle components, so it reaches C_car::Init and returns false.
    fixture.write("Models/COUPE00.4ds", &four_ds(&[dummy_frame(b"part")]));
    fixture.write("Models/COUPE01.4ds", &scene_actors::cover_mesh());
    grid(&mut s);
    let (car, _) = buffer_saloon(&mut s, scene, Some(&fixture));
    let before = s
        .loader()
        .unwrap()
        .content
        .actors
        .world
        .owned_actor_references()
        .count();
    s.load_save_progress.garage.slots[4].car = 2;
    s.load_save_progress.garage.slots[5].car = 0x0100_0002;
    s.load_save_progress.garage.slots[7].car = 0x0200_0001;
    marker(&mut s, scene, b"oblast_garaze_a", [0.; 3]);
    marker(&mut s, scene, b"park00", [3., 0., 0.]);
    marker(&mut s, scene, b"park01", [5., 0., 0.]);
    marker(&mut s, scene, b"park06", [7., 0., 0.]);
    s.garage_game_init().unwrap();
    assert_eq!(
        s.caches.model_open_progress().unwrap().model_open_result,
        Some(0)
    );
    assert_eq!(s.garage_slot_actor(4), None);
    assert_eq!(s.garage_roster().cars[4], 2);
    assert_eq!(s.garage_slot_actor(5), None);
    assert_eq!(s.garage_roster().cars[5], 0x0100_0002);
    assert_eq!(s.garage_slot_actor(7), Some(car));
    let world = &s.loader().unwrap().content.actors.world;
    assert_eq!(world.owned_actor_references().count(), before);
    assert_eq!(world.state(car).unwrap().pos(), [7., 0., 2.]);
    assert_eq!(s.actor_lists.inactive_actors, [car]);
    scene_actors::remove_car(&mut s, car);
    finish(s, MissionScriptTickState::new());
}

#[test]
fn garage_init_never_positions_a_buffered_car_from_empty_bounds() {
    let (_fixture, mut s, scene) = garage_fixture("garage-init-empty", b"garage_show", b"");
    grid(&mut s);
    let (car, frame) = buffer_saloon(&mut s, scene, None);
    let before = s.arena.frame_world_position(frame).unwrap();
    s.load_save_progress.garage.slots[4].car = 0x0200_0001;
    marker(&mut s, scene, b"oblast_garaze_a", [0.; 3]);
    marker(&mut s, scene, b"park00", [7., 0., 0.]);
    assert_eq!(
        s.garage_game_init().unwrap_err(),
        "buffered garage car has no valid hierarchy bounds"
    );
    assert_eq!(s.arena.frame_world_position(frame).unwrap(), before);
    assert_eq!(s.garage_slot_actor(4), None);
    assert!(s.actor_lists.inactive_actors.is_empty());
    assert_eq!(s.indicators().unwrap().radar_car_count(), 0);
    scene_actors::remove_car(&mut s, car);
    finish(s, MissionScriptTickState::new());
}

#[test]
fn garage_manager_marks_and_unmarks_then_retires_only_the_selected_owners() {
    use crate::car_database::CarDetailsRecord;
    let (fixture, mut s, scene) = garage_fixture(
        "garage-manager-commit",
        b"garage_enablesteal b",
        b"commandblock 1\ndim_act 2\nfindactor 0,\"sedan\"\nfindactor 1,\"visitor\"\n\
          garage_carmanager\ngarage_show\ncommandblock 0",
    );
    let mut details = [CarDetailsRecord::default(); 2];
    details[1].color_names = [500, 501, 502, 503, 504];
    fixture.write(
        "tables/carcyclopedia.def",
        &details
            .iter()
            .flat_map(|row| row.to_bytes())
            .collect::<Vec<_>>(),
    );
    grid(&mut s);
    let (owned, owned_frame) = saloon(&mut s, scene, false, None);
    let (guest, guest_frame) = saloon(&mut s, scene, true, None);
    s.arena
        .set_frame_name(guest_frame, Some(b"visitor"))
        .unwrap();
    s.load_save_progress.garage.slots[2].car = 0x0200_0001;
    s.load_save_progress.garage.shown_cars[2] = 0x0200_0001;
    s.bind_incoming_garage_car(2, 0x0200_0001, owned).unwrap();
    s.remember_entered_car(owned).unwrap();
    s.gameplay_tick.unlocked_cars.extend([owned, guest]);
    for frame in [
        Some(owned_frame),
        None,
        Some(guest_frame),
        Some(owned_frame),
    ] {
        s.fires.push(crate::game_inter_city::FireEntry {
            pos: [0.; 3],
            frame: frame.map(|key| s.arena.lookup_reference(key)),
            life: 1000,
            range_sq: 4.,
            damage: 1.,
            timer: Default::default(),
            sound: None,
            hurts: false,
            particle: 0,
        });
    }
    let hud = s.indicators.as_mut().unwrap();
    hud.radar_add_car(Some(owned), 1);
    hud.radar_add_car(Some(guest), 2);
    let mut scripts = MissionScriptTickState::new();
    let tick = tick_mission_scripts_in_gameplay(&mut s, &mut scripts, 16).unwrap();
    assert_eq!(tick.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    let before = s.garage_roster();
    let request = s.garage_manager_request().unwrap().clone();
    assert_eq!(request.cars.len(), 2);
    assert_eq!(request.cars[0].actor, Some(owned));
    assert_eq!(request.cars[1].actor, Some(guest));
    assert_eq!(request.cars[1].slot, None);
    assert_eq!(s.garage_manager_variants().unwrap(), [502, 502]);
    assert!(!s.car_database().details_loaded());
    let owner = request.owner.unwrap();
    let registers = |s: &MissionLoadSession| {
        let entity = s
            .loader()
            .unwrap()
            .content
            .actors
            .world
            .entity(owner)
            .unwrap();
        let fields = &entity.program().unwrap().runtime().unwrap().fields;
        [fields.get_actor_reg(0), fields.get_actor_reg(1)]
    };
    assert_eq!(registers(&s), [Some(owned), Some(guest)]);
    assert!(s.toggle_garage_manager_car(2).is_err());
    s.toggle_garage_manager_car(0).unwrap();
    assert!(s.garage_manager_request().unwrap().marked(0));
    s.toggle_garage_manager_car(0).unwrap();
    assert_eq!(s.garage_manager_request(), Some(&request));
    s.toggle_garage_manager_car(1).unwrap();
    s.toggle_garage_manager_car(0).unwrap();
    assert_eq!(s.garage_roster(), before);
    assert!(s.garage_summary().is_none());
    assert_eq!(registers(&s), [Some(owned), Some(guest)]);
    // DestroyCar erases every occurrence. Keep a scene-owned model around
    // to check the frame slot and visibility after GameDone restores it.
    s.actor_lists.active_actors.push(owned);
    s.actor_lists.inactive_actors.extend([owned, owned]);
    s.close_garage_manager().unwrap();
    assert!(s.close_garage_manager().is_err());
    assert_eq!(registers(&s), [None, None]);
    assert_eq!(s.garage_roster().cars[2], 0);
    assert_eq!(s.garage_roster().shown_cars, before.shown_cars);
    assert_eq!(s.garage_slot_actor(2), None);
    assert_eq!(s.load_save_progress().last_stolen, None);
    assert!(s.gameplay_tick.unlocked_cars.is_empty());
    assert_eq!(s.fires.len(), 1);
    assert_eq!(s.fires.fires()[0].frame, None);
    assert!(!s.actor_lists.active_actors.contains(&owned));
    assert!(!s.actor_lists.inactive_actors.contains(&owned));
    let world = &s.loader().unwrap().content.actors.world;
    assert!(world.car(owned).is_err());
    assert!(get_frame_actor(&s.arena, owned_frame).unwrap().is_none());
    assert!(!s.arena.graph.frame_is_on(owned_frame).unwrap());
    assert!(!s.arena.graph.frame_is_on(guest_frame).unwrap());
    assert_eq!(world.state(guest).unwrap().act_state(), ACTSTATE_NONE);
    let car = world.car(guest).unwrap();
    assert!(car.game_init_entered() && car.session_handles().deactivated);
    assert!(car.session_handles().using_objects.is_empty());
    let hud = s.indicators().unwrap();
    assert_eq!(hud.radar_car_count(), 1);
    assert_eq!(hud.radar_cars()[0].car, guest);
    assert_eq!(hud.fade_color(), 0xffff_ffff);
    assert!(!hud.fade_in_out_get_state());
    synchronize_actor_lists(&mut s);
    assert!(!s.actor_lists.active_actors.contains(&guest));
    assert!(!s.actor_lists.inactive_actors.contains(&guest));
    let tick = tick_mission_scripts_in_gameplay(&mut s, &mut scripts, 16).unwrap();
    assert_eq!(tick.total_isolated_actors, 0, "{:?}", scripts.frontiers);
    assert_eq!(s.garage_summary().unwrap().removed, [0x0200_0001]);
    assert!(s.garage_manager_request().is_none());
    scene_actors::remove_car(&mut s, guest);
    finish(s, scripts);
}

#[test]
fn garage_manager_protects_the_script_car_and_rechecks_every_seat_at_confirmation() {
    let (_fixture, mut s, scene) = garage_fixture(
        "garage-manager-occupants",
        b"dim_act 1\nfindactor 0,\"protected\"\ngarage_nezahazuj 0\ngarage_carmanager\ngarage_enablesteal c",
        b"",
    );
    let (with_rider, _) = scene_actors::add_car(&mut s, scene, [1., 0., 0.]);
    let rider = scene_actors::add_player(&mut s, scene, [2., 0., 0.]);
    let protected = actor_with_frame(&mut s, scene, ACTOR_CAR, b"protected");
    for (index, actor) in [(2, protected), (6, with_rider)] {
        s.load_save_progress.garage.slots[index].car = 1;
        s.bind_incoming_garage_car(index, 1, actor).unwrap();
    }
    s.load_save_progress.garage.slots[7].car = 2;
    start(&mut s);
    let first = s.garage_manager_request().unwrap().clone();
    assert_eq!(first.protected_car, Some(protected));
    assert_eq!(first.cars.len(), 3);
    assert!(first.protected(&first.cars[0]));
    s.toggle_garage_manager_car(0).unwrap();
    let world = &mut s.loader.as_mut().unwrap().content.actors.world;
    world
        .car_mut(with_rider)
        .unwrap()
        .claim_seat(2, rider)
        .unwrap();
    assert!(s.garage_manager_occupied(&first.cars[1]).unwrap());
    s.toggle_garage_manager_car(1).unwrap();
    assert_eq!(s.garage_manager_request(), Some(&first));
    let world = &mut s.loader.as_mut().unwrap().content.actors.world;
    world.car_mut(with_rider).unwrap().release_seat(rider);
    s.toggle_garage_manager_car(1).unwrap();
    s.toggle_garage_manager_car(2).unwrap();
    let pending = s.garage_manager_request().unwrap();
    assert!(pending.marked(1) && pending.marked(2));
    let world = &mut s.loader.as_mut().unwrap().content.actors.world;
    world
        .car_mut(with_rider)
        .unwrap()
        .claim_seat(1, rider)
        .unwrap();
    s.close_garage_manager().unwrap();
    assert_eq!(s.garage_slot_actor(2), Some(protected));
    assert_eq!(s.garage_slot_actor(6), Some(with_rider));
    assert_eq!(s.garage_roster().cars[7], 0);
    assert_eq!(s.garage_roster().steal_cars, 4);
    let world = &mut s.loader.as_mut().unwrap().content.actors.world;
    let car = world.car_mut(with_rider).unwrap();
    assert_eq!(car.seat_owner(1), Some(rider));
    assert!(!car.session_handles().deactivated);
    car.release_seat(rider);
    scene_actors::remove_car(&mut s, with_rider);
    finish(s, MissionScriptTickState::new());
}

#[test]
fn garage_manager_disables_a_null_match_and_does_not_fade_when_nothing_was_marked() {
    let (_fixture, mut s, _) = garage_fixture(
        "garage-manager-no-actor",
        b"garage_addcaridx 2\ngarage_carmanager\ngarage_show",
        b"",
    );
    start(&mut s);
    let first = s.garage_manager_request().unwrap().clone();
    assert_eq!(first.protected_car, None);
    assert!(first.protected(&first.cars[0]));
    let hud = s.indicators.as_mut().unwrap();
    hud.fade_in_out(false, 0, 0x1234);
    s.toggle_garage_manager_car(0).unwrap();
    assert_eq!(s.garage_manager_request(), Some(&first));
    s.close_garage_manager().unwrap();
    assert_eq!(s.indicators().unwrap().fade_color(), 0x1234);
    assert_eq!(s.garage_summary().unwrap().added, [2]);
    finish(s, MissionScriptTickState::new());
}

#[test]
fn garage_manager_failed_removal_keeps_its_prefix_and_cannot_replay_the_callbacks() {
    let (_fixture, mut s, scene) = garage_fixture(
        "garage-manager-error",
        b"garage_carmanager\ngarage_show",
        b"",
    );
    let first = install_saloon(&mut s, scene);
    let last = install_saloon(&mut s, scene);
    for (index, actor) in [(0, first), (1, last)] {
        s.load_save_progress.garage.slots[index].car = 1;
        s.bind_incoming_garage_car(index, 1, actor).unwrap();
    }
    start(&mut s);
    s.toggle_garage_manager_car(1).unwrap();
    s.toggle_garage_manager_car(0).unwrap();
    let world = &mut s.loader.as_mut().unwrap().content.actors.world;
    let frame = world.base_state_mut_for_test(first).frame.take();
    assert!(s.close_garage_manager().is_err());
    assert!(s.garage_manager_request().is_none());
    assert!(s.close_garage_manager().is_err());
    assert_eq!(&s.garage_roster().cars[..2], &[1, 0]);
    assert!(s.garage_summary().is_none());
    let world = &mut s.loader.as_mut().unwrap().content.actors.world;
    assert!(world.car(last).is_err());
    world.base_state_mut_for_test(first).frame = frame;
    finish(s, MissionScriptTickState::new());
}
