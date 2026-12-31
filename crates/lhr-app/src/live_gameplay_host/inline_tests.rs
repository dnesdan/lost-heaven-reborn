use super::*;
use lhr_engine::session_vehicle_audio_bridge::GameplayAudioSlot;

#[test]
fn scripted_action_generates_expected_inputs() {
    let idle = ScriptedAction::Idle.input_for_tick(0, false);
    assert_eq!(idle.forward, 0.0);
    assert_eq!(idle.backward, 0.0);
    assert_eq!(idle.left, 0.0);
    assert_eq!(idle.right, 0.0);
    assert!(!idle.sprint_or_handbrake);
    assert!(!idle.enter_exit_car_pressed);
    assert!(!idle.camera_cycle_pressed);

    let walk = ScriptedAction::WalkForward.input_for_tick(5, false);
    assert_eq!(walk.forward, 1.0);
    assert_eq!(walk.right, 0.0);
    assert!(!walk.enter_exit_car_pressed);

    let drive_on_foot_t0 = ScriptedAction::DriveForward.input_for_tick(0, false);
    assert!(drive_on_foot_t0.enter_exit_car_pressed);
    assert_eq!(drive_on_foot_t0.forward, 0.0);

    let drive_in_car_t0 = ScriptedAction::DriveForward.input_for_tick(0, true);
    assert!(!drive_in_car_t0.enter_exit_car_pressed);
    assert_eq!(drive_in_car_t0.forward, 1.0);

    let turn_in_car = ScriptedAction::DriveTurnRight.input_for_tick(4, true);
    assert_eq!(turn_in_car.forward, 1.0);
    assert_eq!(turn_in_car.right, 1.0);
    assert!(!turn_in_car.enter_exit_car_pressed);

    let board_t0 = ScriptedAction::BoardAndDrive.input_for_tick(0, false);
    assert!(board_t0.enter_exit_car_pressed);
    assert_eq!(board_t0.forward, 0.0);

    let board_t1_on_foot = ScriptedAction::BoardAndDrive.input_for_tick(1, false);
    assert!(!board_t1_on_foot.enter_exit_car_pressed);
    assert_eq!(board_t1_on_foot.forward, 1.0);

    let board_t15_retry = ScriptedAction::BoardAndDrive.input_for_tick(15, false);
    assert!(board_t15_retry.enter_exit_car_pressed);
    assert_eq!(board_t15_retry.forward, 1.0);

    let board_already_in_car = ScriptedAction::BoardAndDrive.input_for_tick(0, true);
    assert!(!board_already_in_car.enter_exit_car_pressed);
    assert_eq!(board_already_in_car.forward, 1.0);

    let showcase_t0 = ScriptedAction::CityShowcase.input_for_tick(0, false);
    assert_eq!(showcase_t0.select_weapon_slot, Some(1));
    assert!(!showcase_t0.toggle_holster);
    let showcase_t3 = ScriptedAction::CityShowcase.input_for_tick(3, false);
    assert!(showcase_t3.toggle_holster);
    let showcase_t5 = ScriptedAction::CityShowcase.input_for_tick(5, false);
    assert!(showcase_t5.enter_exit_car_pressed);
    let showcase_t6 = ScriptedAction::CityShowcase.input_for_tick(6, true);
    assert!(!showcase_t6.toggle_headlights);
    let showcase_drive = ScriptedAction::CityShowcase.input_for_tick(50, true);
    assert_eq!(showcase_drive.forward, 1.0);
    assert!(!showcase_drive.toggle_headlights);
    let showcase_curve_r = ScriptedAction::CityShowcase.input_for_tick(115, true);
    assert_eq!(showcase_curve_r.forward, 1.0);
    assert!(showcase_curve_r.right > 0.0);
    let showcase_curve_l = ScriptedAction::CityShowcase.input_for_tick(145, true);
    assert_eq!(showcase_curve_l.forward, 1.0);
    assert!(showcase_curve_l.left > 0.0);
}

#[test]
fn scripted_action_parser_accepts_canonical_aliases_and_rejects_unknown() {
    assert_eq!(ScriptedAction::parse("idle").unwrap(), ScriptedAction::Idle);
    assert_eq!(
        ScriptedAction::parse("walk-forward").unwrap(),
        ScriptedAction::WalkForward
    );
    assert_eq!(
        ScriptedAction::parse("drive_forward").unwrap(),
        ScriptedAction::DriveForward
    );
    assert_eq!(
        ScriptedAction::parse("Drive-Turn-Right").unwrap(),
        ScriptedAction::DriveTurnRight
    );
    assert_eq!(
        ScriptedAction::parse("board-and-drive").unwrap(),
        ScriptedAction::BoardAndDrive
    );
    assert_eq!(
        ScriptedAction::parse("city-showcase").unwrap(),
        ScriptedAction::CityShowcase
    );
    assert_eq!(
        ScriptedAction::parse("city_showcase").unwrap(),
        ScriptedAction::CityShowcase
    );
    assert_eq!(
        ScriptedAction::parse("showcase").unwrap(),
        ScriptedAction::CityShowcase
    );
    assert_eq!(
        ScriptedAction::parse("mise01-playthrough").unwrap(),
        ScriptedAction::Mise01Playthrough
    );
    assert_eq!(
        ScriptedAction::parse("mise01").unwrap(),
        ScriptedAction::Mise01Playthrough
    );
    assert_eq!(
        ScriptedAction::parse("mission1").unwrap(),
        ScriptedAction::Mise01Playthrough
    );
    assert_eq!(
        ScriptedAction::parse("freeride-taxi").unwrap(),
        ScriptedAction::FreerideTaxi
    );
    assert_eq!(
        ScriptedAction::parse("freeride_taxi").unwrap(),
        ScriptedAction::FreerideTaxi
    );
    assert_eq!(
        ScriptedAction::parse("taxi").unwrap(),
        ScriptedAction::FreerideTaxi
    );
    assert_eq!(
        ScriptedAction::parse("combat-showcase").unwrap(),
        ScriptedAction::CombatShowcase
    );
    assert_eq!(
        ScriptedAction::parse("combat_showcase").unwrap(),
        ScriptedAction::CombatShowcase
    );
    assert_eq!(
        ScriptedAction::parse("combat").unwrap(),
        ScriptedAction::CombatShowcase
    );
    assert_eq!(
        ScriptedAction::parse("locomotion-showcase").unwrap(),
        ScriptedAction::LocomotionShowcase
    );
    assert_eq!(
        ScriptedAction::parse("locomotion_showcase").unwrap(),
        ScriptedAction::LocomotionShowcase
    );
    assert_eq!(
        ScriptedAction::parse("anim-showcase").unwrap(),
        ScriptedAction::LocomotionShowcase
    );
    assert_eq!(
        ScriptedAction::parse("locomotion").unwrap(),
        ScriptedAction::LocomotionShowcase
    );
    assert_eq!(
        ScriptedAction::parse("autodrom-race").unwrap(),
        ScriptedAction::AutodromRace
    );
    assert_eq!(
        ScriptedAction::parse("autodrom_race").unwrap(),
        ScriptedAction::AutodromRace
    );
    assert_eq!(
        ScriptedAction::parse("autodrom").unwrap(),
        ScriptedAction::AutodromRace
    );
    assert_eq!(
        ScriptedAction::parse("fairplay").unwrap(),
        ScriptedAction::AutodromRace
    );
    assert_eq!(
        ScriptedAction::parse("taxi-shift").unwrap(),
        ScriptedAction::TaxiShift
    );
    assert_eq!(
        ScriptedAction::parse("taxi_shift").unwrap(),
        ScriptedAction::TaxiShift
    );
    assert_eq!(
        ScriptedAction::parse("mise02a-taxi").unwrap(),
        ScriptedAction::TaxiShift
    );
    assert!(ScriptedAction::parse("fly").is_err());
}

#[test]
fn autodrom_race_and_taxi_shift_scripts_parse_and_drive() {
    for alias in [
        "autodrom-race",
        "autodrom_race",
        "autodrom",
        "fairplay",
        "FairPlay",
    ] {
        assert_eq!(
            ScriptedAction::parse(alias).unwrap(),
            ScriptedAction::AutodromRace,
            "failed to parse autodrom alias '{alias}'"
        );
    }
    for alias in ["taxi-shift", "taxi_shift", "mise02a-taxi", "MISE02A-TAXI"] {
        assert_eq!(
            ScriptedAction::parse(alias).unwrap(),
            ScriptedAction::TaxiShift,
            "failed to parse taxi-shift alias '{alias}'"
        );
    }

    // AutodromRace boards on tick 0 if on foot, drives forward, and applies gentle steering.
    let race_foot_t0 = ScriptedAction::AutodromRace.input_for_tick(0, false);
    assert!(race_foot_t0.enter_exit_car_pressed);
    assert_eq!(race_foot_t0.forward, 0.0);

    let race_car_t0 = ScriptedAction::AutodromRace.input_for_tick(0, true);
    assert!(!race_car_t0.enter_exit_car_pressed);
    assert_eq!(race_car_t0.forward, 1.0);
    assert_eq!(race_car_t0.left, 0.0);
    assert_eq!(race_car_t0.right, 0.0);

    let race_steer = ScriptedAction::AutodromRace.input_for_tick(130, true);
    assert_eq!(race_steer.forward, 1.0);
    assert!(race_steer.right > 0.0);
    assert_eq!(race_steer.left, 0.0);

    // TaxiShift boards on tick 0 if on foot and drives forward afterward.
    let taxi_foot_t0 = ScriptedAction::TaxiShift.input_for_tick(0, false);
    assert!(taxi_foot_t0.enter_exit_car_pressed);
    assert_eq!(taxi_foot_t0.forward, 0.0);

    let taxi_car_t0 = ScriptedAction::TaxiShift.input_for_tick(0, true);
    assert!(!taxi_car_t0.enter_exit_car_pressed);
    assert_eq!(taxi_car_t0.forward, 1.0);

    let taxi_drive = ScriptedAction::TaxiShift.input_for_tick(40, true);
    assert!(!taxi_drive.enter_exit_car_pressed);
    assert_eq!(taxi_drive.forward, 1.0);
}

#[test]
fn locomotion_showcase_script_parses_and_matches_m29_keyframes() {
    for alias in [
        "locomotion-showcase",
        "locomotion_showcase",
        "anim-showcase",
        "locomotion",
        "Locomotion-Showcase",
    ] {
        assert_eq!(
            ScriptedAction::parse(alias).unwrap(),
            ScriptedAction::LocomotionShowcase,
            "failed to parse alias '{alias}'"
        );
    }

    // 0..25: idle breathing (default)
    for t in [0, 12, 24] {
        assert_eq!(
            ScriptedAction::LocomotionShowcase.input_for_tick(t, false),
            GameplayInputState::default(),
            "expected idle default at tick {t}"
        );
    }

    // 25..85: walk forward
    for t in [25, 50, 84] {
        let inp = ScriptedAction::LocomotionShowcase.input_for_tick(t, false);
        assert_eq!(inp.forward, 1.0);
        assert_eq!(inp.backward, 0.0);
        assert_eq!(inp.right, 0.0);
        assert!(!inp.sprint_or_handbrake);
        assert_eq!(inp.select_weapon_slot, None);
        assert!(!inp.fire_weapon);
    }

    // 85..140: sprint forward
    for t in [85, 110, 139] {
        let inp = ScriptedAction::LocomotionShowcase.input_for_tick(t, false);
        assert_eq!(inp.forward, 1.0);
        assert!(inp.sprint_or_handbrake);
        assert_eq!(inp.backward, 0.0);
        assert_eq!(inp.select_weapon_slot, None);
        assert!(!inp.fire_weapon);
    }

    // 140..175: backpedal
    for t in [140, 160, 174] {
        let inp = ScriptedAction::LocomotionShowcase.input_for_tick(t, false);
        assert_eq!(inp.backward, 1.0);
        assert_eq!(inp.forward, 0.0);
        assert!(!inp.sprint_or_handbrake);
        assert_eq!(inp.select_weapon_slot, None);
        assert!(!inp.fire_weapon);
    }

    // 175..215: draw Colt 1911 on tick 175, strafe right, fire on 185 & 200
    let t175 = ScriptedAction::LocomotionShowcase.input_for_tick(175, false);
    assert_eq!(t175.select_weapon_slot, Some(1));
    assert_eq!(t175.right, 1.0);
    assert!(!t175.fire_weapon);

    for t in [176, 184, 186, 199, 201, 214] {
        let inp = ScriptedAction::LocomotionShowcase.input_for_tick(t, false);
        assert_eq!(inp.right, 1.0);
        assert_eq!(inp.forward, 0.0);
        assert_eq!(inp.select_weapon_slot, None);
        assert!(!inp.fire_weapon, "unexpected Colt shot at tick {t}");
    }
    for t in [185, 200] {
        let inp = ScriptedAction::LocomotionShowcase.input_for_tick(t, false);
        assert_eq!(inp.right, 1.0);
        assert_eq!(inp.select_weapon_slot, None);
        assert!(inp.fire_weapon, "expected Colt shot at tick {t}");
    }

    // 215..260: switch to Thompson 1928 on tick 215, walk forward, fire burst on 225, 232, 239
    let t215 = ScriptedAction::LocomotionShowcase.input_for_tick(215, false);
    assert_eq!(t215.select_weapon_slot, Some(2));
    assert_eq!(t215.forward, 1.0);
    assert_eq!(t215.right, 0.0);
    assert!(!t215.fire_weapon);

    for t in [216, 224, 226, 231, 233, 238, 240, 259] {
        let inp = ScriptedAction::LocomotionShowcase.input_for_tick(t, false);
        assert_eq!(inp.forward, 1.0);
        assert_eq!(inp.right, 0.0);
        assert_eq!(inp.select_weapon_slot, None);
        assert!(!inp.fire_weapon, "unexpected Thompson shot at tick {t}");
    }
    for t in [225, 232, 239] {
        let inp = ScriptedAction::LocomotionShowcase.input_for_tick(t, false);
        assert_eq!(inp.forward, 1.0);
        assert_eq!(inp.select_weapon_slot, None);
        assert!(inp.fire_weapon, "expected Thompson burst shot at tick {t}");
    }

    // Post-sequence (>= 260): idle default
    assert_eq!(
        ScriptedAction::LocomotionShowcase.input_for_tick(260, false),
        GameplayInputState::default()
    );
}

#[test]
fn freeride_taxi_and_combat_showcase_scripts_match_m26_schedule() {
    let taxi_in_car = ScriptedAction::FreerideTaxi.input_for_tick(0, true);
    assert_eq!(taxi_in_car.forward, 1.0);
    assert!(!taxi_in_car.enter_exit_car_pressed);
    let taxi_on_foot = ScriptedAction::FreerideTaxi.input_for_tick(0, false);
    assert!(taxi_on_foot.enter_exit_car_pressed);

    let c0 = ScriptedAction::CombatShowcase.input_for_tick(0, false);
    assert_eq!(c0.select_weapon_slot, Some(1));
    assert!(!c0.fire_weapon);
    assert!(!c0.reload_weapon);

    for t in [4, 24, 44] {
        let shot = ScriptedAction::CombatShowcase.input_for_tick(t, false);
        assert!(shot.fire_weapon, "expected Colt shot at tick {t}");
        assert!(!shot.reload_weapon);
    }
    assert!(
        !ScriptedAction::CombatShowcase
            .input_for_tick(5, false)
            .fire_weapon
    );

    let reload = ScriptedAction::CombatShowcase.input_for_tick(50, false);
    assert!(reload.reload_weapon);
    assert!(!reload.fire_weapon);

    let switch = ScriptedAction::CombatShowcase.input_for_tick(115, false);
    assert_eq!(switch.select_weapon_slot, Some(2));
    assert!(!switch.fire_weapon);

    for t in [120, 126, 132, 138] {
        assert!(
            ScriptedAction::CombatShowcase
                .input_for_tick(t, false)
                .fire_weapon,
            "expected Thompson burst shot at tick {t}"
        );
    }
    for t in [119, 121, 125, 141] {
        assert!(
            !ScriptedAction::CombatShowcase
                .input_for_tick(t, false)
                .fire_weapon,
            "unexpected shot at tick {t}"
        );
    }
}

#[test]
fn mise01_capture_inputs_do_not_force_script_outcomes() {
    for tick in [0, 10, 15, 20, 25] {
        for seated in [false, true] {
            assert_eq!(
                ScriptedAction::Mise01Playthrough.input_for_tick(tick, seated),
                GameplayInputState::default()
            );
        }
    }
}

