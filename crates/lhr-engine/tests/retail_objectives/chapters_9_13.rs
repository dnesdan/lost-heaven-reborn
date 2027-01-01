use super::*;
use lhr_engine::actor_world::ActorPhase;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default)]
struct ActorBreakdown {
    ready_owned: usize,
    detectors: usize,
    cars: usize,
    traffic_cars: usize,
    entities: usize,
    humans: usize,
    players: usize,
    doors: usize,
    airplanes: usize,
    dogs: usize,
}

impl ActorBreakdown {
    fn total_vehicles(&self) -> usize {
        self.cars + self.traffic_cars
    }

    fn total_characters(&self) -> usize {
        self.entities + self.humans + self.players
    }
}

fn inspect_actors(session: &MissionLoadSession) -> ActorBreakdown {
    let mut b = ActorBreakdown::default();
    let Some(loader) = session.loader() else {
        return b;
    };
    let world = &loader.content.actors.world;
    for actor in world.owned_actor_references() {
        if world.phase(actor) != Ok(ActorPhase::Ready) {
            continue;
        }
        let Ok(state) = world.state(actor) else {
            continue;
        };
        b.ready_owned += 1;
        match state.vtable {
            ActorVtable::Detector => b.detectors += 1,
            ActorVtable::Car | ActorVtable::CarEx => b.cars += 1,
            ActorVtable::TrafficCar => b.traffic_cars += 1,
            ActorVtable::Entity => b.entities += 1,
            ActorVtable::Human => b.humans += 1,
            ActorVtable::Player => b.players += 1,
            ActorVtable::Door => b.doors += 1,
            ActorVtable::Airplane => b.airplanes += 1,
            ActorVtable::Dog => b.dogs += 1,
            _ => {}
        }
    }
    b
}

struct BriefingSceneSpec {
    chapter: u8,
    scene_name: &'static str,
    min_actors: usize,
    min_detectors: usize,
    min_vehicles: usize,
    min_characters: usize,
    expected_rep: &'static str,
    expected_objectives: &'static [u32],
    expected_pending_target: Option<&'static str>,
}

const BRIEFING_SPECS: [BriefingSceneSpec; 4] = [
    BriefingSceneSpec {
        chapter: 9,
        scene_name: "MISE09-SALIERY",
        min_actors: 20,
        min_detectors: 8,
        min_vehicles: 1,
        min_characters: 2,
        expected_rep: "record09a.rep",
        expected_objectives: &[9_960_001],
        expected_pending_target: None,
    },
    BriefingSceneSpec {
        chapter: 10,
        scene_name: "MISE10-SALIERY",
        min_actors: 35,
        min_detectors: 10,
        min_vehicles: 8,
        min_characters: 8,
        expected_rep: "record10a.rep",
        expected_objectives: &[10_960_001],
        expected_pending_target: None,
    },
    BriefingSceneSpec {
        chapter: 11,
        scene_name: "MISE11-SALIERY",
        min_actors: 35,
        min_detectors: 10,
        min_vehicles: 7,
        min_characters: 7,
        expected_rep: "record11a.rep",
        expected_objectives: &[11_960_001],
        expected_pending_target: None,
    },
    BriefingSceneSpec {
        chapter: 12,
        scene_name: "MISE12-SALIERY",
        min_actors: 15,
        min_detectors: 6,
        min_vehicles: 0,
        min_characters: 0,
        expected_rep: "record12a1.rep",
        expected_objectives: &[],
        expected_pending_target: Some("mise12-garage"),
    },
];

