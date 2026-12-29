//! Run explicitly with an installed data directory and optimized build.
//! The whole course is driven by ordinary inputs, including after a reload.

use super::super::{
    boot_mission_session, teardown_session, HostMessagePumpMode, MissionOwnedCounts,
    DEFAULT_CAPTURE_VIEWPORT,
};
use super::*;
use lhr_engine::{
    binary_savegame::{load_binary_slot, save_binary_slot},
    combat_gameplay::{VehicleCondition, DEFAULT_CAR_FUEL, DEFAULT_CAR_HEALTH},
    racing_championship::ChampionshipPhase,
};
use std::path::{Path, PathBuf};

const CIRCUIT: &str = "mise06-autodrom";

pub(in super::super) struct Scratch(pub(in super::super) PathBuf);

impl Scratch {
    pub(in super::super) fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "lhr-circuit-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn save_and_resume(s: &mut MissionLoadSession, dir: &Path) -> Result<(), String> {
    let before = s.capture_binary_save_snapshot(CIRCUIT, &[]);
    let tallies = s.gameplay_tick_state().championship.points_array();
    let mode = s.gameplay_tick_state().championship.active;
    let stats = s.gameplay_tick_state().race_course_stats();
    let actor = s.gameplay_tick_state().in_car;
    save_binary_slot(dir, 1, "QA", 1, &before)?;
    let saved = load_binary_slot(dir, 1, 1)?;
    assert_eq!(saved, before);
    s.apply_binary_save_snapshot(&saved)?;
    let state = s.gameplay_tick_state();
    assert_eq!(state.in_car, actor);
    assert_eq!(state.race_course_stats(), stats);
    assert_eq!(state.championship.points_array(), tallies);
    assert_eq!(state.championship.active, mode);
    let after = s.capture_binary_save_snapshot(CIRCUIT, &[]);
    let old = before.car.unwrap();
    let new = after.car.unwrap();
    assert!(old
        .pos
        .into_iter()
        .zip(new.pos)
        .all(|(a, b)| (a - b).abs() < 0.01));
    assert_eq!(old.speed_mps, new.speed_mps);
    assert_eq!(old.car_health, new.car_health);
    assert_eq!(old.car_fuel, new.car_fuel);
    assert_eq!(
        before
            .extensions
            .vehicles
            .iter()
            .filter(|v| v.tracked)
            .count(),
        1
    );
    Ok(())
}

fn retry_after_escape(s: &mut MissionLoadSession, dt: u32) -> Result<(), String> {
    let mut broken = s.capture_binary_save_snapshot(CIRCUIT, &[]);
    let round = broken.championship_round;
    let points = broken.championship_points;
    let car = broken
        .extensions
        .vehicles
        .iter_mut()
        .find(|v| v.tracked)
        .unwrap();
    car.health = 0.0;
    car.fuel = 0.2;
    car.condition = VehicleCondition::Burning { remaining_ms: 5000 };
    car.punctured[0] = true;
    broken.car.as_mut().unwrap().car_health = 0.0;
    s.apply_binary_save_snapshot(&broken)?;
    assert_eq!(
        s.gameplay_tick_state().vehicle_fire_warning_ms(),
        Some(5000)
    );
    let report = s.tick_gameplay(
        dt,
        &GameplayInputState {
            enter_exit_car_pressed: true,
            ..Default::default()
        },
    )?;
    assert!(!report.in_car);
    assert!(s.gameplay_tick_state().race_retry_available());
    let report = s.tick_gameplay(
        dt,
        &GameplayInputState {
            retry_game_over: true,
            ..Default::default()
        },
    )?;
    assert!(report.in_car);
    let state = s.gameplay_tick_state();
    assert_eq!(state.championship.round_index as u32, round);
    assert_eq!(state.championship.points_array(), points);
    assert_eq!(state.championship.phase, ChampionshipPhase::Racing);
    assert!(!state.race_retry_available());
    assert_eq!(state.combat.car_health, DEFAULT_CAR_HEALTH);
    assert!((state.combat.car_fuel - DEFAULT_CAR_FUEL).abs() < 0.001);
    assert_eq!(state.detached_vehicle_part_count(), 0);
    assert!(s
        .capture_binary_save_snapshot(CIRCUIT, &[])
        .extensions
        .vehicles
        .iter()
        .all(|v| !v.punctured.contains(&true)));
    Ok(())
}

