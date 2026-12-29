//! Installation QA. The VM owns the garage requests and scene changes.
//! The story run uses the actual starting car. Only the two cross-city
//! journeys use QA positioning, on foot at live mission sensors.
#![forbid(unsafe_code)]

use super::*;
use lhr_engine::mission_load_session::garage::GarageRoster;
use script_menu::MenuController;

const FINALE: &str = "mise03-salierykonec";
const FOURTH: &str = "mise04-saliery";
const LOAD: &str = "load mise03-salierykonec";
const BAR: &str = "prijezd k baru";
const WALK_MS: u32 = 48;
const SMASH: u32 = 3_960_001;
const RETURN: u32 = 3_960_002;

fn check_scripts(s: &MissionLoadSession) -> Result<(), String> {
    let g = s.gameplay_tick_state();
    let vm = &g.mission_scripts;
    if vm.global_init_frontier.is_some()
        || !vm.frontiers.is_empty()
        || vm.mission_end_status.is_some()
        || g.combat.game_over
    {
        return Err(format!(
            "tick {} init={:?} errors={:?} end={:?} game_over={}",
            vm.tick_count,
            vm.global_init_frontier,
            vm.frontiers,
            vm.mission_end_status,
            g.combat.game_over
        ));
    }
    Ok(())
}

fn run_finale(
    s: &mut MissionLoadSession,
    slot: usize,
    expected: &mut GarageRoster,
) -> Result<MenuController, String> {
    let parked = check_finale_parking(s, slot)?;
    let mut ui = MenuController::default();
    let mut saw_recording = false;
    assert!(!s.gameplay_tick_state().campaign_chapter.active);
    assert!(s.garage_summary().is_none());
    for _ in 0..300 {
        assert_eq!(s.garage_roster(), *expected);
        assert_eq!(s.garage_slot_actor(slot), Some(parked));
        let host = &s.gameplay_tick_state().cutscene_host;
        if host.is_playing() {
            assert_eq!(host.active_rep_name.as_deref(), Some("record03e.rep"));
            saw_recording = true;
        }
        step(s, false)?;
        check_scripts(s)?;
        if let Some(change) = s.pending_mission_change() {
            assert!(saw_recording && !s.gameplay_tick_state().cutscene_host.is_playing());
            assert!(change.target().eq_ignore_ascii_case(FOURTH));
            assert!(change.entry().is_none());
            assert_eq!(change.speed_kmh(), -1.0);
            // The live slot grants its race bits in GarageGameDone, before
            // the summary is acknowledged. GAME 0x60ca41, checked against
            // REA and mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:3150-3173.
            expected.race_cars |= s.car_database().get_car(expected.cars[slot]).race_cars;
            assert_eq!(s.garage_roster(), *expected);
            assert_eq!(s.garage_slot_actor(slot), None);
            let summary = s.garage_summary().ok_or("missing GARAGE_SHOW")?;
            ui.refresh(s);
            assert_eq!(ui.is_open(), summary.needs_menu());
            return Ok(ui);
        }
        ui.refresh(s);
        assert!(!ui.is_open(), "summary before a scene change");
    }
    Err(format!("finale stalled: {}", probe_state(s, &["animace"])))
}

fn check_car_row(s: &MissionLoadSession, row: &str, label: &str, car: u32) {
    let name = String::from_utf8_lossy(s.car_database().get_car_name(car));
    assert!(
        !name.is_empty() && row.starts_with(label) && row.ends_with(name.as_ref()),
        "{row}"
    );
}

fn check_parked_car(
    s: &MissionLoadSession,
    slot: usize,
) -> Result<lhr_engine::script_scheduler::ActorReferenceId, String> {
    let actor = s
        .garage_slot_actor(slot)
        .ok_or_else(|| format!("unbound garage slot {slot}"))?;
    assert_eq!(actor, scene_actor(s, &format!("g_car_{slot}"))?.0);
    let world = &s.loader().unwrap().content.actors.world;
    let frame = FrameKey(world.state(actor).unwrap().frame.unwrap().identity());
    let record = lhr_engine::actor_world::get_frame_actor(s.arena(), frame)?
        .ok_or("missing garage frame record")?;
    assert_eq!(s.arena().actor_data_record(record).unwrap(), Some(actor));
    assert!(lhr_engine::frame_transform::frame_is_on_flag(
        s.arena().state(frame).unwrap().flags
    ));
    let car = world.car(actor).unwrap();
    assert!(car.game_init_entered() && car.num_seats() > 0);
    assert_eq!(car.seat_owner(0), None);
    assert!(car.seat_enabled(0) && !car.session_handles().using_objects.is_empty());
    assert_eq!(car.must_steal(), Some(false));
    assert_eq!(car.enter_protect_flag(), Some(false));
    assert_eq!(
        s.car_database().get_idx_by_model(car.model_name().unwrap()),
        s.garage_roster().cars[slot] & lhr_engine::car_database::CAR_INDEX_MASK
    );
    let radar: Vec<_> = s
        .indicators()
        .unwrap()
        .radar_cars()
        .iter()
        .filter(|row| row.car == actor)
        .map(|row| row.color)
        .collect();
    assert_eq!(radar, [0xffc0_c0c0]);
    Ok(actor)
}

// Check the cutscene's own parking markers before entering the playable yard.
fn check_finale_parking(
    s: &MissionLoadSession,
    slot: usize,
) -> Result<lhr_engine::script_scheduler::ActorReferenceId, String> {
    let scene = s.scene().unwrap().unwrap();
    let exists = |name: &str| {
        s.arena()
            .scene_find_frame(
                scene,
                Some(name.as_bytes()),
                0xffff,
                lhr_engine::frame_lookup::MAX_LOOKUP_VISITS,
            )
            .unwrap()
            .is_some()
    };
    let parks = (exists("oblast_garaze_a") || exists("watercity.oblast_garaze_a"))
        && (0..s.garage_roster().cars.len()).any(|i| exists(&format!("park{i:02}")));
    assert!(parks, "missing garage or parking marker in {FINALE}");
    check_parked_car(s, slot)
}

