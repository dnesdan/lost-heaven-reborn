//! Installation-only QA for the chase after the taxi shift. The runner sends
//! forward, sprint and mouse yaw. The installed programs own both recordings,
//! the route markers, damage and the request to enter the bar.
#![forbid(unsafe_code)]

use super::*;
use glam::Vec3;
use lhr_engine::{
    actor_world::{ActorWorld, ACTSTATE_ACTIVE, ACTSTATE_INACTIVE, ACTSTATE_NONE},
    frame_transform::frame_is_on_flag,
    human_actor::HUMAN_PROPERTY_ENERGY,
};

const ALLEY: &str = "mise02-ulicka";
const BAR: &str = "load mise02-saliery";
const OBJECTIVE: u32 = 2_960_001;
const LOSS: i32 = 2_980_001;
const STEP_MS: u32 = 60;

// QA steering points in XZ. The two narrow staircases need a straight approach.
type Waypoint = [f32; 2];
const FIRST_TURN: &[Waypoint] = &[[-2083.0, -20.0], [-2053.0, -19.0]];
const BACK_STREET: &[Waypoint] = &[
    [-2051.0, -31.0],
    [-2048.0, -43.0],
    [-1995.0, -43.5],
    [-1992.5, -41.4],
    [-1982.0, -41.2],
    [-1975.0, -44.5],
    [-1961.0, -44.5],
    [-1956.0, -41.1],
    [-1951.0, -41.0],
];
// Clear the parked Ford before turning diagonally across the street.
const CROSSING: &[Waypoint] = &[[-1952.0, -34.0], [-1932.0, -21.0], [-1914.0, -19.0]];
const STAIRS: &[Waypoint] = &[
    [-1912.0, -35.0],
    [-1910.0, -39.94],
    // Pass the crate on the landing before turning down the alley.
    [-1890.8, -39.72],
    [-1884.0, -58.5],
    [-1870.0, -58.5],
    [-1851.2, -64.0],
    [-1851.2, -81.9],
    [-1825.0, -83.0],
];
const COURTYARD: &[Waypoint] = &[
    [-1823.0, -58.0],
    [-1805.0, -41.0],
    [-1794.0, -40.0],
    [-1776.0, -2.0],
];
const ROUTE: &[(&[Waypoint], Option<&str>)] = &[
    (FIRST_TURN, None),
    (BACK_STREET, Some("sipka02")),
    (CROSSING, Some("sipka03")),
    (STAIRS, Some("sipka04")),
    (COURTYARD, None),
];

fn world(s: &MissionLoadSession) -> &ActorWorld {
    &s.loader().unwrap().content.actors.world
}

fn check_arrows(s: &MissionLoadSession, visible: Option<&str>) -> Result<(), String> {
    for name in ["sipka01", "sipka02", "sipka03", "sipka04"] {
        let actor = scene_actor(s, name)?.0;
        let frame = world(s).state(actor).unwrap().frame.unwrap();
        let flags = s.arena().state(FrameKey(frame.identity())).unwrap().flags;
        assert_eq!(
            frame_is_on_flag(flags),
            visible == Some(name),
            "{name} at {:?}",
            s.game_state().player_pos()
        );
    }
    Ok(())
}

fn health(s: &MissionLoadSession, lives: u32) {
    let player = s.player_select().unwrap().player.unwrap();
    let energy = world(s)
        .human_property(player, HUMAN_PROPERTY_ENERGY)
        .unwrap()
        .unwrap();
    assert_eq!((energy.current, energy.max), (2.0 * lives as f32, 200.0));
    assert_eq!(energy.alive, lives != 0);
    assert_eq!(world(s).state(player).unwrap().get_dead(), lives == 0);
    assert_eq!(s.gameplay_tick_state().combat.player_health, lives as i32);
    assert_eq!(s.gameplay_tick_state().combat.game_over, lives == 0);
    assert_eq!(s.indicators().unwrap().lives(), lives);
}

