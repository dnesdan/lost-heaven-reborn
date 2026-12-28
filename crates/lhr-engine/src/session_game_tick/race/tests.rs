//! Real session actors on the synthetic course, without installed game data.
#![forbid(unsafe_code)]

use super::super::tests::{open_gameplay_test_session, spawn_dummy_actor, TestFixture};
use super::*;
use crate::combat_gameplay::DEFAULT_CAR_HEALTH;
use crate::game_housekeeping::RACE6_STATE_END;
use crate::human_actor::ACTOR_CAR;
use crate::mission_load_session::MissionOwnedCounts;
use crate::original_program::MissionRacePoll;
use crate::race_course::tests::square;

fn with_grid(count: usize, check: impl FnOnce(&mut MissionLoadSession, BoundActor, BoundActor)) {
    let fixture = TestFixture::new("race-contact");
    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let course = square();
    let player_slot = if count == 3 { 3 } else { 5 };
    let script = (count > 3).then_some(ScriptRaceSettings {
        laps: 5,
        opponents: count as u32,
        circuit: 0,
        car_id: 44,
    });
    let mut starts: Vec<_> = (0..=count)
        .map(|i| course.pose(20.0 + i as f32 * 8.0, 0.0, 1.0))
        .collect();
    starts[player_slot] = course.pose(4.0, 0.0, 1.0);
    let last = count - usize::from(player_slot == count);
    starts[last] = course.pose(-0.75, 0.0, 1.0);
    let player = starts[player_slot];
    let (id, frame) = spawn_dummy_actor(
        &mut session,
        scene,
        ACTOR_PLAYER,
        player.pos.to_array(),
        player.dir.to_array(),
    );
    session.game_inline.set_player(Some(id));
    session.enable_mise01_mission("mise06-autodrom", player.pos.to_array(), 0.0);
    let cars: Vec<_> = starts
        .iter()
        .map(|pose| {
            let (id, frame) = spawn_dummy_actor(
                &mut session,
                scene,
                ACTOR_CAR,
                pose.pos.to_array(),
                pose.dir.to_array(),
            );
            session.arena.set_frame_on(frame, 1).unwrap();
            Racer {
                actor: BoundActor { id, frame },
                wheels: CarWheelFrames::default(),
                seat: [0.; 3],
                radius: 0.3,
            }
        })
        .collect();
    let driver_car = cars[player_slot].actor;
    let rival_car = cars[last].actor;
    let mut run = RaceRun::new(&course, &starts, player_slot, false);
    run.elapsed_ms = 9_000;
    let rival = run.rivals.last_mut().unwrap();
    rival.meters += course.length_m() * script.map_or(3, |s| s.laps) as f32;
    rival.speed = 22.0;
    session.gameplay_tick.race_grid = Some(RaceGrid {
        course,
        starts,
        cars,
        driver: BoundActor { id, frame },
        opponents: (0..count)
            .map(|i| Opponent {
                model: String::new(),
                pace: if i + 1 == count { 1.0 } else { 0.0 },
                frame: None,
            })
            .collect(),
        rival_dynamics: vec![crate::race_course::RaceRival::default(); count],
        player_slot,
        first_car: 0,
        script,
        run,
        reset: false,
    });
    session.gameplay_tick.in_car = Some(driver_car.id);
    session.sync_driven_vehicle();
    Pc24PrecisionState::run_owner(
        &mut session,
        |s| &mut s.precision,
        |s| {
            check(s, driver_car, rival_car);
        },
    );
    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn rival_hits_a_stopped_player_once_before_the_finish_and_can_restart() {
    for count in [3, 12] {
        with_grid(count, |s, player, rival| {
            let pos = s.arena.frame_world_position(player.frame).unwrap();
            assert_eq!(s.gameplay_tick.combat.car_health, DEFAULT_CAR_HEALTH);
            s.tick_race_grid(83, pos).unwrap();
            let grid = s.gameplay_tick.race_grid.as_ref().unwrap();
            let car = grid.run.rivals.last().unwrap();
            assert_eq!(car.speed, 0.0);
            assert_eq!((car.finish_ms, car.best_ms), (None, None));
            let stopped = car.meters;
            let other = s.arena.frame_world_position(rival.frame).unwrap();
            assert!(pos[0] - other[0] >= 4.1);
            assert_eq!(s.arena.frame_world_position(player.frame).unwrap(), pos);
            let health = DEFAULT_CAR_HEALTH - 28.0;
            assert_eq!(s.gameplay_tick.combat.car_health, health);
            let damaged = s.save_vehicle_damage(Some(player.id));
            assert_eq!(damaged.len(), 2);
            assert!(damaged.iter().any(|v| s.saved_vehicle_actor(v)
                == Some((rival.id, rival.frame))
                && v.health == health));
            // Same two live frames, observed in reverse in this same tick.
            s.damage_driven_vehicle_contact(
                player.frame,
                VehicleContact {
                    frame: rival.frame,
                    point: other,
                    speed_loss_mps: 22.0,
                },
            )
            .unwrap();
            s.clear_vehicle_contacts();
            s.tick_race_grid(83, pos).unwrap();
            assert_eq!(
                s.gameplay_tick
                    .race_grid
                    .as_ref()
                    .unwrap()
                    .run
                    .rivals
                    .last()
                    .unwrap()
                    .meters,
                stopped
            );
            assert_eq!(s.gameplay_tick.combat.car_health, health);
            assert_eq!(s.tracked_vehicle_gauges(Some(rival.id)).0, health);

            // The very same XZ on an overpass no longer occupies the route.
            let above = [pos[0], pos[1] + 4.0, pos[2]];
            s.arena.set_frame_position(player.frame, above).unwrap();
            s.arena.update_frame(player.frame).unwrap();
            for _ in 0..20 {
                s.tick_race_grid(33, above).unwrap();
            }
            let grid = s.gameplay_tick.race_grid.as_ref().unwrap();
            assert!(grid.run.rivals.last().unwrap().finish_ms.is_some());
            assert_eq!(s.gameplay_tick.combat.car_health, health);
        });
    }
}

#[test]
fn rival_contact_transfers_only_the_closing_speed_to_the_matching_player_frame() {
    with_grid(3, |s, player, rival| {
        let pos = s.arena.frame_world_position(player.frame).unwrap();
        s.gameplay_tick.car_speed_mps = 18.0;
        let mut grid = s.gameplay_tick.race_grid.take().unwrap();
        let contacts = s.drive_rivals(&mut grid, 83, pos).unwrap();
        let car = grid.run.rivals.last().unwrap();
        assert!((car.speed - 18.0).abs() < 0.001);
        assert_eq!(contacts.len(), 1);
        let (mover, hit) = contacts[0];
        assert_eq!((mover, hit.frame), (rival.frame, player.frame));
        assert!(hit.speed_loss_mps > 0.0 && hit.speed_loss_mps <= 4.0);
        assert!((pos[0] - hit.point[0] - 2.05).abs() < 0.1);
        assert!((pos[2] - hit.point[2]).abs() < 0.01);
        s.gameplay_tick.race_grid = Some(grid);
    });
}

#[test]
fn mission_rival_passes_a_visible_stopped_player_without_bumper_damage() {
    with_grid(12, |s, player, _| {
        let pos = s.arena.frame_world_position(player.frame).unwrap();
        let grid = s.gameplay_tick.race_grid.as_mut().unwrap();
        let rival = grid.run.rivals.last_mut().unwrap();
        rival.meters = -20.0;
        rival.lane = 0.1;
        rival.speed = 15.0;
        for _ in 0..120 {
            s.clear_vehicle_contacts();
            s.tick_race_grid(33, pos).unwrap();
            let grid = s.gameplay_tick.race_grid.as_ref().unwrap();
            let pose = grid.rival_pose(11);
            if (pose.pos.x - pos[0]).abs() < 4.1 {
                assert!((pose.pos.z - pos[2]).abs() >= 1.7);
            }
        }
        let grid = s.gameplay_tick.race_grid.as_ref().unwrap();
        assert!(grid.run.rivals.last().unwrap().meters > 10.0);
        assert_eq!(s.gameplay_tick.combat.car_health, DEFAULT_CAR_HEALTH);
        assert_eq!(s.arena.frame_world_position(player.frame).unwrap(), pos);
    });
}

fn start_story(s: &mut MissionLoadSession) {
    let race = &mut s.gameplay_tick.script_race;
    race.configure(5, 12, 0, 44).unwrap();
    assert_eq!(
        race.poll(&mut s.game_inline, None, 7, Some(0)).unwrap(),
        MissionRacePoll::Waiting
    );
    s.game_inline.enter_mission_race();
    assert!(!s.run_story_scripts_this_tick());
}

#[test]
fn story_win_needs_the_script_request_and_never_grants_a_manual_transition() {
    use super::super::transition::Request;
    with_grid(12, |s, player, _| {
        start_story(s);
        let grid = s.gameplay_tick.race_grid.as_mut().unwrap();
        grid.opponents.last_mut().unwrap().pace = 0.0;
        grid.run.rivals.last_mut().unwrap().meters = -0.75;
        let course = grid.course.clone();
        for gate in 1..=5 * course.gate_count() {
            for offset in [-1.0, 1.0] {
                let pose = course.pose(gate as f32 * 100.0 + offset, 0.0, 1.0);
                s.arena
                    .set_frame_position(player.frame, pose.pos.to_array())
                    .unwrap();
                s.arena.update_frame(player.frame).unwrap();
                s.tick_race_grid(33, pose.pos.to_array()).unwrap();
            }
        }
        let race = &s.gameplay_tick.autodrom_race;
        assert!(race.finished && race.won && race.current_lap == 5);
        assert!(s.run_story_scripts_this_tick());
        assert_eq!(s.manual_campaign_transition_target(), None);
        assert_eq!(s.next_campaign_transition_target(), None);
        let world = &s.loader.as_ref().unwrap().content.actors.world;
        s.gameplay_tick
            .request_mission_change(
                world,
                &mut s.arena,
                &mut s.game_inline,
                &mut s.mission_counters,
                None,
                Request::new(b"mise06-oslava", b"", 0.0).unwrap(),
            )
            .unwrap();
        assert_eq!(s.next_campaign_transition_target(), Some("mise06-oslava"));
        assert_eq!(s.manual_campaign_transition_target(), None);
    });
}

#[test]
fn death_in_a_running_story_grid_returns_dnf_once_and_stops_the_clock() {
    with_grid(12, |s, player, _| {
        start_story(s);
        let pos = s.arena.frame_world_position(player.frame).unwrap();
        s.tick_race_grid(16, pos).unwrap();
        let elapsed = s.gameplay_tick.autodrom_race.race_elapsed_ms;
        assert!(elapsed > 0);
        s.damage_host_player(s.gameplay_tick.combat.player_health)
            .unwrap();
        assert!(s.gameplay_tick.combat.game_over);
        assert!(s.run_story_scripts_this_tick());
        assert_eq!(s.game_inline.get_race6_state(), RACE6_STATE_END);
        for expected in [
            MissionRacePoll::Write {
                register: 0,
                result: 2,
            },
            MissionRacePoll::Finished,
        ] {
            assert_eq!(
                s.gameplay_tick
                    .script_race
                    .poll(&mut s.game_inline, None, 7, Some(0))
                    .unwrap(),
                expected
            );
        }
        s.tick_race_grid(83, pos).unwrap();
        let race = &s.gameplay_tick.autodrom_race;
        assert_eq!(race.race_elapsed_ms, elapsed);
        assert!(!race.finished && !race.won);
        assert!(s.campaign_failed() && s.requires_scene_retry());
        assert_eq!(s.next_campaign_transition_target(), None);
    });
}