fn check_keys(s: &mut MissionLoadSession, ui: &mut MenuController) -> Result<(), String> {
    let before = s.garage_roster();
    let first = ui.overlay(s, None)?;
    assert_eq!(first.selected_index, 0);
    assert!(first.items.len() >= 2);
    for (state, repeat, synthetic) in [
        (ElementState::Released, false, false),
        (ElementState::Pressed, true, false),
        (ElementState::Pressed, false, true),
    ] {
        ui.handle_key(s, KeyCode::Enter, state, repeat, synthetic)?;
        assert!(ui.is_open());
    }
    ui.handle_key(s, KeyCode::ArrowUp, ElementState::Pressed, false, false)?;
    ui.refresh(s);
    let last = ui.overlay(s, None)?;
    assert_eq!(last.selected_index, first.items.len() - 1);
    let install = lhr_assets::Installation::open(installation()).map_err(|e| e.to_string())?;
    let assets = MafiaHudAssets::load(&install);
    let render = |menu: &PauseMenuOverlay| menu.build_texture([1280, 720], Some(&assets)).rgba;
    assert!(
        render(&first) != render(&last),
        "cursor did not move on the HUD"
    );
    ui.handle_key(s, KeyCode::ArrowDown, ElementState::Pressed, false, false)?;
    assert_eq!(ui.overlay(s, None)?, first);
    ui.handle_key(s, KeyCode::KeyW, ElementState::Pressed, true, false)?;
    assert_eq!(ui.overlay(s, None)?, last);
    ui.handle_key(s, KeyCode::KeyS, ElementState::Pressed, false, false)?;
    assert_eq!(ui.overlay(s, None)?, first);
    assert_eq!(s.garage_roster(), before);
    Ok(())
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with the third and fourth story missions"]
fn installed_campaign_vm_shows_garage_changes_before_loading_salieri() -> Result<(), String> {
    // Exercise both rows of the summary independently of driving and combat.
    let mut arrival = CampaignArrival::default();
    arrival.garage.cars[1] = 1;
    arrival.garage.shown_cars[4] = 2;
    // A fresh profile already has bit 0. Deliberately omit it from the
    // staged QA roster so this test can detect an early or missing unlock.
    arrival.garage.race_cars = 0;
    let mut scene = boot(FINALE, Some(&arrival))?;
    assert_eq!(scene.car_database().get_car(1).race_cars, 1);
    let mut expected = arrival.garage;
    let mut ui = run_finale(&mut scene, 1, &mut expected)?;
    let changes = scene.garage_summary().ok_or("summary already consumed")?;
    assert_eq!(changes.added, [1]);
    assert_eq!(changes.removed, [2]);
    assert_eq!(scene.garage_roster(), expected);
    let menu = ui.overlay(&scene, None)?;
    assert_eq!(menu.items.len(), 2);
    check_car_row(&scene, &menu.items[0], "Přidáno", 1);
    check_car_row(&scene, &menu.items[1], "Odebráno", 2);
    check_keys(&mut scene, &mut ui)?;
    assert_eq!(scene.garage_summary(), Some(changes));
    ui.handle_key(
        &mut scene,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    )?;
    ui.refresh(&mut scene);
    assert!(!ui.is_open() && scene.garage_summary().is_none());
    expected.shown_cars = expected.cars;
    assert_eq!(scene.garage_roster(), expected);

    let mut next = follow(scene, FOURTH)?;
    assert_eq!(next.garage_roster(), expected);
    let parked = check_parked_car(&next, 1)?;
    assert!(next.garage_summary().is_none() && next.garage_manager_request().is_none());
    let player = next.player_select().unwrap().player.unwrap();

    // In this seeded QA run only, place the on-foot player next to the
    // newly created actor. Entry must go through the ordinary E binding.
    for _ in 0..140 {
        step(&mut next, false)?;
    }
    assert!(next.gameplay_tick_state().in_car.is_none());
    let (_, mut pos) = scene_actor(&next, "g_car_1")?;
    pos[0] += 1.0;
    assert!(next.apply_saved_player_pose(pos, 0.0));
    press_action(&mut next)?;
    check_scripts(&next)?;
    assert_eq!(next.gameplay_tick_state().in_car, Some(parked));
    let world = &next.loader().unwrap().content.actors.world;
    assert_eq!(world.human_car(player), Ok(Some(Some(parked))));
    assert_eq!(world.car(parked).unwrap().seat_owner(0), Some(player));
    close(next)
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with the third story mission"]
fn installed_campaign_vm_syncs_reordered_slots_without_opening_a_summary() -> Result<(), String> {
    let mut arrival = CampaignArrival::default();
    arrival.garage.cars[4] = 1;
    arrival.garage.shown_cars[1] = 1;
    let mut scene = boot(FINALE, Some(&arrival))?;
    let mut expected = arrival.garage;
    let ui = run_finale(&mut scene, 4, &mut expected)?;
    assert!(!ui.is_open());
    assert!(scene.garage_summary().is_none());
    expected.shown_cars = expected.cars;
    assert_eq!(scene.garage_roster(), expected);
    close(scene)
}

fn open_yard_door(
    s: &mut MissionLoadSession,
    name: &str,
    opened_by_crew: bool,
) -> Result<(), String> {
    use lhr_engine::door_actor::DoorMotionState::{Closed, Closing, Open, Opening};
    let (door, _) = scene_actor(s, name)?;
    let motion = |s: &MissionLoadSession| {
        let world = &s.loader().unwrap().content.actors.world;
        world.door(door).unwrap().motion_state()
    };
    let mut use_door = |start, moving, end| -> Result<(), String> {
        assert_eq!(motion(s), Some(start), "{name}");
        press_action(s)?;
        assert_eq!(motion(s), Some(moving), "{name}");
        for _ in 0..60 {
            if motion(s) == Some(end) {
                break;
            }
            step(s, false)?;
            check_scripts(s)?;
        }
        assert_eq!(motion(s), Some(end), "{name}");
        Ok(())
    };
    // Sam and Paulie leave both doors open. Close each one with E first
    // so the player's own opening and the full swing are still exercised.
    if opened_by_crew {
        use_door(Open, Closing, Closed)?;
    }
    use_door(Closed, Opening, Open)
}

fn wait_for_crew_in_yard(s: &mut MissionLoadSession, door_z: f32) -> Result<(), String> {
    let (sam, sam_start) = scene_actor(s, "Sam")?;
    let (paulie, paulie_start) = scene_actor(s, "Paulie")?;
    assert!(sam_start[2] < door_z && paulie_start[2] < door_z);
    for name in ["bar_door_ch1X", "door_dvuX"] {
        let (door, _) = scene_actor(s, name)?;
        let world = &s.loader().unwrap().content.actors.world;
        assert_eq!(
            world.door(door).unwrap().motion_state(),
            Some(lhr_engine::door_actor::DoorMotionState::Closed),
            "{name}"
        );
    }
    for _ in 0..24_000 / WALK_MS {
        let world = &s.loader().unwrap().content.actors.world;
        if [sam, paulie]
            .into_iter()
            .all(|actor| world.state(actor).unwrap().pos()[2] > door_z + 2.0)
        {
            return Ok(());
        }
        s.tick_gameplay(WALK_MS, &GameplayInputState::default())?;
        check_scripts(s)?;
        assert!(s.pending_mission_change().is_none());
    }
    Err(format!(
        "courtyard passage blocked, Sam {:?}, Paulie {:?}, {}",
        scene_actor(s, "Sam")?.1,
        scene_actor(s, "Paulie")?.1,
        probe_state(s, &["Sam", "Paulie"])
    ))
}

// The fourth mission starts in the office, the eleventh in the bar.
// These are walking directions relative to the same courtyard door.
fn walk_out_to_yard(s: &mut MissionLoadSession, from_office: bool) -> Result<(), String> {
    let (_, [x, y, z]) = scene_actor(s, "door_dvuX")?;
    let via = |s: &mut MissionLoadSession, dx: f32, dz: f32| walk_to(s, [x + dx, y, z + dz], 0.28);
    if from_office {
        // Frank stands between Tommy and the office exit. Walk around
        // Salieri's desk and pass on the free side of the open door.
        for (dx, dz) in [
            (-10.65, 1.3),
            (-14.6, 1.35),
            (-14.6, 5.85),
            (-11.2, 5.46),
            (-9.25, 5.46),
            (-8.75, 1.3),
            (-6.45, 0.55),
        ] {
            via(s, dx, dz)?;
        }
    }
    // Follow the aisle behind the bar patron. Give both companions
    // room to clear the narrow passage before approaching the handles.
    via(s, -6.4, -8.0)?;
    if from_office {
        wait_for_crew_in_yard(s, z)?;
    }
    via(s, -1.42, -8.0)?;
    via(s, -1.22, -5.65)?;
    open_yard_door(s, "bar_door_ch1X", from_office)?;
    via(s, -1.3, -2.8)?;
    via(s, -0.55, 0.55)?;
    open_yard_door(s, "door_dvuX", from_office)?;
    walk_to(s, [x - 0.65, y, z + 0.7], 0.15)?;
    via(s, 1.9, 0.62)?;
    via(s, 2.2, 6.45)
}

fn talk_to_ralph(s: &mut MissionLoadSession) -> Result<(), String> {
    let (_, pos) = scene_actor(s, "Ralph")?;
    assert!(s.gameplay_tick_state().in_car.is_none());
    walk_to(s, pos, 1.0)?;
    assert!(s.garage_manager_request().is_none());
    press_action(s)
}

fn press_action(s: &mut MissionLoadSession) -> Result<(), String> {
    let mut keys = InteractiveInputTracker::default();
    keys.on_key(KeyCode::KeyE, ElementState::Pressed, false, false);
    keys.on_key(KeyCode::KeyE, ElementState::Released, false, false);
    s.tick_gameplay(16, &keys.take_tick_input())?;
    Ok(())
}

fn ask_for_garage(s: &mut MissionLoadSession, ui: &mut MenuController) -> Result<(), String> {
    ui.refresh(s);
    assert!(!ui.is_open() && s.garage_manager_request().is_none());
    talk_to_ralph(s)?;
    for _ in 0..900 {
        check_scripts(s)?;
        ui.refresh(s);
        if ui.is_open() {
            let request = s.garage_manager_request().ok_or("unexpected script menu")?;
            assert_eq!(request.owner, Some(scene_actor(s, "Ralph")?.0));
            return Ok(());
        }
        step(s, false)?;
    }
    Err(format!("no garage manager: {}", probe_state(s, &["Ralph"])))
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with the eleventh story mission"]
fn installed_campaign_vm_reopens_ralphs_garage_and_disposes_the_open_menu() -> Result<(), String> {
    // This scene has a repeatable garage conversation with no car tutorial.
    // Seed two non-adjacent slots so the cursor and slot order are observable.
    let mut arrival = CampaignArrival::default();
    arrival.garage.cars[1] = 1;
    arrival.garage.cars[5] = 2;
    arrival.garage.shown_cars = arrival.garage.cars;
    let mut scene = boot("mise11-saliery", Some(&arrival))?;
    let mut ui = MenuController::default();
    for _ in 0..140 {
        step(&mut scene, false)?;
    }
    walk_out_to_yard(&mut scene, false)?;
    ask_for_garage(&mut scene, &mut ui)?;
    let first = scene.garage_manager_request().unwrap().clone();
    assert_eq!(first.cars.len(), 2);
    let menu = ui.overlay(&scene, None)?;
    assert_eq!((menu.items.len(), menu.selected_index), (3, 2));
    assert_eq!(menu.items[2], "Zavřít");
    for (index, slot) in [1, 5].into_iter().enumerate() {
        let car = &first.cars[index];
        assert_eq!(car.slot, Some(slot));
        assert_eq!(car.actor, Some(check_parked_car(&scene, slot)?));
        assert_eq!(car.car, arrival.garage.cars[slot]);
        check_car_row(&scene, &menu.items[index], "Garáž", car.car);
    }
    let removed = first.cars[0].actor.unwrap();
    let retained = first.cars[1].actor.unwrap();
    assert_ne!(removed, retained);
    let press = |ui: &mut MenuController, s: &mut MissionLoadSession, key| {
        ui.handle_key(s, key, ElementState::Pressed, false, false)
    };
    press(&mut ui, &mut scene, KeyCode::ArrowDown)?;
    check_keys(&mut scene, &mut ui)?;
    assert_eq!(scene.garage_manager_request(), Some(&first));
    for (key, marked) in [
        (KeyCode::Enter, true),
        (KeyCode::Space, false),
        (KeyCode::NumpadEnter, true),
    ] {
        press(&mut ui, &mut scene, key)?;
        ui.refresh(&mut scene);
        let menu = ui.overlay(&scene, None)?;
        assert_eq!(menu.selected_index, 0);
        assert_eq!(scene.garage_manager_request().unwrap().marked(0), marked);
        assert_eq!(menu.items[0].starts_with("Vyřadit"), marked);
        assert_eq!(menu.items[2].starts_with("Vyřadit"), marked);
        assert_eq!(scene.garage_roster(), arrival.garage);
        assert_eq!(scene.garage_slot_actor(1), Some(removed));
    }
    ui.handle_key(
        &mut scene,
        KeyCode::Escape,
        ElementState::Pressed,
        false,
        false,
    )?;
    assert!(!ui.is_open() && scene.garage_manager_request().is_none());
    let mut remaining = arrival.garage;
    remaining.cars[1] = 0;
    assert_eq!(scene.garage_roster(), remaining);
    assert_eq!(scene.garage_slot_actor(1), None);
    assert!(scene
        .loader()
        .unwrap()
        .content
        .actors
        .world
        .car(removed)
        .is_err());
    assert!(!scene
        .indicators()
        .unwrap()
        .radar_cars()
        .iter()
        .any(|row| row.car == removed));
    assert_eq!(check_parked_car(&scene, 5)?, retained);
    for _ in 0..16 {
        step(&mut scene, false)?;
        assert!(scene.garage_manager_request().is_none());
    }

    // Only a new request after a second press proves the first caller
    // consumed its return and can accept another event at the same site.
    ask_for_garage(&mut scene, &mut ui)?;
    let second = scene.garage_manager_request().unwrap();
    assert_ne!(second, &first);
    assert_eq!(second.cars, first.cars[1..]);
    assert!(!second.marked(0));
    assert_eq!(scene.garage_roster(), remaining);
    check_scripts(&scene)?;
    assert!(scene.pending_mission_change().is_none());
    close(scene)
}

fn follow_intro() -> Result<MissionLoadSession, String> {
    let mut scene = boot("mise03-saliery", None)?;
    assert!(!scene.gameplay_tick_state().campaign_chapter.active);
    let mut recordings = Vec::new();
    for _ in 0..300 {
        let host = &scene.gameplay_tick_state().cutscene_host;
        if host.is_playing() {
            recordings.push(host.active_rep_name.clone().ok_or("unnamed recording")?);
        }
        step(&mut scene, false)?;
        check_scripts(&scene)?;
        if let Some(change) = scene.pending_mission_change() {
            assert!(change.entry().is_none());
            assert_eq!(change.speed_kmh(), -1.0);
            assert_eq!(
                recordings,
                ["record03a.rep", "record03b.rep", "record03c.rep"]
            );
            return follow(scene, "mise03-morello");
        }
    }
    Err(format!("Salieri intro stalled after {recordings:?}"))
}

// The first script dispatch stages the save. The next one reads the
// player's current vehicle, so E in between must change the result.
fn start_morello(
    mut scene: MissionLoadSession,
    exit_immediately: bool,
) -> Result<MissionLoadSession, String> {
    use lhr_engine::car_database::{CAR_INDEX_MASK, CAR_LEVEL_MASK};

    assert!(!scene.gameplay_tick_state().campaign_chapter.active);
    let (car, _) = scene_actor(&scene, "auto")?;
    let player = scene.player_select().unwrap().player.unwrap();
    assert_eq!(scene.gameplay_tick_state().in_car, Some(car));
    let before = scene.garage_roster();
    assert!(before.cars.iter().all(|&id| id == 0));
    assert_eq!(before.steal_cars, 0);
    if exit_immediately {
        press_action(&mut scene)?;
    } else {
        step(&mut scene, false)?;
    }
    assert_eq!(scene.garage_roster(), before);
    let saves = &scene.game_state().autosave_log().saves;
    assert_eq!(saves.len(), 1);
    assert!(!saves[0].full);
    assert_eq!(saves[0].head.mission_name_id, 5040);
    let selected = (!exit_immediately).then_some(car);
    assert_eq!(scene.gameplay_tick_state().in_car, selected);
    let world = &scene.loader().unwrap().content.actors.world;
    assert_eq!(world.human_car(player), Ok(Some(selected)));
    let model = world
        .car(car)
        .unwrap()
        .model_name()
        .ok_or("car has no model")?;
    let index = scene.car_database().get_idx_by_model(model);
    assert_ne!(index, 0);

    step(&mut scene, false)?;
    assert_eq!(scene.garage_slot_actor(0), selected);
    let registered = scene.garage_roster();
    if exit_immediately {
        assert_eq!(registered, before);
    } else {
        assert_eq!(registered.cars[0] & CAR_INDEX_MASK, index);
        assert_eq!(registered.cars[0] & CAR_LEVEL_MASK, 0);
        assert_eq!(
            registered.race_cars,
            before.race_cars | scene.car_database().get_car(index).race_cars
        );
        assert!(registered.cars[1..].iter().all(|&id| id == 0));
        assert_eq!(registered.shown_cars, before.shown_cars);
    }
    assert_eq!(registered.steal_cars, 0);
    step(&mut scene, false)?;
    assert_eq!(scene.garage_roster().steal_cars, 1);
    check_scripts(&scene)?;
    Ok(scene)
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with Morello's city"]
fn installed_campaign_vm_only_registers_the_occupied_car_after_the_autosave() -> Result<(), String>
{
    close(start_morello(boot("mise03-morello", None)?, true)?)?;
    let mut city = start_morello(boot("mise03-morello", None)?, false)?;
    let garage = city.garage_roster();
    for _ in 0..64 {
        step(&mut city, false)?;
    }
    let (exit, door) = scene_actor(&city, LOAD)?;
    assert!(city.game_state().objectives().contains(&SMASH));
    assert!(!city
        .gameplay_tick_state()
        .mission_scripts
        .is_waiting_for_use(exit));
    // Try the same door, from the same side, before completing the objective.
    press_action(&mut city)?;
    assert!(city.gameplay_tick_state().in_car.is_none());
    use_courtyard_door(&mut city, door)?;
    for _ in 0..60 {
        step(&mut city, false)?;
    }
    check_scripts(&city)?;
    assert!(city.next_campaign_transition_target().is_none());
    assert!(city.game_state().objectives().contains(&SMASH));
    assert!(city.garage_summary().is_none());
    assert_eq!(city.garage_roster(), garage);
    assert_eq!(
        city.garage_slot_actor(0),
        Some(scene_actor(&city, "auto")?.0)
    );
    close(city)
}

fn walk_toward(s: &MissionLoadSession, to: [f32; 3], reach: f32) -> GameplayInputState {
    let g = s.gameplay_tick_state();
    let from = s.game_state().player_pos();
    let dx = to[0] - from[0];
    let dz = to[2] - from[2];
    let delta = dx.atan2(dz) - g.player_yaw - g.camera_yaw_offset;
    let turn = delta.sin().atan2(delta.cos());
    let walk = dx.hypot(dz) > reach && turn.abs() <= MAX_MOUSE_LOOK_DELTA_RAD;
    GameplayInputState {
        look_yaw_delta: turn.clamp(-MAX_MOUSE_LOOK_DELTA_RAD, MAX_MOUSE_LOOK_DELTA_RAD),
        forward: if walk { 1.0 } else { 0.0 },
        sprint_or_handbrake: walk,
        ..Default::default()
    }
}

fn cars_reported(s: &MissionLoadSession) -> usize {
    s.gameplay_tick_state()
        .mission_scripts
        .console_text_ids
        .iter()
        .filter(|&&id| id == 3471)
        .count()
}

fn walk_to(s: &mut MissionLoadSession, to: [f32; 3], reach: f32) -> Result<(), String> {
    for _ in 0..12_000 / WALK_MS {
        let input = walk_toward(s, to, reach);
        let arrived = input.forward == 0.0 && input.look_yaw_delta.abs() < MAX_MOUSE_LOOK_DELTA_RAD;
        s.tick_gameplay(WALK_MS, &input)?;
        check_scripts(s)?;
        assert!(s.pending_mission_change().is_none());
        if arrived {
            return Ok(());
        }
    }
    Err(format!(
        "blocked at {:?} walking to {to:?}",
        s.game_state().player_pos()
    ))
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with Morello's city"]
fn installed_campaign_vm_delivers_morellos_box_with_e() -> Result<(), String> {
    use lhr_engine::actor_world::get_frame_actor;
    use lhr_engine::frame_transform::frame_is_on_flag;
    use lhr_engine::game_mission_core::ACTOR_DROP_IN_WEAPON;
    use lhr_engine::human_actor::HumanCarriedFrame;
    use lhr_engine::using_object::UsingObjectId;

    let mut city = boot("mise03-morello", None)?;
    for _ in 0..64 {
        step(&mut city, false)?;
    }
    // QA skips the cross-city drive. Leave the car and position the player
    // once at the yard sensor. From here use movement input and E, Q, E, E.
    // Physics settles the crate. Only the script changes the detector signal.
    visit_sensor(&mut city, "detector_dvorek", false)?;
    let (goal, _) = scene_actor(&city, "misto_pro_bednu")?;
    let status = |s: &MissionLoadSession| {
        let world = &s.loader().unwrap().content.actors.world;
        let d = world.detector(goal).unwrap();
        let count = d
            .program()
            .and_then(|p| p.runtime())
            .and_then(|vm| vm.fields.floats.as_deref()?.get(1))
            .copied();
        (d.signal, count)
    };
    for _ in 0..180 {
        step(&mut city, false)?;
        if status(&city) == (false, Some(1.0)) {
            break;
        }
    }
    check_scripts(&city)?;
    assert_eq!(status(&city), (false, Some(1.0)));
    let lists = city.game_lists();
    assert_eq!((lists.boxes.len(), lists.box_dests.len()), (1, 1));
    let parcel = lists.boxes[0];
    let pickup = UsingObjectId::BoxPlacement(parcel);
    let drop = UsingObjectId::BoxDestination(lists.box_dests[0].frame());
    // Walk to the pickup prompt. Keep requesting a sprint on the loaded
    // leg to exercise the carrier's walking restriction.
    let approach = |s: &mut MissionLoadSession, id, prompt: &str| -> Result<(), String> {
        let pos = s.box_action(id).ok_or("missing box action")?.pos;
        for _ in 0..750 {
            if s.gameplay_tick_state().interaction_prompt() == Some(prompt) {
                return Ok(());
            }
            let mut input = walk_toward(s, pos, 0.0);
            input.sprint_or_handbrake &= matches!(id, UsingObjectId::BoxDestination(_));
            let report = s.tick_gameplay(16, &input)?;
            if input.sprint_or_handbrake {
                assert!((0.0..=1.75).contains(&report.on_foot_speed_mps));
            }
            check_scripts(s)?;
        }
        Err(format!(
            "missing {prompt} at {:?}",
            s.game_state().player_pos()
        ))
    };
    approach(&mut city, pickup, "[E] Zvednout bednu")?;
    let host = city.gameplay_tick_state();
    let bat = host.weapon_visual.weapon_model_frame.ok_or("missing bat")?;
    let player = city.player_select().unwrap().player.unwrap();
    let take = |s: &mut MissionLoadSession, id| -> Result<(), String> {
        press_action(s)?;
        check_scripts(s)?;
        let world = &s.loader().unwrap().content.actors.world;
        let human = world.human(player).unwrap();
        assert_eq!(
            human.carried_box(),
            HumanCarriedFrame::Frame(parcel.frame())
        );
        assert!(s.box_action(id).is_none());
        assert!(s.box_action(drop).is_some());
        assert_eq!(human.runtime.weapon_model.unwrap().root(), bat);
        assert!(!frame_is_on_flag(s.arena().state(bat).unwrap().flags));
        assert!(s
            .gameplay_tick_state()
            .weapon_visual
            .weapon_model_frame
            .is_none());
        Ok(())
    };
    let released = |s: &MissionLoadSession| {
        let world = &s.loader().unwrap().content.actors.world;
        assert!(!world.human(player).unwrap().carrying_box());
        assert!(s.box_action(drop).is_none());
        assert_eq!(
            s.gameplay_tick_state().weapon_visual.weapon_model_frame,
            Some(bat)
        );
        assert!(frame_is_on_flag(s.arena().state(bat).unwrap().flags));
    };
    take(&mut city, pickup)?;
    let mut keys = InteractiveInputTracker::default();
    keys.on_key(KeyCode::KeyQ, ElementState::Pressed, false, false);
    keys.on_key(KeyCode::KeyQ, ElementState::Released, false, false);
    city.tick_gameplay(16, &keys.take_tick_input())?;
    check_scripts(&city)?;
    released(&city);
    assert!(city.game_lists().boxes.is_empty());
    let slot = get_frame_actor(city.arena(), FrameKey(parcel.frame().identity()))?
        .ok_or("Q did not attach the temporary box actor")?;
    let actor = city.arena().actor_data_record(slot).unwrap().unwrap();
    let world = &city.loader().unwrap().content.actors.world;
    assert_eq!(world.actor_type_word(actor).unwrap(), ACTOR_DROP_IN_WEAPON);
    let body = world.public_physics(actor)?;
    assert_eq!(body.coll.frame, Some(parcel.frame()));
    assert_eq!((body.weight, body.friction), (10.0, 0.45));
    let start = body.coll.sphere_pos;
    for _ in 0..400 {
        step(&mut city, false)?;
        check_scripts(&city)?;
        if !city.game_lists().boxes.is_empty() {
            break;
        }
    }
    let world = &city.loader().unwrap().content.actors.world;
    let &[resting] = city.game_lists().boxes.as_slice() else {
        let motion = world
            .public_physics(actor)
            .map(|b| (b.coll.sphere_pos, b.velocity, b.still_time, b.rest_time));
        return Err(format!("Q left no single resting box, motion={motion:?}"));
    };
    assert!(world.state(actor).is_err());
    assert_ne!(resting, parcel);
    assert_eq!(resting.frame(), parcel.frame());
    assert_eq!(status(&city), (false, Some(1.0)));
    assert!(city.box_action(pickup).is_none());
    let again = UsingObjectId::BoxPlacement(resting);
    assert_ne!(city.box_action(again).ok_or("no second pickup")?.pos, start);
    approach(&mut city, again, "[E] Zvednout bednu")?;
    take(&mut city, again)?;
    approach(&mut city, drop, "[E] Položit bednu")?;
    press_action(&mut city)?;
    assert!(city.game_lists().box_dests.is_empty());
    released(&city);
    for _ in 0..80 {
        step(&mut city, false)?;
        if status(&city).0 {
            break;
        }
    }
    check_scripts(&city)?;
    assert_eq!(status(&city), (true, Some(0.0)));
    close(city)
}

// Clear the corner, then face the detector from outside the bar.
fn use_courtyard_door(s: &mut MissionLoadSession, door: [f32; 3]) -> Result<(), String> {
    assert!(s.gameplay_tick_state().in_car.is_none());
    let mut corner = door;
    corner[0] += 3.2;
    // E leaves Tommy on the far side of the Ford. Walk along its side
    // past the rear bumper before turning towards the courtyard door.
    let mut behind = s.game_state().player_pos();
    behind[0] = corner[0];
    walk_to(s, behind, 0.2)?;
    walk_to(s, corner, 0.2)?;
    walk_to(s, door, 1.4)?;
    let [x, _, z] = s.game_state().player_pos();
    assert!((x - door[0]).hypot(z - door[2]) <= 1.4);
    press_action(s)
}

// The armed gate guard stands directly on the way to the yard. Approach
// with the bat drawn and stop attacking as soon as the live actor falls.
fn fight_gate_guard(s: &mut MissionLoadSession) -> Result<(), String> {
    let (guard, _) = scene_actor(s, "Enemy13C")?;
    let hits = s.gameplay_tick_state().combat.hits_landed;
    for _ in 0..12_000 / WALK_MS {
        let world = &s.loader().unwrap().content.actors.world;
        let target = world.state(guard).unwrap();
        if target.get_dead() {
            assert!(s.gameplay_tick_state().combat.hits_landed > hits);
            return Ok(());
        }
        let pos = target.pos();
        let [x, _, z] = s.game_state().player_pos();
        let distance = (pos[0] - x).hypot(pos[2] - z);
        let mut input = walk_toward(s, pos, 1.35);
        input.fire_weapon = distance < 2.55
            && input.look_yaw_delta.abs() < MAX_MOUSE_LOOK_DELTA_RAD
            && s.gameplay_tick_state().combat.fire_cooldown_ms <= WALK_MS;
        s.tick_gameplay(WALK_MS, &input)?;
        check_scripts(s)?;
        assert!(s.pending_mission_change().is_none());
    }
    Err(format!(
        "gate guard still fighting: {}",
        probe_state(s, &["Enemy13C"])
    ))
}

// Stop swinging at full damage. Only the VM report advances to the next car.
fn smash_car(s: &mut MissionLoadSession, name: &str) -> Result<(), String> {
    use lhr_engine::indicators::INDF_CAR_DAMAGE;
    let (target, _) = scene_actor(s, name)?;
    let player = s.player_select().unwrap().player.unwrap();
    let before = cars_reported(s);
    let mut struck = false;
    let mut partial = false;
    let mut full = false;
    for _ in 0..20_000 / WALK_MS {
        let world = &s.loader().unwrap().content.actors.world;
        let car = world.state(target).unwrap();
        let frame = FrameKey(car.frame.ok_or("missing car frame")?.identity());
        let g = s.gameplay_tick_state();
        assert!(!g.vehicle_disabled(frame), "host fire fuse on {name}");
        let mut input = walk_toward(s, car.pos(), lhr_engine::combat_gameplay::BAT_MELEE_RANGE_M);
        input.fire_weapon = !full
            && input.forward == 0.0
            && input.look_yaw_delta.abs() < MAX_MOUSE_LOOK_DELTA_RAD
            && g.combat.fire_cooldown_ms <= WALK_MS;
        s.tick_gameplay(WALK_MS, &input)?;
        check_scripts(s)?;
        assert!(s.pending_mission_change().is_none());
        let world = &s.loader().unwrap().content.actors.world;
        let human = world.player(player).unwrap();
        if human.damage_car() == Some(target.identity()) && human.car_damage_time() > 0 {
            let hud = s.indicators().unwrap();
            assert!(hud.is_shown(INDF_CAR_DAMAGE));
            if input.fire_weapon {
                struck |= s.gameplay_tick_state().combat.is_melee_swinging();
            } else if struck {
                // A strike changes the watched actor after the HUD read.
                // Compare samples on later ticks belonging to this car.
                let damage = hud.car_damage();
                assert!((0.0..=1.0).contains(&damage));
                partial |= damage > 0.0 && damage < 1.0;
                full |= damage == 1.0;
            }
        }
        if cars_reported(s) != before {
            assert_eq!(cars_reported(s), before + 1);
            assert!(struck && partial && full, "incomplete bat damage on {name}");
            return Ok(());
        }
    }
    Err(format!(
        "{name} stalled at {:?}, struck={struck} partial={partial} full={full}, {}",
        s.game_state().player_pos(),
        probe_state(s, &["zniceni_aut", LOAD])
    ))
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with the third and fourth story missions"]
fn installed_campaign_vm_smashes_morellos_cars_and_keeps_the_starting_car() -> Result<(), String> {
    use lhr_engine::combat_gameplay::SLOT_BASEBALL_BAT;
    use lhr_engine::weapon_models::GAMEITEM_BASEBALL_BAT;

    let mut city = start_morello(follow_intro()?, false)?;
    let mut garage = city.garage_roster();
    for _ in 0..64 {
        step(&mut city, false)?;
    }
    let player = city.player_select().unwrap().player.unwrap();
    let world = &city.loader().unwrap().content.actors.world;
    let (paulie, _) = scene_actor(&city, "Paulie")?;
    let car = city
        .gameplay_tick_state()
        .in_car
        .ok_or("starting car lost")?;
    assert_eq!(world.human_car(paulie), Ok(Some(Some(car))));
    let item = world
        .human(player)
        .unwrap()
        .inventory()
        .right_hand()
        .item_id();
    assert_eq!(usize::from(item), GAMEITEM_BASEBALL_BAT);
    let (exit, door) = scene_actor(&city, LOAD)?;
    let (_, street) = scene_actor(&city, BAR)?;
    let (_, gate) = scene_actor(&city, "detector_blackhawk")?;
    let (_, yard) = scene_actor(&city, "detector_dvorek")?;
    assert!(!city
        .gameplay_tick_state()
        .mission_scripts
        .is_waiting_for_use(exit));
    assert!(city.game_state().objectives().contains(&SMASH));

    // QA bypasses both cross-city drives. E leaves the starting car
    // before the arrival sensor. Walk from the street to the guarded gate.
    visit_sensor(&mut city, BAR, false)?;
    for _ in 0..120 {
        step(&mut city, false)?;
    }
    check_scripts(&city)?;
    assert!(city
        .game_state()
        .autosave_log()
        .saves
        .iter()
        .any(|save| save.full && save.head.mission_name_id == 5045));
    assert_eq!(cars_reported(&city), 0);
    walk_to(&mut city, gate, 0.6)?;
    let mut keys = InteractiveInputTracker::default();
    keys.on_key(KeyCode::Digit4, ElementState::Pressed, false, false);
    keys.on_key(KeyCode::Digit4, ElementState::Released, false, false);
    city.tick_gameplay(WALK_MS, &keys.take_tick_input())?;
    let weapons = &city.gameplay_tick_state().weapons;
    assert_eq!(weapons.active_slot, SLOT_BASEBALL_BAT);
    assert!(!weapons.holstered);
    fight_gate_guard(&mut city)?;
    walk_to(&mut city, yard, 0.6)?;

    // The cars are solid. Approach the first from its side, round the
    // second bumper, then stand in the gap between the last two cars.
    let (_, [ax, ay, az]) = scene_actor(&city, "enemycar01")?;
    let (_, [bx, by, bz]) = scene_actor(&city, "enemycar02")?;
    let (_, [cx, cy, cz]) = scene_actor(&city, "enemycar03")?;
    let aisle = [ax, ay, az + 2.65];
    let bend = [bx + 3.45, by, bz];
    let gap = [cx, cy, (bz + cz) * 0.5];
    let turn = [bend[0], by, gap[2]];
    walk_to(&mut city, [ax + 3.65, ay, aisle[2]], 0.25)?;
    walk_to(&mut city, aisle, 0.25)?;
    for name in ["enemycar01", "enemycar02", "enemycar03"] {
        if name == "enemycar03" {
            for point in [bend, turn, gap] {
                walk_to(&mut city, point, 0.25)?;
            }
        }
        assert!(!city
            .gameplay_tick_state()
            .mission_scripts
            .is_waiting_for_use(exit));
        assert!(city.game_state().objectives().contains(&SMASH));
        smash_car(&mut city, name)?;
    }
    for _ in 0..180 {
        if city
            .gameplay_tick_state()
            .mission_scripts
            .is_waiting_for_use(exit)
        {
            break;
        }
        step(&mut city, false)?;
    }
    let vm = &city.gameplay_tick_state().mission_scripts;
    assert!(
        vm.is_waiting_for_use(exit),
        "{}",
        probe_state(&city, &["zniceni_aut", LOAD])
    );
    assert_eq!(cars_reported(&city), 3);
    assert!(!city.game_state().objectives().contains(&SMASH));
    assert!(city.game_state().objectives().contains(&RETURN));
    let world = &city.loader().unwrap().content.actors.world;
    assert_eq!(
        vm.compass_target,
        Some(world.state(exit).unwrap().frame.unwrap())
    );
    for point in [turn, bend, aisle] {
        walk_to(&mut city, point, 0.25)?;
    }
    walk_to(&mut city, yard, 0.6)?;
    walk_to(&mut city, gate, 0.6)?;
    walk_to(&mut city, street, 0.6)?;
    let world = &city.loader().unwrap().content.actors.world;
    assert_eq!(world.player(player).unwrap().damage_car(), None);
    assert!(!city
        .indicators()
        .unwrap()
        .is_shown(lhr_engine::indicators::INDF_CAR_DAMAGE));

    // Return to the parking area, then approach the door from the courtyard.
    visit_sensor(&mut city, "privezl_blackhawk", false)?;
    use_courtyard_door(&mut city, door)?;
    await_request(&mut city, 350)?;
    check_scripts(&city)?;
    let change = city.pending_mission_change().unwrap();
    assert!(change.entry().is_none());
    assert_eq!(change.speed_kmh(), 0.0);
    assert_eq!(city.garage_roster(), garage);

    let mut finale = follow(city, FINALE)?;
    assert_eq!(finale.garage_roster(), garage);
    let mut ui = run_finale(&mut finale, 0, &mut garage)?;
    let diff = finale.garage_summary().ok_or("no new car to show")?;
    assert_eq!(diff.added, [garage.cars[0]]);
    assert!(diff.removed.is_empty());
    let menu = ui.overlay(&finale, None)?;
    assert_eq!(menu.items.len(), 1);
    check_car_row(&finale, &menu.items[0], "Přidáno", garage.cars[0]);
    ui.handle_key(
        &mut finale,
        KeyCode::NumpadEnter,
        ElementState::Pressed,
        false,
        false,
    )?;
    assert!(!ui.is_open() && finale.garage_summary().is_none());
    garage.shown_cars = garage.cars;
    let mut next = follow(finale, FOURTH)?;
    assert_eq!(next.garage_roster(), garage);
    check_parked_car(&next, 0)?;
    match (learn_from_ralph(&mut next), close(next)) {
        (Err(lesson), Err(cleanup)) => Err(format!("{lesson}, cleanup failed: {cleanup}")),
        (lesson, cleanup) => lesson.and(cleanup),
    }
}

// Keep the player stationary. Both NPCs must be able to leave without
// a push from the player or a second use of an already open door.
#[test]
#[ignore = "requires LHR_GAME_ROOT and an optimized build"]
fn installed_campaign_vm_walks_both_npcs_through_the_open_office_and_bar_doors(
) -> Result<(), String> {
    let mut scene = boot(FOURTH, None)?;
    let result = observe_door_crossings(&mut scene);
    let disposed = close(scene);
    result.and(disposed)
}

fn observe_door_crossings(s: &mut MissionLoadSession) -> Result<(), String> {
    let web = s.navigation().web_path().ok_or("missing walking web")?;
    let office = web.node(20).ok_or("missing office exit")?.pos();
    let bar = web.node(57).ok_or("missing bar exit")?.pos();
    let mut intro = false;
    let mut office_approach = false;
    let mut bar_approach = false;
    let mut crossed_office = false;
    let mut crossed_bar = false;
    for _ in 0..1400 {
        let host = &s.gameplay_tick_state().cutscene_host;
        if host.is_playing() {
            assert_eq!(host.active_rep_name.as_deref(), Some("record04a.rep"));
            intro = true;
        }
        step(s, false)?;
        check_scripts(s)?;
        if !intro || s.player_controls_locked()? {
            continue;
        }
        let sam = scene_actor(s, "Sam")?.1;
        let paulie = scene_actor(s, "Paulie")?.1;
        office_approach |= sam[0] < office[0] && (sam[2] - office[2]).abs() < 1.;
        bar_approach |= paulie[2] < bar[2] - 1. && (paulie[0] - bar[0]).abs() < 1.;
        crossed_office |= office_approach && sam[0] > office[0] + 0.6;
        crossed_bar |= bar_approach && paulie[2] > bar[2] - 0.3 && (paulie[0] - bar[0]).abs() < 1.;
        if crossed_office && crossed_bar {
            return Ok(());
        }
    }
    Err(format!(
        "office crossing={crossed_office} bar crossing={crossed_bar}, Sam {:?}, Paulie {:?}, {}",
        scene_actor(s, "Sam")?.1,
        scene_actor(s, "Paulie")?.1,
        probe_state(s, &["Sam", "Paulie"])
    ))
}

// Mission four's first USE_AB starts a two-part lesson. Follow Ralph to
// the Ford, wait for his return and ask again for the actual garage menu.
fn learn_from_ralph(s: &mut MissionLoadSession) -> Result<(), String> {
    const LESSON: u32 = 4_960_012;
    let mut recorded = false;
    for _ in 0..140 {
        let host = &s.gameplay_tick_state().cutscene_host;
        if host.is_playing() {
            assert_eq!(host.active_rep_name.as_deref(), Some("record04a.rep"));
            recorded = true;
        }
        step(s, false)?;
    }
    check_scripts(s)?;
    assert!(recorded && s.game_state().objectives().contains(&LESSON));
    assert!(!s.gameplay_tick_state().cutscene_host.is_playing() && !s.player_controls_locked()?);
    let before = s.garage_roster();
    assert_eq!(before.steal_cars & 2, 0);
    let player = s.player_select().unwrap().player.unwrap();
    let (ralph, home) = scene_actor(s, "Ralph")?;
    let (ford, _) = scene_actor(s, "FordA")?;
    let ignored = scene_actor(s, "nesahat_fordtFor")?.0;
    walk_out_to_yard(s, true)?;
    talk_to_ralph(s)?;
    let distance = |a: [f32; 3], b: [f32; 3]| (a[0] - b[0]).hypot(a[2] - b[2]);
    let mut dialogs = 0;
    let mut was_talking = false;
    for _ in 0..1800 {
        check_scripts(s)?;
        assert!(s.garage_manager_request().is_none());
        let g = s.gameplay_tick_state();
        let world = &s.loader().unwrap().content.actors.world;
        let locked = world.player(player).unwrap().controls_locked();
        let pos = world.state(ralph).unwrap().pos();
        let talking = g.cutscene_host.dialog_active && locked;
        if talking && !was_talking {
            dialogs += 1;
            assert!(distance(s.game_state().player_pos(), pos) < 2.0);
            if dialogs == 2 {
                let parked = world.state(ford).unwrap().pos();
                assert!(distance(pos, home) > 10.0 && distance(pos, parked) < 2.0);
            }
        }
        was_talking = talking;
        if !s.game_state().objectives().contains(&LESSON)
            && !locked
            && !g.cutscene_host.dialog_active
        {
            break;
        }
        let input = if dialogs == 1 && !locked {
            walk_toward(s, pos, 1.35)
        } else {
            GameplayInputState::default()
        };
        s.tick_gameplay(WALK_MS, &input)?;
    }
    let world = &s.loader().unwrap().content.actors.world;
    assert!(!world.player(player).unwrap().controls_locked());
    assert!(!s.gameplay_tick_state().cutscene_host.dialog_active);
    assert_eq!(dialogs, 2, "{}", probe_state(s, &["Ralph"]));
    assert!(!s.game_state().objectives().contains(&LESSON));
    assert!(s
        .gameplay_tick_state()
        .mission_scripts
        .console_text_ids
        .contains(&3452));
    let mut learned = before;
    learned.steal_cars |= 2;
    assert_eq!(s.garage_roster(), learned);

    // The lesson leaves Tommy directly on Ralph's return path. Step
    // aside as soon as the script gives back control.
    let [x, y, z] = s.game_state().player_pos();
    let aside = [x - 1.0, y, z + 1.0];
    for _ in 0..450 {
        let world = &s.loader().unwrap().content.actors.world;
        assert!(s.garage_manager_request().is_none());
        if distance(world.state(ralph).unwrap().pos(), home) < 0.1 {
            break;
        }
        let input = walk_toward(s, aside, 0.28);
        s.tick_gameplay(WALK_MS, &input)?;
        check_scripts(s)?;
        assert!(s.pending_mission_change().is_none());
    }
    assert!(distance(s.game_state().player_pos(), aside) < 0.28);
    assert!(distance(scene_actor(s, "Ralph")?.1, home) < 0.1);
    let mut ui = MenuController::default();
    ask_for_garage(s, &mut ui)?;
    let request = s.garage_manager_request().unwrap();
    assert_eq!(request.protected_car, Some(ford));
    assert_eq!(request.cars.len(), 2);
    assert!(!request
        .cars
        .iter()
        .any(|entry| entry.actor == Some(ignored)));
    let stored = &request.cars[0];
    assert_eq!(stored.slot, Some(0));
    assert_eq!(stored.car, before.cars[0]);
    assert_eq!(stored.actor, Some(check_parked_car(s, 0)?));
    let current = &request.cars[1];
    assert_eq!(current.actor, Some(ford));
    assert_eq!(current.slot, None);
    let world = &s.loader().unwrap().content.actors.world;
    let model = world
        .car(ford)
        .unwrap()
        .model_name()
        .ok_or("missing Ford model")?;
    let index = s.car_database().get_idx_by_model(model);
    assert_ne!(index, 0);
    assert_eq!(
        current.car & lhr_engine::car_database::CAR_INDEX_MASK,
        index
    );
    let menu = ui.overlay(s, None)?;
    assert_eq!((menu.items.len(), menu.selected_index), (3, 2));
    check_car_row(s, &menu.items[0], "Garáž", stored.car);
    check_car_row(s, &menu.items[1], "Aktuální", current.car);
    ui.handle_key(s, KeyCode::ArrowDown, ElementState::Pressed, false, false)?;
    check_keys(s, &mut ui)?;
    ui.handle_key(s, KeyCode::ArrowDown, ElementState::Pressed, false, false)?;
    ui.handle_key(s, KeyCode::Enter, ElementState::Pressed, false, false)?;
    assert!(ui.is_open());
    assert!(!s.garage_manager_request().unwrap().marked(1));
    ui.handle_key(s, KeyCode::ArrowDown, ElementState::Pressed, false, false)?;
    assert_eq!(ui.overlay(s, None)?.selected_index, 2);
    ui.handle_key(s, KeyCode::Enter, ElementState::Pressed, false, false)?;
    for _ in 0..20 {
        step(s, false)?;
    }
    assert!(!ui.is_open() && s.garage_manager_request().is_none());
    assert_eq!(s.garage_roster(), learned);
    assert!(s.pending_mission_change().is_none());
    check_scripts(s)
}
