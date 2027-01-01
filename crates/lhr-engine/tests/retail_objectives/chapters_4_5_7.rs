use super::*;

fn horiz_dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((b[0] - a[0]).powi(2) + (b[2] - a[2]).powi(2)).sqrt()
}

/// Chapter 4 (*Běžná rutina*):
/// `MISE04-SALIERY` -> `mise04-mesto` -> `mise04-krajina` -> `MISE04-MOTOREST`.
#[test]
#[ignore = "requires a retail installation (LHR_GAME_ROOT)"]
fn retail_chapter_04_ordinary_routine_scene_probes() {
    let mafia_root = retail_game_data_root();

    // 1. MISE04-SALIERY: briefing cutscene `record04a.rep`, courtyard objectives
    //    `[4960011, 4960012, 4960013]`, live Tommy + Vincenzo/Ralph/Sam/Paulie + detectors,
    //    on-foot movement, binary save/reload, zero frontiers, zero leaks.
    {
        let scene_name = "MISE04-SALIERY";
        let mut session = boot_retail_scene(&mafia_root, scene_name);
        let actors = inspect_unique_actors(&session);
        assert_eq!(
            actors.players, 1,
            "{scene_name}: expected Tommy ACTOR_PLAYER"
        );
        assert!(
            actors.detectors >= 16,
            "{scene_name}: expected >= 16 detectors (incl. detector_vincenzo & detector_loadmesto), got {}",
            actors.detectors
        );
        assert!(
            actors.cars >= 2 && actors.entities >= 15 && actors.doors >= 11,
            "{scene_name}: unexpected actor breakdown {actors:?}"
        );

        let mut cutscenes = Vec::new();
        for tick in 1..=25u32 {
            record_and_skip_cutscene(&mut session, &mut cutscenes);
            let report = session
                .tick_gameplay(33, &GameplayInputState::default())
                .unwrap_or_else(|e| panic!("{scene_name}: warmup tick #{tick} failed: {e}"));
            assert!(report.player_pos.iter().all(|v| v.is_finite()));
            assert_clean_vm_state(&session, scene_name, "briefing-warmup");
        }
        assert!(
            cutscenes
                .iter()
                .any(|c| c.eq_ignore_ascii_case("record04a.rep")),
            "{scene_name}: expected retail briefing cutscene record04a.rep, saw {cutscenes:?}"
        );

        let objectives = session.game_state().objectives().to_vec();
        for required_obj in [4960011u32, 4960012, 4960013] {
            assert!(
                objectives.contains(&required_obj),
                "{scene_name}: expected retail courtyard objective {required_obj}, got {objectives:?}"
            );
        }
        assert!(
            !session.gameplay_tick_state().free_camera_anchor_active,
            "{scene_name}: Tommy must be a live ACTOR_PLAYER, not free camera"
        );
        assert!(
            !session.player_controls_locked().unwrap_or(true),
            "{scene_name}: player controls must be unlocked after record04a.rep"
        );

        // Step out from Salieri's bar doorway into the open courtyard across cardinal directions
        // and test aiming/interact stability.
        let start_pos = session.game_state().player_pos();
        let mut max_walk_mps = 0.0_f32;
        let mut max_disp = 0.0_f32;
        for tick in 1..=80u32 {
            record_and_skip_cutscene(&mut session, &mut cutscenes);
            let input = GameplayInputState {
                forward: if (1..=20).contains(&tick) { 1.0 } else { 0.0 },
                left: if (21..=45).contains(&tick) { 1.0 } else { 0.0 },
                right: if (46..=65).contains(&tick) { 1.0 } else { 0.0 },
                aim_held: (66..=76).contains(&tick),
                enter_exit_car_pressed: tick == 72,
                ..Default::default()
            };
            let report = session
                .tick_gameplay(33, &input)
                .unwrap_or_else(|e| panic!("{scene_name}: walk tick #{tick} failed: {e}"));
            assert!(report.player_pos.iter().all(|v| v.is_finite()));
            max_disp = max_disp.max(horiz_dist(start_pos, report.player_pos));
            max_walk_mps = max_walk_mps.max(report.on_foot_speed_mps);
            assert_clean_vm_state(&session, scene_name, "courtyard-walk");
        }
        let walk_dist = max_disp;
        assert!(
            max_walk_mps >= 1.5 && walk_dist >= 0.4,
            "{scene_name}: expected real on-foot courtyard motion, got max_walk={max_walk_mps:.2} m/s, dist={walk_dist:.2} m"
        );

        let save_bytes = assert_binary_save_reload_roundtrip(&mut session, scene_name);
        eprintln!(
            "[Ch4] {scene_name}: actors={actors:?}, cutscenes={cutscenes:?}, objectives={objectives:?}, max_walk={max_walk_mps:.2}m/s, walk_dist={walk_dist:.2}m, save_bytes={save_bytes}"
        );
        teardown_and_assert_zero_leaks(&mut session, scene_name);
    }

    // 2. mise04-mesto: city collection drive scene — real objective `4960001`,
    //    56 detectors, 23 cars, 14 combat targets, camera movement & aim/fire, save/reload.
    {
        let scene_name = "mise04-mesto";
        let mut session = boot_retail_scene(&mafia_root, scene_name);
        let actors = inspect_unique_actors(&session);
        assert!(
            actors.total >= 300
                && actors.detectors >= 50
                && actors.cars >= 20
                && actors.traffic_cars >= 1,
            "{scene_name}: unexpected city actor breakdown {actors:?}"
        );

        let mut cutscenes = Vec::new();
        let mut start_pos = None;
        let mut end_pos = [0.0; 3];
        let mut max_camera_mps = 0.0_f32;
        for tick in 1..=70u32 {
            record_and_skip_cutscene(&mut session, &mut cutscenes);
            let input = GameplayInputState {
                forward: if (10..=45).contains(&tick) { 0.9 } else { 0.0 },
                look_yaw_delta: if (46..=52).contains(&tick) { 0.03 } else { 0.0 },
                aim_held: (53..=66).contains(&tick),
                fire_weapon: matches!(tick, 56 | 62),
                fire_held: (56..=65).contains(&tick),
                reload_weapon: tick == 68,
                ..Default::default()
            };
            let report = session
                .tick_gameplay(33, &input)
                .unwrap_or_else(|e| panic!("{scene_name}: tick #{tick} failed: {e}"));
            assert!(report.player_pos.iter().all(|v| v.is_finite()));
            if tick == 10 {
                start_pos = Some(report.player_pos);
            }
            end_pos = report.player_pos;
            max_camera_mps = max_camera_mps.max(report.on_foot_speed_mps);
            assert_clean_vm_state(&session, scene_name, "city-gameplay");
        }

        let objectives = session.game_state().objectives().to_vec();
        assert!(
            objectives.contains(&4960001),
            "{scene_name}: expected retail city objective 4960001, got {objectives:?}"
        );
        let combat_targets = session.gameplay_tick_state().combat_targets.len();
        assert!(
            combat_targets >= 10,
            "{scene_name}: expected >= 10 live combat_targets, got {combat_targets}"
        );
        let camera_dist = horiz_dist(start_pos.unwrap_or(end_pos), end_pos);
        assert!(
            max_camera_mps >= 1.5 && camera_dist >= 1.5,
            "{scene_name}: expected free camera movement, got max_camera={max_camera_mps:.2} m/s, dist={camera_dist:.2} m"
        );

        let save_bytes = assert_binary_save_reload_roundtrip(&mut session, scene_name);
        eprintln!(
            "[Ch4] {scene_name}: actors={actors:?}, objectives={objectives:?}, combat_targets={combat_targets}, max_camera={max_camera_mps:.2}m/s, camera_dist={camera_dist:.2}m, save_bytes={save_bytes}"
        );
        teardown_and_assert_zero_leaks(&mut session, scene_name);
    }

    // 3. mise04-krajina: countryside chase/road scene — real objective `4960005`,
    //    24 detectors, 17 cars, camera movement, save/reload, zero frontiers, zero leaks.
    {
        let scene_name = "mise04-krajina";
        let mut session = boot_retail_scene(&mafia_root, scene_name);
        let actors = inspect_unique_actors(&session);
        assert!(
            actors.total >= 200
                && actors.detectors >= 20
                && actors.cars >= 15
                && actors.traffic_cars >= 1,
            "{scene_name}: unexpected countryside actor breakdown {actors:?}"
        );

        let mut cutscenes = Vec::new();
        let mut start_pos = None;
        let mut end_pos = [0.0; 3];
        let mut max_camera_mps = 0.0_f32;
        for tick in 1..=60u32 {
            record_and_skip_cutscene(&mut session, &mut cutscenes);
            let input = GameplayInputState {
                forward: if (10..=45).contains(&tick) { 0.9 } else { 0.0 },
                look_yaw_delta: if (46..=55).contains(&tick) {
                    0.025
                } else {
                    0.0
                },
                ..Default::default()
            };
            let report = session
                .tick_gameplay(33, &input)
                .unwrap_or_else(|e| panic!("{scene_name}: tick #{tick} failed: {e}"));
            assert!(report.player_pos.iter().all(|v| v.is_finite()));
            if tick == 10 {
                start_pos = Some(report.player_pos);
            }
            end_pos = report.player_pos;
            max_camera_mps = max_camera_mps.max(report.on_foot_speed_mps);
            assert_clean_vm_state(&session, scene_name, "countryside-gameplay");
        }

        let objectives = session.game_state().objectives().to_vec();
        assert!(
            objectives.contains(&4960005),
            "{scene_name}: expected retail countryside objective 4960005, got {objectives:?}"
        );
        let camera_dist = horiz_dist(start_pos.unwrap_or(end_pos), end_pos);
        assert!(
            max_camera_mps >= 1.5 && camera_dist >= 1.5,
            "{scene_name}: expected free camera movement, got max_camera={max_camera_mps:.2} m/s, dist={camera_dist:.2} m"
        );

        let save_bytes = assert_binary_save_reload_roundtrip(&mut session, scene_name);
        eprintln!(
            "[Ch4] {scene_name}: actors={actors:?}, objectives={objectives:?}, max_camera={max_camera_mps:.2}m/s, camera_dist={camera_dist:.2}m, save_bytes={save_bytes}"
        );
        teardown_and_assert_zero_leaks(&mut session, scene_name);
    }

    // 4. MISE04-MOTOREST: Clark's Motel shootout — arrival cutscene `record04d.rep`,
    //    real objective `4960004`, 32 exterior/interior detectors, 20 doors, 12 entities,
    //    28 using_objects, aim/fire inputs, binary save/reload, zero frontiers, zero leaks.
    {
        let scene_name = "MISE04-MOTOREST";
        let mut session = boot_retail_scene(&mafia_root, scene_name);
        let actors = inspect_unique_actors(&session);
        assert!(
            actors.total >= 90
                && actors.detectors >= 30
                && actors.doors >= 20
                && actors.entities >= 12
                && actors.cars >= 1,
            "{scene_name}: unexpected motel actor breakdown {actors:?}"
        );

        let mut cutscenes = Vec::new();
        let mut start_pos = None;
        let mut end_pos = [0.0; 3];
        let mut max_camera_mps = 0.0_f32;
        for tick in 1..=70u32 {
            record_and_skip_cutscene(&mut session, &mut cutscenes);
            let input = GameplayInputState {
                forward: if (15..=40).contains(&tick) { 0.85 } else { 0.0 },
                look_yaw_delta: if (41..=48).contains(&tick) { 0.03 } else { 0.0 },
                aim_held: (49..=65).contains(&tick),
                fire_weapon: matches!(tick, 52 | 58 | 64),
                fire_held: (52..=64).contains(&tick),
                reload_weapon: tick == 67,
                ..Default::default()
            };
            let report = session
                .tick_gameplay(33, &input)
                .unwrap_or_else(|e| panic!("{scene_name}: tick #{tick} failed: {e}"));
            assert!(report.player_pos.iter().all(|v| v.is_finite()));
            if tick == 15 {
                start_pos = Some(report.player_pos);
            }
            end_pos = report.player_pos;
            max_camera_mps = max_camera_mps.max(report.on_foot_speed_mps);
            assert_clean_vm_state(&session, scene_name, "motel-gameplay");
        }

        assert!(
            cutscenes
                .iter()
                .any(|c| c.eq_ignore_ascii_case("record04d.rep")),
            "{scene_name}: expected retail motel arrival cutscene record04d.rep, saw {cutscenes:?}"
        );
        let objectives = session.game_state().objectives().to_vec();
        assert!(
            objectives.contains(&4960004),
            "{scene_name}: expected retail motel objective 4960004, got {objectives:?}"
        );
        let using_objs = session.using_object().objects().len();
        assert!(
            using_objs >= 20,
            "{scene_name}: expected >= 20 motel using_objects (doors/medkit/interactions), got {using_objs}"
        );
        let camera_dist = horiz_dist(start_pos.unwrap_or(end_pos), end_pos);
        assert!(
            max_camera_mps >= 1.5 && camera_dist >= 0.5,
            "{scene_name}: expected free camera movement in motel exterior/interior, got max_camera={max_camera_mps:.2} m/s, dist={camera_dist:.2} m"
        );

        let save_bytes = assert_binary_save_reload_roundtrip(&mut session, scene_name);
        eprintln!(
            "[Ch4] {scene_name}: actors={actors:?}, using_objs={using_objs}, cutscenes={cutscenes:?}, objectives={objectives:?}, max_camera={max_camera_mps:.2}m/s, camera_dist={camera_dist:.2}m, save_bytes={save_bytes}"
        );
        teardown_and_assert_zero_leaks(&mut session, scene_name);
    }
}