#[test]
#[ignore = "requires a retail installation (LHR_GAME_ROOT)"]
fn retail_chapters_9_to_12_briefings_cutscenes_and_vm_handoffs() {
    let mafia_root = retail_game_data_root();

    for spec in BRIEFING_SPECS {
        let mut session = boot_retail_scene(&mafia_root, spec.scene_name);
        let actors = inspect_actors(&session);

        assert!(
            actors.ready_owned >= spec.min_actors,
            "{}: expected >= {} live actors, got {}",
            spec.scene_name,
            spec.min_actors,
            actors.ready_owned
        );
        assert!(
            actors.detectors >= spec.min_detectors,
            "{}: expected >= {} Detector actors, got {}",
            spec.scene_name,
            spec.min_detectors,
            actors.detectors
        );
        assert!(
            actors.total_vehicles() >= spec.min_vehicles,
            "{}: expected >= {} vehicle actors, got {}",
            spec.scene_name,
            spec.min_vehicles,
            actors.total_vehicles()
        );
        assert!(
            actors.total_characters() >= spec.min_characters,
            "{}: expected >= {} character actors, got {}",
            spec.scene_name,
            spec.min_characters,
            actors.total_characters()
        );

        let mut reps_seen: Vec<String> = Vec::new();
        let mut objs_seen: BTreeSet<u32> = BTreeSet::new();
        let mut pending_target: Option<(u32, String)> = None;
        let mut saw_unlocked_controls = false;

        for tick in 1..=180u32 {
            record_and_skip_cutscene(&mut session, &mut reps_seen);
            let report = session
                .tick_gameplay(33, &GameplayInputState::default())
                .unwrap_or_else(|e| {
                    panic!("{}: briefing tick #{tick} failed: {e}", spec.scene_name)
                });
            assert!(
                report.player_pos.iter().all(|v| v.is_finite()),
                "{}: non-finite player_pos {:?} on tick #{tick}",
                spec.scene_name,
                report.player_pos
            );
            assert_clean_vm_state(&session, spec.scene_name, "briefing");
            for &obj in session.game_state().objectives() {
                objs_seen.insert(obj);
            }
            if motion_owner(&session, spec.scene_name) == MotionOwner::Player
                && !session
                    .player_controls_locked()
                    .expect("query controls lock")
            {
                saw_unlocked_controls = true;
            }
            if let Some(change) = session.pending_mission_change() {
                pending_target = Some((tick, change.target().to_string()));
                break;
            }
        }

        assert!(
            reps_seen
                .iter()
                .any(|r| r.eq_ignore_ascii_case(spec.expected_rep)),
            "{}: expected retail cutscene '{}', observed {:?}",
            spec.scene_name,
            spec.expected_rep,
            reps_seen
        );
        for &expected_obj in spec.expected_objectives {
            assert!(
                objs_seen.contains(&expected_obj),
                "{}: expected retail objective {expected_obj}, observed {:?}",
                spec.scene_name,
                objs_seen
            );
        }
        if let Some(expected_next) = spec.expected_pending_target {
            let actual = pending_target
                .as_ref()
                .map(|(_, target)| target.as_str())
                .unwrap_or("<none>");
            assert!(
                actual.eq_ignore_ascii_case(expected_next),
                "{}: expected VM pending_mission_change '{}', got '{}'",
                spec.scene_name,
                expected_next,
                actual
            );
        } else {
            assert!(
                saw_unlocked_controls,
                "{}: Salieri courtyard briefing never unlocked player controls",
                spec.scene_name
            );
        }

        let vm_ticks = session.gameplay_tick_state().mission_scripts.tick_count;
        eprintln!(
            "[Ch.{} Briefing] {}: actors={} (det={}, veh={}, chars={}, doors={}), reps={:?}, objs={:?}, pending={:?}, vm_ticks={}",
            spec.chapter,
            spec.scene_name,
            actors.ready_owned,
            actors.detectors,
            actors.total_vehicles(),
            actors.total_characters(),
            actors.doors,
            reps_seen,
            objs_seen,
            pending_target,
            vm_ticks,
        );

        assert_binary_save_reload_roundtrip(&mut session, spec.scene_name);
        teardown_and_assert_zero_leaks(&mut session, spec.scene_name);
    }
}