fn tick(s: &mut MissionLoadSession, input: &GameplayInputState) -> Result<(), String> {
    s.tick_gameplay(STEP_MS, input)?;
    let state = s.gameplay_tick_state();
    let vm = &state.mission_scripts;
    if vm.global_init_frontier.is_some() || !vm.frontiers.is_empty() || vm.diagnostic_beeps != 0 {
        return Err(format!(
            "{} tick {} at {:?}, init={:?}, errors={:?}, beeps={}",
            state.active_mission_name,
            vm.tick_count,
            s.game_state().player_pos(),
            vm.global_init_frontier,
            vm.frontiers,
            vm.diagnostic_beeps
        ));
    }
    assert!(!state.campaign_chapter.active);
    assert!(s.manual_campaign_transition_target().is_none());
    assert!(!s.campaign_finished());
    Ok(())
}

fn advance(s: &mut MissionLoadSession, input: &GameplayInputState) -> Result<(), String> {
    tick(s, input)?;
    let state = s.gameplay_tick_state();
    if state.combat.game_over
        || s.campaign_failed()
        || state.mission_scripts.mission_end_status.is_some()
    {
        return Err(format!(
            "unexpected failure at {:?}, health={}, {}",
            s.game_state().player_pos(),
            state.combat.player_health,
            probe_state(s, &["supervisor", "detector_death1", "detector_death2"])
        ));
    }
    Ok(())
}

fn play_intro(s: &mut MissionLoadSession) -> Result<(), String> {
    let gunman = scene_actor(s, "Enemy08K")?.0;
    let mut played = false;
    for _ in 0..90_000 / STEP_MS {
        advance(s, &GameplayInputState::default())?;
        assert!(s.pending_mission_change().is_none());
        let state = s.gameplay_tick_state();
        if state.cutscene_host.is_playing() {
            assert_eq!(
                state.cutscene_host.active_rep_name.as_deref(),
                Some("record02a.rep")
            );
            assert!(s.player_controls_locked()? && !s.city_traffic_visible());
            assert!(s.game_state().objectives().is_empty());
            assert_eq!(
                world(s).state(gunman).unwrap().act_state(),
                ACTSTATE_INACTIVE
            );
            played = true;
        } else if played
            && !s.player_controls_locked()?
            && s.game_state().objectives() == [OBJECTIVE]
        {
            let frame = world(s)
                .state(scene_actor(s, BAR)?.0)
                .unwrap()
                .frame
                .unwrap();
            assert_eq!(state.mission_scripts.compass_target, Some(frame));
            assert!(s.city_traffic_visible());
            assert_eq!(world(s).state(gunman).unwrap().act_state(), ACTSTATE_ACTIVE);
            let gun = world(s).human(gunman).unwrap().inventory();
            assert_eq!(gun.right_hand().item_id(), 8);
            assert_eq!(gun.get_ammo(), (0, 100));
            let saves = &s.game_state().autosave_log().saves;
            assert_eq!(saves.len(), 1);
            assert_eq!(
                (saves[0].head.mission_name_id, saves[0].full),
                (5030, false)
            );
            health(s, 100);
            return check_arrows(s, Some("sipka01"));
        }
    }
    Err(format!(
        "no chase after intro, played={played}, {}",
        probe_state(s, &["animace"])
    ))
}

fn run_input(s: &MissionLoadSession, [x, z]: Waypoint) -> Option<GameplayInputState> {
    let [px, _, pz] = s.game_state().player_pos();
    if (x - px).hypot(z - pz) < 0.33 {
        return None;
    }
    let state = s.gameplay_tick_state();
    let delta = (x - px).atan2(z - pz) - state.player_yaw - state.camera_yaw_offset;
    let turn = delta.sin().atan2(delta.cos());
    let forward = turn.abs() < 0.22;
    Some(GameplayInputState {
        look_yaw_delta: turn.clamp(-0.2, 0.2),
        forward: if forward { 1.0 } else { 0.0 },
        sprint_or_handbrake: forward,
        ..Default::default()
    })
}

fn run_route(s: &mut MissionLoadSession, legs: usize) -> Result<f32, String> {
    let mut distance = 0.0;
    for &(points, arrow) in &ROUTE[..legs] {
        for &goal in points {
            let mut budget = 20_000 / STEP_MS;
            while let Some(input) = run_input(s, goal) {
                let [x, _, z] = s.game_state().player_pos();
                if budget == 0 {
                    return Err(format!(
                        "could not reach {goal:?} from [{x}, {z}], ForAde={:?}, {}",
                        scene_actor(s, "ForAde").map(|(_, pos)| pos),
                        probe_state(s, &["detector_driver", "driver01"])
                    ));
                }
                budget -= 1;
                advance(s, &input)?;
                assert!(s.gameplay_tick_state().in_car.is_none() && !s.player_controls_locked()?);
                assert!(s.pending_mission_change().is_none());
                assert_eq!(s.game_state().objectives(), [OBJECTIVE]);
                let [nx, _, nz] = s.game_state().player_pos();
                let step = (nx - x).hypot(nz - z);
                assert!(step < 0.5, "unexpected {step} m step from [{x}, {z}]");
                distance += step;
            }
        }
        check_arrows(s, arrow)?;
    }
    Ok(distance)
}