/// Chapter 5 (*Fairplay — Sabotáž*):
/// `MISE05-SALIERY` -> `mise05-mesto`.
#[test]
#[ignore = "requires a retail installation (LHR_GAME_ROOT)"]
fn retail_chapter_05_fairplay_sabotage_scene_probes() {
    let mafia_root = retail_game_data_root();

    // 1. MISE05-SALIERY: briefing cutscene `record05a.rep`, objective `5960004`,
    //    live Tommy + Ralph + courtyard cars/detectors, on-foot movement, save/reload.
    {
        let scene_name = "MISE05-SALIERY";
        let mut session = boot_retail_scene(&mafia_root, scene_name);
        let actors = inspect_unique_actors(&session);
        assert_eq!(
            actors.players, 1,
            "{scene_name}: expected Tommy ACTOR_PLAYER"
        );
        assert!(
            actors.detectors >= 11
                && actors.cars >= 2
                && actors.doors >= 12
                && actors.entities >= 5,
            "{scene_name}: unexpected Salieri courtyard actor breakdown {actors:?}"
        );

        let mut cutscenes = Vec::new();
        // `[5:animace_start]` runs `wait 5000` before/around `record05a.rep` and objective `5960004`.
        for tick in 1..=220u32 {
            record_and_skip_cutscene(&mut session, &mut cutscenes);
            let report = session
                .tick_gameplay(33, &GameplayInputState::default())
                .unwrap_or_else(|e| panic!("{scene_name}: warmup tick #{tick} failed: {e}"));
            assert!(report.player_pos.iter().all(|v| v.is_finite()));
            assert_clean_vm_state(&session, scene_name, "briefing-warmup");
            if cutscenes
                .iter()
                .any(|c| c.eq_ignore_ascii_case("record05a.rep"))
                && session.game_state().objectives().contains(&5960004)
                && !session.player_controls_locked().unwrap_or(true)
            {
                break;
            }
        }
        assert!(
            cutscenes
                .iter()
                .any(|c| c.eq_ignore_ascii_case("record05a.rep")),
            "{scene_name}: expected retail briefing cutscene record05a.rep, saw {cutscenes:?}"
        );
        let objectives = session.game_state().objectives().to_vec();
        assert!(
            objectives.contains(&5960004),
            "{scene_name}: expected retail briefing objective 5960004, got {objectives:?}"
        );
        assert!(
            !session.gameplay_tick_state().free_camera_anchor_active,
            "{scene_name}: Tommy must be a live ACTOR_PLAYER"
        );
        assert!(
            !session.player_controls_locked().unwrap_or(true),
            "{scene_name}: player controls must be unlocked after record05a.rep"
        );

        let start_pos = session.game_state().player_pos();
        let mut end_pos = start_pos;
        let mut max_walk_mps = 0.0_f32;
        for tick in 1..=60u32 {
            record_and_skip_cutscene(&mut session, &mut cutscenes);
            let input = GameplayInputState {
                look_yaw_delta: if (1..=12).contains(&tick) { 0.1 } else { 0.0 },
                forward: if (13..=50).contains(&tick) { 1.0 } else { 0.0 },
                ..Default::default()
            };
            let report = session
                .tick_gameplay(33, &input)
                .unwrap_or_else(|e| panic!("{scene_name}: walk tick #{tick} failed: {e}"));
            assert!(report.player_pos.iter().all(|v| v.is_finite()));
            end_pos = report.player_pos;
            max_walk_mps = max_walk_mps.max(report.on_foot_speed_mps);
            assert_clean_vm_state(&session, scene_name, "courtyard-walk");
        }
        let walk_dist = horiz_dist(start_pos, end_pos);
        assert!(
            max_walk_mps >= 1.5 && walk_dist >= 0.4,
            "{scene_name}: expected real courtyard motion, got max_walk={max_walk_mps:.2} m/s, dist={walk_dist:.2} m"
        );

        let save_bytes = assert_binary_save_reload_roundtrip(&mut session, scene_name);
        eprintln!(
            "[Ch5] {scene_name}: actors={actors:?}, cutscenes={cutscenes:?}, objectives={objectives:?}, max_walk={max_walk_mps:.2}m/s, walk_dist={walk_dist:.2}m, save_bytes={save_bytes}"
        );
        teardown_and_assert_zero_leaks(&mut session, scene_name);
    }

    // 2. mise05-mesto: city sabotage scene — objective `5960001`, 41 detectors,
    //    17 cars, 11 entities (incl. HlidacBob), combat_targets, camera motion and input ticks, save/reload.
    {
        let scene_name = "mise05-mesto";
        let mut session = boot_retail_scene(&mafia_root, scene_name);
        let actors = inspect_unique_actors(&session);
        assert!(
            actors.total >= 300
                && actors.detectors >= 40
                && actors.cars >= 15
                && actors.traffic_cars >= 1
                && actors.entities >= 10,
            "{scene_name}: unexpected city actor breakdown {actors:?}"
        );

        let mut cutscenes = Vec::new();
        let mut start_pos = None;
        let mut end_pos = [0.0; 3];
        let mut max_camera_mps = 0.0_f32;
        for tick in 1..=80u32 {
            record_and_skip_cutscene(&mut session, &mut cutscenes);
            let input = GameplayInputState {
                forward: if (20..=55).contains(&tick) { 0.9 } else { 0.0 },
                look_yaw_delta: if (56..=62).contains(&tick) { 0.03 } else { 0.0 },
                aim_held: (63..=75).contains(&tick),
                fire_weapon: matches!(tick, 66 | 72),
                fire_held: (66..=74).contains(&tick),
                reload_weapon: tick == 78,
                ..Default::default()
            };
            let report = session
                .tick_gameplay(33, &input)
                .unwrap_or_else(|e| panic!("{scene_name}: tick #{tick} failed: {e}"));
            assert!(report.player_pos.iter().all(|v| v.is_finite()));
            if tick == 20 {
                start_pos = Some(report.player_pos);
            }
            end_pos = report.player_pos;
            max_camera_mps = max_camera_mps.max(report.on_foot_speed_mps);
            assert_clean_vm_state(&session, scene_name, "city-gameplay");
        }

        let objectives = session.game_state().objectives().to_vec();
        assert!(
            objectives.contains(&5960001),
            "{scene_name}: expected retail Fairplay sabotage objective 5960001, got {objectives:?}"
        );
        let combat_targets = session.gameplay_tick_state().combat_targets.len();
        assert!(
            combat_targets >= 2,
            "{scene_name}: expected >= 2 live combat_targets, got {combat_targets}"
        );
        let camera_dist = horiz_dist(start_pos.unwrap_or(end_pos), end_pos);
        assert!(
            max_camera_mps >= 1.5 && camera_dist >= 1.5,
            "{scene_name}: expected free camera movement, got max_camera={max_camera_mps:.2} m/s, dist={camera_dist:.2} m"
        );

        let save_bytes = assert_binary_save_reload_roundtrip(&mut session, scene_name);
        eprintln!(
            "[Ch5] {scene_name}: actors={actors:?}, objectives={objectives:?}, combat_targets={combat_targets}, max_camera={max_camera_mps:.2}m/s, camera_dist={camera_dist:.2}m, save_bytes={save_bytes}"
        );
        teardown_and_assert_zero_leaks(&mut session, scene_name);
    }
}