struct ActionSceneSpec {
    chapter: u8,
    scene_name: &'static str,
    min_actors: usize,
    min_detectors: usize,
    min_vehicles: usize,
    min_characters: usize,
    expected_rep: Option<&'static str>,
    expected_objectives: &'static [u32],
    expected_pending_target: Option<&'static str>,
    expect_in_car_drive: bool,
    expect_weapon_fire: bool,
    expect_airplane: bool,
}

const CH_9_TO_11_ACTION_SPECS: [ActionSceneSpec; 7] = [
    ActionSceneSpec {
        chapter: 9,
        scene_name: "MISE09-MESTO",
        min_actors: 300,
        min_detectors: 30,
        min_vehicles: 20,
        min_characters: 5,
        expected_rep: None,
        expected_objectives: &[9_960_001],
        expected_pending_target: None,
        expect_in_car_drive: false,
        expect_weapon_fire: false,
        expect_airplane: false,
    },
    ActionSceneSpec {
        chapter: 9,
        scene_name: "mise09-krajina",
        min_actors: 100,
        min_detectors: 10,
        min_vehicles: 3,
        min_characters: 5,
        expected_rep: Some("record09b1.rep"),
        expected_objectives: &[],
        expected_pending_target: Some("mise09-prejimka"),
        expect_in_car_drive: false,
        expect_weapon_fire: false,
        expect_airplane: false,
    },
    ActionSceneSpec {
        chapter: 9,
        scene_name: "MISE09-PREJIMKA",
        min_actors: 100,
        min_detectors: 50,
        min_vehicles: 4,
        min_characters: 20,
        expected_rep: Some("record09b2.rep"),
        expected_objectives: &[9_960_002],
        expected_pending_target: None,
        expect_in_car_drive: false,
        expect_weapon_fire: true,
        expect_airplane: false,
    },
    ActionSceneSpec {
        chapter: 10,
        scene_name: "MISE10-MESTO",
        min_actors: 300,
        min_detectors: 50,
        min_vehicles: 20,
        min_characters: 10,
        expected_rep: None,
        expected_objectives: &[10_960_001],
        expected_pending_target: None,
        expect_in_car_drive: false,
        expect_weapon_fire: false,
        expect_airplane: false,
    },
    ActionSceneSpec {
        chapter: 10,
        scene_name: "MISE10-LETISTE",
        min_actors: 100,
        min_detectors: 20,
        min_vehicles: 10,
        min_characters: 30,
        expected_rep: None,
        expected_objectives: &[10_960_003],
        expected_pending_target: None,
        expect_in_car_drive: false,
        expect_weapon_fire: false,
        expect_airplane: true,
    },
    ActionSceneSpec {
        chapter: 11,
        scene_name: "mise11-mesto",
        min_actors: 300,
        min_detectors: 30,
        min_vehicles: 8,
        min_characters: 2,
        expected_rep: None,
        expected_objectives: &[11_960_001],
        expected_pending_target: None,
        expect_in_car_drive: false,
        expect_weapon_fire: false,
        expect_airplane: false,
    },
    ActionSceneSpec {
        chapter: 11,
        scene_name: "MISE11-VILA",
        min_actors: 120,
        min_detectors: 80,
        min_vehicles: 1,
        min_characters: 10,
        expected_rep: None,
        expected_objectives: &[11_960_002, 11_960_005],
        expected_pending_target: None,
        expect_in_car_drive: false,
        expect_weapon_fire: false,
        expect_airplane: false,
    },
];