fn results_protect_driver(s: &mut MissionLoadSession, dt: u32) -> Result<(), String> {
    let mut broken = s.capture_binary_save_snapshot(CIRCUIT, &[]);
    let car = broken
        .extensions
        .vehicles
        .iter_mut()
        .find(|v| v.tracked)
        .unwrap();
    car.health = 0.0;
    car.condition = VehicleCondition::Burning { remaining_ms: 5000 };
    broken.car.as_mut().unwrap().car_health = 0.0;
    s.apply_binary_save_snapshot(&broken)?;
    let health = s.gameplay_tick_state().combat.player_health;
    s.gameplay_tick_state_mut()
        .combat
        .set_toast("Chyba uložení", 2500);
    for _ in 0..(6000 / dt) {
        s.tick_gameplay(dt, &GameplayInputState::default())?;
    }
    let live = s.gameplay_tick_state();
    assert!(live.championship_modal_open());
    assert_eq!(live.vehicle_fire_warning_ms(), Some(5000));
    assert!(live.combat.active_toast().is_none());
    assert_eq!(live.combat.player_health, health);
    assert!(!live.combat.game_over);
    Ok(())
}

#[test]
#[ignore = "requires LHR_GAME_ROOT and an optimized build"]
fn installed_fairplay_resume_in_progress_and_after_both_outcomes() -> Result<(), String> {
    use super::super::campaign_tests::check_race_enter;

    let root = PathBuf::from(std::env::var_os("LHR_GAME_ROOT").expect("set LHR_GAME_ROOT"));
    let dir = Scratch::new();
    for delayed in [false, true] {
        let (mut s, _, _) = boot_mission_session(
            &root,
            CIRCUIT,
            &[],
            None,
            DEFAULT_CAPTURE_VIEWPORT,
            HostMessagePumpMode::NoWindow,
        )?;
        let gt = s.gameplay_tick_state();
        assert!(!gt.championship.active && !gt.story_race());
        assert_eq!((gt.race_total_laps(), gt.race_competitor_count()), (3, 4));
        assert_eq!(gt.race_course_stats().unwrap().2, 3);
        check_race_enter(&s, None);
        let driver = CaptureDriver::from_grid(&s)?;
        let mut last = s.tick_gameplay(16, &GameplayInputState::default())?;
        if delayed {
            // Let the opponents build a lead using ordinary stationary inputs.
            for _ in 0..3750 {
                last = s.tick_gameplay(16, &GameplayInputState::default())?;
            }
        }
        let mut resumed = false;
        for _ in 0..45000 {
            let state = s.gameplay_tick_state();
            if state.autodrom_race.finished {
                break;
            }
            assert!(last.in_car && !state.combat.game_over);
            if !resumed && state.autodrom_race.checkpoints_passed >= 5 {
                let progress = state.autodrom_race.checkpoints_passed;
                save_and_resume(&mut s, &dir.0)?;
                assert_eq!(
                    s.gameplay_tick_state().autodrom_race.checkpoints_passed,
                    progress
                );
                assert!(s.next_campaign_transition_target().is_none());
                resumed = true;
            }
            let input = driver.input(&s, last.player_pos);
            last = s.tick_gameplay(16, &input)?;
        }
        let race = &s.gameplay_tick_state().autodrom_race;
        eprintln!(
            "Fairplay delayed={delayed} time={}ms place={}",
            race.race_elapsed_ms, race.position
        );
        assert!(resumed && race.finished);
        assert_eq!(race.won, !delayed);
        let target = race.won.then_some("mise06-oslava");
        check_race_enter(&s, target);
        save_and_resume(&mut s, &dir.0)?;
        let state = s.gameplay_tick_state();
        assert!(state.autodrom_race.finished);
        assert_eq!(state.autodrom_race.won, !delayed);
        assert_eq!(state.race_retry_available(), delayed);
        assert_eq!(s.next_campaign_transition_target(), target);
        check_race_enter(&s, target);
        assert_eq!(teardown_session(&mut s)?, MissionOwnedCounts::default());
    }
    Ok(())
}

