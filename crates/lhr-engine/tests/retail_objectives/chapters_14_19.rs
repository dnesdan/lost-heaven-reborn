use super::*;
use lhr_engine::combat_gameplay::GAMEITEM_MOSIN_NAGANT;
use lhr_engine::player_actor::SNIPER_CAMERA_FOV;

struct BriefingSpec {
    chapter: u8,
    scene: &'static str,
    expected_rep: &'static str,
    expected_objectives: &'static [u32],
    max_ticks: u32,
}

const BRIEFING_SPECS: [BriefingSpec; 6] = [
    BriefingSpec {
        chapter: 14,
        scene: "MISE14-SALIERY",
        expected_rep: "record14a.rep",
        expected_objectives: &[14_960_000],
        max_ticks: 180,
    },
    BriefingSpec {
        chapter: 15,
        scene: "mise15-saliery",
        expected_rep: "record15a",
        expected_objectives: &[15_960_000],
        max_ticks: 180,
    },
    BriefingSpec {
        chapter: 16,
        scene: "MISE16-SALIERY",
        expected_rep: "record16a",
        expected_objectives: &[16_960_000],
        max_ticks: 180,
    },
    BriefingSpec {
        chapter: 17,
        scene: "mise17-saliery",
        expected_rep: "record17a.rep",
        expected_objectives: &[17_960_000],
        // Cutscene opens after the Salieri bar intro delay (~tick 158).
        max_ticks: 210,
    },
    BriefingSpec {
        chapter: 18,
        scene: "MISE18-SALIERY",
        expected_rep: "record18a.rep",
        expected_objectives: &[7_960_002, 5_960_004],
        max_ticks: 180,
    },
    BriefingSpec {
        chapter: 19,
        scene: "MISE19-PAULI",
        expected_rep: "record19a",
        expected_objectives: &[19_960_000],
        max_ticks: 180,
    },
];