fn escape(s: &mut MissionLoadSession) -> Result<(), String> {
    play_intro(s)?;
    let (gunman, start) = scene_actor(s, "Enemy08K")?;
    let (car, parked) = scene_actor(s, "ForAde")?;
    let driver = scene_actor(s, "driver01")?.0;
    let destination = Vec3::from_array(scene_actor(s, "dummy-driver")?.1);
    assert_eq!(world(s).state(driver).unwrap().act_state(), ACTSTATE_ACTIVE);
    assert!(destination.distance(Vec3::from_array(parked)) > 100.0);

    let distance = run_route(s, ROUTE.len())?;

    // The driver must clear the second turn and finish the scripted trip
    // while the player runs to the bar.
    let arrival = Vec3::from_array(world(s).state(car).unwrap().pos());
    assert!(
        arrival.distance(destination) < 3.0,
        "ForAde at {arrival:?}, expected near {destination:?}"
    );
    assert_eq!(world(s).state(driver).unwrap().act_state(), ACTSTATE_NONE);
    let player = s.player_select().unwrap().player.unwrap();
    let pos = Vec3::from_array(world(s).state(player).unwrap().pos());
    let remaining = pos.distance(Vec3::from_array(scene_actor(s, BAR)?.1));
    assert!(distance > 400.0 && remaining < 10.0);
    let pursuer = Vec3::from_array(world(s).state(gunman).unwrap().pos());
    assert!(pursuer.distance(Vec3::from_array(start)) > 20.0);
    assert_eq!(
        world(s).human(gunman).unwrap().inventory().get_ammo(),
        (4, 94)
    );
    health(s, 60);

    // Stay on foot without pressing Use. The proximity script starts the
    // second recording and only its continuation may request the new scene.
    let mut played = false;
    for _ in 0..90_000 / STEP_MS {
        advance(s, &GameplayInputState::default())?;
        let state = s.gameplay_tick_state();
        if state.cutscene_host.is_playing() {
            assert_eq!(
                state.cutscene_host.active_rep_name.as_deref(),
                Some("record02b.rep")
            );
            assert!(s.player_controls_locked()?);
            assert!(state.mission_scripts.compass_target.is_none());
            assert!(s.pending_mission_change().is_none());
            played = true;
        }
        if let Some(change) = s.pending_mission_change() {
            assert!(played && !s.player_controls_locked()? && s.game_state().mission_passed());
            assert!(change.entry().is_none());
            assert_eq!(change.speed_kmh(), -1.0);
            eprintln!(
                "{distance:.1} m on foot, {remaining:.1} m from bar, {} HP, VM tick {} -> {}",
                state.combat.player_health,
                state.mission_scripts.tick_count,
                change.target()
            );
            return Ok(());
        }
    }
    Err(format!(
        "no bar transition, played={played}, {}",
        probe_state(s, &[BAR, "animace"])
    ))
}