const CH_12_TO_13_ACTION_SPECS: [ActionSceneSpec; 6] = [
    ActionSceneSpec {
        chapter: 12,
        scene_name: "MISE12-MESTO",
        min_actors: 300,
        min_detectors: 40,
        min_vehicles: 15,
        min_characters: 8,
        expected_rep: None,
        expected_objectives: &[12_960_002],
        expected_pending_target: None,
        expect_in_car_drive: true,
        expect_weapon_fire: false,
        expect_airplane: false,
    },
    ActionSceneSpec {
        chapter: 12,
        scene_name: "mise12-garage",
        min_actors: 100,
        min_detectors: 20,
        min_vehicles: 35,
        min_characters: 30,
        expected_rep: Some("record12a2.rep"),
        expected_objectives: &[12_960_000],
        expected_pending_target: None,
        expect_in_car_drive: false,
        expect_weapon_fire: true,
        expect_airplane: false,
    },
    ActionSceneSpec {
        chapter: 13,
        scene_name: "mise13-mesto",
        min_actors: 300,
        min_detectors: 40,
        min_vehicles: 20,
        min_characters: 2,
        expected_rep: Some("record13a.rep"),
        expected_objectives: &[13_960_001],
        expected_pending_target: None,
        expect_in_car_drive: false,
        expect_weapon_fire: true,
        expect_airplane: false,
    },
    ActionSceneSpec {
        chapter: 13,
        scene_name: "MISE13-RESTAURACE",
        min_actors: 50,
        min_detectors: 10,
        min_vehicles: 10,
        min_characters: 8,
        expected_rep: Some("record13b.rep"),
        expected_objectives: &[],
        expected_pending_target: None,
        expect_in_car_drive: false,
        expect_weapon_fire: false,
        expect_airplane: false,
    },
    ActionSceneSpec {
        chapter: 13,
        scene_name: "MISE13-MESTO2",
        min_actors: 300,
        min_detectors: 40,
        min_vehicles: 20,
        min_characters: 4,
        expected_rep: None,
        expected_objectives: &[13_960_002],
        expected_pending_target: None,
        expect_in_car_drive: false,
        expect_weapon_fire: false,
        expect_airplane: false,
    },
    ActionSceneSpec {
        chapter: 13,
        scene_name: "MISE13-ZRADCE",
        min_actors: 30,
        min_detectors: 8,
        min_vehicles: 0,
        min_characters: 8,
        expected_rep: None,
        expected_objectives: &[],
        expected_pending_target: None,
        expect_in_car_drive: false,
        expect_weapon_fire: false,
        expect_airplane: false,
    },
];