#[test]
#[ignore = "requires a retail installation (LHR_GAME_ROOT)"]
fn retail_chapters_14_to_19_briefing_cutscenes_objectives_and_actors() {
    let mafia_root = retail_game_data_root();

    for spec in BRIEFING_SPECS {
        let mut session = boot_retail_scene(&mafia_root, spec.scene);
        let mut observed_reps: Vec<String> = Vec::new();
        let mut cutscene_ticks = 0u32;
        let mut cutscene_skipped = false;
        let mut pending_target: Option<String> = None;

        for tick in 1..=spec.max_ticks {
            if session.gameplay_tick_state().cutscene_host.is_playing() {
                if let Some(rep) = session
                    .gameplay_tick_state()
                    .cutscene_host
                    .active_rep_name
                    .clone()
                {
                    if !observed_reps.iter().any(|r| r.eq_ignore_ascii_case(&rep)) {
                        observed_reps.push(rep);
                    }
                }
                cutscene_ticks += 1;
                if cutscene_ticks >= 3 {
                    session.skip_active_cutscene();
                    cutscene_skipped = true;
                }
            }

            // Once the briefing cutscene finishes/skips, exercise light hub movement
            // (all 6 Ch. 14–19 briefings open into interactive bar/apartment hubs).
            let input = if cutscene_skipped {
                GameplayInputState {
                    forward: if tick % 10 < 4 { 0.5 } else { 0.0 },
                    look_yaw_delta: if tick % 15 == 0 { 0.02 } else { 0.0 },
                    ..Default::default()
                }
            } else {
                GameplayInputState::default()
            };

            let report = session
                .tick_gameplay(33, &input)
                .unwrap_or_else(|e| panic!("{}: briefing tick #{tick} failed: {e}", spec.scene));
            assert!(
                report.player_pos.iter().all(|v| v.is_finite()),
                "{}: non-finite player_pos {:?} on tick #{tick}",
                spec.scene,
                report.player_pos
            );
            assert_clean_vm_state(&session, spec.scene, "briefing");

            if let Some(rep) = session
                .gameplay_tick_state()
                .cutscene_host
                .active_rep_name
                .clone()
            {
                if !observed_reps.iter().any(|r| r.eq_ignore_ascii_case(&rep)) {
                    observed_reps.push(rep);
                }
            }

            if let Some(change) = session.pending_mission_change() {
                assert!(
                    !change.target().trim().is_empty(),
                    "{}: pending_mission_change target must be non-empty",
                    spec.scene
                );
                pending_target = Some(change.target().to_string());
                break;
            }
        }

        assert!(
            observed_reps
                .iter()
                .any(|r| r.eq_ignore_ascii_case(spec.expected_rep)),
            "{}: expected retail .rep cutscene '{}', observed {:?}",
            spec.scene,
            spec.expected_rep,
            observed_reps
        );
        assert!(
            cutscene_skipped,
            "{}: briefing cutscene did not play and skip cleanly",
            spec.scene
        );

        let objectives = session.game_state().objectives();
        for expected_id in spec.expected_objectives {
            assert!(
                objectives.contains(expected_id),
                "{}: expected retail objective {} in {:?}",
                spec.scene,
                expected_id,
                objectives
            );
        }

        let actors = inspect_unique_actors(&session);
        assert!(
            actors.players >= 1,
            "{}: expected live ActorVtable::Player in briefing hub, got {:?}",
            spec.scene,
            actors
        );
        assert!(
            actors.detectors >= 10,
            "{}: expected >= 10 detectors in briefing hub, got {}",
            spec.scene,
            actors.detectors
        );
        assert!(
            actors.cars >= 5,
            "{}: expected >= 5 vehicles in briefing hub, got {}",
            spec.scene,
            actors.cars
        );
        assert!(
            actors.entities >= 1,
            "{}: expected >= 1 NPC entity in briefing hub, got {}",
            spec.scene,
            actors.entities
        );
        let using_count = session.using_object().objects().len();
        assert!(
            using_count > 0,
            "{}: expected interactive using_objects in briefing hub",
            spec.scene
        );

        eprintln!(
            "[Ch.{:02} Briefing] {} | reps={:?} | objs={:?} | uniq={} (det={}, car={}, ent={}, ply={}, door={}) | using={} | pending={:?}",
            spec.chapter,
            spec.scene,
            observed_reps,
            objectives,
            actors.total,
            actors.detectors,
            actors.cars,
            actors.entities,
            actors.players,
            actors.doors,
            using_count,
            pending_target
        );

        if spec.chapter == 17 {
            // This hub has a real player inventory, unlike the prison cold start.
            verify_mosin_nagant_scope_probe(&mut session, spec.scene);
        }
        assert_binary_save_reload_roundtrip(&mut session, spec.scene);
        teardown_and_assert_zero_leaks(&mut session, spec.scene);
    }
}

struct CoreActionSpec {
    chapter: u8,
    scene: &'static str,
    expected_objective: u32,
    expected_rep: Option<&'static str>,
    min_detectors: usize,
    min_entities: usize,
    min_cars: usize,
    min_players: usize,
    min_doors: usize,
    min_airplanes: usize,
    min_wagons: usize,
    min_using_objects: usize,
}