fn run_championship(root: &Path, class: i32, dt: u32) -> Result<(), String> {
    let dir = Scratch::new();
    let (mut s, _, _) = boot_mission_session(
        root,
        CIRCUIT,
        &[],
        None,
        DEFAULT_CAPTURE_VIEWPORT,
        HostMessagePumpMode::NoWindow,
    )?;
    s.enable_racing_championship()?;
    s.championship_cycle_car(class)?;
    let selected = s.gameplay_tick_state().championship.car_class;
    let car = s.gameplay_tick_state().in_car.unwrap();
    assert_eq!(s.car_driving_level(car), Some(0));
    // No intervening tick is allowed: saving straight from setup used to
    // pair the new class with the previous grid's driver and damage.
    save_and_resume(&mut s, &dir.0)?;
    assert_eq!(s.gameplay_tick_state().championship.car_class, selected);
    assert_eq!(
        s.gameplay_tick_state().championship.phase,
        ChampionshipPhase::PreRaceSetup
    );
    s.championship_confirm_or_advance()?;

    for round in 0..3 {
        if round != 0 {
            s.championship_confirm_or_advance()?;
            assert!(!s.gameplay_tick_state().combat.game_over);
            assert!(s.gameplay_tick_state().vehicle_fire_warning_ms().is_none());
            save_and_resume(&mut s, &dir.0)?;
            if round == 1 {
                retry_after_escape(&mut s, dt)?;
            }
        }
        let driver = CaptureDriver::from_grid(&s)?;
        let mut last = s.tick_gameplay(dt, &GameplayInputState::default())?;
        let (gates, length, rivals, _) = s.gameplay_tick_state().race_course_stats().unwrap();
        assert_eq!((gates, rivals), (27, 3));
        assert!(length > 3000.0);
        let mut peak_speed = 0.0_f32;
        let mut resumed = false;
        for _ in 0..900_000 / dt {
            let state = s.gameplay_tick_state();
            let ch = &state.championship;
            if state.autodrom_race.finished {
                break;
            }
            assert!(!state.combat.game_over && last.in_car);
            assert_eq!(ch.current_round_spec().reversed, round == 1);
            peak_speed = peak_speed.max(state.car_speed_mps);
            if !resumed && ch.checkpoints_passed >= 5 {
                let progress = (ch.checkpoints_passed, ch.round_elapsed_ms, ch.rival_xz);
                save_and_resume(&mut s, &dir.0)?;
                let ch = &s.gameplay_tick_state().championship;
                assert_eq!(
                    (ch.checkpoints_passed, ch.round_elapsed_ms, ch.rival_xz),
                    progress
                );
                resumed = true;
            }
            let input = driver.input(&s, last.player_pos);
            last = s.tick_gameplay(dt, &input)?;
        }
        let state = s.gameplay_tick_state();
        let ch = &state.championship;
        assert!(
            state.autodrom_race.finished,
            "{selected:?}, step={dt}, round={round}, gate={}, pos={:?}, speed={}",
            ch.checkpoint_index, last.player_pos, state.car_speed_mps
        );
        assert!(resumed && peak_speed > 25.0);
        assert!(ch.checkpoints_passed >= ch.current_round_spec().laps * gates as u32);
        assert_eq!(ch.round_index, round);
        assert_eq!(
            ch.phase,
            if round == 2 {
                ChampionshipPhase::PodiumFinish
            } else {
                ChampionshipPhase::RoundStandings
            }
        );
        assert_eq!(
            ch.points_array().into_iter().sum::<u32>(),
            30 * (round as u32 + 1)
        );
        assert!(s.next_campaign_transition_target().is_none());
        eprintln!(
            "{selected:?} dt={dt} round={round} time={}ms best={:?} place={} peak={:.1}km/h",
            ch.round_elapsed_ms,
            ch.best_lap_ms,
            ch.live_position,
            peak_speed * 3.6
        );
        let health = state.combat.car_health;
        let parts = state.detached_vehicle_part_count();
        let points = ch.points_array();
        for _ in 0..4 {
            s.tick_gameplay(dt, &GameplayInputState::default())?;
        }
        assert_eq!(s.gameplay_tick_state().combat.car_health, health);
        assert_eq!(s.gameplay_tick_state().detached_vehicle_part_count(), parts);
        save_and_resume(&mut s, &dir.0)?;
        s.tick_gameplay(dt, &GameplayInputState::default())?;
        assert_eq!(s.gameplay_tick_state().championship.points_array(), points);
        if round == 0 && class == 0 {
            results_protect_driver(&mut s, dt)?;
        }
    }
    assert_eq!(teardown_session(&mut s)?, MissionOwnedCounts::default());
    Ok(())
}

#[test]
#[ignore = "requires LHR_GAME_ROOT and an optimized build"]
fn installed_championship_all_classes_and_both_directions() -> Result<(), String> {
    let root = PathBuf::from(std::env::var_os("LHR_GAME_ROOT").expect("set LHR_GAME_ROOT"));
    for class in 0..4 {
        run_championship(&root, class, 16)?;
    }
    Ok(())
}

#[test]
#[ignore = "requires LHR_GAME_ROOT and an optimized build"]
fn installed_championship_long_frame_hills() -> Result<(), String> {
    let root = PathBuf::from(std::env::var_os("LHR_GAME_ROOT").expect("set LHR_GAME_ROOT"));
    run_championship(&root, 0, 40)
}