/// Chapter 7 (*Sára & Radši si zvykej*):
/// `MISE07-SALIERY` -> (real `MissionTransition`) -> `MISE07-SARA`
/// -> `MISE07B-SALIERY` -> `MISE07B-CHULIGANI`.
#[test]
#[ignore = "requires a retail installation (LHR_GAME_ROOT)"]
fn retail_chapter_07_sarah_and_better_get_used_to_it_scene_probes() {
    let mafia_root = retail_game_data_root();

    // 1. MISE07-SALIERY: plays retail `record07a.rep` and executes real VM
    //    `CHANGE_MISSION "mise07-sara"` -> capture real `MissionTransition`!
    let sara_transition: MissionTransition = {
        let scene_name = "MISE07-SALIERY";
        let mut session = boot_retail_scene(&mafia_root, scene_name);
        let actors = inspect_unique_actors(&session);
        assert!(
            actors.total >= 18 && actors.detectors >= 2 && actors.doors >= 11,
            "{scene_name}: unexpected briefing actor breakdown {actors:?}"
        );

        let mut cutscenes = Vec::new();
        let mut transition_tick = 0u32;
        let mut captured: Option<MissionTransition> = None;
        for tick in 1..=60u32 {
            record_and_skip_cutscene(&mut session, &mut cutscenes);
            let report = session
                .tick_gameplay(33, &GameplayInputState::default())
                .unwrap_or_else(|e| panic!("{scene_name}: tick #{tick} failed: {e}"));
            assert!(report.player_pos.iter().all(|v| v.is_finite()));
            assert_clean_vm_state(&session, scene_name, "briefing");
            if let Some(change) = session.pending_mission_change() {
                assert!(
                    change.target().eq_ignore_ascii_case("mise07-sara"),
                    "{scene_name}: expected transition target mise07-sara, got '{}'",
                    change.target()
                );
                transition_tick = tick;
                captured = session
                    .capture_mission_change()
                    .unwrap_or_else(|e| panic!("{scene_name}: capture_mission_change failed: {e}"));
                break;
            }
        }
        assert!(
            cutscenes
                .iter()
                .any(|c| c.eq_ignore_ascii_case("record07a.rep")),
            "{scene_name}: expected retail briefing cutscene record07a.rep, saw {cutscenes:?}"
        );
        let transition =
            captured.expect("MISE07-SALIERY must trigger real VM MissionTransition to mise07-sara");
        assert!(
            session.game_state().mission_passed(),
            "{scene_name}: mission_passed must be true on briefing handoff"
        );
        eprintln!(
            "[Ch7] {scene_name}: actors={actors:?}, cutscenes={cutscenes:?}, vm_transition='{}' (tick={transition_tick})",
            transition.target()
        );
        assert_binary_save_reload_roundtrip(&mut session, scene_name);
        teardown_and_assert_zero_leaks(&mut session, scene_name);
        transition
    };

    // 2. MISE07-SARA: booted WITH the real `MissionTransition` from `MISE07-SALIERY`.
    //    Verifies retail objective `7960000`, live Sarah intro dialog unlocking controls,
    //    Brass Knuckles (`GAMEITEM_KNUCKLES = 2`) inventory, on-foot motion, melee block &
    //    strikes, 5 hooligan combat targets, 28 detectors, binary save/reload, zero leaks.
    {
        let scene_name = "MISE07-SARA";
        let mut session =
            boot_retail_scene_with_transition(&mafia_root, scene_name, Some(sara_transition));
        let actors = inspect_unique_actors(&session);
        assert_eq!(
            actors.players, 1,
            "{scene_name}: expected Tommy ACTOR_PLAYER"
        );
        assert!(
            actors.detectors >= 25
                && actors.cars >= 9
                && actors.traffic_cars >= 1
                && actors.entities >= 9
                && actors.doors >= 6,
            "{scene_name}: unexpected Sarah escort actor breakdown {actors:?}"
        );

        let mut cutscenes = Vec::new();
        let mut saw_intro_lock = false;
        let mut unlocked_tick: Option<u32> = None;
        for tick in 1..=450u32 {
            record_and_skip_cutscene(&mut session, &mut cutscenes);
            let report = session
                .tick_gameplay(33, &GameplayInputState::default())
                .unwrap_or_else(|e| panic!("{scene_name}: intro dialog tick #{tick} failed: {e}"));
            assert!(report.player_pos.iter().all(|v| v.is_finite()));
            assert_clean_vm_state(&session, scene_name, "intro-dialog");
            let locked = session
                .player_controls_locked()
                .expect("query controls lock");
            if locked {
                saw_intro_lock = true;
            } else if saw_intro_lock {
                unlocked_tick = Some(tick);
                break;
            }
        }
        assert!(
            saw_intro_lock,
            "{scene_name}: expected [27:Sara] to lock controls during intro dialog"
        );
        let unlocked_at = unlocked_tick.expect(
            "MISE07-SARA: [27:Sara] must unlock player controls after intro dialog (07990051/07990061)",
        );

        let objectives = session.game_state().objectives().to_vec();
        assert!(
            objectives.contains(&7960000),
            "{scene_name}: expected retail Sarah escort objective 7960000, got {objectives:?}"
        );
        assert_eq!(
            session.gameplay_tick_state().weapons.inventory_items[3],
            Some(2),
            "{scene_name}: expected Brass Knuckles (GAMEITEM_KNUCKLES=2) in melee slot 4"
        );
        let combat_targets = session.gameplay_tick_state().combat_targets.len();
        assert!(
            combat_targets >= 5,
            "{scene_name}: expected >= 5 hooligan combat_targets, got {combat_targets}"
        );

        // Post-unlock interactive movement, Brass Knuckles selection, melee guard/block,
        // aiming, and melee strikes.
        let start_pos = session.game_state().player_pos();
        let mut end_pos = start_pos;
        let mut max_walk_mps = 0.0_f32;
        let mut saw_melee_block = false;
        let mut saw_melee_swing = false;
        for tick in 1..=85u32 {
            let input = GameplayInputState {
                look_yaw_delta: if (1..=10).contains(&tick) { 0.05 } else { 0.0 },
                forward: if (11..=45).contains(&tick) { 1.0 } else { 0.0 },
                select_weapon_slot: (tick == 46).then_some(4),
                melee_block_held: (48..=56).contains(&tick),
                aim_held: (58..=80).contains(&tick),
                fire_weapon: matches!(tick, 60 | 68 | 76),
                fire_held: (60..=78).contains(&tick),
                ..Default::default()
            };
            let report = session
                .tick_gameplay(33, &input)
                .unwrap_or_else(|e| panic!("{scene_name}: gameplay tick #{tick} failed: {e}"));
            assert!(report.player_pos.iter().all(|v| v.is_finite()));
            end_pos = report.player_pos;
            max_walk_mps = max_walk_mps.max(report.on_foot_speed_mps);
            if session.gameplay_tick_state().combat.melee_blocking {
                saw_melee_block = true;
            }
            if tick >= 60 && session.gameplay_tick_state().combat.fire_cooldown_ms > 0 {
                saw_melee_swing = true;
            }
            assert_clean_vm_state(&session, scene_name, "post-unlock-gameplay");
        }
        let walk_dist = horiz_dist(start_pos, end_pos);
        assert!(
            max_walk_mps >= 1.5 && walk_dist >= 0.4,
            "{scene_name}: expected real post-unlock on-foot movement, got max_walk={max_walk_mps:.2} m/s, dist={walk_dist:.2} m"
        );
        assert!(
            saw_melee_block,
            "{scene_name}: expected melee_block_held with Brass Knuckles to engage melee_blocking"
        );
        assert!(
            saw_melee_swing,
            "{scene_name}: expected fire_weapon with Brass Knuckles to trigger melee swing cooldown"
        );

        let save_bytes = assert_binary_save_reload_roundtrip(&mut session, scene_name);
        eprintln!(
            "[Ch7] {scene_name}: actors={actors:?}, unlocked_tick={unlocked_at}, objectives={objectives:?}, combat_targets={combat_targets}, max_walk={max_walk_mps:.2}m/s, walk_dist={walk_dist:.2}m, melee_block={saw_melee_block}, melee_swing={saw_melee_swing}, save_bytes={save_bytes}"
        );
        teardown_and_assert_zero_leaks(&mut session, scene_name);
    }

    // 3. MISE07B-SALIERY: briefing cutscene `record07c.rep`, timed retail objectives
    //    `[7960002, 7960003]`, live Tommy + Paulie + Vincenzo + 24 detectors + 7 cars.
    {
        let scene_name = "MISE07B-SALIERY";
        let mut session = boot_retail_scene(&mafia_root, scene_name);
        let actors = inspect_unique_actors(&session);
        assert_eq!(
            actors.players, 1,
            "{scene_name}: expected Tommy ACTOR_PLAYER"
        );
        assert!(
            actors.total >= 70
                && actors.detectors >= 20
                && actors.cars >= 7
                && actors.traffic_cars >= 1
                && actors.entities >= 9
                && actors.doors >= 11,
            "{scene_name}: unexpected briefing courtyard actor breakdown {actors:?}"
        );

        let mut cutscenes = Vec::new();
        // Run >= 170 ticks (~5.6s) so `[5:objectives]` completes `wait 5000` and adds 7960003.
        for tick in 1..=180u32 {
            record_and_skip_cutscene(&mut session, &mut cutscenes);
            let input = GameplayInputState {
                forward: if (25..=55).contains(&tick) { 0.85 } else { 0.0 },
                ..Default::default()
            };
            let report = session
                .tick_gameplay(33, &input)
                .unwrap_or_else(|e| panic!("{scene_name}: tick #{tick} failed: {e}"));
            assert!(report.player_pos.iter().all(|v| v.is_finite()));
            assert_clean_vm_state(&session, scene_name, "briefing-courtyard");
        }
        assert!(
            cutscenes
                .iter()
                .any(|c| c.eq_ignore_ascii_case("record07c.rep")),
            "{scene_name}: expected retail briefing cutscene record07c.rep, saw {cutscenes:?}"
        );
        let objectives = session.game_state().objectives().to_vec();
        for required_obj in [7960002u32, 7960003] {
            assert!(
                objectives.contains(&required_obj),
                "{scene_name}: expected retail objective {required_obj}, got {objectives:?}"
            );
        }

        let save_bytes = assert_binary_save_reload_roundtrip(&mut session, scene_name);
        eprintln!(
            "[Ch7] {scene_name}: actors={actors:?}, cutscenes={cutscenes:?}, objectives={objectives:?}, save_bytes={save_bytes}"
        );
        teardown_and_assert_zero_leaks(&mut session, scene_name);
    }

    // 4. MISE07B-CHULIGANI: hooligan chase & combat — starts IN CAR (`in_car == true`),
    //    real objective `7960004`, real drivetrain acceleration (`>= 25 km/h`, `>= 10 m`),
    //    exit car -> on-foot movement + melee/aim combat, 66 detectors, 16 cars, 23 entities,
    //    binary save/reload, zero frontiers, zero leaks.
    {
        let scene_name = "MISE07B-CHULIGANI";
        let mut session = boot_retail_scene(&mafia_root, scene_name);
        let actors = inspect_unique_actors(&session);
        assert_eq!(
            actors.players, 1,
            "{scene_name}: expected Tommy ACTOR_PLAYER"
        );
        assert!(
            actors.total >= 250
                && actors.detectors >= 60
                && actors.cars >= 15
                && actors.traffic_cars >= 1
                && actors.entities >= 20,
            "{scene_name}: unexpected hooligan chase actor breakdown {actors:?}"
        );

        let mut cutscenes = Vec::new();
        let mut drive_start: Option<[f32; 3]> = None;
        let mut drive_end = [0.0; 3];
        let mut max_speed_kmh = 0.0_f32;
        for tick in 1..=95u32 {
            record_and_skip_cutscene(&mut session, &mut cutscenes);
            let input = GameplayInputState {
                forward: 1.0,
                ..Default::default()
            };
            let report = session
                .tick_gameplay(33, &input)
                .unwrap_or_else(|e| panic!("{scene_name}: drive tick #{tick} failed: {e}"));
            assert!(report.player_pos.iter().all(|v| v.is_finite()));
            if tick == 1 {
                assert!(
                    report.in_car,
                    "{scene_name}: Tommy must start seated in the getaway car"
                );
                drive_start = Some(report.player_pos);
            }
            drive_end = report.player_pos;
            max_speed_kmh = max_speed_kmh.max(report.car_speed_kmh);
            assert_clean_vm_state(&session, scene_name, "car-drive");
        }
        let drive_dist = horiz_dist(drive_start.unwrap_or(drive_end), drive_end);
        assert!(
            max_speed_kmh >= 25.0,
            "{scene_name}: car must accelerate >= 25 km/h under native drivetrain, got {max_speed_kmh:.1} km/h"
        );
        assert!(
            drive_dist >= 10.0,
            "{scene_name}: car must cover >= 10 m during chase drive, got {drive_dist:.1} m"
        );

        // Exit the car, walk on foot, engage melee guard & strikes/aim.
        let mut exited_car = false;
        let mut foot_start: Option<[f32; 3]> = None;
        let mut foot_end = [0.0; 3];
        let mut max_walk_mps = 0.0_f32;
        let mut saw_melee_block = false;
        let mut saw_melee_swing = false;
        for tick in 1..=65u32 {
            let in_car = session.gameplay_tick_state().in_car.is_some();
            let input = GameplayInputState {
                enter_exit_car_pressed: in_car && tick == 1,
                forward: if !in_car && (5..=30).contains(&tick) {
                    1.0
                } else {
                    0.0
                },
                melee_block_held: !in_car && (32..=40).contains(&tick),
                aim_held: !in_car && (42..=60).contains(&tick),
                fire_weapon: !in_car && matches!(tick, 44 | 52 | 58),
                fire_held: !in_car && (44..=59).contains(&tick),
                reload_weapon: !in_car && tick == 62,
                ..Default::default()
            };
            let report = session
                .tick_gameplay(33, &input)
                .unwrap_or_else(|e| panic!("{scene_name}: on-foot tick #{tick} failed: {e}"));
            assert!(report.player_pos.iter().all(|v| v.is_finite()));
            if !report.in_car {
                exited_car = true;
                if foot_start.is_none() {
                    foot_start = Some(report.player_pos);
                }
                foot_end = report.player_pos;
                max_walk_mps = max_walk_mps.max(report.on_foot_speed_mps);
                if session.gameplay_tick_state().combat.melee_blocking {
                    saw_melee_block = true;
                }
                if tick >= 44 && session.gameplay_tick_state().combat.fire_cooldown_ms > 0 {
                    saw_melee_swing = true;
                }
            }
            assert_clean_vm_state(&session, scene_name, "on-foot-combat");
        }
        assert!(exited_car, "{scene_name}: Tommy must cleanly exit the car");
        let walk_dist = horiz_dist(foot_start.unwrap_or(foot_end), foot_end);
        assert!(
            max_walk_mps >= 1.5,
            "{scene_name}: expected real on-foot speed >= 1.5 m/s after car exit, got {max_walk_mps:.2} m/s"
        );
        assert!(
            saw_melee_block && saw_melee_swing,
            "{scene_name}: expected melee block ({saw_melee_block}) and melee strike ({saw_melee_swing}) after exiting car"
        );

        let objectives = session.game_state().objectives().to_vec();
        assert!(
            objectives.contains(&7960004),
            "{scene_name}: expected retail hooligan chase objective 7960004, got {objectives:?}"
        );
        let using_objs = session.using_object().objects().len();
        assert!(
            using_objs >= 15,
            "{scene_name}: expected >= 15 using_objects, got {using_objs}"
        );

        let save_bytes = assert_binary_save_reload_roundtrip(&mut session, scene_name);
        eprintln!(
            "[Ch7] {scene_name}: actors={actors:?}, using_objs={using_objs}, objectives={objectives:?}, max_speed={max_speed_kmh:.1}km/h, drive_dist={drive_dist:.1}m, max_walk={max_walk_mps:.2}m/s, walk_dist={walk_dist:.2}m, melee_block={saw_melee_block}, melee_swing={saw_melee_swing}, save_bytes={save_bytes}"
        );
        teardown_and_assert_zero_leaks(&mut session, scene_name);
    }
}