const CORE_ACTION_SPECS: [CoreActionSpec; 6] = [
    CoreActionSpec {
        chapter: 14,
        scene: "mise14-parnik",
        expected_objective: 14_960_001,
        expected_rep: None,
        min_detectors: 20,
        min_entities: 30,
        min_cars: 0,
        min_players: 1,
        min_doors: 20,
        min_airplanes: 0,
        min_wagons: 0,
        min_using_objects: 50,
    },
    CoreActionSpec {
        chapter: 15,
        scene: "MISE15-PRISTAV",
        expected_objective: 15_960_004,
        expected_rep: Some("record15h"),
        min_detectors: 40,
        min_entities: 40,
        min_cars: 5,
        min_players: 1,
        min_doors: 10,
        min_airplanes: 0,
        min_wagons: 2,
        min_using_objects: 20,
    },
    CoreActionSpec {
        chapter: 16,
        scene: "MISE16-LETISTE",
        expected_objective: 16_960_001,
        expected_rep: None,
        min_detectors: 15,
        min_entities: 4,
        min_cars: 1,
        min_players: 0,
        min_doors: 8,
        min_airplanes: 1,
        min_wagons: 0,
        min_using_objects: 10,
    },
    CoreActionSpec {
        chapter: 17,
        scene: "mise17-vezeni",
        expected_objective: 17_960_000,
        expected_rep: None,
        min_detectors: 30,
        min_entities: 40,
        min_cars: 3,
        min_players: 0,
        min_doors: 40,
        min_airplanes: 0,
        min_wagons: 0,
        min_using_objects: 50,
    },
    CoreActionSpec {
        chapter: 18,
        scene: "mise18-pristav",
        expected_objective: 18_960_007,
        expected_rep: None,
        min_detectors: 25,
        min_entities: 20,
        min_cars: 4,
        min_players: 0,
        min_doors: 5,
        min_airplanes: 0,
        min_wagons: 0,
        min_using_objects: 30,
    },
    CoreActionSpec {
        chapter: 19,
        scene: "mise19-banka",
        expected_objective: 19_960_000,
        expected_rep: None,
        min_detectors: 50,
        min_entities: 30,
        min_cars: 2,
        min_players: 0,
        min_doors: 20,
        min_airplanes: 0,
        min_wagons: 0,
        min_using_objects: 30,
    },
];

fn verify_mosin_nagant_scope_probe(session: &mut MissionLoadSession, scene_name: &str) {
    let scene = session.scene().unwrap().expect("briefing scene");
    let cam = session
        .arena()
        .scene_active_camera(scene)
        .unwrap()
        .expect("active camera");
    let initial_fov = session
        .arena()
        .camera_fov(cam)
        .unwrap()
        .expect("camera FOV");
    assert!(initial_fov.is_finite() && initial_fov > 0.0);

    // Verify Mosin-Nagant spec reports optical scope capability (`ITEMF_SCOPE`).
    let mosin_spec = lhr_engine::combat_gameplay::mafia_weapon_spec(GAMEITEM_MOSIN_NAGANT)
        .expect("Mosin-Nagant spec must exist in MAFIA_WEAPON_SPECS");
    assert!(
        mosin_spec.has_scope,
        "{scene_name}: Mosin-Nagant (id={GAMEITEM_MOSIN_NAGANT}) must have optical scope"
    );

    // This cold start lacks the prior chapter inventory. Equip the test rifle
    // explicitly, without claiming that the script grants it on arrival.
    session
        .sync_gunshop_purchase_to_inventory(GAMEITEM_MOSIN_NAGANT)
        .unwrap();
    assert!(
        session.gameplay_tick_state().weapons.active_has_scope(),
        "rifle missing after inventory update"
    );
    let shots_before = session.gameplay_tick_state().combat.shots_fired;
    session
        .tick_gameplay(
            33,
            &GameplayInputState {
                toggle_sniper_scope_pressed: true,
                aim_held: true,
                ..Default::default()
            },
        )
        .unwrap_or_else(|e| panic!("{scene_name}: sniper scope toggle tick failed: {e}"));
    assert_clean_vm_state(session, scene_name, "mosin-scope-toggle");

    let engaged = session.gameplay_tick_state().sniper_scope_active;
    assert!(engaged, "{scene_name}: equipped scope failed to engage");
    assert!(
        session.gameplay_tick_state().sniper_saved_fov.is_some(),
        "{scene_name}: sniper_saved_fov must record original camera FOV"
    );
    let scoped_fov = session
        .arena()
        .camera_fov(cam)
        .ok()
        .flatten()
        .expect("scoped camera FOV must exist");
    assert!(
        (scoped_fov - SNIPER_CAMERA_FOV).abs() < 1e-5,
        "{scene_name}: expected narrowed sniper FOV {SNIPER_CAMERA_FOV}, got {scoped_fov}"
    );

    for tick in 1..=5u32 {
        let _ = session
            .tick_gameplay(
                33,
                &GameplayInputState {
                    aim_held: true,
                    look_yaw_delta: 0.005,
                    fire_weapon: tick == 3,
                    ..Default::default()
                },
            )
            .unwrap_or_else(|e| panic!("{scene_name}: scoped aim tick #{tick} failed: {e}"));
        assert_clean_vm_state(session, scene_name, "mosin-scope-aim");
        assert!(session.gameplay_tick_state().sniper_scope_active);
    }
    assert!(
        session.gameplay_tick_state().combat.shots_fired > shots_before,
        "no scoped shot"
    );

    session
        .tick_gameplay(
            33,
            &GameplayInputState {
                toggle_sniper_scope_pressed: true,
                ..Default::default()
            },
        )
        .unwrap_or_else(|e| panic!("{scene_name}: sniper scope exit tick failed: {e}"));
    assert!(
        !session.gameplay_tick_state().sniper_scope_active,
        "{scene_name}: sniper_scope_active must be false after exit toggle"
    );
    assert_eq!(
        session.gameplay_tick_state().sniper_saved_fov,
        None,
        "{scene_name}: sniper_saved_fov must be None after exit toggle"
    );
    let expected_fov = initial_fov;
    let restored_fov = session
        .arena()
        .camera_fov(cam)
        .ok()
        .flatten()
        .expect("restored camera FOV must exist");
    assert!(
        (restored_fov - expected_fov).abs() < 1e-5,
        "{scene_name}: expected restored FOV {expected_fov}, got {restored_fov}"
    );
    assert_clean_vm_state(session, scene_name, "mosin-scope-off");
}