fn start_bar_recording(bar: &mut MissionLoadSession) -> Result<(), String> {
    for _ in 0..16 {
        advance(bar, &GameplayInputState::default())?;
        assert!(bar.pending_mission_change().is_none());
    }
    let host = &bar.gameplay_tick_state().cutscene_host;
    assert!(host.is_playing());
    assert_eq!(host.active_rep_name.as_deref(), Some("record02c.rep"));
    assert!(bar.game_state().objectives().is_empty());
    Ok(())
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with the original chapter two scenes"]
fn installed_campaign_vm_runs_through_the_alley_to_salieri() -> Result<(), String> {
    let mut scene = boot(ALLEY, None)?;
    if let Err(error) = escape(&mut scene) {
        close(scene)?;
        return Err(error);
    }
    let mut bar = follow(scene, "mise02-saliery")?;
    let result = start_bar_recording(&mut bar);
    close(bar)?;
    result
}

fn await_loss(s: &mut MissionLoadSession, cause: &str) -> Result<(), String> {
    for _ in 0..5_000 / STEP_MS {
        health(s, 0);
        assert!(s.campaign_failed() && s.requires_scene_retry());
        assert!(!s.game_state().mission_passed() && s.next_campaign_transition_target().is_none());
        if let Some(result) = s.gameplay_tick_state().mission_scripts.mission_end_status {
            assert_eq!(result, (0, LOSS));
            assert_eq!(s.mission_failure(), Some(LOSS));
            assert!(!can_save_session(s));
            eprintln!(
                "VM reported {result:?} after {cause} at tick {}",
                s.gameplay_tick_state().mission_scripts.tick_count
            );
            return Ok(());
        }
        tick(s, &GameplayInputState::default())?;
    }
    Err(format!(
        "no failure dialog, {}",
        probe_state(s, &["supervisor"])
    ))
}

fn take_fire(s: &mut MissionLoadSession) -> Result<(), String> {
    play_intro(s)?;
    let gunman = scene_actor(s, "Enemy08K")?.0;
    let player = s.player_select().unwrap().player.unwrap();
    for (lives, loaded) in [(80, 5), (60, 4), (40, 3), (20, 2), (0, 1)] {
        for _ in 0..10_000 / STEP_MS {
            tick(s, &GameplayInputState::default())?;
            assert!(s.next_campaign_transition_target().is_none());
            if s.gameplay_tick_state().combat.player_health <= lives as i32 {
                break;
            }
        }
        health(s, lives);
        let shooter = world(s).human(gunman).unwrap();
        assert_eq!(shooter.inventory().get_ammo(), (loaded, 94));
        if lives != 0 {
            assert!(shooter.aimed());
            assert_eq!(shooter.fire_target(), world(s).state(player).unwrap().frame);
        }
    }
    await_loss(s, "Enemy08K fire")
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with the original chapter two scenes"]
fn installed_campaign_vm_lethal_alley_fire_offers_a_retry() -> Result<(), String> {
    let mut scene = boot(ALLEY, None)?;
    let result = take_fire(&mut scene);
    close(scene)?;
    result
}

fn wrong_turn(
    s: &mut MissionLoadSession,
    legs: usize,
    goal: Waypoint,
    sensor: &str,
    lives: u32,
) -> Result<(), String> {
    play_intro(s)?;
    run_route(s, legs)?;
    health(s, lives);
    let gunman = scene_actor(s, "Enemy08K")?.0;
    let ammo = world(s).human(gunman).unwrap().inventory().get_ammo();
    let detector = scene_actor(s, sensor)?.0;
    // Run past the marked turn. The detector sets Energy to zero
    // without another round from the pursuer.
    for _ in 0..10_000 / STEP_MS {
        let Some(input) = run_input(s, goal) else {
            break;
        };
        tick(s, &input)?;
        assert!(s.next_campaign_transition_target().is_none());
        if s.gameplay_tick_state().combat.game_over {
            health(s, 0);
            assert_eq!(world(s).human(gunman).unwrap().inventory().get_ammo(), ammo);
            await_loss(s, sensor)?;
            assert!(s.player_controls_locked()?);
            let runtime = world(s)
                .inspect_detector(detector)
                .and_then(|d| d.program())
                .and_then(|p| p.runtime())
                .ok_or_else(|| format!("{sensor} has no program"))?;
            assert!(!runtime.instructions.active().is_empty());
            assert_eq!(
                runtime.fields.program_counter() as usize,
                runtime.instructions.active().len()
            );
            return Ok(());
        }
        health(s, lives);
    }
    Err(format!(
        "survived {sensor}, {}",
        probe_state(s, &[sensor, "supervisor"])
    ))
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with the original chapter two scenes"]
fn installed_campaign_vm_wrong_alley_turns_trigger_scripted_death() -> Result<(), String> {
    for (legs, goal, sensor, lives) in [
        (1, [-2030.0, -14.0], "detector_death1", 80),
        (3, [-1882.0, -12.0], "detector_death2", 60),
    ] {
        let mut scene = boot(ALLEY, None)?;
        let result = wrong_turn(&mut scene, legs, goal, sensor, lives);
        close(scene)?;
        result?;
    }
    Ok(())
}