#[test]
fn pause_menu_key_state_machine_toggles_navigates_wraps_and_dispatches_actions() {
    let mut open = false;
    let mut selected = 2usize;
    let mut pending: Option<PauseMenuAction> = None;
    let mut pause_command = PauseMenuCommand::None;
    let mut input = InteractiveInputTracker::default();

    // Confirm PauseMenuOverlay::czech_default matches the 7-item layout.
    let overlay = PauseMenuOverlay::czech_default(1);
    assert_eq!(overlay.items.len(), PAUSE_MENU_ITEM_COUNT);
    assert_eq!(overlay.items[0], "Pokračovat");
    assert_eq!(overlay.items[1], "Uložit hru");
    assert_eq!(overlay.items[2], "Načíst hru");
    assert_eq!(overlay.items[3], "Nastavení");
    assert_eq!(overlay.items[4], "Restartovat misi");
    assert_eq!(overlay.items[5], "Hlavní menu");
    assert_eq!(overlay.items[6], "Konec");

    // Hold W before pausing to verify pausing clears held movement inputs.
    assert!(!input.on_key(KeyCode::KeyW, ElementState::Pressed, false, false));
    assert_eq!(input.take_tick_input().forward, 1.0);

    // Esc opens pause menu at index 0 and clears movement inputs.
    assert!(handle_pause_menu_key(
        &mut open,
        &mut selected,
        &mut pending,
        &mut pause_command,
        &mut input,
        KeyCode::Escape,
        ElementState::Pressed,
        false,
        false,
    ));
    assert!(open);
    assert_eq!(selected, 0);
    assert_eq!(pending, None);
    assert_eq!(pause_command, PauseMenuCommand::None);
    assert_eq!(input.take_tick_input().forward, 0.0);

    // ArrowUp wraps 0 -> 6 (Konec / QuitApp).
    assert!(handle_pause_menu_key(
        &mut open,
        &mut selected,
        &mut pending,
        &mut pause_command,
        &mut input,
        KeyCode::ArrowUp,
        ElementState::Pressed,
        false,
        false,
    ));
    assert_eq!(selected, 6);

    // Enter on 6 selects QuitApp.
    assert!(handle_pause_menu_key(
        &mut open,
        &mut selected,
        &mut pending,
        &mut pause_command,
        &mut input,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    ));
    assert_eq!(pending.take(), Some(PauseMenuAction::QuitApp));
    assert_eq!(pause_command, PauseMenuCommand::None);

    // ArrowDown wraps 6 -> 0..=5 (Hlavní menu).
    for expected in [0, 1, 2, 3, 4, 5] {
        handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::ArrowDown,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(selected, expected);
    }
    handle_pause_menu_key(
        &mut open,
        &mut selected,
        &mut pending,
        &mut pause_command,
        &mut input,
        KeyCode::Space,
        ElementState::Pressed,
        false,
        false,
    );
    assert_eq!(pending.take(), Some(PauseMenuAction::ReturnToMainMenu));
    assert_eq!(pause_command, PauseMenuCommand::None);

    // KeyW decrements 5 -> 4 (Restartovat misi), Enter selects RestartMission.
    handle_pause_menu_key(
        &mut open,
        &mut selected,
        &mut pending,
        &mut pause_command,
        &mut input,
        KeyCode::KeyW,
        ElementState::Pressed,
        false,
        false,
    );
    assert_eq!(selected, 4);
    handle_pause_menu_key(
        &mut open,
        &mut selected,
        &mut pending,
        &mut pause_command,
        &mut input,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    );
    assert_eq!(pending.take(), Some(PauseMenuAction::RestartMission));

    // KeyW decrements 4 -> 3 (Nastavení), Enter closes pause menu & requests OpenOptions.
    handle_pause_menu_key(
        &mut open,
        &mut selected,
        &mut pending,
        &mut pause_command,
        &mut input,
        KeyCode::KeyW,
        ElementState::Pressed,
        false,
        false,
    );
    assert_eq!(selected, 3);
    handle_pause_menu_key(
        &mut open,
        &mut selected,
        &mut pending,
        &mut pause_command,
        &mut input,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(!open);
    assert_eq!(pause_command, PauseMenuCommand::OpenOptions);
    pause_command = PauseMenuCommand::None;

    // Re-open with Esc (resets to 0), navigate to 2 (Načíst hru), Enter requests OpenLoadPicker.
    handle_pause_menu_key(
        &mut open,
        &mut selected,
        &mut pending,
        &mut pause_command,
        &mut input,
        KeyCode::Escape,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(open);
    assert_eq!(selected, 0);
    for expected in [1, 2] {
        handle_pause_menu_key(
            &mut open,
            &mut selected,
            &mut pending,
            &mut pause_command,
            &mut input,
            KeyCode::ArrowDown,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(selected, expected);
    }
    handle_pause_menu_key(
        &mut open,
        &mut selected,
        &mut pending,
        &mut pause_command,
        &mut input,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(open);
    assert_eq!(pause_command, PauseMenuCommand::OpenLoadPicker);
    pause_command = PauseMenuCommand::None;

    // KeyW decrements 2 -> 1 (Uložit hru), Enter requests OpenSavePicker.
    handle_pause_menu_key(
        &mut open,
        &mut selected,
        &mut pending,
        &mut pause_command,
        &mut input,
        KeyCode::KeyW,
        ElementState::Pressed,
        false,
        false,
    );
    assert_eq!(selected, 1);
    handle_pause_menu_key(
        &mut open,
        &mut selected,
        &mut pending,
        &mut pause_command,
        &mut input,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(open);
    assert_eq!(pause_command, PauseMenuCommand::OpenSavePicker);
    pause_command = PauseMenuCommand::None;

    // KeyW decrements 1 -> 0 (Pokračovat), Enter closes menu & emits Resume.
    handle_pause_menu_key(
        &mut open,
        &mut selected,
        &mut pending,
        &mut pause_command,
        &mut input,
        KeyCode::KeyW,
        ElementState::Pressed,
        false,
        false,
    );
    assert_eq!(selected, 0);
    handle_pause_menu_key(
        &mut open,
        &mut selected,
        &mut pending,
        &mut pause_command,
        &mut input,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(!open);
    assert_eq!(pause_command, PauseMenuCommand::None);
    assert_eq!(pending.take(), Some(PauseMenuAction::Resume));

    // Esc opens then Esc again closes & resumes.
    handle_pause_menu_key(
        &mut open,
        &mut selected,
        &mut pending,
        &mut pause_command,
        &mut input,
        KeyCode::Escape,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(open);
    handle_pause_menu_key(
        &mut open,
        &mut selected,
        &mut pending,
        &mut pause_command,
        &mut input,
        KeyCode::Escape,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(!open);
    assert_eq!(pause_command, PauseMenuCommand::None);
    assert_eq!(pending.take(), Some(PauseMenuAction::Resume));
}

#[test]
fn interactive_input_tracker_distinguishes_edge_triggers_from_held_keys() {
    let mut tracker = InteractiveInputTracker::default();
    assert_eq!(camera_mode_label_for(0), "FOLLOW");
    assert_eq!(camera_mode_label_for(1), "FAR");
    assert_eq!(camera_mode_label_for(2), "HOOD");
    assert_eq!(camera_mode_label_for(3), "FOLLOW");

    // Synthetic presses are ignored; synthetic releases still clear keys.
    assert!(!tracker.on_key(KeyCode::KeyW, ElementState::Pressed, false, true));
    assert_eq!(tracker.take_tick_input().forward, 0.0);

    // Held WASD + Shift + ArrowRight persists across ticks until released.
    assert!(!tracker.on_key(KeyCode::KeyW, ElementState::Pressed, false, false));
    assert!(!tracker.on_key(KeyCode::KeyD, ElementState::Pressed, false, false));
    assert!(!tracker.on_key(KeyCode::ShiftLeft, ElementState::Pressed, false, false));
    assert!(!tracker.on_key(KeyCode::ArrowRight, ElementState::Pressed, false, false));
    assert!(!tracker.on_key(KeyCode::KeyE, ElementState::Pressed, false, false));
    assert!(!tracker.on_key(KeyCode::KeyC, ElementState::Pressed, false, false));
    assert!(!tracker.on_key(KeyCode::F12, ElementState::Pressed, false, false));

    let tick1 = tracker.take_tick_input();
    assert_eq!(tick1.forward, 1.0);
    assert_eq!(tick1.right, 1.0);
    assert!(tick1.sprint_or_handbrake);
    assert!(tick1.look_yaw_delta > 0.0);
    assert!(tick1.enter_exit_car_pressed);
    assert!(tick1.camera_cycle_pressed);
    assert!(tracker.take_screenshot_request());
    assert!(!tracker.take_screenshot_request());

    // OS key repeats must NOT re-trigger edge actions E/C/F12.
    assert!(!tracker.on_key(KeyCode::KeyE, ElementState::Pressed, true, false));
    assert!(!tracker.on_key(KeyCode::KeyC, ElementState::Pressed, true, false));
    assert!(!tracker.on_key(KeyCode::F12, ElementState::Pressed, true, false));
    let tick2 = tracker.take_tick_input();
    assert_eq!(tick2.forward, 1.0);
    assert_eq!(tick2.right, 1.0);
    assert!(tick2.sprint_or_handbrake);
    assert!(!tick2.enter_exit_car_pressed);
    assert!(!tick2.camera_cycle_pressed);
    assert!(!tracker.take_screenshot_request());

    // Releasing KeyE then pressing again fires edge trigger once more.
    assert!(!tracker.on_key(KeyCode::KeyE, ElementState::Released, false, false));
    assert!(!tracker.on_key(KeyCode::KeyE, ElementState::Pressed, false, false));
    assert!(tracker.take_tick_input().enter_exit_car_pressed);

    // Edge-triggered L (headlights), 1/2 (weapons), Q (holster), F (fire), R (reload/retry).
    assert!(!tracker.on_key(KeyCode::KeyL, ElementState::Pressed, false, false));
    assert!(!tracker.on_key(KeyCode::Digit2, ElementState::Pressed, false, false));
    assert!(!tracker.on_key(KeyCode::KeyQ, ElementState::Pressed, false, false));
    assert!(!tracker.on_key(KeyCode::KeyF, ElementState::Pressed, false, false));
    assert!(!tracker.on_key(KeyCode::KeyR, ElementState::Pressed, false, false));
    let edge = tracker.take_tick_input();
    assert!(edge.toggle_headlights);
    assert_eq!(edge.select_weapon_slot, Some(2));
    assert!(edge.toggle_holster);
    assert!(edge.fire_weapon);
    assert!(edge.reload_weapon);
    assert!(edge.retry_game_over);

    // Left mouse button triggers fire_weapon for a single tick; release and right click do not.
    tracker.on_mouse_button(MouseButton::Right, ElementState::Pressed);
    tracker.on_mouse_button(MouseButton::Left, ElementState::Released);
    assert!(!tracker.take_tick_input().fire_weapon);
    tracker.on_mouse_button(MouseButton::Left, ElementState::Pressed);
    assert!(tracker.take_tick_input().fire_weapon);
    assert!(!tracker.take_tick_input().fire_weapon);

    // Repeat presses of L/1/Q/F/R must not re-fire.
    assert!(!tracker.on_key(KeyCode::KeyL, ElementState::Pressed, true, false));
    assert!(!tracker.on_key(KeyCode::Digit1, ElementState::Pressed, true, false));
    assert!(!tracker.on_key(KeyCode::KeyQ, ElementState::Pressed, true, false));
    assert!(!tracker.on_key(KeyCode::KeyF, ElementState::Pressed, true, false));
    assert!(!tracker.on_key(KeyCode::KeyR, ElementState::Pressed, true, false));
    let after_repeat = tracker.take_tick_input();
    assert!(!after_repeat.toggle_headlights);
    assert_eq!(after_repeat.select_weapon_slot, None);
    assert!(!after_repeat.toggle_holster);
    assert!(!after_repeat.fire_weapon);
    assert!(!after_repeat.reload_weapon);
    assert!(!after_repeat.retry_game_over);

    // Escape press requests exit; repeat Escape does not.
    assert!(!tracker.on_key(KeyCode::Escape, ElementState::Pressed, true, false));
    assert!(tracker.on_key(KeyCode::Escape, ElementState::Pressed, false, false));

    // Focus loss clears held keys and unconsumed edge triggers.
    assert!(!tracker.on_key(KeyCode::KeyH, ElementState::Pressed, false, false));
    assert!(tracker.horn_pressed());
    assert!(!tracker.on_key(KeyCode::KeyH, ElementState::Released, false, false));
    assert!(!tracker.horn_pressed());
    assert!(!tracker.on_key(KeyCode::KeyH, ElementState::Pressed, false, false));
    assert!(tracker.horn_pressed());
    assert!(!tracker.on_key(KeyCode::F12, ElementState::Pressed, false, false));
    tracker.on_focus_lost();
    assert!(!tracker.horn_pressed());
    let after_blur = tracker.take_tick_input();
    assert_eq!(after_blur.forward, 0.0);
    assert_eq!(after_blur.right, 0.0);
    assert!(!after_blur.sprint_or_handbrake);
    assert!(!tracker.take_screenshot_request());
}

#[test]
fn stereo_frames_for_ms_tracks_exact_44100hz_without_drift() {
    let mut rem = 0u64;
    let mut total_frames = 0usize;
    // 62 * 16 ms + 8 ms = 1000 ms => exact 44,100 frames.
    for _ in 0..62 {
        total_frames += stereo_frames_for_ms(INTERACTIVE_AUDIO_SAMPLE_RATE, 16, &mut rem);
    }
    total_frames += stereo_frames_for_ms(INTERACTIVE_AUDIO_SAMPLE_RATE, 8, &mut rem);
    assert_eq!(total_frames, INTERACTIVE_AUDIO_SAMPLE_RATE as usize);
    assert_eq!(rem, 0);
    assert_eq!(stereo_frames_for_ms(0, 16, &mut rem), 0);
    assert_eq!(stereo_frames_for_ms(44_100, 0, &mut rem), 0);
}

#[test]
fn select_gameplay_sound_paths_classifies_czech_and_english_wavs() {
    let catalog = vec![
        "sounds/music_theme.ogg".to_string(),
        "sounds/motor_taxi.wav".to_string(),
        "sounds/smyk_asphalt.wav".to_string(),
        "sounds/klakson01.wav".to_string(),
        "sounds/razeni.wav".to_string(),
        "sounds/krok_beton.wav".to_string(),
        "sounds/ambient_wind.wav".to_string(),
    ];
    let selected = lhr_engine::session_vehicle_audio_bridge::select_authentic_gameplay_sound_paths_from_catalog(&catalog);
    assert_eq!(selected.engine.as_deref(), Some("sounds/motor_taxi.wav"));
    assert_eq!(selected.skid.as_deref(), Some("sounds/smyk_asphalt.wav"));
    assert_eq!(selected.horn.as_deref(), Some("sounds/klakson01.wav"));
    assert_eq!(selected.gear_shift.as_deref(), Some("sounds/razeni.wav"));
    assert_eq!(selected.footstep.as_deref(), Some("sounds/krok_beton.wav"));
}

#[test]
fn attach_installation_gameplay_sounds_loads_mixes_and_releases_with_zero_leaks() {
    let make_pcm_wav = |sample_rate: u32, freq_hz: f32, frames: usize| -> Vec<u8> {
        let data_len = (frames * 2) as u32;
        let riff_len = 36 + data_len;
        let mut wav = Vec::with_capacity((44 + data_len) as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&riff_len.to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // mono
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        for i in 0..frames {
            let t = i as f32 / sample_rate as f32;
            let s = ((t * freq_hz * std::f32::consts::TAU).sin() * 12_000.0) as i16;
            wav.extend_from_slice(&s.to_le_bytes());
        }
        wav
    };

    let root =
        std::env::temp_dir().join(format!("lhr-live-host-audio-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Sounds")).unwrap();
    std::fs::write(
        root.join("Sounds/motor_bolt.wav"),
        make_pcm_wav(22_050, 110.0, 2205),
    )
    .unwrap();
    std::fs::write(
        root.join("Sounds/klakson_bolt.wav"),
        make_pcm_wav(22_050, 440.0, 2205),
    )
    .unwrap();
    // Also place a corrupt/non-PCM wav to verify graceful skipping.
    std::fs::write(root.join("Sounds/skid_bad.wav"), b"NOT_A_WAV").unwrap();

    let installation = lhr_assets::Installation::open(&root).unwrap();
    let mut session = MissionLoadSession::new(
        lhr_assets::Installation::open(&root).unwrap(),
        Pc24PrecisionState::new(false),
    )
    .unwrap();
    let mut bridge = GameplayAudioBridge::default();
    let attached = attach_installation_gameplay_sounds(&session, &installation, &mut bridge);
    assert_eq!(attached, 2);
    assert!(bridge.has_slot(GameplayAudioSlot::Engine));
    assert!(bridge.has_slot(GameplayAudioSlot::Horn));
    assert!(!bridge.has_slot(GameplayAudioSlot::Skid));
    assert_eq!(bridge.owned_sound_count(), 2);

    let mut pcm = vec![0.0_f32; 705 * 2];
    session
        .audio()
        .mix_stereo(INTERACTIVE_AUDIO_SAMPLE_RATE, &mut pcm)
        .unwrap();
    assert_eq!(session.audio().mixed_frames().unwrap(), 705);

    release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
    assert_eq!(bridge.owned_sound_count(), 0);
    assert_eq!(session.audio().live_sound_count().unwrap(), 0);
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn retry_reuses_the_saved_garage_with_the_profiles_final_unlocks() {
    let root = std::env::temp_dir().join(format!("lhr-profile-retry-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let fresh = || {
        MissionLoadSession::new(
            lhr_assets::Installation::open(&root).unwrap(),
            Pc24PrecisionState::new(false),
        )
        .unwrap()
    };
    let mut arrival = CampaignArrival::default();
    arrival.garage.cars[7] = 4;
    arrival.garage.shown_cars[12] = 6;
    arrival.garage.steal_cars = 0x80;
    arrival.garage.set_profile(FreerideProfile::NEW_PROFILE);
    let mut outgoing = fresh();
    CampaignArrival::stage(Some(&arrival), None, &mut outgoing, "story").unwrap();
    outgoing
        .adopt_load_save_profile(ProfileFileIntake::NoProfileFile)
        .unwrap();
    outgoing.save_game_new_game_for_new_mission().unwrap();
    assert_eq!(outgoing.garage_roster(), arrival.garage);

    // A failed mission can unlock a race car during GarageGameDone.
    // Its new campaign slots and theft permissions must stay behind.
    let profile = ProfileProgress::open(&root, 1, "Driver").unwrap();
    let mut changed = outgoing.garage_roster();
    changed.cars[9] = 7;
    changed.steal_cars |= 8;
    changed.freeride_enabled = 3;
    changed.freeride_cars = 1 << 20;
    changed.race_cars = 0x11;
    outgoing.restore_garage_roster(changed);
    assert_eq!(
        teardown_session(&mut outgoing).unwrap(),
        MissionOwnedCounts::default()
    );
    profile.finish(outgoing.garage_roster().profile()).unwrap();

    let incoming = ProfileProgress::open(&root, 1, "Driver").unwrap().unlocks();
    assert_eq!(incoming, changed.profile());
    for retry in [Some(&arrival), None] {
        let mut session = fresh();
        CampaignArrival::stage(retry, Some(incoming), &mut session, "story").unwrap();
        session
            .adopt_load_save_profile(ProfileFileIntake::NoProfileFile)
            .unwrap();
        session.save_game_new_game_for_new_mission().unwrap();
        let mut expected = retry.map(|a| a.garage).unwrap_or_default();
        expected.set_profile(incoming);
        assert_eq!(session.garage_roster(), expected);
        assert_eq!(
            teardown_session(&mut session).unwrap(),
            MissionOwnedCounts::default()
        );
    }
    let other = ProfileProgress::open(&root, 4, "Other").unwrap();
    assert_eq!(other.unlocks(), FreerideProfile::NEW_PROFILE);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn teardown_live_resources_verifies_zero_leaks_across_sequential_sessions() {
    let make_pcm_wav = |sample_rate: u32, freq_hz: f32, frames: usize| -> Vec<u8> {
        let data_len = (frames * 2) as u32;
        let riff_len = 36 + data_len;
        let mut wav = Vec::with_capacity((44 + data_len) as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&riff_len.to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        for i in 0..frames {
            let t = i as f32 / sample_rate as f32;
            let s = ((t * freq_hz * std::f32::consts::TAU).sin() * 10_000.0) as i16;
            wav.extend_from_slice(&s.to_le_bytes());
        }
        wav
    };

    let root = std::env::temp_dir().join(format!(
        "lhr-live-host-sequential-teardown-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Sounds")).unwrap();
    std::fs::write(
        root.join("Sounds/motor_taxi.wav"),
        make_pcm_wav(22_050, 120.0, 2205),
    )
    .unwrap();

    for mission_tag in ["MISE01", "freeride"] {
        let installation = lhr_assets::Installation::open(&root).unwrap();
        let mut session = MissionLoadSession::new(
            lhr_assets::Installation::open(&root).unwrap(),
            Pc24PrecisionState::new(false),
        )
        .unwrap();
        let mut bridge = GameplayAudioBridge::default();
        let attached = attach_installation_gameplay_sounds(&session, &installation, &mut bridge);
        assert_eq!(attached, 1, "expected 1 sound attached for {mission_tag}");
        let mut audio_output = None;
        let counts = teardown_live_resources(&mut session, &mut bridge, &mut audio_output)
            .expect("sequential live teardown must succeed with zero leaks");
        assert_eq!(counts, MissionOwnedCounts::default());
        assert_eq!(bridge.owned_sound_count(), 0);
        assert_eq!(session.audio().live_sound_count().unwrap(), 0);
    }

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn config_validation_rejects_bad_missions_viewports_and_paths() {
    let valid_capture = ScriptedCaptureConfig::new(
        PathBuf::from("/synthetic-installation"),
        "MISE01",
        ScriptedAction::WalkForward,
        30,
        PathBuf::from("out.png"),
    );
    assert!(valid_capture.validate().is_ok());

    let mut bad_mission = valid_capture.clone();
    bad_mission.mission = "../escape".into();
    assert!(bad_mission.validate().is_err());

    let mut bad_viewport = valid_capture.clone();
    bad_viewport.viewport = [0, 768];
    assert!(bad_viewport.validate().is_err());

    let mut bad_dir = valid_capture.clone();
    bad_dir.model_directories.push("bad\0dir".into());
    assert!(bad_dir.validate().is_err());

    let mut bad_extra = valid_capture.clone();
    bad_extra
        .extra_captures
        .push((31, PathBuf::from("mid.png")));
    assert!(bad_extra.validate().is_err());

    let mut valid_extra = valid_capture;
    valid_extra
        .extra_captures
        .push((15, PathBuf::from("mid.png")));
    assert!(valid_extra.validate().is_ok());

    let valid_window =
        InteractiveGameplayConfig::new(PathBuf::from("/synthetic-installation"), "freeride");
    assert!(valid_window.validate().is_ok());

    let mut bad_window = valid_window;
    bad_window.root = PathBuf::new();
    assert!(bad_window.validate().is_err());
}

#[test]
fn default_freeride_selection_matches_canonical_values() {
    let state = default_freeride_selection();
    assert_eq!(state.car, 1);
    assert_eq!(state.flags, 0);
    assert_eq!(state.location, 1);
    assert_eq!(state.traffic_density, 1.0);
    assert_eq!(state.pedestrian_density, 1.0);
    assert_eq!(state.police_density, 1.0);
}

#[test]
fn estimate_rpm_norm_is_bounded_and_zero_on_foot() {
    assert_eq!(estimate_rpm_norm(false, 50.0, 2), 0.0);
    assert_eq!(estimate_rpm_norm(true, f32::NAN, 1), 0.0);
    let idle = estimate_rpm_norm(true, 0.0, 1);
    assert!((idle - 0.15).abs() < 1e-6);
    let redline = estimate_rpm_norm(true, 250.0, 4);
    assert!((redline - 1.0).abs() < 1e-6);
}

#[test]
fn mesh_replacement_ranges_handle_stable_growing_and_shrinking_scenes() {
    let make_mesh = |tag: u8| Mesh {
        vertices: vec![
            Vertex {
                position: [0.0, 0.0, 0.0],
                uv: [0.0, 0.0],
            },
            Vertex {
                position: [1.0, 0.0, 0.0],
                uv: [1.0, 0.0],
            },
            Vertex {
                position: [0.0, 1.0, 0.0],
                uv: [0.0, 1.0],
            },
        ],
        indices: vec![0, 1, 2],
        texture: Some(Arc::new(lhr_render::Texture {
            width: 1,
            height: 1,
            rgba: vec![tag, 0, 0, 255],
            repeat: [false, false],
        })),
        material: RenderMaterial::Legacy,
    };
    let a = vec![make_mesh(1), make_mesh(2), make_mesh(3)];
    let same = vec![make_mesh(1), make_mesh(2), make_mesh(3)];
    assert_eq!(mesh_replacement_ranges(&a, &same), (3..3, 3..3));

    let grown = vec![make_mesh(1), make_mesh(9), make_mesh(8), make_mesh(3)];
    assert_eq!(mesh_replacement_ranges(&a, &grown), (1..2, 1..3));

    let shrunk = vec![make_mesh(1), make_mesh(3)];
    assert_eq!(mesh_replacement_ranges(&grown, &shrunk), (1..3, 1..1));
}

#[test]
fn hud_overlay_slot_action_preserves_trailing_slot_across_scene_changes_and_resizes() {
    // Initial install appends at exact scene mesh count.
    assert_eq!(
        hud_overlay_slot_action(423, None, [1280, 720]),
        HudOverlaySlotAction::Insert(423)
    );
    // Steady viewport size updates the trailing HUD texture in-place even as
    // scene mesh counts grow/shrink from city streaming or visibility changes.
    assert_eq!(
        hud_overlay_slot_action(450, Some([1280, 720]), [1280, 720]),
        HudOverlaySlotAction::UpdateInPlace(450)
    );
    assert_eq!(
        hud_overlay_slot_action(310, Some([1280, 720]), [1280, 720]),
        HudOverlaySlotAction::UpdateInPlace(310)
    );
    // Window resize replaces only the single trailing HUD slot.
    assert_eq!(
        hud_overlay_slot_action(310, Some([1280, 720]), [1920, 1080]),
        HudOverlaySlotAction::ReplaceOnResize(310)
    );
}

#[test]
fn mesh_lighting_and_normal_fingerprints_distinguish_mutations() {
    let base_normals = vec![[0.0, 1.0, 0.0], [0.0, 0.0, -1.0]];
    let rotated_normals = vec![[1.0, 0.0, 0.0], [0.0, 0.0, -1.0]];
    assert_eq!(
        mesh_normals_fingerprint(&base_normals),
        mesh_normals_fingerprint(&base_normals)
    );
    assert_ne!(
        mesh_normals_fingerprint(&base_normals),
        mesh_normals_fingerprint(&rotated_normals)
    );

    let base_lighting = MeshLighting {
        uv2: vec![[0.25, 0.5], [0.75, 0.25]],
        colors: vec![[1.0, 0.9, 0.8, 1.0], [0.5, 0.5, 0.5, 1.0]],
        atlas: None,
        mode: lhr_render::LightingMode::VertexColors { modulate_2x: true },
    };
    let mut changed_color = MeshLighting {
        uv2: base_lighting.uv2.clone(),
        colors: base_lighting.colors.clone(),
        atlas: None,
        mode: base_lighting.mode,
    };
    changed_color.colors[0][0] = 0.75;
    assert_eq!(
        mesh_lighting_fingerprint(&base_lighting),
        mesh_lighting_fingerprint(&base_lighting)
    );
    assert_ne!(
        mesh_lighting_fingerprint(&base_lighting),
        mesh_lighting_fingerprint(&changed_color)
    );
}

#[test]
fn validate_mission_name_allows_internal_spaces_and_rejects_unsafe_names() {
    for valid in [
        "MISE01",
        "mise02-saliery",
        "fmv konec",
        "fmv intermezzo05",
        "mission_02",
    ] {
        assert!(
            validate_mission_name(valid).is_ok(),
            "expected valid mission name: {valid:?}"
        );
    }
    for invalid in [
        "",
        " ",
        " bad",
        "bad ",
        "../bad",
        "..",
        "a/b",
        "a\\b",
        "a\tb",
        "a\nb",
        "a\0b",
        "mise02-č",
    ] {
        assert!(
            validate_mission_name(invalid).is_err(),
            "expected invalid mission name: {invalid:?}"
        );
    }
}

#[test]
fn is_menu_or_cutscene_mission_matches_menu_intro_intermezzo_and_fmv() {
    for matched in [
        "00menu",
        "00MENU",
        " 00Menu ",
        "intro",
        "INTRO",
        "intermezzo",
        "intermezzo01",
        "Intermezzo_05",
        "fmv",
        "fmv konec",
        "FMV_intermezzo02",
    ] {
        assert!(
            is_menu_or_cutscene_mission(matched),
            "expected menu/cutscene match for {matched:?}"
        );
    }
    for gameplay in [
        "",
        "MISE01",
        "mise02-saliery",
        "freeride",
        "extreme",
        "tutorial",
        "00menu_extra",
        "intro_city",
    ] {
        assert!(
            !is_menu_or_cutscene_mission(gameplay),
            "expected gameplay mission (not menu/cutscene) for {gameplay:?}"
        );
    }
}

#[test]
fn scene_camera_pose_extraction_and_interior_room_fallback_stay_inside_room() {
    // Row-major SMatrix: row 1 = up, row 2 = forward, row 3 = eye.
    let mat: [f32; 16] = [
        1.0, 0.0, 0.0, 0.0, // row 0 (right)
        0.0, 1.0, 0.0, 0.0, // row 1 (up)
        0.0, 0.0, 1.0, 0.0, // row 2 (forward)
        2.5, 1.6, -3.0, 1.0, // row 3 (eye)
    ];
    let pose = extract_pose_from_matrix(mat, "intro_pos".into(), 0.87, 0.1, 300.0)
        .expect("valid matrix should produce scene camera pose");
    assert_eq!(pose.frame_name, "intro_pos");
    assert_eq!(pose.eye_pc, [2.5, 1.6, -3.0]);
    assert_eq!(pose.forward_pc, [0.0, 0.0, 1.0]);
    assert_eq!(pose.up_pc, [0.0, 1.0, 0.0]);

    // Room static mesh spanning [-4..4, 0..3.2, -5..5] in GPU space.
    let room_mesh = Mesh {
        vertices: vec![
            Vertex {
                position: [-4.0, 0.0, -5.0],
                uv: [0.0, 0.0],
            },
            Vertex {
                position: [4.0, 3.2, 5.0],
                uv: [1.0, 1.0],
            },
            Vertex {
                position: [0.0, 0.0, 0.0],
                uv: [0.5, 0.5],
            },
        ],
        indices: vec![0, 1, 2],
        texture: None,
        material: RenderMaterial::Legacy,
    };
    let meshes = [room_mesh];
    assert!(pose_eye_is_near_room_bounds(&pose, &meshes, &[0]));

    // A camera floating outside at [10, 5, 10] must be rejected by room bounds.
    let outside_pose = SceneCameraPose {
        frame_name: "outside".into(),
        eye_pc: [10.0, 5.0, 10.0],
        forward_pc: [0.0, 0.0, -1.0],
        up_pc: [0.0, 1.0, 0.0],
        vertical_fov_radians: 0.87,
        near: 0.1,
        far: 300.0,
    };
    assert!(!pose_eye_is_near_room_bounds(&outside_pose, &meshes, &[0]));

    // Interior room fallback must place the eye strictly inside the room AABB.
    let fallback = compute_interior_room_camera(&meshes, &[0]).expect("room bounds fallback pose");
    let eye_gpu = [fallback.eye_pc[0], fallback.eye_pc[1], -fallback.eye_pc[2]];
    assert!(eye_gpu[0] > -4.0 && eye_gpu[0] < 4.0);
    assert!(eye_gpu[1] > 0.0 && eye_gpu[1] < 3.2);
    assert!(eye_gpu[2] > -5.0 && eye_gpu[2] < 5.0);
}

#[test]
#[ignore = "requires a DX12/Vulkan GPU adapter; run with --ignored"]
fn gpu_hud_overlay_and_visual_environment_survive_scene_growth_shrink_and_resize() {
    use lhr_render::{SceneRenderFrame, SceneRenderPass};
    use session_visual_environment::{
        build_lab_environment, ExtractedFogLight, ExtractedSceneAtmosphere,
    };

    let make_tri = |x: f32, rgb: [u8; 3]| Mesh {
        vertices: vec![
            Vertex {
                position: [x, -0.2, 0.5],
                uv: [0.0, 0.0],
            },
            Vertex {
                position: [x + 0.2, -0.2, 0.5],
                uv: [1.0, 0.0],
            },
            Vertex {
                position: [x, 0.2, 0.5],
                uv: [0.0, 1.0],
            },
        ],
        indices: vec![0, 1, 2],
        texture: Some(Arc::new(lhr_render::Texture {
            width: 1,
            height: 1,
            rgba: vec![rgb[0], rgb[1], rgb[2], 255],
            repeat: [false; 2],
        })),
        material: RenderMaterial::Legacy,
    };

    let instance = lhr_render::instance();
    let mut renderer = pollster::block_on(Renderer::new(
        &instance,
        None,
        &Scene { meshes: Vec::new() },
        wgpu::TextureFormat::Rgba8Unorm,
        false,
    ))
    .expect("GPU renderer");

    let (day_env, _, _, _) = build_lab_environment(
        &ExtractedSceneAtmosphere {
            fog_light: Some(ExtractedFogLight {
                light_type: 5,
                fog_mode: lhr_render::FogMode::Linear,
                density: 0.0,
                color: [0.333, 0.376, 0.400],
                near_frac: 0.30,
                far_frac: 1.00,
            }),
            ambient_color: Some([0.4693, 0.5512, 0.6981]),
            camera_far: 280.0,
            ..ExtractedSceneAtmosphere::default()
        },
        "freeride",
    );
    renderer
        .set_lab_environment(day_env, [0.0, 0.0, 0.0], 0.0)
        .unwrap();

    let telemetry = LiveHudTelemetry {
        health: 100,
        max_health: 100,
        in_car: true,
        speed_kmh: 64.0,
        speedometer_mph: true,
        car_gear: 3,
        car_rpm_norm: 0.6,
        player_pos: [0.0; 3],
        player_yaw_rad: 0.0,
        radar_cars: vec![[10.0, 20.0]],
        traffic_blips: Vec::new(),
        subtitle_text: None,
        objective_text: None,
        mission_label: "FREERIDE".into(),
        camera_mode_label: "FOLLOW",
        fps_or_tick: 1,
        ..LiveHudTelemetry::default()
    };

    let mut sync = SceneGpuSync::default();

    // Frame 1: 2 meshes + initial HUD insert at 128x128.
    sync.sync(
        &mut renderer,
        vec![make_tri(-0.8, [200, 40, 40]), make_tri(0.6, [40, 200, 40])],
        &[None, None],
        &[None, None],
        &[(0.0, [1.0; 3]); 2],
    )
    .unwrap();
    sync.sync_hud_overlay(&mut renderer, [128, 128], &telemetry, None)
        .unwrap();
    assert_eq!(sync.hud_overlay_viewport, Some([128, 128]));

    // Frame 2: scene grows to 3 meshes, HUD updates in-place via update_texture.
    sync.sync(
        &mut renderer,
        vec![
            make_tri(-0.8, [200, 40, 40]),
            make_tri(0.0, [40, 40, 200]),
            make_tri(0.6, [40, 200, 40]),
        ],
        &[None, None, None],
        &[None, None, None],
        &[(0.0, [1.0; 3]); 3],
    )
    .unwrap();
    sync.sync_hud_overlay(&mut renderer, [128, 128], &telemetry, None)
        .unwrap();

    // Frame 3: scene shrinks to 1 mesh + viewport resizes to 160x120.
    sync.sync(
        &mut renderer,
        vec![make_tri(-0.8, [200, 40, 40])],
        &[None],
        &[None],
        &[(0.0, [1.0; 3]); 1],
    )
    .unwrap();
    sync.sync_hud_overlay(&mut renderer, [160, 120], &telemetry, None)
        .unwrap();
    assert_eq!(sync.hud_overlay_viewport, Some([160, 120]));

    let frame = SceneRenderFrame {
        viewport: [0, 0, 160, 120],
        initial_cull: None,
        backdrop: SceneRenderPass {
            view_projection: glam::Mat4::IDENTITY,
            draws: vec![],
        },
        main: SceneRenderPass {
            view_projection: glam::Mat4::IDENTITY,
            draws: vec![0],
        },
        near: SceneRenderPass {
            view_projection: glam::Mat4::IDENTITY,
            draws: vec![],
        },
    };
    let out_path =
        std::env::temp_dir().join(format!("lhr-gpu-hud-env-test-{}.png", std::process::id()));
    renderer
        .capture_scene_frame_with_overlay(160, 120, &frame, [160.0, 120.0], &out_path)
        .unwrap();
    let bytes = std::fs::read(&out_path).unwrap();
    let _ = std::fs::remove_file(&out_path);
    let (w, h, rgba) = lhr_engine::session_hud_overlay::decode_png_to_rgba8(&bytes).unwrap();
    assert_eq!((w, h), (160, 120));
    // Top-right empty sky pixel must match the authentic Lost Heaven daytime sky, not black!
    let sky_px = &rgba[(8 * 160 + 150) * 4..(8 * 160 + 150) * 4 + 4];
    assert!(
        sky_px[2] > 130 && sky_px[2] > sky_px[0],
        "expected daytime sky blue, got {sky_px:?}"
    );
    // Bottom-left health card region must differ from bare sky due to live GPU HUD overlay.
    let hud_region_differs = (90..118).any(|y| {
        (4..70).any(|x| {
            let px = &rgba[(y * 160 + x) * 4..(y * 160 + x) * 4 + 4];
            px[0].abs_diff(sky_px[0]) > 20
                || px[1].abs_diff(sky_px[1]) > 20
                || px[2].abs_diff(sky_px[2]) > 20
        })
    });
    assert!(
        hud_region_differs,
        "expected GPU HUD overlay pixels in bottom-left"
    );
}

#[test]
fn f5_speed_limiter_key_and_night_mission_classification() {
    let mut tracker = InteractiveInputTracker::default();

    // Pressing F5 triggers a single-tick speed limiter toggle.
    assert!(!tracker.on_key(KeyCode::F5, ElementState::Pressed, false, false));
    let tick1 = tracker.take_tick_input();
    assert!(tick1.toggle_speed_limiter);

    // Next tick does not re-trigger without a new press.
    let tick2 = tracker.take_tick_input();
    assert!(!tick2.toggle_speed_limiter);

    // Key repeat and synthetic presses must not trigger the speed limiter.
    assert!(!tracker.on_key(KeyCode::F5, ElementState::Pressed, true, false));
    assert!(!tracker.on_key(KeyCode::F5, ElementState::Pressed, false, true));
    assert!(!tracker.take_tick_input().toggle_speed_limiter);

    // Focus loss clears an unconsumed F5 trigger.
    assert!(!tracker.on_key(KeyCode::F5, ElementState::Pressed, false, false));
    tracker.on_focus_lost();
    assert!(!tracker.take_tick_input().toggle_speed_limiter);

    // Night mission helper covers MISE01, freeridenoc, freekrajinanoc, and any *noc* name.
    assert!(is_night_mission("MISE01"));
    assert!(is_night_mission("mise01"));
    assert!(is_night_mission("freeridenoc"));
    assert!(is_night_mission("freekrajinanoc"));
    assert!(is_night_mission("custom_noc_scene"));
    assert!(!is_night_mission("freeride"));
    assert!(!is_night_mission("freekrajina"));
    assert!(!is_night_mission("mise02-ulicka"));

    // ScriptedCaptureConfig validates audio_out_path.
    let mut cfg = ScriptedCaptureConfig::new(
        PathBuf::from("game"),
        "MISE01",
        ScriptedAction::Idle,
        10,
        PathBuf::from("out.png"),
    );
    cfg.audio_out_path = Some(PathBuf::from("out.wav"));
    assert!(cfg.validate().is_ok());
    cfg.audio_out_path = Some(PathBuf::new());
    assert!(cfg.validate().is_err());
}

#[test]
fn full_map_toggle_with_tab_m_and_esc_closes_map_before_pause_menu() {
    let mut full_map_open = false;
    let mut pause_menu_open = false;
    let mut pause_selected = 0usize;
    let mut pending_pause_action: Option<PauseMenuAction> = None;
    let mut input = InteractiveInputTracker::default();

    // Tab opens full-screen city map.
    assert!(handle_full_map_key(
        &mut full_map_open,
        pause_menu_open,
        KeyCode::Tab,
        ElementState::Pressed,
        false,
        false,
    ));
    assert!(full_map_open);
    assert!(!pause_menu_open);

    // Key repeat, synthetic press, and key release do not toggle map.
    assert!(!handle_full_map_key(
        &mut full_map_open,
        pause_menu_open,
        KeyCode::Tab,
        ElementState::Pressed,
        true,
        false,
    ));
    assert!(!handle_full_map_key(
        &mut full_map_open,
        pause_menu_open,
        KeyCode::KeyM,
        ElementState::Pressed,
        false,
        true,
    ));
    assert!(!handle_full_map_key(
        &mut full_map_open,
        pause_menu_open,
        KeyCode::Tab,
        ElementState::Released,
        false,
        false,
    ));
    assert!(full_map_open);

    // M toggles map closed, then opens it again.
    assert!(handle_full_map_key(
        &mut full_map_open,
        pause_menu_open,
        KeyCode::KeyM,
        ElementState::Pressed,
        false,
        false,
    ));
    assert!(!full_map_open);
    assert!(handle_full_map_key(
        &mut full_map_open,
        pause_menu_open,
        KeyCode::KeyM,
        ElementState::Pressed,
        false,
        false,
    ));
    assert!(full_map_open);

    // First Esc closes the full-screen map instead of opening the Pause Menu.
    assert!(handle_full_map_key(
        &mut full_map_open,
        pause_menu_open,
        KeyCode::Escape,
        ElementState::Pressed,
        false,
        false,
    ));
    assert!(!full_map_open);
    assert!(!pause_menu_open);

    // Second Esc is not consumed by map handler and opens the Pause Menu.
    assert!(!handle_full_map_key(
        &mut full_map_open,
        pause_menu_open,
        KeyCode::Escape,
        ElementState::Pressed,
        false,
        false,
    ));
    let mut pause_command = PauseMenuCommand::None;
    assert!(handle_pause_menu_key(
        &mut pause_menu_open,
        &mut pause_selected,
        &mut pending_pause_action,
        &mut pause_command,
        &mut input,
        KeyCode::Escape,
        ElementState::Pressed,
        false,
        false,
    ));
    assert!(pause_menu_open);
    assert!(!full_map_open);

    // While Pause Menu is open, Tab and M must not open the city map.
    assert!(!handle_full_map_key(
        &mut full_map_open,
        pause_menu_open,
        KeyCode::Tab,
        ElementState::Pressed,
        false,
        false,
    ));
    assert!(!handle_full_map_key(
        &mut full_map_open,
        pause_menu_open,
        KeyCode::KeyM,
        ElementState::Pressed,
        false,
        false,
    ));
    assert!(!full_map_open);
}

#[test]
fn cutscene_letterbox_telemetry_and_saved_profile_restore_work_as_expected() {
    // 00menu stays HUD-free (cutscene.active == false), while intro/intermezzo/fmv are active.
    assert!(!CutsceneTimelineState::for_scene("00menu").active);
    assert!(!CutsceneTimelineState::for_scene("MISE01").active);

    let mut cutscene = CutsceneTimelineState::for_scene("intro");
    assert!(cutscene.active);
    let initial_hud = build_cutscene_hud_telemetry(&cutscene, None);
    assert!(initial_hud.cutscene_letterbox);
    assert!(initial_hud.pause_menu.is_none());
    let first_subtitle = initial_hud
        .subtitle_text
        .clone()
        .expect("intro should have an initial Czech subtitle");
    assert!(first_subtitle.contains("Lost Heaven"));

    // Advance cutscene timeline and verify subtitle beat advances and pause overlay passes through.
    for _ in 0..350 {
        cutscene.tick(FIXED_TICK_MS);
    }
    let paused_hud =
        build_cutscene_hud_telemetry(&cutscene, Some(PauseMenuOverlay::czech_default(1)));
    assert!(paused_hud.cutscene_letterbox);
    let later_subtitle = paused_hud
        .subtitle_text
        .clone()
        .expect("intro should still have a Czech subtitle after advancing");
    assert_ne!(later_subtitle, first_subtitle);
    let pause = paused_hud
        .pause_menu
        .expect("pause overlay should be preserved in cutscene telemetry");
    assert_eq!(pause.items.len(), PAUSE_MENU_ITEM_COUNT);
    assert_eq!(pause.items[1], "Uložit hru");

    // Verify apply_saved_profile_to_session restores combat + economy + Czech toast.
    let root = std::env::temp_dir().join(format!(
        "lhr-live-host-save-restore-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let installation = lhr_assets::Installation::open(&root).unwrap();
    let mut session =
        MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();

    let profile = GameSaveProfile {
        version: SAVE_PROFILE_VERSION,
        slot: 1,
        mission_name: "freeride".to_string(),
        player_pos: [12.0, 1.5, -24.0],
        player_yaw: 0.75,
        player_health: 64,
        car_health: 78.5,
        cash_usd: 1450,
        fares_completed: 7,
        completed_missions: vec!["MISE01".to_string()],
        garage_cars: Vec::new(),
        unlocked_weapons_mask: 0,
    };
    let mut taxi = profile.clone();
    taxi.mission_name = "mise02a-taxi".into();
    let before = session.gameplay_tick_state().clone();
    assert!(apply_saved_profile_to_session(&mut session, &taxi).is_err());
    assert_eq!(session.gameplay_tick_state(), &before);
    apply_saved_profile_to_session(&mut session, &profile).unwrap();

    let state = session.gameplay_tick_state();
    assert!((state.player_yaw - 0.75).abs() < 1e-5);
    assert_eq!(state.combat.player_health, 64);
    assert!((state.combat.car_health - 78.5).abs() < 1e-5);
    assert_eq!(state.freeride_economy.cash_usd, 1450);
    assert_eq!(state.freeride_economy.fares_completed, 7);
    assert_eq!(state.combat.active_toast(), Some("Hra načtena (Slot 1)"));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn options_menu_key_state_machine_toggles_navigates_adjusts_and_closes() {
    use lhr_engine::game_options::{
        OPTIONS_MENU_EXTENDED_ITEM_COUNT, OPTIONS_ROW_BACK, OPTIONS_ROW_CONTROLS_SUBMENU,
    };

    let mut state = shared_bridge::OptionsModalState {
        selected_index: 3,
        ..shared_bridge::OptionsModalState::default()
    };
    let mut options = GameOptions::default();
    let mut input = InteractiveInputTracker::default();

    // Hold W before opening options to verify opening clears held gameplay keys.
    assert!(!input.on_key(KeyCode::KeyW, ElementState::Pressed, false, false));
    assert_eq!(input.take_tick_input().forward, 1.0);

    // Repeat and synthetic KeyO presses do not open the menu.
    assert_eq!(
        handle_options_menu_key(
            &mut state,
            &mut options,
            &mut input,
            KeyCode::KeyO,
            ElementState::Pressed,
            true,
            false,
        ),
        OptionsMenuKeyResult::default()
    );
    assert_eq!(
        handle_options_menu_key(
            &mut state,
            &mut options,
            &mut input,
            KeyCode::KeyO,
            ElementState::Pressed,
            false,
            true,
        ),
        OptionsMenuKeyResult::default()
    );
    assert!(!state.open);

    // Pressing KeyO opens the options submenu at index 0 and clears movement input.
    assert_eq!(
        handle_options_menu_key(
            &mut state,
            &mut options,
            &mut input,
            KeyCode::KeyO,
            ElementState::Pressed,
            false,
            false,
        ),
        OptionsMenuKeyResult {
            consumed: true,
            changed_or_closed: false,
        }
    );
    assert!(state.open);
    assert_eq!(state.selected_index, 0);
    assert_eq!(input.take_tick_input().forward, 0.0);

    // ArrowRight increments music_volume (row 0); ArrowLeft decrements it back.
    let initial_music = options.music_volume;
    assert_eq!(
        handle_options_menu_key(
            &mut state,
            &mut options,
            &mut input,
            KeyCode::ArrowRight,
            ElementState::Pressed,
            false,
            false,
        ),
        OptionsMenuKeyResult {
            consumed: true,
            changed_or_closed: true,
        }
    );
    assert!(options.music_volume > initial_music);
    assert_eq!(
        handle_options_menu_key(
            &mut state,
            &mut options,
            &mut input,
            KeyCode::ArrowLeft,
            ElementState::Pressed,
            false,
            false,
        ),
        OptionsMenuKeyResult {
            consumed: true,
            changed_or_closed: true,
        }
    );
    assert!((options.music_volume - initial_music).abs() < 1e-6);

    // ArrowUp wraps 0 -> 18 ("Zpět"); ArrowDown wraps 18 -> 0 -> 1 -> 2 (speedometer_mph).
    assert_eq!(
        handle_options_menu_key(
            &mut state,
            &mut options,
            &mut input,
            KeyCode::ArrowUp,
            ElementState::Pressed,
            false,
            false,
        ),
        OptionsMenuKeyResult {
            consumed: true,
            changed_or_closed: false,
        }
    );
    assert_eq!(state.selected_index, OPTIONS_ROW_BACK);
    for expected in [0, 1, 2] {
        let res = handle_options_menu_key(
            &mut state,
            &mut options,
            &mut input,
            KeyCode::ArrowDown,
            ElementState::Pressed,
            false,
            false,
        );
        assert!(res.consumed && !res.changed_or_closed);
        assert_eq!(state.selected_index, expected);
    }

    // Enter on row 2 toggles speedometer_mph without closing the menu.
    assert!(!options.speedometer_mph);
    assert_eq!(
        handle_options_menu_key(
            &mut state,
            &mut options,
            &mut input,
            KeyCode::Enter,
            ElementState::Pressed,
            false,
            false,
        ),
        OptionsMenuKeyResult {
            consumed: true,
            changed_or_closed: true,
        }
    );
    assert!(options.speedometer_mph);
    assert!(state.open);

    // WASD navigation (KeyS/KeyW/KeyD/KeyA) works identically to Arrow keys.
    for expected in [3, 4, 5, 6, 7, 8, 9, 10, 11] {
        handle_options_menu_key(
            &mut state,
            &mut options,
            &mut input,
            KeyCode::KeyS,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(state.selected_index, expected);
    }
    // Row 11 = sun_shadows, row 12 = planar_reflections; toggle via KeyD / KeyA.
    let initial_shadows = options.sun_shadows;
    assert_eq!(
        handle_options_menu_key(
            &mut state,
            &mut options,
            &mut input,
            KeyCode::KeyD,
            ElementState::Pressed,
            false,
            false,
        ),
        OptionsMenuKeyResult {
            consumed: true,
            changed_or_closed: true,
        }
    );
    assert_eq!(options.sun_shadows, !initial_shadows);
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::KeyS,
        ElementState::Pressed,
        false,
        false,
    );
    assert_eq!(state.selected_index, 12);
    let initial_reflections = options.planar_reflections;
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::KeyA,
        ElementState::Pressed,
        false,
        false,
    );
    assert_eq!(options.planar_reflections, !initial_reflections);

    // Advance through rows 13..=16 (display_mode, resolution_preset, vsync, key_bindings).
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::ArrowDown,
        ElementState::Pressed,
        false,
        false,
    );
    assert_eq!(state.selected_index, 13);
    let initial_display_mode = options.display_mode;
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::ArrowRight,
        ElementState::Pressed,
        false,
        false,
    );
    assert_ne!(options.display_mode, initial_display_mode);

    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::ArrowDown,
        ElementState::Pressed,
        false,
        false,
    );
    assert_eq!(state.selected_index, 14);
    let initial_res = options.resolution_preset;
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::ArrowRight,
        ElementState::Pressed,
        false,
        false,
    );
    assert_ne!(options.resolution_preset, initial_res);

    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::ArrowDown,
        ElementState::Pressed,
        false,
        false,
    );
    assert_eq!(state.selected_index, 15);
    let initial_vsync = options.vsync;
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    );
    assert_eq!(options.vsync, !initial_vsync);

    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::ArrowDown,
        ElementState::Pressed,
        false,
        false,
    );
    assert_eq!(state.selected_index, 16);
    let initial_preset = options.key_bindings.preset_label();
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::ArrowRight,
        ElementState::Pressed,
        false,
        false,
    );
    assert_ne!(options.key_bindings.preset_label(), initial_preset);

    // Advance past row 17 ("Zvuk") and row 18 ("Pozastavit na pozadí") to row 19 ("Nastavení kláves...").
    for _ in 0..3 {
        handle_options_menu_key(
            &mut state,
            &mut options,
            &mut input,
            KeyCode::ArrowDown,
            ElementState::Pressed,
            false,
            false,
        );
    }
    assert_eq!(state.selected_index, OPTIONS_ROW_CONTROLS_SUBMENU);
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(state.open && state.controls_open);
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::Escape,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(state.open && !state.controls_open);

    // Navigate to row 18 ("Zpět") and press Enter to close.
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::ArrowDown,
        ElementState::Pressed,
        false,
        false,
    );
    assert_eq!(state.selected_index, OPTIONS_ROW_BACK);
    assert_eq!(
        handle_options_menu_key(
            &mut state,
            &mut options,
            &mut input,
            KeyCode::Enter,
            ElementState::Pressed,
            false,
            false,
        ),
        OptionsMenuKeyResult {
            consumed: true,
            changed_or_closed: true,
        }
    );
    assert!(!state.open);

    // Re-open with KeyO, verify KeyW wraps 0 -> 18, and close with Escape.
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::KeyO,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(state.open);
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::KeyW,
        ElementState::Pressed,
        false,
        false,
    );
    assert_eq!(state.selected_index, OPTIONS_ROW_BACK);
    assert_eq!(
        handle_options_menu_key(
            &mut state,
            &mut options,
            &mut input,
            KeyCode::Escape,
            ElementState::Pressed,
            false,
            false,
        ),
        OptionsMenuKeyResult {
            consumed: true,
            changed_or_closed: true,
        }
    );
    assert!(!state.open);

    // Re-open with KeyO and toggle closed with KeyO on root screen.
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::KeyO,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(state.open);
    assert_eq!(
        handle_options_menu_key(
            &mut state,
            &mut options,
            &mut input,
            KeyCode::KeyO,
            ElementState::Pressed,
            false,
            false,
        ),
        OptionsMenuKeyResult {
            consumed: true,
            changed_or_closed: true,
        }
    );
    assert!(!state.open);

    // Verify 21-row extended overlay shape matches Czech Options specification.
    let overlay = shared_bridge::build_options_menu_overlay(&options, &state);
    assert_eq!(overlay.title, "NASTAVENÍ");
    assert_eq!(overlay.items.len(), OPTIONS_MENU_EXTENDED_ITEM_COUNT);
    assert_eq!(overlay.items.len(), 21);
    assert_eq!(overlay.items[2], "Jednotky rychlosti: MPH");
    assert_eq!(
        overlay.items[OPTIONS_ROW_CONTROLS_SUBMENU],
        "Nastavení kláves..."
    );
    assert_eq!(overlay.items[OPTIONS_ROW_BACK], "Zpět");
}

#[test]
fn in_game_options_interactive_rebind_captures_key_o_mouse_conflicts_and_esc_cancel() {
    use lhr_engine::game_options::OPTIONS_ROW_CONTROLS_SUBMENU;

    let mut state = shared_bridge::OptionsModalState::default();
    let mut options = GameOptions::default();
    let mut input = InteractiveInputTracker::default();

    // Open Options via KeyO, jump to row 17 ("Nastavení kláves..."), press Enter.
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::KeyO,
        ElementState::Pressed,
        false,
        false,
    );
    state.selected_index = OPTIONS_ROW_CONTROLS_SUBMENU;
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(state.open && state.controls_open);

    // Enter capture on MoveForward (row 0), press KeyO -> MUST bind KeyO instead of closing Options!
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(state.is_capturing());
    let key_o_bind = handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::KeyO,
        ElementState::Pressed,
        false,
        false,
    );
    assert_eq!(
        key_o_bind,
        OptionsMenuKeyResult {
            consumed: true,
            changed_or_closed: true,
        }
    );
    assert!(state.open && state.controls_open && !state.is_capturing());
    assert_eq!(
        options.key_bindings.key_for(BindableAction::MoveForward),
        "KeyO"
    );

    // Rebind MoveForward to KeyQ -> saved cleanly.
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    );
    let key_q_bind = handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::KeyQ,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(key_q_bind.consumed && key_q_bind.changed_or_closed);
    assert_eq!(
        options.key_bindings.key_for(BindableAction::MoveForward),
        "KeyQ"
    );

    // Rebind Reload to MouseMiddle via handle_options_modal_mouse -> saved cleanly.
    state.controls_selected_index = BindableAction::ALL
        .iter()
        .position(|&a| a == BindableAction::Reload)
        .expect("Reload index");
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    );
    assert_eq!(
        shared_bridge::handle_options_modal_mouse(&mut state, &mut options, MouseButton::Middle,),
        shared_bridge::OptionsMenuKeyOutcome::RefreshOverlay { save: true }
    );
    assert_eq!(
        options.key_bindings.key_for(BindableAction::Reload),
        "MouseMiddle"
    );

    // Press Esc during capture -> cancels WITHOUT closing Controls or Options.
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(state.is_capturing());
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::Escape,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(!state.is_capturing());
    assert!(state.controls_open && state.open);

    // Conflict dialog: bind MoveForward (currently KeyQ) to KeyA (MoveLeft) -> Ano swaps!
    state.controls_selected_index = 0;
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    );
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::KeyA,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(state.pending_conflict.is_some());
    // Pressing KeyO while conflict dialog is open must NOT close Options.
    handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::KeyO,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(state.open && state.controls_open && state.pending_conflict.is_some());
    // Confirm Ano (Enter) -> swaps KeyA <-> KeyQ!
    let swap_res = handle_options_menu_key(
        &mut state,
        &mut options,
        &mut input,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    );
    assert!(swap_res.consumed && swap_res.changed_or_closed);
    assert!(state.pending_conflict.is_none());
    assert_eq!(
        options.key_bindings.key_for(BindableAction::MoveForward),
        "KeyA"
    );
    assert_eq!(
        options.key_bindings.key_for(BindableAction::MoveLeft),
        "KeyQ"
    );
}

#[test]
fn planar_reflection_option_gates_water_and_mission_reflections() {
    let mut opts = GameOptions {
        planar_reflections: true,
        ..GameOptions::default()
    };
    let enabled = resolve_planar_reflection_config(&opts, Some(-3.2), "freeride");
    assert!(enabled.enabled);
    assert!((enabled.plane_y - (-3.2)).abs() < 1e-6);

    let fallback = resolve_planar_reflection_config(&opts, None, "mise01");
    assert!(fallback.enabled);
    assert!((fallback.plane_y - (-4.8)).abs() < 1e-6);

    opts.planar_reflections = false;
    let disabled = resolve_planar_reflection_config(&opts, Some(-3.2), "freeride");
    assert!(!disabled.enabled);
}

#[test]
fn f6_garage_and_f7_gunshop_require_proximity_with_czech_distance_toast() {
    // Near Salieri's Garage in Little Italy -> allowed.
    assert_eq!(
        check_city_service_access(
            "freeride",
            [
                SALIERI_GARAGE_ANCHOR[0] + 2.0,
                SALIERI_GARAGE_ANCHOR[1],
                SALIERI_GARAGE_ANCHOR[2] - 2.0,
            ],
            CityServiceKind::SalieriGarage,
        ),
        Ok(())
    );
    // Inside Salieri's Bar story scene -> allowed cleanly.
    assert_eq!(
        check_city_service_access(
            "MISE03-SALIERY",
            [0.0, 0.0, 0.0],
            CityServiceKind::SalieriGarage,
        ),
        Ok(())
    );
    // Far away on city map -> Czech toast with distance and compass direction.
    let garage_err = check_city_service_access(
        "freeride",
        [-1768.0, -5.0, -74.0],
        CityServiceKind::SalieriGarage,
    )
    .expect_err("garage should require proximity");
    assert!(garage_err.contains("100 m"));
    assert!(garage_err.contains("S"));

    // Near Yellow Pete's Gunshop in Hoboken -> allowed.
    assert_eq!(
        check_city_service_access(
            "freeride",
            [
                YELLOW_PETE_ANCHOR[0] - 1.5,
                YELLOW_PETE_ANCHOR[1],
                YELLOW_PETE_ANCHOR[2] + 1.5,
            ],
            CityServiceKind::YellowPeteGunshop,
        ),
        Ok(())
    );
    // Far away in Little Italy -> Hoboken is to the East (+X = "V").
    let gunshop_err = check_city_service_access(
        "freeitaly",
        SALIERI_GARAGE_ANCHOR,
        CityServiceKind::YellowPeteGunshop,
    )
    .expect_err("gunshop should require proximity");
    assert!(gunshop_err.contains("Yellow Pete"));
    assert!(gunshop_err.contains("V"));

    // Non-city interior/countryside map -> helpful Czech toast without teleporting.
    let countryside_err = check_city_service_access(
        "freekrajina",
        [0.0, 0.0, 0.0],
        CityServiceKind::SalieriGarage,
    )
    .expect_err("countryside has no Salieri garage");
    assert!(countryside_err.contains("Little Italy"));
}

#[test]
fn mouse_look_rmb_hold_tracks_cursor_and_raw_motion_and_clears_on_release() {
    let mut tracker = InteractiveInputTracker::default();

    // Moving the cursor without RMB held or F4 lock active updates baseline only.
    tracker.on_cursor_moved(100.0, 200.0, true);
    tracker.on_cursor_moved(140.0, 180.0, true);
    let idle_tick = tracker.take_tick_input();
    assert_eq!(idle_tick.look_yaw_delta, 0.0);
    assert_eq!(idle_tick.look_pitch_delta, 0.0);
    assert_eq!(tracker.last_cursor_pos, Some([140.0, 180.0]));

    // Holding RMB enables cursor-delta accumulation; moving up (-dy) pitches negatively (tilts camera UP via -sin(pitch) > 0).
    tracker.on_mouse_button(MouseButton::Right, ElementState::Pressed);
    assert!(tracker.right_mouse_held);
    tracker.on_cursor_moved(165.0, 160.0, true);
    let tick1 = tracker.take_tick_input();
    assert!((tick1.look_yaw_delta - 25.0 * MOUSE_LOOK_RAD_PER_PX).abs() < 1e-6);
    assert!((tick1.look_pitch_delta - (-20.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);

    // Drained deltas reset to zero on the following tick.
    let tick2 = tracker.take_tick_input();
    assert_eq!(tick2.look_yaw_delta, 0.0);
    assert_eq!(tick2.look_pitch_delta, 0.0);

    // Disabled state (e.g. pause/options/map open) suppresses deltas while updating baseline.
    tracker.on_cursor_moved(200.0, 220.0, false);
    tracker.on_raw_mouse_motion(30.0, -15.0, false);
    let disabled_tick = tracker.take_tick_input();
    assert_eq!(disabled_tick.look_yaw_delta, 0.0);
    assert_eq!(disabled_tick.look_pitch_delta, 0.0);
    assert_eq!(tracker.last_cursor_pos, Some([200.0, 220.0]));

    // Mouse-look adds cleanly on top of keyboard arrow orbit deltas.
    assert!(!tracker.on_key(KeyCode::ArrowRight, ElementState::Pressed, false, false));
    tracker.on_raw_mouse_motion(10.0, -5.0, true);
    let combined = tracker.take_tick_input();
    assert!(
        (combined.look_yaw_delta - (CAMERA_ORBIT_YAW_STEP_RAD + 10.0 * MOUSE_LOOK_RAD_PER_PX))
            .abs()
            < 1e-6
    );
    assert!((combined.look_pitch_delta - (-5.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);
    assert!(!tracker.on_key(KeyCode::ArrowRight, ElementState::Released, false, false));

    // Releasing RMB clears right_mouse_held and last_cursor_pos so re-pressing never jumps.
    tracker.on_mouse_button(MouseButton::Right, ElementState::Released);
    assert!(!tracker.right_mouse_held);
    assert_eq!(tracker.last_cursor_pos, None);
    tracker.on_raw_mouse_motion(20.0, 20.0, true);
    assert_eq!(tracker.take_tick_input().look_yaw_delta, 0.0);

    tracker.on_mouse_button(MouseButton::Right, ElementState::Pressed);
    tracker.on_cursor_moved(500.0, 400.0, true);
    let first_after_repress = tracker.take_tick_input();
    assert_eq!(first_after_repress.look_yaw_delta, 0.0);
    assert_eq!(first_after_repress.look_pitch_delta, 0.0);
    assert_eq!(tracker.last_cursor_pos, Some([500.0, 400.0]));
}

#[test]
fn mouse_look_f4_toggle_enables_and_disables_locked_camera_orbit() {
    let mut tracker = InteractiveInputTracker::default();
    assert!(!tracker.mouse_look_locked);

    // Synthetic and repeat F4 presses do not toggle lock.
    assert!(!tracker.on_key(KeyCode::F4, ElementState::Pressed, false, true));
    assert!(!tracker.mouse_look_locked);
    assert!(!tracker.on_key(KeyCode::F4, ElementState::Pressed, true, false));
    assert!(!tracker.mouse_look_locked);

    // Fresh F4 press locks mouse-look ON without requiring RMB.
    assert!(!tracker.on_key(KeyCode::F4, ElementState::Pressed, false, false));
    assert!(tracker.mouse_look_locked);
    assert!(!tracker.on_key(KeyCode::F4, ElementState::Released, false, false));

    tracker.on_cursor_moved(300.0, 300.0, true);
    tracker.on_cursor_moved(290.0, 315.0, true);
    let tick = tracker.take_tick_input();
    assert!((tick.look_yaw_delta - (-10.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);
    assert!((tick.look_pitch_delta - (15.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);

    // Raw mouse motion also works while F4 lock is active.
    tracker.on_raw_mouse_motion(12.0, -8.0, true);
    let raw_tick = tracker.take_tick_input();
    assert!((raw_tick.look_yaw_delta - 12.0 * MOUSE_LOOK_RAD_PER_PX).abs() < 1e-6);
    assert!((raw_tick.look_pitch_delta - (-8.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);

    // Pressing F4 again disables mouse-look lock.
    assert!(!tracker.on_key(KeyCode::F4, ElementState::Pressed, false, false));
    assert!(!tracker.mouse_look_locked);
    tracker.on_raw_mouse_motion(40.0, -40.0, true);
    let after_unlock = tracker.take_tick_input();
    assert_eq!(after_unlock.look_yaw_delta, 0.0);
    assert_eq!(after_unlock.look_pitch_delta, 0.0);
}

#[test]
fn mouse_look_clamps_extreme_deltas_and_ignores_non_finite_values() {
    let mut tracker = InteractiveInputTracker::default();
    tracker.on_mouse_button(MouseButton::Right, ElementState::Pressed);

    // Single huge spike clamps to +/- MAX_MOUSE_LOOK_DELTA_RAD.
    tracker.on_raw_mouse_motion(5000.0, -5000.0, true);
    let clamped_pos = tracker.take_tick_input();
    assert!((clamped_pos.look_yaw_delta - MAX_MOUSE_LOOK_DELTA_RAD).abs() < 1e-6);
    assert!((clamped_pos.look_pitch_delta - (-MAX_MOUSE_LOOK_DELTA_RAD)).abs() < 1e-6);

    // Multiple deltas accumulating past limit clamp cleanly.
    tracker.on_raw_mouse_motion(-60.0, 60.0, true);
    tracker.on_raw_mouse_motion(-60.0, 60.0, true);
    let clamped_neg = tracker.take_tick_input();
    assert!((clamped_neg.look_yaw_delta - (-MAX_MOUSE_LOOK_DELTA_RAD)).abs() < 1e-6);
    assert!((clamped_neg.look_pitch_delta - MAX_MOUSE_LOOK_DELTA_RAD).abs() < 1e-6);

    // Non-finite cursor or raw values are ignored without corrupting state.
    tracker.on_cursor_moved(100.0, 100.0, true);
    tracker.on_cursor_moved(f64::NAN, 120.0, true);
    tracker.on_cursor_moved(120.0, f64::INFINITY, true);
    tracker.on_raw_mouse_motion(f64::NAN, f64::NEG_INFINITY, true);
    assert_eq!(tracker.last_cursor_pos, Some([100.0, 100.0]));
    let clean = tracker.take_tick_input();
    assert_eq!(clean.look_yaw_delta, 0.0);
    assert_eq!(clean.look_pitch_delta, 0.0);
}

#[test]
fn mouse_look_focus_loss_resets_deltas_rmb_hold_and_cursor_baseline() {
    let mut tracker = InteractiveInputTracker::default();
    tracker.on_cursor_moved(250.0, 180.0, true);
    tracker.on_mouse_button(MouseButton::Right, ElementState::Pressed);
    tracker.on_cursor_moved(280.0, 160.0, true);
    assert!(tracker.pending_mouse_yaw_delta > 0.0);
    assert!(tracker.pending_mouse_pitch_delta < 0.0);
    assert!(tracker.right_mouse_held);
    assert_eq!(tracker.last_cursor_pos, Some([280.0, 160.0]));

    tracker.on_focus_lost();
    assert_eq!(tracker.pending_mouse_yaw_delta, 0.0);
    assert_eq!(tracker.pending_mouse_pitch_delta, 0.0);
    assert!(!tracker.right_mouse_held);
    assert_eq!(tracker.last_cursor_pos, None);

    let after_blur = tracker.take_tick_input();
    assert_eq!(after_blur.look_yaw_delta, 0.0);
    assert_eq!(after_blur.look_pitch_delta, 0.0);

    // Motion after blur does not accumulate until RMB is pressed again.
    tracker.on_raw_mouse_motion(50.0, -50.0, true);
    let still_zero = tracker.take_tick_input();
    assert_eq!(still_zero.look_yaw_delta, 0.0);
    assert_eq!(still_zero.look_pitch_delta, 0.0);
}

#[test]
fn digit3_and_digit4_select_pump_shotgun_and_baseball_bat_as_edge_triggers() {
    let mut tracker = InteractiveInputTracker::default();

    // Digit3 selects slot 3 (Pump Shotgun) for a single tick.
    assert!(!tracker.on_key(KeyCode::Digit3, ElementState::Pressed, false, false));
    let t1 = tracker.take_tick_input();
    assert_eq!(t1.select_weapon_slot, Some(3));
    assert_eq!(tracker.take_tick_input().select_weapon_slot, None);

    // Digit4 selects slot 4 (Baseball Bat) for a single tick.
    assert!(!tracker.on_key(KeyCode::Digit4, ElementState::Pressed, false, false));
    let t2 = tracker.take_tick_input();
    assert_eq!(t2.select_weapon_slot, Some(4));
    assert_eq!(tracker.take_tick_input().select_weapon_slot, None);

    // Repeat, synthetic, and release events must not trigger Digit3/Digit4.
    assert!(!tracker.on_key(KeyCode::Digit3, ElementState::Pressed, true, false));
    assert!(!tracker.on_key(KeyCode::Digit4, ElementState::Pressed, true, false));
    assert!(!tracker.on_key(KeyCode::Digit3, ElementState::Pressed, false, true));
    assert!(!tracker.on_key(KeyCode::Digit4, ElementState::Pressed, false, true));
    assert!(!tracker.on_key(KeyCode::Digit3, ElementState::Released, false, false));
    assert!(!tracker.on_key(KeyCode::Digit4, ElementState::Released, false, false));
    assert_eq!(tracker.take_tick_input().select_weapon_slot, None);

    // Focus loss clears an unconsumed Digit3 or Digit4 selection.
    assert!(!tracker.on_key(KeyCode::Digit3, ElementState::Pressed, false, false));
    tracker.on_focus_lost();
    assert_eq!(tracker.take_tick_input().select_weapon_slot, None);
    assert!(!tracker.on_key(KeyCode::Digit4, ElementState::Pressed, false, false));
    tracker.on_focus_lost();
    assert_eq!(tracker.take_tick_input().select_weapon_slot, None);
}

#[test]
fn weapon_showcase_script_parses_and_matches_m32_keyframes() {
    for alias in [
        "weapon-showcase",
        "weapon_showcase",
        "weapons",
        "Weapon-Showcase",
        " WEAPONS ",
    ] {
        assert_eq!(
            ScriptedAction::parse(alias).unwrap(),
            ScriptedAction::WeaponShowcase,
            "failed to parse weapon showcase alias '{alias}'"
        );
    }

    let expected_select = |t: u32| match t {
        0 => Some(1),
        45 => Some(2),
        95 => Some(3),
        140 => Some(4),
        _ => None,
    };
    let expected_fire = |t: u32| matches!(t, 12 | 30 | 55 | 62 | 69 | 110 | 155);

    for t in 0..=180 {
        let inp = ScriptedAction::WeaponShowcase.input_for_tick(t, false);
        assert_eq!(
            inp.select_weapon_slot,
            expected_select(t),
            "unexpected weapon slot at tick {t}"
        );
        assert_eq!(
            inp.fire_weapon,
            expected_fire(t),
            "unexpected fire_weapon at tick {t}"
        );
        assert_eq!(inp.forward, 0.0);
        assert_eq!(inp.backward, 0.0);
        assert_eq!(inp.left, 0.0);
        assert_eq!(inp.right, 0.0);
        assert!(!inp.reload_weapon);
        assert!(!inp.toggle_holster);
    }

    // Post-sequence (>= 175) is clean default idle.
    assert_eq!(
        ScriptedAction::WeaponShowcase.input_for_tick(175, false),
        GameplayInputState::default()
    );
}

#[test]
fn morello_party_script_parses_and_matches_m33_keyframes() {
    for alias in [
        "morello-party",
        "morello_party",
        "mise03-morello",
        "Morello-Party",
        " MISE03-MORELLO ",
    ] {
        assert_eq!(
            ScriptedAction::parse(alias).unwrap(),
            ScriptedAction::MorelloParty,
            "failed to parse morello party alias '{alias}'"
        );
    }

    for t in 0..=120 {
        let inp = ScriptedAction::MorelloParty.input_for_tick(t, false);
        assert_eq!(
            inp.select_weapon_slot,
            (t == 0).then_some(4),
            "unexpected weapon slot at tick {t}"
        );
        assert_eq!(inp.forward, 1.0, "expected forward sprint at tick {t}");
        assert!(
            inp.sprint_or_handbrake,
            "expected sprint_or_handbrake at tick {t}"
        );
        assert_eq!(
            inp.fire_weapon,
            t > 0 && t.is_multiple_of(30),
            "unexpected swing at tick {t}"
        );
        assert_eq!(inp.backward, 0.0);
        assert_eq!(inp.left, 0.0);
        assert_eq!(inp.right, 0.0);
        assert!(!inp.reload_weapon);
        assert!(!inp.toggle_holster);
    }
}

#[test]
fn parnik_mission_script_parses_and_matches_m33_keyframes() {
    for alias in [
        "parnik-mission",
        "parnik_mission",
        "mise14-parnik",
        "Parnik-Mission",
        " MISE14-PARNIK ",
    ] {
        assert_eq!(
            ScriptedAction::parse(alias).unwrap(),
            ScriptedAction::ParnikMission,
            "failed to parse parnik mission alias '{alias}'"
        );
    }

    for t in 0..=100 {
        let inp = ScriptedAction::ParnikMission.input_for_tick(t, false);
        assert_eq!(
            inp.select_weapon_slot,
            (t == 0).then_some(1),
            "unexpected weapon slot at tick {t}"
        );
        assert_eq!(inp.forward, 1.0, "expected forward walk at tick {t}");
        assert!(
            !inp.sprint_or_handbrake,
            "expected steady deck walk at tick {t}"
        );
        assert_eq!(inp.fire_weapon, t == 70, "unexpected shot at tick {t}");
        assert_eq!(inp.backward, 0.0);
        assert_eq!(inp.left, 0.0);
        assert_eq!(inp.right, 0.0);
        assert!(!inp.reload_weapon);
        assert!(!inp.toggle_holster);
    }
}

#[test]
fn interactive_input_tracker_maps_digit5_digit6_and_key_g_one_shot() {
    let mut tracker = InteractiveInputTracker::default();

    // Digit5 -> Molotov (slot 5)
    assert!(!tracker.on_key(KeyCode::Digit5, ElementState::Pressed, false, false));
    let tick1 = tracker.take_tick_input();
    assert_eq!(tick1.select_weapon_slot, Some(5));
    assert!(!tick1.use_medkit_pressed);
    // One-shot: next tick clears select_weapon_slot.
    assert_eq!(tracker.take_tick_input().select_weapon_slot, None);

    // Digit6 -> Frag Grenade (slot 6)
    assert!(!tracker.on_key(KeyCode::Digit6, ElementState::Pressed, false, false));
    let tick2 = tracker.take_tick_input();
    assert_eq!(tick2.select_weapon_slot, Some(6));
    assert!(!tick2.use_medkit_pressed);

    // KeyG -> one-shot Medkit heal
    assert!(!tracker.on_key(KeyCode::KeyG, ElementState::Pressed, false, false));
    let tick3 = tracker.take_tick_input();
    assert!(tick3.use_medkit_pressed);
    assert!(!tracker.take_tick_input().use_medkit_pressed);

    // Focus loss clears pending medkit trigger.
    let _ = tracker.on_key(KeyCode::KeyG, ElementState::Pressed, false, false);
    tracker.on_focus_lost();
    assert!(!tracker.take_tick_input().use_medkit_pressed);
}

#[test]
fn next_chapter_enter_key_emits_interactive_exit_reason_only_without_modals() {
    let mut pending: Option<InteractiveExitReason> = None;

    // Suppressed when pause/options/map modal is open.
    for (opts, map, pause) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        assert!(!handle_next_chapter_enter_key(
            Some("mise02a-taxi"),
            opts,
            map,
            pause,
            &mut pending,
            KeyCode::Enter,
            ElementState::Pressed,
            false,
            false,
        ));
        assert_eq!(pending, None);
    }

    // Suppressed when no target, on release, on repeat, or on synthetic press.
    assert!(!handle_next_chapter_enter_key(
        None,
        false,
        false,
        false,
        &mut pending,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    ));
    assert!(!handle_next_chapter_enter_key(
        Some("mise02a-taxi"),
        false,
        false,
        false,
        &mut pending,
        KeyCode::Enter,
        ElementState::Released,
        false,
        false,
    ));
    assert!(!handle_next_chapter_enter_key(
        Some("mise02a-taxi"),
        false,
        false,
        false,
        &mut pending,
        KeyCode::Enter,
        ElementState::Pressed,
        true,
        false,
    ));
    assert!(!handle_next_chapter_enter_key(
        Some("mise02a-taxi"),
        false,
        false,
        false,
        &mut pending,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        true,
    ));
    assert_eq!(pending, None);

    // Active completion + Enter without modals -> NextMission("mise02a-taxi").
    assert!(handle_next_chapter_enter_key(
        Some("mise02a-taxi"),
        false,
        false,
        false,
        &mut pending,
        KeyCode::Enter,
        ElementState::Pressed,
        false,
        false,
    ));
    assert_eq!(
        pending.take(),
        Some(InteractiveExitReason::NextMission("mise02a-taxi".into()))
    );

    // NumpadEnter also transitions cleanly.
    assert!(handle_next_chapter_enter_key(
        Some("fmv konec"),
        false,
        false,
        false,
        &mut pending,
        KeyCode::NumpadEnter,
        ElementState::Pressed,
        false,
        false,
    ));
    assert_eq!(
        pending.take(),
        Some(InteractiveExitReason::NextMission("fmv konec".into()))
    );
}

#[test]
fn molotov_showcase_and_gallery_finale_scripts_parse_and_match_keyframes() {
    for alias in [
        "molotov-showcase",
        "molotov_showcase",
        "molotov",
        "grenades",
        "Molotov-Showcase",
    ] {
        assert_eq!(
            ScriptedAction::parse(alias).unwrap(),
            ScriptedAction::MolotovShowcase,
            "failed to parse molotov-showcase alias '{alias}'"
        );
    }
    for alias in [
        "gallery-finale",
        "gallery_finale",
        "gallery",
        "mise20-galery",
        "Gallery-Finale",
    ] {
        assert_eq!(
            ScriptedAction::parse(alias).unwrap(),
            ScriptedAction::GalleryFinale,
            "failed to parse gallery-finale alias '{alias}'"
        );
    }

    // MolotovShowcase: 0..=5 select Molotov (5), tick 8 throw, 10..=45 watch,
    // tick 50 select Frag Grenade (6), tick 54 throw, 55..=145 watch.
    for t in 0..=5 {
        let inp = ScriptedAction::MolotovShowcase.input_for_tick(t, false);
        assert_eq!(inp.select_weapon_slot, Some(5));
        assert!(!inp.fire_weapon);
    }
    assert!(
        ScriptedAction::MolotovShowcase
            .input_for_tick(8, false)
            .fire_weapon
    );
    for t in 10..=45 {
        assert_eq!(
            ScriptedAction::MolotovShowcase.input_for_tick(t, false),
            GameplayInputState::default()
        );
    }
    assert_eq!(
        ScriptedAction::MolotovShowcase
            .input_for_tick(50, false)
            .select_weapon_slot,
        Some(6)
    );
    assert!(
        ScriptedAction::MolotovShowcase
            .input_for_tick(54, false)
            .fire_weapon
    );
    for t in 55..=145 {
        assert_eq!(
            ScriptedAction::MolotovShowcase.input_for_tick(t, false),
            GameplayInputState::default()
        );
    }

    // GalleryFinale: Thompson (2), advance & bursts, Molotov (5) + throw, G Medkit, return fire.
    assert_eq!(
        ScriptedAction::GalleryFinale
            .input_for_tick(0, false)
            .select_weapon_slot,
        Some(2)
    );
    assert!(
        ScriptedAction::GalleryFinale
            .input_for_tick(20, false)
            .fire_weapon
    );
    assert_eq!(
        ScriptedAction::GalleryFinale
            .input_for_tick(20, false)
            .forward,
        1.0
    );
    assert_eq!(
        ScriptedAction::GalleryFinale
            .input_for_tick(56, false)
            .select_weapon_slot,
        Some(5)
    );
    assert!(
        ScriptedAction::GalleryFinale
            .input_for_tick(62, false)
            .fire_weapon
    );
    assert!(
        ScriptedAction::GalleryFinale
            .input_for_tick(72, false)
            .use_medkit_pressed
    );
    assert_eq!(
        ScriptedAction::GalleryFinale
            .input_for_tick(80, false)
            .select_weapon_slot,
        Some(2)
    );
    assert!(
        ScriptedAction::GalleryFinale
            .input_for_tick(93, false)
            .fire_weapon
    );
}

#[test]
fn milestone37_crouch_jump_controls_and_combat_mechanics_showcase() {
    // 1. ControlLeft / ControlRight (held) -> crouch; Space (press, !repeat) -> jump_pressed;
    //    KeyC preserved as camera cycle; Space still engages handbrake while held.
    let mut tracker = InteractiveInputTracker::default();
    assert!(!tracker.on_key(KeyCode::ControlLeft, ElementState::Pressed, false, false));
    let t1 = tracker.take_tick_input();
    assert!(t1.crouch);
    assert!(!t1.jump_pressed);

    // Held crouch persists until released.
    assert!(tracker.take_tick_input().crouch);
    assert!(!tracker.on_key(KeyCode::ControlLeft, ElementState::Released, false, false));
    assert!(!tracker.take_tick_input().crouch);

    // ControlRight also activates crouch; focus loss clears it.
    assert!(!tracker.on_key(KeyCode::ControlRight, ElementState::Pressed, false, false));
    assert!(tracker.take_tick_input().crouch);
    tracker.on_focus_lost();
    assert!(!tracker.take_tick_input().crouch);

    // Shift sprints on foot without triggering jump or space-handbrake.
    assert!(!tracker.on_key(KeyCode::ShiftLeft, ElementState::Pressed, false, false));
    let shift_tick = tracker.take_tick_input();
    assert!(shift_tick.sprint_or_handbrake);
    assert!(!shift_tick.handbrake);
    assert!(!shift_tick.jump_pressed);
    assert!(!tracker.on_key(KeyCode::ShiftLeft, ElementState::Released, false, false));
    assert!(!tracker.take_tick_input().sprint_or_handbrake);

    // Space triggers jump_pressed for a single tick and engages in-car handbrake while held
    // WITHOUT injecting on-foot sprint_or_handbrake.
    assert!(!tracker.on_key(KeyCode::Space, ElementState::Pressed, false, false));
    let jump_tick = tracker.take_tick_input();
    assert!(jump_tick.jump_pressed);
    assert!(jump_tick.handbrake);
    assert!(!jump_tick.sprint_or_handbrake);

    // OS key repeat on Space must NOT re-trigger jump_pressed.
    assert!(!tracker.on_key(KeyCode::Space, ElementState::Pressed, true, false));
    let hold_tick = tracker.take_tick_input();
    assert!(!hold_tick.jump_pressed);
    assert!(hold_tick.handbrake);
    assert!(!hold_tick.sprint_or_handbrake);
    assert!(!tracker.on_key(KeyCode::Space, ElementState::Released, false, false));
    assert!(!tracker.take_tick_input().handbrake);

    // Focus loss clears an unconsumed jump_pressed edge trigger.
    assert!(!tracker.on_key(KeyCode::Space, ElementState::Pressed, false, false));
    tracker.on_focus_lost();
    assert!(!tracker.take_tick_input().jump_pressed);

    // KeyC remains camera cycle (does not crouch).
    assert!(!tracker.on_key(KeyCode::KeyC, ElementState::Pressed, false, false));
    let cam_tick = tracker.take_tick_input();
    assert!(cam_tick.camera_cycle_pressed);
    assert!(!cam_tick.crouch);

    // 2. ScriptedAction::CombatMechanicsShowcase parsing and deterministic keyframes.
    for alias in [
        "combat-mechanics-showcase",
        "combat_mechanics_showcase",
        "combat-mechanics",
        "combat_mechanics",
        "Combat-Mechanics-Showcase",
    ] {
        assert_eq!(
            ScriptedAction::parse(alias).unwrap(),
            ScriptedAction::CombatMechanicsShowcase,
            "failed to parse combat-mechanics-showcase alias '{alias}'"
        );
    }

    // Tick 0: idle baseline.
    assert_eq!(
        ScriptedAction::CombatMechanicsShowcase.input_for_tick(0, false),
        GameplayInputState::default()
    );
    // Ticks 1..=30: crouch walk forward.
    for t in 1..=30 {
        let inp = ScriptedAction::CombatMechanicsShowcase.input_for_tick(t, false);
        assert!(inp.crouch, "expected crouch at tick {t}");
        assert_eq!(inp.forward, 1.0, "expected forward=1.0 at tick {t}");
        assert!(!inp.jump_pressed);
    }
    // Tick 35: jump.
    let jump = ScriptedAction::CombatMechanicsShowcase.input_for_tick(35, false);
    assert!(jump.jump_pressed);
    assert!(!jump.crouch);
    // Ticks 50..=120: select Colt 1911 on tick 50 and fire at hostile targets.
    assert_eq!(
        ScriptedAction::CombatMechanicsShowcase
            .input_for_tick(50, false)
            .select_weapon_slot,
        Some(1)
    );
    assert!(
        (50..=120).any(|t| {
            ScriptedAction::CombatMechanicsShowcase
                .input_for_tick(t, false)
                .fire_weapon
        }),
        "expected weapon fire during ticks 50..=120"
    );
    // Ticks 121..=160: approach and trigger interact.
    for t in 121..=160 {
        let inp = ScriptedAction::CombatMechanicsShowcase.input_for_tick(t, false);
        assert_eq!(
            inp.forward, 1.0,
            "expected approach forward=1.0 at tick {t}"
        );
    }
    assert!(
        (121..=160).any(|t| {
            ScriptedAction::CombatMechanicsShowcase
                .input_for_tick(t, false)
                .enter_exit_car_pressed
        }),
        "expected interact trigger during ticks 121..=160"
    );
}

#[test]
fn carcyclopedia_state_controls_orbit_camera_script_and_native_save_mirror() {
    assert!(is_carcyclopedia_mission("autosalon"));
    assert!(is_carcyclopedia_mission("AUTOSALON"));
    assert!(!is_carcyclopedia_mission("MISE01"));

    for alias in [
        "carcyclopedia-showcase",
        "carcyclopedia_showcase",
        "carcyclopedia",
        "autosalon",
    ] {
        assert_eq!(
            ScriptedAction::parse(alias).unwrap(),
            ScriptedAction::CarcyclopediaShowcase
        );
    }

    let mut cc = CarcyclopediaHostState::load_for_installation(None, None);
    assert!(cc.entries.len() >= 3);
    assert_eq!(cc.selected_index, 0);
    assert!(cc.auto_rotate);

    let initial_yaw = cc.turntable_yaw;
    cc.tick(100);
    assert!(cc.turntable_yaw != initial_yaw);

    assert_eq!(
        cc.handle_key(KeyCode::ArrowRight),
        Some(CarcyclopediaKeyOutcome::Consumed)
    );
    assert_eq!(cc.selected_index, 1);
    assert_eq!(
        cc.handle_key(KeyCode::KeyA),
        Some(CarcyclopediaKeyOutcome::Consumed)
    );
    assert_eq!(cc.selected_index, 0);

    let zoom_before = cc.zoom;
    assert_eq!(
        cc.handle_key(KeyCode::ArrowUp),
        Some(CarcyclopediaKeyOutcome::Consumed)
    );
    assert!(cc.zoom < zoom_before);
    assert_eq!(
        cc.handle_key(KeyCode::ArrowDown),
        Some(CarcyclopediaKeyOutcome::Consumed)
    );

    assert_eq!(
        cc.handle_key(KeyCode::KeyR),
        Some(CarcyclopediaKeyOutcome::Consumed)
    );
    assert!(!cc.auto_rotate);
    let frozen_yaw = cc.turntable_yaw;
    cc.tick(200);
    assert_eq!(cc.turntable_yaw, frozen_yaw);

    assert_eq!(
        cc.handle_key(KeyCode::Escape),
        Some(CarcyclopediaKeyOutcome::ExitToMainMenu)
    );

    let card = cc.to_hud_card();
    assert!(card.index_label.starts_with("1 / "));
    assert!(card.footer_hint.contains("LMB") && card.footer_hint.contains("Zoom"));

    let pose = cc.compute_orbit_camera_pose(None, None, None);
    assert!(pose.eye_pc.iter().all(|v| v.is_finite()));
    assert!(pose.forward_pc.iter().all(|v| v.is_finite()));
    let dist_origin = glam::Vec3::from_array(pose.eye_pc).length();
    assert!(
        (3.8..=8.5).contains(&dist_origin),
        "fallback showroom camera distance must stay inside showroom bounds: {dist_origin}"
    );

    // Verify is_named_scene_camera accepts autosalon / autosalon2 and showroom
    // orbit camera stays strictly <= 8.5m from NGon02 across all zoom levels.
    assert!(is_named_scene_camera("autosalon"));
    assert!(is_named_scene_camera("AutoSalon2"));
    let ngon = [2.0_f32, 0.1, -1.5];
    let far_cam = [25.0_f32, 18.0, 20.0];
    for zoom in [0.55_f32, 1.0, 1.85] {
        cc.zoom = zoom;
        let showroom_pose = cc.compute_orbit_camera_pose(Some(ngon), Some(far_cam), None);
        let dist =
            (glam::Vec3::from_array(showroom_pose.eye_pc) - glam::Vec3::from_array(ngon)).length();
        assert!(
            (3.8..=8.5).contains(&dist),
            "showroom orbit camera at zoom={zoom} must stay strictly <= 8.5m from NGon02, got {dist:.2}m"
        );
        let rel_y = showroom_pose.eye_pc[1] - ngon[1];
        assert!(
            (1.5..=3.6).contains(&rel_y),
            "showroom eye height must stay inside showroom ceiling, got {rel_y:.2}m"
        );
    }

    // Verify native encrypted savegame/mafia000.sav & mafia000.000 mirror round-trips via GStream.
    let tmp_dir = std::env::temp_dir().join(format!(
        "lhr-native-save-mirror-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let profile = GameSaveProfile {
        version: SAVE_PROFILE_VERSION,
        slot: 1,
        mission_name: "MISE01".into(),
        player_pos: [1.0, 2.0, 3.0],
        player_yaw: 0.5,
        player_health: 92,
        car_health: 100.0,
        cash_usd: 500,
        fares_completed: 2,
        completed_missions: Vec::new(),
        garage_cars: Vec::new(),
        unlocked_weapons_mask: 0,
    };
    let (prof_path, save_path) =
        mirror_native_encrypted_save_headers(&tmp_dir, &profile, 0, "Tommy").unwrap();
    assert!(prof_path.exists());
    assert!(save_path.exists());

    // Also verify non-zero active profile writes mafia002.sav & mafia002.000 with its own name.
    let (prof2_path, save2_path) =
        mirror_native_encrypted_save_headers(&tmp_dir, &profile, 2, "Paulie").unwrap();
    assert!(prof2_path.ends_with("mafia002.sav"));
    assert!(save2_path.ends_with("mafia002.000"));
    let prof2_raw = std::fs::read(&prof2_path).unwrap();
    let mut prof2_dec = prof2_raw[24..].to_vec();
    let mut s_p2 = GStream::new();
    s_p2.set_params(PROFILE_MAGIC, true, false);
    s_p2.decrypt_in_place(&mut prof2_dec);
    let decoded_p2 = ProfileFileHead::from_bytes(&prof2_dec).expect("valid Paulie ProfileFileHead");
    assert_eq!(decoded_p2.number, 2);
    assert_eq!(decoded_p2.name_str(), "Paulie");

    // Decrypt both files with GStream::decrypt_in_place and verify exact binary headers
    // (full 1,052-byte retail Game.exe profile payload: head + 60 controls + settings + tail).
    let prof_raw = std::fs::read(&prof_path).unwrap();
    assert_eq!(
        prof_raw.len(),
        24 + lhr_engine::binary_savegame::retail_game_exe::RETAIL_PROFILE_PAYLOAD_BYTES
    );
    let retail_prof =
        lhr_engine::binary_savegame::retail_game_exe::decode_retail_profile_bytes(&prof_raw)
            .expect("valid full retail Game.exe mafia000.sav");
    assert_eq!(retail_prof.head.name_str(), "Tommy");
    let mut prof_dec = prof_raw[24..].to_vec();
    let mut s1 = GStream::new();
    s1.set_params(PROFILE_MAGIC, true, false);
    s1.decrypt_in_place(&mut prof_dec);
    let decoded_prof = ProfileFileHead::from_bytes(&prof_dec).expect("valid ProfileFileHead");
    assert_eq!(decoded_prof.magic, PROFILE_MAGIC);
    assert_eq!(decoded_prof.version, PROFILE_VERSION);
    assert_eq!(decoded_prof.name_str(), "Tommy");

    let save_raw = std::fs::read(&save_path).unwrap();
    assert_eq!(
        save_raw.len(),
        24 + lhr_engine::load_save_ui::SAVEGAME_HEAD_BYTES
            + lhr_engine::load_save_ui::SAVEGAME_INFO_BYTES
    );
    let mut save_dec = save_raw[24..].to_vec();
    let mut s2 = GStream::new();
    s2.set_params(SAVEGAME_MAGIC, true, false);
    s2.decrypt_in_place(&mut save_dec);
    let decoded_save = SaveGameFileHead::from_bytes(&save_dec).expect("valid SaveGameFileHead");
    let decoded_info =
        SaveGameInfo::from_bytes(&save_dec[lhr_engine::load_save_ui::SAVEGAME_HEAD_BYTES..])
            .expect("valid SaveGameInfo");
    assert_eq!(decoded_save.magic, SAVEGAME_MAGIC);
    assert_eq!(decoded_save.version, SAVEGAME_VERSION);
    assert_eq!(decoded_info.health, 92);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn milestone43_championship_and_police_scripts_and_config_defaults() {
    for alias in [
        "championship-showcase",
        "championship_showcase",
        "championship",
        "grand-prix",
    ] {
        assert_eq!(
            ScriptedAction::parse(alias).unwrap(),
            ScriptedAction::ChampionshipShowcase
        );
    }
    for alias in [
        "police-showcase",
        "police_showcase",
        "police",
        "police-pursuit",
    ] {
        assert_eq!(
            ScriptedAction::parse(alias).unwrap(),
            ScriptedAction::PoliceShowcase
        );
    }

    // ChampionshipShowcase drives forward in car and attempts to board if on foot.
    assert!(
        ScriptedAction::ChampionshipShowcase
            .input_for_tick(0, false)
            .enter_exit_car_pressed
    );
    let champ_drive = ScriptedAction::ChampionshipShowcase.input_for_tick(25, true);
    assert!(champ_drive.forward > 0.5);

    // PoliceShowcase exits car if seated, equips Thompson (slot 2), and fires bursts.
    assert!(
        ScriptedAction::PoliceShowcase
            .input_for_tick(0, true)
            .enter_exit_car_pressed
    );
    assert_eq!(
        ScriptedAction::PoliceShowcase
            .input_for_tick(6, false)
            .select_weapon_slot,
        Some(2)
    );
    assert!(
        ScriptedAction::PoliceShowcase
            .input_for_tick(12, false)
            .fire_weapon
    );

    // InteractiveGameplayConfig defaults safely to championship_mode=false & pending_binary_save=None.
    let cfg = InteractiveGameplayConfig::new(PathBuf::from("game"), "mise06-autodrom");
    assert!(!cfg.championship_mode);
    assert!(cfg.pending_binary_save.is_none());
}

#[test]
fn manual_shift_delta_edge_triggers_on_x_pageup_v_pagedown_and_consumes() {
    let mut tracker = InteractiveInputTracker::default();

    // KeyX triggers +1 once, then resets to 0 on the following tick.
    assert!(!tracker.on_key(KeyCode::KeyX, ElementState::Pressed, false, false));
    assert_eq!(tracker.take_tick_input().manual_shift_delta, 1);
    assert_eq!(tracker.take_tick_input().manual_shift_delta, 0);

    // Repeat and synthetic presses do not trigger shifts.
    assert!(!tracker.on_key(KeyCode::KeyX, ElementState::Pressed, true, false));
    assert!(!tracker.on_key(KeyCode::PageUp, ElementState::Pressed, false, true));
    assert!(!tracker.on_key(KeyCode::KeyV, ElementState::Pressed, true, false));
    assert!(!tracker.on_key(KeyCode::PageDown, ElementState::Pressed, false, true));
    assert_eq!(tracker.take_tick_input().manual_shift_delta, 0);

    // PageUp triggers +1; KeyV and PageDown each trigger -1.
    assert!(!tracker.on_key(KeyCode::PageUp, ElementState::Pressed, false, false));
    assert_eq!(tracker.take_tick_input().manual_shift_delta, 1);
    assert_eq!(tracker.take_tick_input().manual_shift_delta, 0);

    assert!(!tracker.on_key(KeyCode::KeyV, ElementState::Pressed, false, false));
    assert_eq!(tracker.take_tick_input().manual_shift_delta, -1);
    assert_eq!(tracker.take_tick_input().manual_shift_delta, 0);

    assert!(!tracker.on_key(KeyCode::PageDown, ElementState::Pressed, false, false));
    assert_eq!(tracker.take_tick_input().manual_shift_delta, -1);
    assert_eq!(tracker.take_tick_input().manual_shift_delta, 0);

    // Multiple upshifts or downshifts within one tick clamp to -1..=1.
    assert!(!tracker.on_key(KeyCode::KeyX, ElementState::Pressed, false, false));
    assert!(!tracker.on_key(KeyCode::PageUp, ElementState::Pressed, false, false));
    assert_eq!(tracker.take_tick_input().manual_shift_delta, 1);

    assert!(!tracker.on_key(KeyCode::KeyV, ElementState::Pressed, false, false));
    assert!(!tracker.on_key(KeyCode::PageDown, ElementState::Pressed, false, false));
    assert_eq!(tracker.take_tick_input().manual_shift_delta, -1);

    // Focus loss clears any unconsumed pending manual shift.
    assert!(!tracker.on_key(KeyCode::KeyX, ElementState::Pressed, false, false));
    tracker.on_focus_lost();
    assert_eq!(tracker.take_tick_input().manual_shift_delta, 0);
}

#[test]
fn mouse_look_applies_mouse_sensitivity_invert_y_and_guards_non_finite() {
    let mut tracker = InteractiveInputTracker::default();
    tracker.on_mouse_button(MouseButton::Right, ElementState::Pressed);

    // 2.0x sensitivity without Y inversion scales both axes cleanly.
    let high_sens = GameOptions {
        mouse_sensitivity: 2.0,
        invert_mouse_y: false,
        ..GameOptions::default()
    };
    tracker.on_raw_mouse_motion(10.0, -5.0, true);
    let tick_high = tracker.take_tick_input_with_options(&high_sens);
    assert!((tick_high.look_yaw_delta - (20.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);
    assert!((tick_high.look_pitch_delta - (-10.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);

    // 0.5x sensitivity with invert_mouse_y flips pitch sign and scales both axes.
    let low_inverted = GameOptions {
        mouse_sensitivity: 0.5,
        invert_mouse_y: true,
        ..GameOptions::default()
    };
    tracker.on_cursor_moved(100.0, 200.0, true);
    tracker.on_cursor_moved(120.0, 180.0, true);
    let tick_inv = tracker.take_tick_input_with_options(&low_inverted);
    assert!((tick_inv.look_yaw_delta - (10.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);
    assert!((tick_inv.look_pitch_delta - (10.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);

    // Non-finite or non-positive sensitivity safely falls back to 1.0x.
    for bad_sens in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.5] {
        let bad_opts = GameOptions {
            mouse_sensitivity: bad_sens,
            invert_mouse_y: true,
            ..GameOptions::default()
        };
        tracker.on_raw_mouse_motion(10.0, 4.0, true);
        let tick_safe = tracker.take_tick_input_with_options(&bad_opts);
        assert!(tick_safe.look_yaw_delta.is_finite());
        assert!(tick_safe.look_pitch_delta.is_finite());
        assert!((tick_safe.look_yaw_delta - (10.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);
        assert!((tick_safe.look_pitch_delta - (-4.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);
    }
}

#[test]
fn manual_transmission_forwarded_through_gameplay_input_into_vehicle_drive_step() {
    use lhr_engine::session_vehicle_audio_bridge::{
        step_vehicle_drive_with_input, VehicleDriveInput, VehicleDriveParams, VehicleDriveState,
    };

    let mut tracker = InteractiveInputTracker::default();
    let manual_opts = GameOptions {
        manual_transmission: true,
        ..GameOptions::default()
    };
    assert!(!tracker.on_key(KeyCode::KeyW, ElementState::Pressed, false, false));

    let params = VehicleDriveParams::default();
    let mut drive_state = VehicleDriveState::default();

    // Shift from neutral (0) to 1st gear via KeyX and accelerate hard.
    assert!(!tracker.on_key(KeyCode::KeyX, ElementState::Pressed, false, false));
    let shift1_input = tracker.take_tick_input_with_options(&manual_opts);
    assert!(shift1_input.manual_transmission);
    assert_eq!(shift1_input.manual_shift_delta, 1);

    let out1 = step_vehicle_drive_with_input(
        &mut drive_state,
        &params,
        VehicleDriveInput {
            throttle: shift1_input.forward,
            brake: shift1_input.backward,
            handbrake: shift1_input.handbrake,
            steer: shift1_input.right - shift1_input.left,
            manual_transmission: shift1_input.manual_transmission,
            manual_shift_delta: shift1_input.manual_shift_delta,
            fuel_empty: false,
        },
        1.0 / 60.0,
    );
    assert_eq!(out1.gear, 1);

    // Hold full throttle for 3 seconds without shifting: manual transmission holds gear 1.
    for _ in 0..180 {
        let hold_input = tracker.take_tick_input_with_options(&manual_opts);
        assert!(hold_input.manual_transmission);
        assert_eq!(hold_input.manual_shift_delta, 0);
        let out = step_vehicle_drive_with_input(
            &mut drive_state,
            &params,
            VehicleDriveInput {
                throttle: hold_input.forward,
                brake: hold_input.backward,
                handbrake: hold_input.handbrake,
                steer: hold_input.right - hold_input.left,
                manual_transmission: hold_input.manual_transmission,
                manual_shift_delta: hold_input.manual_shift_delta,
                fuel_empty: false,
            },
            1.0 / 60.0,
        );
        assert_eq!(out.gear, 1);
    }

    // Shift up to 2nd gear via PageUp, then down back to 1st gear via KeyV.
    assert!(!tracker.on_key(KeyCode::PageUp, ElementState::Pressed, false, false));
    let up_input = tracker.take_tick_input_with_options(&manual_opts);
    assert_eq!(up_input.manual_shift_delta, 1);
    let out_up = step_vehicle_drive_with_input(
        &mut drive_state,
        &params,
        VehicleDriveInput {
            throttle: up_input.forward,
            brake: up_input.backward,
            handbrake: up_input.handbrake,
            steer: up_input.right - up_input.left,
            manual_transmission: up_input.manual_transmission,
            manual_shift_delta: up_input.manual_shift_delta,
            fuel_empty: false,
        },
        1.0 / 60.0,
    );
    assert_eq!(out_up.gear, 2);

    assert!(!tracker.on_key(KeyCode::KeyV, ElementState::Pressed, false, false));
    let down_input = tracker.take_tick_input_with_options(&manual_opts);
    assert_eq!(down_input.manual_shift_delta, -1);
    let out_down = step_vehicle_drive_with_input(
        &mut drive_state,
        &params,
        VehicleDriveInput {
            throttle: down_input.forward,
            brake: down_input.backward,
            handbrake: down_input.handbrake,
            steer: down_input.right - down_input.left,
            manual_transmission: down_input.manual_transmission,
            manual_shift_delta: down_input.manual_shift_delta,
            fuel_empty: false,
        },
        1.0 / 60.0,
    );
    assert_eq!(out_down.gear, 1);
}

#[test]
fn fmv_video_candidates_and_resolution_handle_konec_intermezzo05_and_missing_gracefully() {
    let konec = fmv_video_candidates_for_mission("fmv konec");
    assert!(konec.iter().any(|c| c == "konec"));
    assert!(konec.iter().any(|c| c == "fmv konec"));

    let inter05 = fmv_video_candidates_for_mission("FMV intermezzo05");
    assert!(inter05.iter().any(|c| c == "intermezzo05"));
    assert!(inter05.iter().any(|c| c == "fmv intermezzo05"));

    assert!(fmv_video_candidates_for_mission("MISE01").is_empty());
    assert!(fmv_video_candidates_for_mission("freeride").is_empty());

    let tmp = std::env::temp_dir().join(format!("lhr-m58-fmv-resolve-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("videos")).unwrap();

    // Missing files return None cleanly so callers fall straight through to 3D scenes.
    assert_eq!(resolve_mission_fmv_video(&tmp, "fmv konec"), None);
    assert_eq!(resolve_mission_fmv_video(&tmp, "fmv intermezzo05"), None);

    // Matching .bik / .avi files resolve automatically.
    let konec_bik = tmp.join("videos").join("konec.bik");
    std::fs::write(&konec_bik, b"BIKi").unwrap();
    let resolved_konec = resolve_mission_fmv_video(&tmp, "fmv konec").unwrap();
    assert_eq!(resolved_konec.0, "konec");
    assert_eq!(resolved_konec.1, konec_bik);

    let inter05_avi = tmp.join("videos").join("intermezzo05.avi");
    std::fs::write(&inter05_avi, b"RIFF").unwrap();
    let resolved_inter = resolve_mission_fmv_video(&tmp, "fmv intermezzo05").unwrap();
    assert_eq!(resolved_inter.0, "intermezzo05");
    assert_eq!(resolved_inter.1, inter05_avi);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn in_window_fmv_state_machine_advances_queue_and_skips_cleanly_on_all_triggers() {
    #[derive(Debug)]
    struct MockPlayer {
        stopped: bool,
    }

    // Natural progression skips missing entries and advances logo1 -> logo2 -> Idle.
    let mut sm: InWindowFmvStateMachine<MockPlayer> = InWindowFmvStateMachine::new();
    assert_eq!(sm.phase(), InWindowFmvPhase::Idle);
    sm.enqueue("missing_logo", None);
    sm.enqueue("logo1", Some((800.0, 600.0)));
    sm.enqueue("logo2", Some((704.0, 400.0)));

    let open = |entry: &QueuedFmvEntry| {
        (entry.name != "missing_logo").then_some(MockPlayer { stopped: false })
    };
    assert!(sm.start_next_available(open));
    assert_eq!(
        sm.phase(),
        InWindowFmvPhase::Playing {
            name: "logo1".to_string()
        }
    );

    // Non-skip key is consumed without ending FMV playback.
    let mut stop_calls = 0usize;
    assert!(sm.handle_skip_input(FmvSkipInput::Key(KeyCode::KeyW), |p| {
        p.stopped = true;
        stop_calls += 1;
    }));
    assert_eq!(stop_calls, 0);
    assert!(sm.is_active());

    // Natural EOF advances cleanly from logo1 -> logo2 -> Idle.
    assert!(sm.finish_current_and_advance(
        |p| {
            p.stopped = true;
            stop_calls += 1;
        },
        open
    ));
    assert_eq!(stop_calls, 1);
    assert_eq!(
        sm.phase(),
        InWindowFmvPhase::Playing {
            name: "logo2".to_string()
        }
    );
    assert!(!sm.finish_current_and_advance(
        |p| {
            p.stopped = true;
            stop_calls += 1;
        },
        open
    ));
    assert_eq!(stop_calls, 2);
    assert_eq!(sm.phase(), InWindowFmvPhase::Idle);

    // Esc, Space, Enter, NumpadEnter, and MouseClick immediately skip and clear queue.
    for trigger in [
        FmvSkipInput::Key(KeyCode::Escape),
        FmvSkipInput::Key(KeyCode::Space),
        FmvSkipInput::Key(KeyCode::Enter),
        FmvSkipInput::Key(KeyCode::NumpadEnter),
        FmvSkipInput::MouseClick,
    ] {
        sm.enqueue("logo1", None);
        sm.enqueue("logo3", None);
        assert!(sm.start_next_available(open));
        assert!(sm.is_active());
        let mut skipped = false;
        assert!(sm.handle_skip_input(trigger, |p| {
            p.stopped = true;
            skipped = true;
        }));
        assert!(skipped, "trigger {trigger:?} must invoke stop callback");
        assert_eq!(sm.phase(), InWindowFmvPhase::Idle);
        assert!(
            !sm.start_next_available(open),
            "remaining queue must be cleared on skip"
        );
    }
}

#[test]
fn blit_video_frame_letterboxed_into_reuses_allocation_and_matches_reference() {
    let src_w = 4u32;
    let src_h = 2u32;
    let dst_w = 8u32;
    let dst_h = 6u32;
    let rect =
        lhr_engine::video_player::compute_play_logo_rect(dst_w, dst_h, src_w as f32, src_h as f32);
    let frame_a: Vec<u8> = (0..(src_w * src_h * 4) as usize)
        .map(|i| ((i * 19) & 0xff) as u8)
        .collect();
    let frame_b: Vec<u8> = (0..(src_w * src_h * 4) as usize)
        .map(|i| ((i * 37 + 11) & 0xff) as u8)
        .collect();

    let mut reusable = Vec::new();
    clear_fmv_canvas_opaque_black(&mut reusable, dst_w, dst_h);
    blit_video_frame_letterboxed_into(&frame_a, src_w, src_h, dst_w, dst_h, rect, &mut reusable);
    let expected_a = lhr_engine::video_player::blit_video_frame_letterboxed(
        &frame_a, src_w, src_h, dst_w, dst_h, rect,
    );
    assert_eq!(reusable, expected_a);

    let ptr_before = reusable.as_ptr();
    let cap_before = reusable.capacity();
    blit_video_frame_letterboxed_into(&frame_b, src_w, src_h, dst_w, dst_h, rect, &mut reusable);
    assert_eq!(reusable.as_ptr(), ptr_before);
    assert_eq!(reusable.capacity(), cap_before);
    let expected_b = lhr_engine::video_player::blit_video_frame_letterboxed(
        &frame_b, src_w, src_h, dst_w, dst_h, rect,
    );
    assert_eq!(reusable, expected_b);
}

#[test]
fn m60c_can_save_session_unlocked_for_native_vm_chapters_and_disabled_for_menu() {
    let root = std::env::temp_dir().join(format!("lhr-m60c-can-save-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let installation = lhr_assets::Installation::open(&root).unwrap();
    let mut session =
        MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();

    for playable in [
        "MISE01",
        "mise02-ulicka",
        "mise04-mesto",
        "mise11-vila",
        "freeride",
    ] {
        session.enable_mise01_mission(playable, [0.0; 3], 0.0);
        assert!(
            can_save_session(&session),
            "can_save_session must be enabled for playable chapter '{playable}'"
        );
    }

    for non_playable in ["00menu", "00MENU", "fmv", "fmv_intro", ""] {
        session.enable_mise01_mission(non_playable, [0.0; 3], 0.0);
        assert!(
            !can_save_session(&session),
            "can_save_session must be disabled for non-playable scene '{non_playable}'"
        );
    }

    session.enable_mise01_mission("MISE01", [0.0; 3], 0.0);
    session.gameplay_tick_state_mut().combat.game_over = true;
    assert!(!can_save_session(&session));

    session.discard_terminal().unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn m60c_cross_mission_load_returns_load_saved_mission_and_caches_overlay_texture() {
    use lhr_engine::binary_savegame::{BinarySaveSnapshot, BinaryVmProgramFullState};

    let mut snap = BinarySaveSnapshot {
        mission_name: "mise04-mesto".to_string(),
        cash_usd: 500,
        ..Default::default()
    };
    snap.player.health = 90;
    snap.player.max_health = 100;
    snap.extensions
        .vm_programs_full
        .push(BinaryVmProgramFullState {
            kind: 2,
            owner_name: "main_script".to_string(),
            owner_id: 0,
            pc: 7,
            ai_priority: 50,
            ..Default::default()
        });

    // Same mission -> None (in-place restore).
    assert_eq!(
        resolve_slot_load_transition(snap.clone(), "MISE04-MESTO").unwrap(),
        None
    );
    // Different active mission -> InteractiveExitReason::LoadSavedMission.
    assert_eq!(
        resolve_slot_load_transition(snap.clone(), "MISE01").unwrap(),
        Some(InteractiveExitReason::LoadSavedMission {
            mission_name: "mise04-mesto".to_string(),
            snapshot: Box::new(snap.clone()),
        })
    );
    assert_eq!(
        resolve_slot_load_transition(snap.clone(), "freeride").unwrap(),
        Some(InteractiveExitReason::LoadSavedMission {
            mission_name: "mise04-mesto".to_string(),
            snapshot: Box::new(snap),
        })
    );

    // Verify load_cutscene_overlay_texture decodes and caches maps/*.tga.
    let root =
        std::env::temp_dir().join(format!("lhr-m60c-overlay-tex-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("maps")).unwrap();
    // Minimal 2x2 uncompressed 32-bit BGRA TGA (top-left origin).
    let mut tga = vec![0u8; 18 + 2 * 2 * 4];
    tga[2] = 2;
    tga[12] = 2;
    tga[14] = 2;
    tga[16] = 32;
    tga[17] = 0x20;
    for px in tga[18..].as_chunks_mut::<4>().0 {
        *px = [10, 40, 220, 255];
    }
    std::fs::write(root.join("maps/newspaper.tga"), &tga).unwrap();

    let installation = lhr_assets::Installation::open(&root).unwrap();
    let mut cache = std::collections::BTreeMap::new();
    let first = load_cutscene_overlay_texture(&installation, &mut cache, "newspaper.tga")
        .expect("newspaper.tga must decode from maps/");
    assert_eq!((first.width, first.height), (2, 2));
    let second = load_cutscene_overlay_texture(&installation, &mut cache, "NEWSPAPER.TGA")
        .expect("cached hit");
    assert!(Arc::ptr_eq(&first, &second));
    assert!(load_cutscene_overlay_texture(&installation, &mut cache, "missing.tga").is_none());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn m61c_input_bindings_siren_melee_block_and_turn_signals() {
    let mut tracker = InteractiveInputTracker::default();

    // KeyK edge-triggers police siren toggle for one tick only.
    assert!(!tracker.on_key(KeyCode::KeyK, ElementState::Pressed, false, false));
    let t1 = tracker.take_tick_input();
    assert!(t1.siren_toggle_pressed);
    assert_eq!(t1.turn_signal_delta, 0);
    assert!(!t1.melee_block_held);
    let t2 = tracker.take_tick_input();
    assert!(!t2.siren_toggle_pressed);
    assert!(!tracker.on_key(KeyCode::KeyK, ElementState::Released, false, false));

    // KeyB holds melee_block_held until released.
    assert!(!tracker.on_key(KeyCode::KeyB, ElementState::Pressed, false, false));
    assert!(tracker.take_tick_input().melee_block_held);
    assert!(tracker.take_tick_input().melee_block_held);
    assert!(!tracker.on_key(KeyCode::KeyB, ElementState::Released, false, false));
    assert!(!tracker.take_tick_input().melee_block_held);

    // Right mouse button also holds melee_block_held until released.
    tracker.on_mouse_button(MouseButton::Right, ElementState::Pressed);
    assert!(tracker.take_tick_input().melee_block_held);
    tracker.on_mouse_button(MouseButton::Right, ElementState::Released);
    assert!(!tracker.take_tick_input().melee_block_held);

    // KeyComma (-1 left) and KeyPeriod (+1 right) edge-trigger manual turn signals.
    assert!(!tracker.on_key(KeyCode::Comma, ElementState::Pressed, false, false));
    assert_eq!(tracker.take_tick_input().turn_signal_delta, -1);
    assert_eq!(tracker.take_tick_input().turn_signal_delta, 0);
    assert!(!tracker.on_key(KeyCode::Comma, ElementState::Released, false, false));

    assert!(!tracker.on_key(KeyCode::Period, ElementState::Pressed, false, false));
    assert_eq!(tracker.take_tick_input().turn_signal_delta, 1);
    assert_eq!(tracker.take_tick_input().turn_signal_delta, 0);
    assert!(!tracker.on_key(KeyCode::Period, ElementState::Released, false, false));

    // Focus loss clears held block and pending edge triggers.
    assert!(!tracker.on_key(KeyCode::KeyK, ElementState::Pressed, false, false));
    assert!(!tracker.on_key(KeyCode::Comma, ElementState::Pressed, false, false));
    assert!(!tracker.on_key(KeyCode::KeyB, ElementState::Pressed, false, false));
    tracker.on_focus_lost();
    let after_blur = tracker.take_tick_input();
    assert!(!after_blur.siren_toggle_pressed);
    assert_eq!(after_blur.turn_signal_delta, 0);
    assert!(!after_blur.melee_block_held);
}

#[test]
fn present_mode_for_vsync_maps_to_auto_vsync_and_no_vsync() {
    assert_eq!(present_mode_for_vsync(true), wgpu::PresentMode::AutoVsync);
    assert_eq!(
        present_mode_for_vsync(false),
        wgpu::PresentMode::AutoNoVsync
    );
}

#[test]
fn key_code_to_token_covers_standard_and_preset_keys() {
    assert_eq!(key_code_to_token(KeyCode::KeyA), Some("KeyA"));
    assert_eq!(key_code_to_token(KeyCode::KeyE), Some("KeyE"));
    assert_eq!(key_code_to_token(KeyCode::KeyZ), Some("KeyZ"));
    assert_eq!(key_code_to_token(KeyCode::Digit0), Some("Digit0"));
    assert_eq!(key_code_to_token(KeyCode::Digit9), Some("Digit9"));
    assert_eq!(key_code_to_token(KeyCode::Space), Some("Space"));
    assert_eq!(key_code_to_token(KeyCode::ControlLeft), Some("ControlLeft"));
    assert_eq!(
        key_code_to_token(KeyCode::ControlRight),
        Some("ControlRight")
    );
    assert_eq!(key_code_to_token(KeyCode::ShiftLeft), Some("ShiftLeft"));
    assert_eq!(key_code_to_token(KeyCode::ShiftRight), Some("ShiftRight"));
    assert_eq!(key_code_to_token(KeyCode::PageUp), Some("PageUp"));
    assert_eq!(key_code_to_token(KeyCode::PageDown), Some("PageDown"));
    assert_eq!(key_code_to_token(KeyCode::F1), Some("F1"));
    assert_eq!(key_code_to_token(KeyCode::F6), Some("F6"));
    assert_eq!(key_code_to_token(KeyCode::F7), Some("F7"));
    assert_eq!(key_code_to_token(KeyCode::F12), Some("F12"));
    assert_eq!(key_code_to_token(KeyCode::Tab), Some("Tab"));
    assert_eq!(key_code_to_token(KeyCode::Comma), Some("Comma"));
    assert_eq!(key_code_to_token(KeyCode::Period), Some("Period"));
    assert_eq!(key_code_to_token(KeyCode::BracketLeft), Some("BracketLeft"));
    assert_eq!(
        key_code_to_token(KeyCode::BracketRight),
        Some("BracketRight")
    );
    assert_eq!(key_code_to_token(KeyCode::ArrowUp), Some("ArrowUp"));
    assert_eq!(key_code_to_token(KeyCode::ArrowDown), Some("ArrowDown"));
    assert_eq!(key_code_to_token(KeyCode::ArrowLeft), Some("ArrowLeft"));
    assert_eq!(key_code_to_token(KeyCode::ArrowRight), Some("ArrowRight"));
    assert_eq!(key_code_to_token(KeyCode::Numpad0), Some("Numpad0"));
    assert_eq!(key_code_to_token(KeyCode::Backspace), Some("Backspace"));
    assert_eq!(key_code_to_token(KeyCode::Slash), Some("Slash"));
    assert_eq!(key_code_to_token(KeyCode::Semicolon), Some("Semicolon"));
    assert_eq!(key_code_to_token(KeyCode::Quote), Some("Quote"));
}

#[test]
fn custom_rebound_key_bindings_trigger_gameplay_and_city_service_actions() {
    let mut options = GameOptions::default();
    assert!(options
        .key_bindings
        .rebind(BindableAction::Interact, "KeyF"));
    assert!(options.key_bindings.rebind(BindableAction::Reload, "KeyT"));
    assert!(options
        .key_bindings
        .rebind(BindableAction::SniperScope, "KeyY"));
    assert!(options
        .key_bindings
        .rebind(BindableAction::HandbrakeJump, "KeyJ"));
    assert!(options.key_bindings.rebind(BindableAction::Crouch, "KeyC"));
    assert!(options
        .key_bindings
        .rebind(BindableAction::PoliceSiren, "KeyP"));
    assert!(options
        .key_bindings
        .rebind(BindableAction::MeleeBlock, "KeyM"));
    assert!(options.key_bindings.rebind(BindableAction::ShiftUp, "KeyU"));
    assert!(options
        .key_bindings
        .rebind(BindableAction::ShiftDown, "KeyI"));
    assert!(options
        .key_bindings
        .rebind(BindableAction::RadioNext, "Digit8"));
    assert!(options
        .key_bindings
        .rebind(BindableAction::RadioPrev, "Digit7"));
    assert!(options.key_bindings.rebind(BindableAction::Garage, "F9"));
    assert!(options.key_bindings.rebind(BindableAction::Gunshop, "F10"));

    let mut tracker = InteractiveInputTracker::default();

    // Old classic keys no longer trigger rebound actions.
    assert!(!tracker.on_key_with_bindings(
        KeyCode::KeyE,
        ElementState::Pressed,
        false,
        false,
        &options.key_bindings,
    ));
    assert!(!tracker.on_key_with_bindings(
        KeyCode::KeyR,
        ElementState::Pressed,
        false,
        false,
        &options.key_bindings,
    ));
    assert!(!tracker.on_key_with_bindings(
        KeyCode::KeyK,
        ElementState::Pressed,
        false,
        false,
        &options.key_bindings,
    ));
    assert!(!tracker.on_key_with_bindings(
        KeyCode::KeyX,
        ElementState::Pressed,
        false,
        false,
        &options.key_bindings,
    ));
    assert!(!tracker.on_key_with_bindings(
        KeyCode::Space,
        ElementState::Pressed,
        false,
        false,
        &options.key_bindings,
    ));
    assert!(!tracker.on_key_with_bindings(
        KeyCode::ControlLeft,
        ElementState::Pressed,
        false,
        false,
        &options.key_bindings,
    ));
    assert!(!tracker.on_key_with_bindings(
        KeyCode::KeyB,
        ElementState::Pressed,
        false,
        false,
        &options.key_bindings,
    ));
    let ignored = tracker.take_tick_input_with_options(&options);
    assert!(!ignored.enter_exit_car_pressed);
    assert!(!ignored.reload_weapon);
    assert!(!ignored.siren_toggle_pressed);
    assert_eq!(ignored.manual_shift_delta, 0);
    assert!(!ignored.jump_pressed);
    assert!(!ignored.handbrake);
    assert!(!ignored.crouch);
    assert!(!ignored.melee_block_held);
    assert_eq!(tracker.take_radio_delta(), 0);
    tracker.on_focus_lost();

    // Custom rebound keys trigger Interact, Reload, SniperScope, PoliceSiren, ShiftUp,
    // HandbrakeJump, Crouch, MeleeBlock, and RadioNext cleanly without leaking fixed defaults.
    for key in [
        KeyCode::KeyF,
        KeyCode::KeyT,
        KeyCode::KeyY,
        KeyCode::KeyP,
        KeyCode::KeyU,
        KeyCode::KeyJ,
        KeyCode::KeyC,
        KeyCode::KeyM,
        KeyCode::Digit8,
    ] {
        assert!(!tracker.on_key_with_bindings(
            key,
            ElementState::Pressed,
            false,
            false,
            &options.key_bindings,
        ));
    }
    let custom = tracker.take_tick_input_with_options(&options);
    assert!(custom.enter_exit_car_pressed);
    assert!(
        !custom.fire_weapon,
        "rebound Interact on KeyF must not double-fire fixed KeyF weapon fire"
    );
    assert!(custom.reload_weapon);
    assert!(custom.retry_game_over);
    assert!(custom.toggle_sniper_scope_pressed);
    assert!(custom.siren_toggle_pressed);
    assert_eq!(custom.manual_shift_delta, 1);
    assert!(custom.jump_pressed);
    assert!(custom.handbrake);
    assert!(custom.crouch);
    assert!(
        !custom.camera_cycle_pressed,
        "rebound Crouch on KeyC must not double-trigger fixed KeyC camera cycle"
    );
    assert!(custom.melee_block_held);
    assert_eq!(tracker.take_radio_delta(), 1);

    // ShiftDown and RadioPrev custom bindings.
    assert!(!tracker.on_key_with_bindings(
        KeyCode::KeyI,
        ElementState::Pressed,
        false,
        false,
        &options.key_bindings,
    ));
    assert!(!tracker.on_key_with_bindings(
        KeyCode::Digit7,
        ElementState::Pressed,
        false,
        false,
        &options.key_bindings,
    ));
    let down = tracker.take_tick_input_with_options(&options);
    assert_eq!(down.manual_shift_delta, -1);
    assert_eq!(tracker.take_radio_delta(), -1);

    // City service hotkeys Garage (rebound to F9) and Gunshop (rebound to F10).
    assert_eq!(
        resolve_city_service_hotkey(&options.key_bindings, KeyCode::F6),
        None
    );
    assert_eq!(
        resolve_city_service_hotkey(&options.key_bindings, KeyCode::F7),
        None
    );
    assert_eq!(
        resolve_city_service_hotkey(&options.key_bindings, KeyCode::F9),
        Some(CityServiceKind::SalieriGarage)
    );
    assert_eq!(
        resolve_city_service_hotkey(&options.key_bindings, KeyCode::F10),
        Some(CityServiceKind::YellowPeteGunshop)
    );
    assert_eq!(
        resolve_city_service_hotkey(&KeyBindings::default(), KeyCode::F6),
        Some(CityServiceKind::SalieriGarage)
    );
    assert_eq!(
        resolve_city_service_hotkey(&KeyBindings::default(), KeyCode::F7),
        Some(CityServiceKind::YellowPeteGunshop)
    );
}

#[test]
fn fmv_active_gates_pending_mission_change_and_campaign_finished() {
    let mut fmv: InWindowFmvStateMachine<()> = InWindowFmvStateMachine::new();
    assert!(!fmv.is_active());
    assert_eq!(
        gate_pending_mission_change(&fmv, false, false, Some("mise01")),
        Some("mise01")
    );
    assert!(gate_campaign_finished(&fmv, false, true));

    // While an FMV (e.g. PLAY_AVI_INTRO or `fmv konec`) is active, both
    // pending_mission_change and campaign_finished must stay gated.
    fmv.enqueue("konec", None);
    assert!(fmv.start_next_available(|_| Some(())));
    assert!(fmv.is_active());
    assert_eq!(
        gate_pending_mission_change(&fmv, false, false, Some("mise01")),
        None
    );
    assert!(!gate_campaign_finished(&fmv, false, true));

    // Once the FMV finishes or is skipped, mission transition / campaign
    // completion resumes cleanly.
    assert!(!fmv.finish_current_and_advance(|_| {}, |_| None));
    assert!(!fmv.is_active());
    assert_eq!(
        gate_pending_mission_change(&fmv, false, false, Some("mise01")),
        Some("mise01")
    );
    assert!(gate_campaign_finished(&fmv, false, true));

    // Script menu / error gates remain honored when FMV is idle.
    assert_eq!(
        gate_pending_mission_change(&fmv, true, false, Some("mise01")),
        None
    );
    assert_eq!(
        gate_pending_mission_change(&fmv, false, true, Some("mise01")),
        None
    );
    assert!(!gate_campaign_finished(&fmv, true, true));
}

#[test]
fn fmv_clock_accumulator_preserves_sub_ms_remainder_and_caps_hitches() {
    let t0 = Instant::now();
    let mut last_tick: Option<Instant> = None;

    // First sample establishes baseline and advances by 0 ms.
    assert_eq!(advance_fmv_clock_ms(&mut last_tick, t0), 0);
    assert_eq!(last_tick, Some(t0));

    // Simulate VSync OFF at 2500 FPS (0.4 ms per tick): 25 ticks = 10.0 ms wall time.
    // Without sub-ms retention, every tick would compute 0 ms and freeze on frame 0.
    let mut total_ms = 0u32;
    for step in 1..=25u64 {
        let now = t0 + Duration::from_micros(step * 400);
        total_ms += advance_fmv_clock_ms(&mut last_tick, now);
    }
    assert_eq!(total_ms, 10);

    // A long hitch (> 250 ms) caps the step to 250 ms and snaps `last_tick = Some(now)`
    // so subsequent normal ticks do not drain a stale backlog.
    let after_hitch = t0 + Duration::from_millis(620);
    assert_eq!(
        advance_fmv_clock_ms(&mut last_tick, after_hitch),
        MAX_FMV_STEP_DELTA_MS
    );
    assert_eq!(last_tick, Some(after_hitch));
    assert_eq!(
        advance_fmv_clock_ms(&mut last_tick, after_hitch + Duration::from_millis(16)),
        16
    );

    // Pacing interval stays cleanly bounded for standard, high-FPS, and non-finite rates.
    assert_eq!(fmv_frame_interval(25.0), Duration::from_millis(16));
    assert_eq!(fmv_frame_interval(30.0), Duration::from_millis(16));
    assert_eq!(fmv_frame_interval(60.0), Duration::from_millis(16));
    assert_eq!(fmv_frame_interval(120.0), Duration::from_millis(8));
    assert_eq!(fmv_frame_interval(f32::NAN), Duration::from_millis(16));
}

#[test]
fn rebound_crouch_and_melee_block_do_not_double_trigger_and_left_handed_preset_uses_arrows() {
    // Rebinding Crouch/MeleeBlock/Garage/Gunshop onto hardcoded camera/action keys
    // must never double-trigger the fixed action.
    let mut options = GameOptions::default();
    assert!(options.key_bindings.rebind(BindableAction::Crouch, "KeyC"));
    assert!(options
        .key_bindings
        .rebind(BindableAction::MeleeBlock, "KeyF"));
    assert!(options.key_bindings.rebind(BindableAction::Garage, "KeyL"));
    assert!(options.key_bindings.rebind(BindableAction::Gunshop, "KeyQ"));

    let mut tracker = InteractiveInputTracker::default();
    for key in [KeyCode::KeyC, KeyCode::KeyF, KeyCode::KeyL, KeyCode::KeyQ] {
        assert!(!tracker.on_key_with_bindings(
            key,
            ElementState::Pressed,
            false,
            false,
            &options.key_bindings,
        ));
    }
    let rebound_tick = tracker.take_tick_input_with_options(&options);
    assert!(rebound_tick.crouch);
    assert!(!rebound_tick.camera_cycle_pressed);
    assert!(rebound_tick.melee_block_held);
    assert!(!rebound_tick.fire_weapon);
    assert!(!rebound_tick.toggle_headlights);
    assert!(!rebound_tick.toggle_holster);

    // Also check MeleeBlock rebound onto KeyG (medkit).
    tracker.on_focus_lost();
    assert!(options
        .key_bindings
        .rebind(BindableAction::MeleeBlock, "KeyG"));
    assert!(!tracker.on_key_with_bindings(
        KeyCode::KeyG,
        ElementState::Pressed,
        false,
        false,
        &options.key_bindings,
    ));
    let block_g_tick = tracker.take_tick_input_with_options(&options);
    assert!(block_g_tick.melee_block_held);
    assert!(!block_g_tick.use_medkit_pressed);

    // "Šipky / Levák" preset maps Arrow keys to movement, WASD to camera orbit,
    // and prevents ShiftRight from colliding sprint vs handbrake.
    let left_handed_opts = GameOptions {
        key_bindings: KeyBindings::arrows_left_handed(),
        ..GameOptions::default()
    };
    assert!(left_handed_opts.key_bindings.is_left_handed_preset());

    let mut lh_tracker = InteractiveInputTracker::default();
    assert!(!lh_tracker.on_key_with_bindings(
        KeyCode::ArrowUp,
        ElementState::Pressed,
        false,
        false,
        &left_handed_opts.key_bindings,
    ));
    assert!(!lh_tracker.on_key_with_bindings(
        KeyCode::ArrowLeft,
        ElementState::Pressed,
        false,
        false,
        &left_handed_opts.key_bindings,
    ));
    let move_tick = lh_tracker.take_tick_input_with_options(&left_handed_opts);
    assert_eq!(move_tick.forward, 1.0);
    assert_eq!(move_tick.backward, 0.0);
    assert_eq!(move_tick.left, 1.0);
    assert_eq!(move_tick.right, 0.0);
    assert_eq!(move_tick.look_yaw_delta, 0.0);
    assert_eq!(move_tick.look_pitch_delta, 0.0);

    lh_tracker.on_focus_lost();
    assert!(!lh_tracker.on_key_with_bindings(
        KeyCode::ArrowDown,
        ElementState::Pressed,
        false,
        false,
        &left_handed_opts.key_bindings,
    ));
    assert!(!lh_tracker.on_key_with_bindings(
        KeyCode::ArrowRight,
        ElementState::Pressed,
        false,
        false,
        &left_handed_opts.key_bindings,
    ));
    assert!(!lh_tracker.on_key_with_bindings(
        KeyCode::KeyD,
        ElementState::Pressed,
        false,
        false,
        &left_handed_opts.key_bindings,
    ));
    assert!(!lh_tracker.on_key_with_bindings(
        KeyCode::KeyW,
        ElementState::Pressed,
        false,
        false,
        &left_handed_opts.key_bindings,
    ));
    let orbit_tick = lh_tracker.take_tick_input_with_options(&left_handed_opts);
    assert_eq!(orbit_tick.forward, 0.0);
    assert_eq!(orbit_tick.backward, 1.0);
    assert_eq!(orbit_tick.left, 0.0);
    assert_eq!(orbit_tick.right, 1.0);
    assert!(orbit_tick.look_yaw_delta > 0.0);
    assert!(orbit_tick.look_pitch_delta > 0.0);

    // ShiftRight triggers HandbrakeJump without conflicting sprint_or_handbrake;
    // ShiftLeft still triggers sprint_or_handbrake independently.
    lh_tracker.on_focus_lost();
    assert!(!lh_tracker.on_key_with_bindings(
        KeyCode::ShiftRight,
        ElementState::Pressed,
        false,
        false,
        &left_handed_opts.key_bindings,
    ));
    let rshift_tick = lh_tracker.take_tick_input_with_options(&left_handed_opts);
    assert!(rshift_tick.handbrake);
    assert!(rshift_tick.jump_pressed);
    assert!(
        !rshift_tick.sprint_or_handbrake,
        "ShiftRight bound to HandbrakeJump must not simultaneously trigger sprint"
    );

    lh_tracker.on_focus_lost();
    assert!(!lh_tracker.on_key_with_bindings(
        KeyCode::ShiftLeft,
        ElementState::Pressed,
        false,
        false,
        &left_handed_opts.key_bindings,
    ));
    let lshift_tick = lh_tracker.take_tick_input_with_options(&left_handed_opts);
    assert!(lshift_tick.sprint_or_handbrake);
    assert!(!lshift_tick.handbrake);
}

#[test]
fn scene_gpu_sync_resident_pool_hysteresis_evicts_past_300_frames_and_enforces_cap() {
    let make_key = |id: u32| StaticMeshKey::Mirror {
        frame_id: id,
        texture_ptr: 0,
    };

    assert_eq!(RESIDENT_POOL_EVICT_AFTER_FRAMES, 300);
    assert_eq!(RESIDENT_POOL_MAX_ENTRIES, 8192);

    let mut sync = SceneGpuSync::default();
    let key_a = make_key(1);
    let key_b = make_key(2);
    let key_c = make_key(3);
    let key_unknown = make_key(999);

    sync.insert_resident_entry_for_test(key_a, ResidentMeshId(1), 10);
    sync.insert_resident_entry_for_test(key_b, ResidentMeshId(2), 11);
    sync.insert_resident_entry_for_test(key_c, ResidentMeshId(3), 50);

    assert!(sync.is_resident(key_a));
    assert!(sync.is_resident(key_b));
    assert!(sync.is_resident(key_c));
    assert!(!sync.is_resident(key_unknown));

    // At frame 310: key_a age == 300 (<= 300) must be retained along with key_b and key_c.
    let evicted_at_310 = sync.evict_resident_entries_for_test(310);
    assert!(evicted_at_310.is_empty());
    assert_eq!(sync.resident_pool_len(), 3);
    assert!(sync.is_resident(key_a));

    // At frame 311: key_a age == 301 (> 300) is evicted; key_b (age 300) and key_c remain.
    let evicted_at_311 = sync.evict_resident_entries_for_test(311);
    assert_eq!(evicted_at_311, vec![ResidentMeshId(1)]);
    assert_eq!(sync.resident_pool_len(), 2);
    assert!(!sync.is_resident(key_a));
    assert!(sync.is_resident(key_b));
    assert!(sync.is_resident(key_c));

    // Capacity cap (> 8192): evicts the oldest entries from prior frames down to 8192.
    let mut capped = SceneGpuSync::default();
    for i in 0..8195u32 {
        let last_used = if i < 3 { 320 } else { 321 + u64::from(i % 4) };
        capped.insert_resident_entry_for_test(make_key(10_000 + i), ResidentMeshId(i), last_used);
    }
    let cap_evicted = capped.evict_resident_entries_for_test(400);
    assert_eq!(capped.resident_pool_len(), RESIDENT_POOL_MAX_ENTRIES);
    assert_eq!(
        cap_evicted,
        vec![ResidentMeshId(0), ResidentMeshId(1), ResidentMeshId(2)]
    );

    // Entries touched on the current frame (`last_used_frame == frame_counter`) are
    // never evicted mid-frame even if current-frame entries exceed `max_entries`.
    let mut active_pool = std::collections::HashMap::new();
    for i in 0..3u32 {
        active_pool.insert(
            make_key(50_000 + i),
            ResidentPoolEntry {
                id: ResidentMeshId(i),
                last_used_frame: 50,
                water_local_y: None,
                dynamic_lighting_fp: None,
                dynamic_vertex_fp: None,
            },
        );
    }
    let active_evicted = evict_stale_resident_entries(&mut active_pool, 50, 300, 2);
    assert!(active_evicted.is_empty());
    assert_eq!(active_pool.len(), 3);

    // Dynamic vertex fingerprinting distinguishes position and UV mutations.
    let base_verts = [
        Vertex {
            position: [0.0, 1.0, 2.0],
            uv: [0.25, 0.75],
        },
        Vertex {
            position: [1.0, 0.0, -1.0],
            uv: [0.5, 0.5],
        },
    ];
    let mut moved_verts = base_verts;
    moved_verts[0].position[1] = 1.5;
    let mut uv_verts = base_verts;
    uv_verts[1].uv[0] = 0.75;
    assert_eq!(
        mesh_vertices_fingerprint(&base_verts),
        mesh_vertices_fingerprint(&base_verts)
    );
    assert_ne!(
        mesh_vertices_fingerprint(&base_verts),
        mesh_vertices_fingerprint(&moved_verts)
    );
    assert_ne!(
        mesh_vertices_fingerprint(&base_verts),
        mesh_vertices_fingerprint(&uv_verts)
    );
}

#[test]
fn hud_uses_cpu_fallback_routes_live_driving_to_gpu_and_modals_to_cpu() {
    // Live on-foot gameplay -> GPU HudSpriteBatch.
    let on_foot = LiveHudTelemetry {
        health: 100,
        max_health: 100,
        mission_label: "FREERIDE".into(),
        ..LiveHudTelemetry::default()
    };
    assert!(!hud_uses_cpu_fallback(&on_foot, false));

    // Live driving gameplay -> GPU HudSpriteBatch.
    let driving = LiveHudTelemetry {
        in_car: true,
        speed_kmh: 72.5,
        car_gear: 3,
        car_rpm_norm: 0.65,
        headlights_on: true,
        mission_label: "MISE01".into(),
        ..on_foot.clone()
    };
    assert!(!hud_uses_cpu_fallback(&driving, false));

    // Live cutscene letterbox without modal -> GPU HudSpriteBatch.
    let cutscene = LiveHudTelemetry {
        cutscene_letterbox: true,
        subtitle_text: Some("Lost Heaven, 1930.".into()),
        ..LiveHudTelemetry::default()
    };
    assert!(!hud_uses_cpu_fallback(&cutscene, false));

    // Live racing championship (modal closed) -> GPU HudSpriteBatch.
    let live_championship = LiveHudTelemetry {
        in_car: true,
        championship_hud: Some(ChampionshipHudOverlay {
            show_modal: false,
            ..ChampionshipHudOverlay::default()
        }),
        ..driving.clone()
    };
    assert!(!hud_uses_cpu_fallback(&live_championship, false));

    // Script menu open -> CPU fallback overlay.
    assert!(hud_uses_cpu_fallback(&driving, true));

    // Pause menu modal -> CPU fallback overlay.
    let pause_modal = LiveHudTelemetry {
        pause_menu: Some(PauseMenuOverlay::czech_default(0)),
        ..driving.clone()
    };
    assert!(hud_uses_cpu_fallback(&pause_modal, false));

    // Options menu modal -> CPU fallback overlay.
    let options_modal = LiveHudTelemetry {
        options_menu: Some(PauseMenuOverlay::czech_default(0)),
        ..driving.clone()
    };
    assert!(hud_uses_cpu_fallback(&options_modal, false));

    // Full city map -> CPU fallback overlay.
    let map_modal = LiveHudTelemetry {
        full_map_open: true,
        ..driving.clone()
    };
    assert!(hud_uses_cpu_fallback(&map_modal, false));

    // Carcyclopedia info plate -> CPU fallback overlay.
    let carcyclopedia_modal = LiveHudTelemetry {
        carcyclopedia: Some(CarcyclopediaHudCard {
            car_name: "Bolt Ace".into(),
            manufacturer_class: "Tudor".into(),
            index_label: "1 / 51".into(),
            color_count: 4,
            description_lines: vec!["Klasický vůz.".into()],
            auto_rotate: true,
            footer_hint: CarcyclopediaHudCard::DEFAULT_FOOTER_HINT.into(),
        }),
        ..LiveHudTelemetry::default()
    };
    assert!(hud_uses_cpu_fallback(&carcyclopedia_modal, false));

    // Credits screen -> CPU fallback overlay.
    let credits_modal = LiveHudTelemetry {
        credits_screen: Some(CreditsOverlay {
            header: "TVŮRCI".into(),
            lines: Vec::new(),
            scroll_y: 0.0,
            total_height: 100.0,
            footer_hint: "ESC".into(),
        }),
        ..LiveHudTelemetry::default()
    };
    assert!(hud_uses_cpu_fallback(&credits_modal, false));

    // Scene selector modal -> CPU fallback overlay.
    let selector_modal = LiveHudTelemetry {
        scene_selector: Some(SceneSelectorOverlay {
            title: "MISE".into(),
            items: vec!["mise01".into()],
            selected_index: 0,
            footer_hint: "ENTER".into(),
        }),
        ..LiveHudTelemetry::default()
    };
    assert!(hud_uses_cpu_fallback(&selector_modal, false));

    // Championship standings/setup modal -> CPU fallback overlay.
    let champ_modal = LiveHudTelemetry {
        championship_hud: Some(ChampionshipHudOverlay {
            show_modal: true,
            ..ChampionshipHudOverlay::default()
        }),
        ..driving.clone()
    };
    assert!(hud_uses_cpu_fallback(&champ_modal, false));

    // Sniper scope / GameOver / Busted / CampaignFailed -> CPU fallback overlay.
    for state in [
        LiveHudTelemetry {
            sniper_scope_active: true,
            ..on_foot.clone()
        },
        LiveHudTelemetry {
            game_over: true,
            ..on_foot.clone()
        },
        LiveHudTelemetry {
            busted: true,
            ..on_foot.clone()
        },
        LiveHudTelemetry {
            campaign_failed: true,
            ..on_foot
        },
    ] {
        assert!(hud_uses_cpu_fallback(&state, false));
    }
}

#[test]
fn resident_o1_bounds_camera_helpers_match_interior_room_framing() {
    let bounds = Some((
        glam::Vec3::new(-6.0, 0.0, -5.0),
        glam::Vec3::new(6.0, 4.0, 5.0),
    ));
    let inside = SceneCameraPose {
        frame_name: "Camera".into(),
        eye_pc: [1.0, 1.8, 0.5],
        forward_pc: [0.0, 0.0, 1.0],
        up_pc: [0.0, 1.0, 0.0],
        vertical_fov_radians: 50.0_f32.to_radians(),
        near: 0.1,
        far: 500.0,
    };
    let outside = SceneCameraPose {
        eye_pc: [50.0, 20.0, 50.0],
        ..inside.clone()
    };
    assert!(pose_eye_is_near_bounds_gpu(&inside, bounds));
    assert!(!pose_eye_is_near_bounds_gpu(&outside, bounds));

    let fallback = compute_interior_room_camera_from_bounds(bounds)
        .expect("O(1) bounds must produce an interior room camera");
    assert!(pose_eye_is_near_bounds_gpu(&fallback, bounds));
    assert!(compute_interior_room_camera_from_bounds(None).is_none());
}

#[test]
fn interactive_input_tracker_dispatches_rebound_ijkl_movement_and_mouse_bindings() {
    let mut options = GameOptions::default();
    assert!(options
        .key_bindings
        .rebind_with_swap(BindableAction::MoveForward, "KeyI")
        .is_ok());
    assert!(options
        .key_bindings
        .rebind_with_swap(BindableAction::MoveBackward, "KeyK")
        .is_ok());
    assert!(options
        .key_bindings
        .rebind_with_swap(BindableAction::MoveLeft, "KeyJ")
        .is_ok());
    assert!(options
        .key_bindings
        .rebind_with_swap(BindableAction::MoveRight, "KeyL")
        .is_ok());
    assert!(options
        .key_bindings
        .rebind_with_swap(BindableAction::Reload, "MouseMiddle")
        .is_ok());
    assert!(options
        .key_bindings
        .rebind_with_swap(BindableAction::Fire, "KeyE")
        .is_ok());
    assert!(options
        .key_bindings
        .rebind_with_swap(BindableAction::Aim, "MouseBack")
        .is_ok());

    let mut tracker = InteractiveInputTracker::default();

    // Old WASD keys must NOT produce movement when rebound to I/J/K/L.
    for key in [KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD] {
        let _ = tracker.on_key_with_bindings(
            key,
            ElementState::Pressed,
            false,
            false,
            &options.key_bindings,
        );
    }
    let old_wasd = tracker.take_tick_input_with_options(&options);
    assert_eq!(old_wasd.forward, 0.0);
    assert_eq!(old_wasd.backward, 0.0);
    assert_eq!(old_wasd.left, 0.0);
    assert_eq!(old_wasd.right, 0.0);
    tracker.on_focus_lost();

    // Rebound IJKL drives movement cleanly without triggering fixed KeyL headlights;
    // Arrow keys remain available for keyboard camera orbit.
    for key in [KeyCode::KeyI, KeyCode::KeyL, KeyCode::ArrowRight] {
        let _ = tracker.on_key_with_bindings(
            key,
            ElementState::Pressed,
            false,
            false,
            &options.key_bindings,
        );
    }
    let ijkl_tick = tracker.take_tick_input_with_options(&options);
    assert_eq!(ijkl_tick.forward, 1.0);
    assert_eq!(ijkl_tick.backward, 0.0);
    assert_eq!(ijkl_tick.left, 0.0);
    assert_eq!(ijkl_tick.right, 1.0);
    assert!(!ijkl_tick.toggle_headlights);
    assert!(ijkl_tick.look_yaw_delta > 0.0);
    tracker.on_focus_lost();

    // KeyK + KeyJ drive backward + left cleanly.
    for key in [KeyCode::KeyK, KeyCode::KeyJ] {
        let _ = tracker.on_key_with_bindings(
            key,
            ElementState::Pressed,
            false,
            false,
            &options.key_bindings,
        );
    }
    let kj_tick = tracker.take_tick_input_with_options(&options);
    assert_eq!(kj_tick.backward, 1.0);
    assert_eq!(kj_tick.left, 1.0);
    assert!(!kj_tick.siren_toggle_pressed);
    tracker.on_focus_lost();

    // MouseMiddle triggers Reload; KeyE triggers Fire; old MouseLeft does NOT fire.
    tracker.on_mouse_button_with_bindings(
        MouseButton::Left,
        ElementState::Pressed,
        &options.key_bindings,
    );
    let old_lmb = tracker.take_tick_input_with_options(&options);
    assert!(!old_lmb.fire_weapon);
    assert!(old_lmb.enter_exit_car_pressed);

    tracker.on_mouse_button_with_bindings(
        MouseButton::Middle,
        ElementState::Pressed,
        &options.key_bindings,
    );
    let _ = tracker.on_key_with_bindings(
        KeyCode::KeyE,
        ElementState::Pressed,
        false,
        false,
        &options.key_bindings,
    );
    let custom_fire_reload = tracker.take_tick_input_with_options(&options);
    assert!(custom_fire_reload.reload_weapon);
    assert!(custom_fire_reload.fire_weapon);

    // Rebound Aim on MouseBack controls melee_block_held and mouse-look (not old MouseRight).
    tracker.on_mouse_button_with_bindings(
        MouseButton::Right,
        ElementState::Pressed,
        &options.key_bindings,
    );
    tracker.on_raw_mouse_motion(15.0, 0.0, true);
    let old_rmb = tracker.take_tick_input_with_options(&options);
    assert!(!old_rmb.melee_block_held);
    assert_eq!(old_rmb.look_yaw_delta, 0.0);

    tracker.on_mouse_button_with_bindings(
        MouseButton::Back,
        ElementState::Pressed,
        &options.key_bindings,
    );
    tracker.on_raw_mouse_motion(15.0, 0.0, true);
    let rebound_aim = tracker.take_tick_input_with_options(&options);
    assert!(rebound_aim.melee_block_held);
    assert!(rebound_aim.look_yaw_delta > 0.0);

    // Focus loss clears held mouse buttons and Aim state cleanly.
    tracker.on_focus_lost();
    let after_blur = tracker.take_tick_input_with_options(&options);
    assert!(!after_blur.melee_block_held);
    assert!(!tracker.right_mouse_held);
}

#[test]
fn fmv_state_machine_logs_missing_ffmpeg_once_and_emits_czech_hud_toast() {
    let mut sm: InWindowFmvStateMachine<()> = InWindowFmvStateMachine::new();
    sm.enqueue("logo1", None);
    sm.enqueue("logo3", None);
    sm.enqueue("logo2", None);

    assert!(!sm.logged_missing_ffmpeg_hint());
    assert_eq!(sm.take_status_toast(), None);

    let opened = sm.start_next_available(|entry| FmvOpenOutcome::MissingExternalTool {
        hint: format!(
            "optional external tool 'ffmpeg' not found while opening {}",
            entry.name
        ),
    });
    assert!(!opened);
    assert!(!sm.is_active());
    assert!(sm.logged_missing_ffmpeg_hint());
    assert_eq!(
        sm.take_status_toast().as_deref(),
        Some(FMV_MISSING_FFMPEG_TOAST)
    );
    // Toast is consumed once and subsequent missing-ffmpeg opens do not re-emit or spam.
    assert_eq!(sm.take_status_toast(), None);
    sm.enqueue("konec", None);
    assert!(
        !sm.start_next_available(|_| FmvOpenOutcome::MissingExternalTool {
            hint: "missing ffmpeg again".to_string(),
        })
    );
    assert_eq!(sm.take_status_toast(), None);
}

#[test]
fn interactive_input_tracker_mouse_look_lock_setter_and_focus_persistence() {
    let mut tracker = InteractiveInputTracker::default();
    assert!(!tracker.is_mouse_look_locked());

    tracker.on_cursor_moved(100.0, 100.0, true);
    assert_eq!(tracker.last_cursor_pos, Some([100.0, 100.0]));

    // Enabling locked mouse-look clears cursor baseline so the first motion after lock never jumps.
    tracker.set_mouse_look_locked(true);
    assert!(tracker.is_mouse_look_locked());
    assert_eq!(tracker.last_cursor_pos, None);

    tracker.on_cursor_moved(300.0, 250.0, true);
    let first = tracker.take_tick_input();
    assert_eq!(first.look_yaw_delta, 0.0);
    assert_eq!(first.look_pitch_delta, 0.0);

    // Subsequent mouse movement orbits without holding RMB.
    tracker.on_cursor_moved(320.0, 240.0, true);
    let moved = tracker.take_tick_input();
    assert!((moved.look_yaw_delta - 20.0 * MOUSE_LOOK_RAD_PER_PX).abs() < 1e-6);
    assert!((moved.look_pitch_delta - (-10.0 * MOUSE_LOOK_RAD_PER_PX)).abs() < 1e-6);

    // Focus loss clears held inputs & deltas, but preserves the user's mouse-look lock preference
    // so regaining focus resumes cleanly once cursor capture re-engages.
    tracker.on_focus_lost();
    assert!(tracker.is_mouse_look_locked());
    assert_eq!(tracker.last_cursor_pos, None);

    // Pressing F4 toggles it off cleanly.
    assert!(!tracker.on_key(KeyCode::F4, ElementState::Pressed, false, false));
    assert!(!tracker.is_mouse_look_locked());
    tracker.set_mouse_look_locked(false);
    assert!(!tracker.is_mouse_look_locked());
}

#[test]
fn cursor_capture_engages_in_playable_missions_and_auto_releases_for_modals_and_focus_loss() {
    // Playable missions enable default mouse-look; menu, cutscene, and showroom scenes do not.
    assert!(mission_uses_default_mouse_look("freeride"));
    assert!(mission_uses_default_mouse_look("MISE01"));
    assert!(mission_uses_default_mouse_look("MISE20-GALERY"));
    assert!(mission_uses_default_mouse_look("EXTREME"));
    assert!(!mission_uses_default_mouse_look("00menu"));
    assert!(!mission_uses_default_mouse_look("autosalon"));
    assert!(!mission_uses_default_mouse_look("intro"));
    assert!(!mission_uses_default_mouse_look("intermezzo01"));
    assert!(!mission_uses_default_mouse_look("fmv_konec"));

    let base = CursorCaptureInputs {
        window_focused: true,
        mouse_look_locked: true,
        mission_allows_mouse_look: true,
        ..CursorCaptureInputs::default()
    };
    assert!(should_capture_cursor_for(&base));

    // Pause (`Esc`), Map (`Tab`/`M`), Garage (`F6`), Gunshop (`F7`), Options (`O`),
    // Save/Load picker, Championship modal, Script Menu, FMV, F4 unlock, Game Over,
    // Carcyclopedia, scene camera, campaign failure/finish, and focus loss each auto-release.
    type CaptureMutator = fn(&mut CursorCaptureInputs);
    let release_cases: [(&str, CaptureMutator); 15] = [
        ("focus_lost", |s| s.window_focused = false),
        ("f4_unlocked", |s| s.mouse_look_locked = false),
        ("non_playable_mission", |s| {
            s.mission_allows_mouse_look = false
        }),
        ("carcyclopedia", |s| s.carcyclopedia_active = true),
        ("scene_camera", |s| s.use_scene_camera = true),
        ("fmv", |s| s.fmv_active = true),
        ("pause_esc", |s| s.pause_menu_open = true),
        ("save_slot_picker", |s| s.save_slot_picker_open = true),
        ("options_modal", |s| s.options_menu_open = true),
        ("full_map_tab_m", |s| s.full_map_open = true),
        ("garage_f6", |s| s.garage_modal_open = true),
        ("gunshop_f7", |s| s.gunshop_modal_open = true),
        ("championship_modal", |s| s.championship_modal_open = true),
        ("script_menu", |s| s.script_menu_open = true),
        ("game_over", |s| s.game_over = true),
    ];

    for (label, mutate) in release_cases {
        let mut state = base;
        mutate(&mut state);
        assert!(
            !should_capture_cursor_for(&state),
            "cursor capture must auto-release on {label}"
        );
    }

    // Simulated Esc pause -> Resume and Tab map -> Close and Focus loss -> Regain resume cleanly.
    let mut tracker = InteractiveInputTracker::default();
    tracker.set_mouse_look_locked(true);
    let mut pause_open = false;
    let mut pause_selected = 0usize;
    let mut pending_action = None;
    let mut pause_cmd = PauseMenuCommand::None;
    let mut full_map_open = false;

    // Open pause via Esc -> auto-releases cursor capture.
    assert!(handle_pause_menu_key(
        &mut pause_open,
        &mut pause_selected,
        &mut pending_action,
        &mut pause_cmd,
        &mut tracker,
        KeyCode::Escape,
        ElementState::Pressed,
        false,
        false,
    ));
    let mut live = base;
    live.pause_menu_open = pause_open;
    live.mouse_look_locked = tracker.is_mouse_look_locked();
    assert!(!should_capture_cursor_for(&live));

    // Close pause via Esc -> resumes cursor capture cleanly.
    assert!(handle_pause_menu_key(
        &mut pause_open,
        &mut pause_selected,
        &mut pending_action,
        &mut pause_cmd,
        &mut tracker,
        KeyCode::Escape,
        ElementState::Pressed,
        false,
        false,
    ));
    live.pause_menu_open = pause_open;
    assert!(should_capture_cursor_for(&live));

    // Toggle full map via Tab -> releases; press Tab again -> resumes.
    assert!(handle_full_map_key(
        &mut full_map_open,
        pause_open,
        KeyCode::Tab,
        ElementState::Pressed,
        false,
        false,
    ));
    live.full_map_open = full_map_open;
    assert!(!should_capture_cursor_for(&live));
    assert!(handle_full_map_key(
        &mut full_map_open,
        pause_open,
        KeyCode::Tab,
        ElementState::Pressed,
        false,
        false,
    ));
    live.full_map_open = full_map_open;
    assert!(should_capture_cursor_for(&live));

    // Focus loss -> releases; focus regain -> resumes.
    tracker.on_focus_lost();
    live.window_focused = false;
    live.mouse_look_locked = tracker.is_mouse_look_locked();
    assert!(!should_capture_cursor_for(&live));
    live.window_focused = true;
    assert!(should_capture_cursor_for(&live));
}