fn verify_action_scene(mafia_root: &Path, spec: &ActionSceneSpec) {
    let scene_name = spec.scene_name;
    let mut session = boot_retail_scene(mafia_root, scene_name);
    let actors = inspect_actors(&session);

    assert!(
        actors.ready_owned >= spec.min_actors,
        "{scene_name}: expected >= {} live actors, got {}",
        spec.min_actors,
        actors.ready_owned
    );
    assert!(
        actors.detectors >= spec.min_detectors,
        "{scene_name}: expected >= {} Detector actors, got {}",
        spec.min_detectors,
        actors.detectors
    );
    assert!(
        actors.total_vehicles() >= spec.min_vehicles,
        "{scene_name}: expected >= {} vehicle actors, got {}",
        spec.min_vehicles,
        actors.total_vehicles()
    );
    assert!(
        actors.total_characters() >= spec.min_characters,
        "{scene_name}: expected >= {} character actors, got {}",
        spec.min_characters,
        actors.total_characters()
    );
    if spec.expect_airplane {
        assert!(
            actors.airplanes >= 1,
            "{scene_name}: expected >= 1 Airplane actor (Frank's escape plane), got {}",
            actors.airplanes
        );
    }

    let mut reps_seen: Vec<String> = Vec::new();
    let mut objs_seen: BTreeSet<u32> = BTreeSet::new();
    let mut first_pending: Option<(u32, String)> = None;

    // 1. Warmup: let intro .rep cutscenes trigger/skip, initial objectives register,
    //    and any intro control-lock sequence (e.g. mise13-mesto) finish cleanly.
    let mut warmup_ticks = 0u32;
    for tick in 1..=115u32 {
        warmup_ticks = tick;
        record_and_skip_cutscene(&mut session, &mut reps_seen);
        let report = session
            .tick_gameplay(33, &GameplayInputState::default())
            .unwrap_or_else(|e| panic!("{scene_name}: warmup tick #{tick} failed: {e}"));
        assert!(
            report.player_pos.iter().all(|v| v.is_finite()),
            "{scene_name}: non-finite player_pos {:?} on warmup tick #{tick}",
            report.player_pos
        );
        assert_clean_vm_state(&session, scene_name, "warmup");
        for &obj in session.game_state().objectives() {
            objs_seen.insert(obj);
        }
        if first_pending.is_none() {
            if let Some(change) = session.pending_mission_change() {
                first_pending = Some((tick, change.target().to_string()));
            }
        }
        let cutscene_active = session.gameplay_tick_state().cutscene_host.is_playing();
        let ready = motion_owner(&session, scene_name) == MotionOwner::FreeCamera
            || !session
                .player_controls_locked()
                .expect("query controls lock");
        if tick >= 15 && !cutscene_active && ready {
            break;
        }
    }

    let first_owned_weapon_slot = session
        .gameplay_tick_state()
        .weapons
        .slot_item_ids
        .iter()
        .position(|&id| id != 0)
        .map(|idx| (idx + 1) as u8);

    // 2. Run 120 input ticks (driving when in vehicle; walking,
    //    turning, weapon selection, aiming, firing, and reloading on foot).
    let mut ever_in_car = session.gameplay_tick_state().in_car.is_some();
    let mut max_speed_kmh = 0.0_f32;
    let mut max_on_foot_mps = 0.0_f32;
    let mut start_pos: Option<[f32; 3]> = None;
    let mut end_pos = [0.0_f32; 3];
    let mut shots_fired = 0u32;

    for tick in 1..=120u32 {
        record_and_skip_cutscene(&mut session, &mut reps_seen);
        let in_car = session.gameplay_tick_state().in_car.is_some();
        ever_in_car |= in_car;
        let input = if in_car {
            GameplayInputState {
                forward: if (1..=85).contains(&tick) { 1.0 } else { 0.0 },
                enter_exit_car_pressed: tick == 100,
                ..Default::default()
            }
        } else {
            GameplayInputState {
                forward: if (5..=32).contains(&tick) { 0.85 } else { 0.0 },
                right: if (33..=45).contains(&tick) { 0.75 } else { 0.0 },
                look_yaw_delta: if (46..=58).contains(&tick) { 0.03 } else { 0.0 },
                select_weapon_slot: (tick == 60).then_some(first_owned_weapon_slot.unwrap_or(1)),
                aim_held: (62..=96).contains(&tick),
                fire_weapon: matches!(tick, 66 | 74 | 82 | 90),
                fire_held: (66..=92).contains(&tick),
                reload_weapon: tick == 102,
                ..Default::default()
            }
        };
        let report = session
            .tick_gameplay(33, &input)
            .unwrap_or_else(|e| panic!("{scene_name}: interactive tick #{tick} failed: {e}"));
        assert!(
            report.player_pos.iter().all(|v| v.is_finite()),
            "{scene_name}: non-finite player_pos {:?} on interactive tick #{tick}",
            report.player_pos
        );
        if start_pos.is_none() {
            start_pos = Some(report.player_pos);
        }
        end_pos = report.player_pos;
        max_speed_kmh = max_speed_kmh.max(report.car_speed_kmh);
        max_on_foot_mps = max_on_foot_mps.max(report.on_foot_speed_mps);
        shots_fired = report.shots_fired;
        for &obj in session.game_state().objectives() {
            objs_seen.insert(obj);
        }
        if first_pending.is_none() {
            if let Some(change) = session.pending_mission_change() {
                first_pending = Some((warmup_ticks + tick, change.target().to_string()));
            }
        }
        assert_clean_vm_state(&session, scene_name, "interactive-120");
    }

    let sp = start_pos.unwrap_or([0.0; 3]);
    let move_dist = ((end_pos[0] - sp[0]).powi(2) + (end_pos[2] - sp[2]).powi(2)).sqrt();

    if let Some(expected_rep) = spec.expected_rep {
        assert!(
            reps_seen
                .iter()
                .any(|r| r.eq_ignore_ascii_case(expected_rep)),
            "{scene_name}: expected retail cutscene '{expected_rep}', observed {reps_seen:?}"
        );
    }
    for &expected_obj in spec.expected_objectives {
        assert!(
            objs_seen.contains(&expected_obj),
            "{scene_name}: expected retail objective {expected_obj}, observed {objs_seen:?}"
        );
    }
    if let Some(expected_next) = spec.expected_pending_target {
        let actual = first_pending
            .as_ref()
            .map(|(_, target)| target.as_str())
            .unwrap_or("<none>");
        assert!(
            actual.eq_ignore_ascii_case(expected_next),
            "{scene_name}: expected VM pending_mission_change '{expected_next}', got '{actual}'"
        );
    }
    let owner = motion_owner(&session, scene_name);
    if spec.expect_weapon_fire || spec.expect_in_car_drive {
        assert_eq!(owner, MotionOwner::Player, "{scene_name}: live controls");
    }
    if spec.expect_in_car_drive {
        assert!(
            ever_in_car,
            "{scene_name}: expected player to drive in vehicle"
        );
        assert!(
            max_speed_kmh >= 20.0,
            "{scene_name}: expected vehicle acceleration >= 20 km/h, got {max_speed_kmh:.1} km/h"
        );
        assert!(
            move_dist >= 8.0,
            "{scene_name}: expected vehicle distance >= 8 m, got {move_dist:.1} m"
        );
    } else {
        assert!(
            move_dist >= 0.25 && max_on_foot_mps >= 0.5,
            "{scene_name}: expected responsive {owner:?} movement (dist={move_dist:.2} m, max_foot={max_on_foot_mps:.2} m/s)"
        );
    }
    if spec.expect_weapon_fire {
        assert!(
            first_owned_weapon_slot.is_some(),
            "{scene_name}: expected script-armed firearm slot in player inventory"
        );
        assert!(
            shots_fired >= 1,
            "{scene_name}: expected >= 1 shot fired with armed weapon slot {first_owned_weapon_slot:?}, got {shots_fired}"
        );
    }

    let save_bytes = assert_binary_save_reload_roundtrip(&mut session, scene_name);
    let using_objs = session.using_object().objects().len();
    eprintln!(
        "[Ch.{} Action] {}: actors={} (det={}, veh={}, chars={}, doors={}, air={}, dogs={}), using={}, reps={:?}, objs={:?}, pending={:?}, warmup={}, in_car={}, max_spd={:.1}km/h, owner={owner:?}, speed={:.1}m/s, dist={:.1}m, wslot={:?}, shots={}, save={}B",
        spec.chapter,
        scene_name,
        actors.ready_owned,
        actors.detectors,
        actors.total_vehicles(),
        actors.total_characters(),
        actors.doors,
        actors.airplanes,
        actors.dogs,
        using_objs,
        reps_seen,
        objs_seen,
        first_pending,
        warmup_ticks,
        ever_in_car,
        max_speed_kmh,
        max_on_foot_mps,
        move_dist,
        first_owned_weapon_slot,
        shots_fired,
        save_bytes,
    );

    // 5. Teardown and zero-leak verification.
    teardown_and_assert_zero_leaks(&mut session, scene_name);
}

#[test]
#[ignore = "requires a retail installation (LHR_GAME_ROOT)"]
fn retail_chapters_9_to_11_action_scenes_objectives_and_save_reload() {
    let mafia_root = retail_game_data_root();

    for spec in &CH_9_TO_11_ACTION_SPECS {
        verify_action_scene(&mafia_root, spec);
    }
}

#[test]
#[ignore = "requires a retail installation (LHR_GAME_ROOT)"]
fn retail_chapters_12_to_13_action_scenes_objectives_and_save_reload() {
    let mafia_root = retail_game_data_root();

    for spec in &CH_12_TO_13_ACTION_SPECS {
        verify_action_scene(&mafia_root, spec);
    }
}