#[test]
#[ignore = "requires a retail installation (LHR_GAME_ROOT)"]
fn retail_chapters_14_to_19_core_action_scenes_objectives_gameplay_and_save_reload() {
    let mafia_root = retail_game_data_root();

    for spec in CORE_ACTION_SPECS {
        let mut session = boot_retail_scene(&mafia_root, spec.scene);
        let mut observed_reps: Vec<String> = Vec::new();
        let mut cutscene_ticks = 0u32;
        let mut first_pos: Option<[f32; 3]> = None;
        let mut last_pos = [0.0_f32; 3];
        let mut max_speed_kmh = 0.0_f32;

        // 120 input ticks (movement, steering/look, aiming, firing, reloading).
        for tick in 1..=120u32 {
            if session.gameplay_tick_state().cutscene_host.is_playing() {
                if let Some(rep) = session
                    .gameplay_tick_state()
                    .cutscene_host
                    .active_rep_name
                    .clone()
                {
                    if !observed_reps.iter().any(|r| r.eq_ignore_ascii_case(&rep)) {
                        observed_reps.push(rep);
                    }
                }
                cutscene_ticks += 1;
                if cutscene_ticks >= 2 {
                    session.skip_active_cutscene();
                }
            }

            let in_car = session.gameplay_tick_state().in_car.is_some();
            let input = if in_car {
                GameplayInputState {
                    forward: if (1..=80).contains(&tick) { 1.0 } else { 0.0 },
                    right: if (20..=35).contains(&tick) { 0.3 } else { 0.0 },
                    enter_exit_car_pressed: tick == 90,
                    ..Default::default()
                }
            } else {
                GameplayInputState {
                    forward: if (10..=45).contains(&tick) { 0.85 } else { 0.0 },
                    look_yaw_delta: if (46..=60).contains(&tick) {
                        0.025
                    } else {
                        0.0
                    },
                    select_weapon_slot: (tick == 61).then_some(1),
                    aim_held: (62..=95).contains(&tick),
                    fire_weapon: matches!(tick, 68 | 78 | 88),
                    fire_held: (68..=90).contains(&tick),
                    reload_weapon: tick == 98,
                    enter_exit_car_pressed: tick == 105,
                    ..Default::default()
                }
            };

            let report = session
                .tick_gameplay(33, &input)
                .unwrap_or_else(|e| panic!("{}: interactive tick #{tick} failed: {e}", spec.scene));
            assert!(
                report.player_pos.iter().all(|v| v.is_finite()),
                "{}: non-finite player_pos {:?} on tick #{tick}",
                spec.scene,
                report.player_pos
            );
            if first_pos.is_none() {
                first_pos = Some(report.player_pos);
            }
            last_pos = report.player_pos;
            max_speed_kmh = max_speed_kmh.max(report.car_speed_kmh);
            assert_clean_vm_state(&session, spec.scene, "core-action-interactive");
        }

        if let Some(expected_rep) = spec.expected_rep {
            assert!(
                observed_reps
                    .iter()
                    .any(|r| r.eq_ignore_ascii_case(expected_rep)),
                "{}: expected retail .rep cutscene '{}', observed {:?}",
                spec.scene,
                expected_rep,
                observed_reps
            );
        }

        // The prison cold start has no carried player inventory. Verify that
        // a scope request cannot give an unarmed player an optical zoom.
        if spec.chapter == 17 {
            assert!(!session.gameplay_tick_state().weapons.active_has_scope());
            session
                .tick_gameplay(
                    33,
                    &GameplayInputState {
                        toggle_sniper_scope_pressed: true,
                        ..Default::default()
                    },
                )
                .unwrap();
            assert!(!session.gameplay_tick_state().sniper_scope_active);
            assert_clean_vm_state(&session, spec.scene, "unarmed-scope");
        }

        let objectives = session.game_state().objectives().to_vec();
        assert!(
            objectives.contains(&spec.expected_objective),
            "{}: expected retail objective {} in {:?}",
            spec.scene,
            spec.expected_objective,
            objectives
        );

        let actors = inspect_unique_actors(&session);
        assert!(
            actors.detectors >= spec.min_detectors,
            "{}: expected >= {} detectors, got {}",
            spec.scene,
            spec.min_detectors,
            actors.detectors
        );
        assert!(
            actors.entities >= spec.min_entities,
            "{}: expected >= {} NPC entities, got {}",
            spec.scene,
            spec.min_entities,
            actors.entities
        );
        assert!(
            actors.cars >= spec.min_cars,
            "{}: expected >= {} cars, got {}",
            spec.scene,
            spec.min_cars,
            actors.cars
        );
        assert!(
            actors.players >= spec.min_players,
            "{}: expected >= {} player actors, got {}",
            spec.scene,
            spec.min_players,
            actors.players
        );
        assert!(
            actors.doors >= spec.min_doors,
            "{}: expected >= {} doors, got {}",
            spec.scene,
            spec.min_doors,
            actors.doors
        );
        assert!(
            actors.airplanes >= spec.min_airplanes,
            "{}: expected >= {} airplanes, got {}",
            spec.scene,
            spec.min_airplanes,
            actors.airplanes
        );
        assert!(
            actors.wagons >= spec.min_wagons,
            "{}: expected >= {} wagons, got {}",
            spec.scene,
            spec.min_wagons,
            actors.wagons
        );
        let using_count = session.using_object().objects().len();
        assert!(
            using_count >= spec.min_using_objects,
            "{}: expected >= {} using_objects, got {}",
            spec.scene,
            spec.min_using_objects,
            using_count
        );

        let owner = motion_owner(&session, spec.scene);
        let save_bytes = assert_binary_save_reload_roundtrip(&mut session, spec.scene);

        let start = first_pos.unwrap_or(last_pos);
        let moved_m = ((last_pos[0] - start[0]).powi(2) + (last_pos[2] - start[2]).powi(2)).sqrt();
        assert!(
            moved_m > 0.1,
            "{}: expected measurable {owner:?} displacement during 120 input ticks, got {moved_m:.3}m",
            spec.scene
        );

        eprintln!(
            "[Ch.{:02} Action] {} | reps={:?} | objs={:?} | uniq={} (det={}, car={}, ent={}, ply={}, door={}, air={}, wag={}) | using={} | owner={owner:?} moved={:.2}m max_kmh={:.1} | save={}B",
            spec.chapter,
            spec.scene,
            observed_reps,
            objectives,
            actors.total,
            actors.detectors,
            actors.cars,
            actors.entities,
            actors.players,
            actors.doors,
            actors.airplanes,
            actors.wagons,
            using_count,
            moved_m,
            max_speed_kmh,
            save_bytes
        );

        teardown_and_assert_zero_leaks(&mut session, spec.scene);
    }
}

struct ApproachSpec {
    chapter: u8,
    scene: &'static str,
    expected_objective: u32,
    expect_waypoint: bool,
    expect_in_car_drive: bool,
    min_detectors: usize,
    min_cars: usize,
    min_entities: usize,
    min_railways: usize,
}

const APPROACH_SPECS: [ApproachSpec; 7] = [
    ApproachSpec {
        chapter: 14,
        scene: "mise14-mesto",
        expected_objective: 14_960_000,
        expect_waypoint: true,
        expect_in_car_drive: false,
        min_detectors: 30,
        min_cars: 15,
        min_entities: 10,
        min_railways: 20,
    },
    ApproachSpec {
        chapter: 15,
        scene: "mise15-mesto",
        expected_objective: 15_960_000,
        expect_waypoint: true,
        expect_in_car_drive: false,
        min_detectors: 80,
        min_cars: 25,
        min_entities: 30,
        min_railways: 20,
    },
    ApproachSpec {
        chapter: 16,
        scene: "mise16-mesto",
        expected_objective: 16_960_000,
        expect_waypoint: true,
        expect_in_car_drive: false,
        min_detectors: 35,
        min_cars: 15,
        min_entities: 15,
        min_railways: 20,
    },
    ApproachSpec {
        chapter: 16,
        scene: "mise16-krajina",
        expected_objective: 16_960_001,
        expect_waypoint: true,
        expect_in_car_drive: false,
        min_detectors: 20,
        min_cars: 8,
        min_entities: 4,
        min_railways: 0,
    },
    ApproachSpec {
        chapter: 17,
        scene: "mise17-mesto",
        expected_objective: 17_960_000,
        expect_waypoint: true,
        expect_in_car_drive: false,
        min_detectors: 60,
        min_cars: 20,
        min_entities: 15,
        min_railways: 20,
    },
    ApproachSpec {
        chapter: 18,
        scene: "mise18-mesto",
        expected_objective: 18_960_000,
        expect_waypoint: true,
        expect_in_car_drive: true,
        min_detectors: 80,
        min_cars: 15,
        min_entities: 15,
        min_railways: 20,
    },
    ApproachSpec {
        chapter: 19,
        scene: "mise19-mesto",
        expected_objective: 19_960_000,
        expect_waypoint: false,
        expect_in_car_drive: false,
        min_detectors: 70,
        min_cars: 15,
        min_entities: 20,
        min_railways: 20,
    },
];

#[test]
#[ignore = "requires a retail installation (LHR_GAME_ROOT)"]
fn retail_chapters_14_to_19_city_and_countryside_approaches() {
    let mafia_root = retail_game_data_root();

    for spec in APPROACH_SPECS {
        let mut session = boot_retail_scene(&mafia_root, spec.scene);
        let mut first_pos: Option<[f32; 3]> = None;
        let mut last_pos = [0.0_f32; 3];
        let mut max_speed_kmh = 0.0_f32;
        let mut saw_in_car = false;
        let mut saw_waypoint: Option<[f32; 2]> = None;

        for tick in 1..=120u32 {
            if session.gameplay_tick_state().cutscene_host.is_playing() {
                session.skip_active_cutscene();
            }
            let in_car = session.gameplay_tick_state().in_car.is_some();
            if in_car {
                saw_in_car = true;
            }
            let input = if in_car {
                GameplayInputState {
                    forward: if (1..=85).contains(&tick) { 1.0 } else { 0.0 },
                    right: if (25..=40).contains(&tick) { 0.2 } else { 0.0 },
                    enter_exit_car_pressed: tick == 100,
                    ..Default::default()
                }
            } else {
                GameplayInputState {
                    forward: if (8..=45).contains(&tick) { 0.85 } else { 0.0 },
                    look_yaw_delta: if (46..=60).contains(&tick) {
                        0.025
                    } else {
                        0.0
                    },
                    aim_held: (62..=85).contains(&tick),
                    fire_weapon: matches!(tick, 70 | 80),
                    reload_weapon: tick == 92,
                    ..Default::default()
                }
            };

            let report = session
                .tick_gameplay(33, &input)
                .unwrap_or_else(|e| panic!("{}: approach tick #{tick} failed: {e}", spec.scene));
            assert!(
                report.player_pos.iter().all(|v| v.is_finite()),
                "{}: non-finite player_pos {:?} on tick #{tick}",
                spec.scene,
                report.player_pos
            );
            if first_pos.is_none() {
                first_pos = Some(report.player_pos);
            }
            last_pos = report.player_pos;
            max_speed_kmh = max_speed_kmh.max(report.car_speed_kmh);
            if saw_waypoint.is_none() {
                saw_waypoint = session.gameplay_tick_state().script_waypoint;
            }
            assert_clean_vm_state(&session, spec.scene, "approach-interactive");
        }

        let objectives = session.game_state().objectives().to_vec();
        assert!(
            objectives.contains(&spec.expected_objective),
            "{}: expected retail objective {} in {:?}",
            spec.scene,
            spec.expected_objective,
            objectives
        );

        if spec.expect_waypoint {
            let wp = saw_waypoint.unwrap_or_else(|| {
                panic!(
                    "{}: expected retail SETCOMPASS waypoint to be staged",
                    spec.scene
                )
            });
            assert!(
                wp[0].is_finite() && wp[1].is_finite(),
                "{}: non-finite script_waypoint {:?}",
                spec.scene,
                wp
            );
        }

        let start = first_pos.unwrap_or(last_pos);
        let moved_m = ((last_pos[0] - start[0]).powi(2) + (last_pos[2] - start[2]).powi(2)).sqrt();
        if spec.expect_in_car_drive {
            assert_eq!(motion_owner(&session, spec.scene), MotionOwner::Player);
            assert!(
                saw_in_car,
                "{}: expected Tommy to spawn in a drivable vehicle",
                spec.scene
            );
            assert!(
                max_speed_kmh >= 25.0,
                "{}: expected native vehicle acceleration >= 25 km/h, got {max_speed_kmh:.1} km/h",
                spec.scene
            );
            assert!(
                moved_m >= 12.0,
                "{}: expected >= 12 m driven distance, got {moved_m:.2} m",
                spec.scene
            );
        } else {
            assert!(
                moved_m > 0.5,
                "{}: expected measurable displacement during 120 ticks, got {moved_m:.2} m",
                spec.scene
            );
        }

        let actors = inspect_unique_actors(&session);
        assert!(
            actors.detectors >= spec.min_detectors,
            "{}: expected >= {} detectors, got {}",
            spec.scene,
            spec.min_detectors,
            actors.detectors
        );
        assert!(
            actors.cars >= spec.min_cars,
            "{}: expected >= {} cars, got {}",
            spec.scene,
            spec.min_cars,
            actors.cars
        );
        assert!(
            actors.entities >= spec.min_entities,
            "{}: expected >= {} NPC entities, got {}",
            spec.scene,
            spec.min_entities,
            actors.entities
        );
        assert!(
            actors.railways >= spec.min_railways,
            "{}: expected >= {} railways, got {}",
            spec.scene,
            spec.min_railways,
            actors.railways
        );
        assert!(
            actors.human_characters() >= spec.min_entities,
            "{}: expected populated human/entity roster, got {:?}",
            spec.scene,
            actors
        );

        let owner = motion_owner(&session, spec.scene);
        let save_bytes = assert_binary_save_reload_roundtrip(&mut session, spec.scene);

        eprintln!(
            "[Ch.{:02} Approach] {} | objs={:?} | wp={:?} | uniq={} (det={}, car={}, tcar={}, ent={}, ply={}, rail={}) | in_car={} owner={owner:?} moved={:.2}m max_kmh={:.1} | save={}B",
            spec.chapter,
            spec.scene,
            objectives,
            saw_waypoint,
            actors.total,
            actors.detectors,
            actors.cars,
            actors.traffic_cars,
            actors.entities,
            actors.players,
            actors.railways,
            saw_in_car,
            moved_m,
            max_speed_kmh,
            save_bytes
        );

        teardown_and_assert_zero_leaks(&mut session, spec.scene);
    }
}
