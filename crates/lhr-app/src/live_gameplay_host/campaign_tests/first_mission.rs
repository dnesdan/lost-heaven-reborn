//! Installation-only QA for the original MISE01 scripts. The driver steers
//! the normal host vehicle with gameplay input. It never writes poses, actors,
//! detector signals or mission state.
#![forbid(unsafe_code)]

use super::super::first_mission_capture::Driver;
use super::*;
use glam::Vec3;
use lhr_engine::actor_world::{ACTSTATE_ACTIVE, ACTSTATE_INACTIVE, ACTSTATE_NONE};
use lhr_engine::session_hud_overlay::{telemetry_from_session, RadarBlipKind};
const STEP_MS: u32 = 60;

// As in the window, each simulated step must advance the logical mixer
// clock. A drawbridge waits for its start sound before raising. Without
// this, a ship request during the intro can block the road indefinitely.
fn tick_taxi(
    scene: &mut MissionLoadSession,
    input: &GameplayInputState,
) -> Result<GameTickReport, String> {
    const FRAMES: usize = (STEP_MS * INTERACTIVE_AUDIO_SAMPLE_RATE / 1000) as usize;
    const _: () = assert!((STEP_MS * INTERACTIVE_AUDIO_SAMPLE_RATE).is_multiple_of(1000));
    let report = scene.tick_gameplay(STEP_MS, input)?;
    let mut stereo = [0.0; FRAMES * 2];
    scene
        .audio()
        .mix_stereo(INTERACTIVE_AUDIO_SAMPLE_RATE, &mut stereo)
        .map_err(|why| format!("MISE01 audio tick: {why}"))?;
    Ok(report)
}

fn check_scripts(s: &MissionLoadSession) -> Result<(), String> {
    let state = s.gameplay_tick_state();
    let vm = &state.mission_scripts;
    if vm.global_init_frontier.is_some() || !vm.frontiers.is_empty() || state.combat.game_over {
        return Err(format!(
            "MISE01 tick {} init={:?} errors={:?} game_over={}",
            vm.tick_count, vm.global_init_frontier, vm.frontiers, state.combat.game_over
        ));
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Recordings {
    Skip,
    Play,
}

fn start_taxi(mode: Recordings) -> Result<(MissionLoadSession, [f32; 3]), String> {
    let mut scene = boot("MISE01", None)?;
    let (taxi, _) = scene_actor(&scene, "taxi")?;
    let (pursuer, _) = scene_actor(&scene, "enemy_car")?;
    let world = &scene.loader().unwrap().content.actors.world;
    for car in [taxi, pursuer] {
        assert_eq!(world.is_car_usable(car), Ok(Some(true)));
    }
    let mut started = false;
    let mut ran_light_program = false;
    let mut last_time = 0;
    for _ in 0..if mode == Recordings::Play { 6_000 } else { 250 } {
        let host = &scene.gameplay_tick_state().cutscene_host;
        if host.is_playing() {
            assert_eq!(host.active_rep_name.as_deref(), Some("record01a.rep"));
            started = true;
            if mode == Recordings::Skip {
                scene.skip_active_cutscene();
            } else {
                let rec = &host.recorder;
                last_time = last_time.max(rec.cur_time);
                ran_light_program |= rec.programs.items.iter().enumerate().any(|(index, call)| {
                    call.name_str().eq_ignore_ascii_case("SvetlaOn")
                        && rec.programs.last >= index as i32
                });
            }
        }
        let tick = tick_taxi(&mut scene, &GameplayInputState::default())?;
        check_scripts(&scene)?;
        let state = scene.gameplay_tick_state();
        assert_eq!(state.mission_scripts.mission_end_status, None);
        assert!(scene.pending_mission_change().is_none());
        if state.in_car == Some(taxi) && !state.cutscene_host.is_playing() {
            assert!(started);
            if mode == Recordings::Play {
                assert!(ran_light_program && last_time > 2_000);
                eprintln!("MISE01 intro ran to {last_time} ms before handing over the taxi");
            }
            let world = &scene.loader().unwrap().content.actors.world;
            assert_eq!(world.is_car_usable(taxi), Ok(Some(true)));
            for (car, names) in [
                (taxi, ["TommyTAXIDRIVER", "Sam", "Paulie"]),
                (pursuer, ["Enemy01", "Enemy02", "Enemy03"]),
            ] {
                for (seat, name) in names.into_iter().enumerate() {
                    let (actor, _) = scene_actor(&scene, name)?;
                    assert_eq!(world.car(car).unwrap().seat_owner(seat), Some(actor));
                    assert_eq!(world.human_car(actor), Ok(Some(Some(car))));
                }
            }
            return Ok((scene, tick.player_pos));
        }
    }
    Err("intro did not seat the player in the taxi".into())
}

#[test]
#[ignore = "requires LHR_GAME_ROOT and an optimized build"]
fn installed_campaign_vm_escapes_and_drives_to_salieri() -> Result<(), String> {
    drive_to_salieri(Recordings::Skip)
}

#[test]
#[ignore = "requires LHR_GAME_ROOT, lets all three MISE01 recordings play"]
fn installed_campaign_vm_drives_the_first_mission_without_skipping_recordings() -> Result<(), String>
{
    drive_to_salieri(Recordings::Play)
}

fn drive_to_salieri(mode: Recordings) -> Result<(), String> {
    let (mut scene, mut pos) = start_taxi(mode)?;
    let mut driver = Driver::new(&scene)?;
    let (taxi, _) = scene_actor(&scene, "taxi")?;
    let (enemy, start) = scene_actor(&scene, "enemy_car")?;
    let (finish, destination) = scene_actor(&scene, "detector_konec")?;
    let world = &scene.loader().unwrap().content.actors.world;
    let detector = world.state(finish).unwrap();
    let compass = detector.frame.ok_or("finish has no frame")?;
    assert_eq!(detector.act_state(), ACTSTATE_INACTIVE);

    let mut hunted = false;
    let mut saw_pursuer_on_radar = false;
    let mut escaped = false;
    let mut arrived = false;
    let mut recordings = Vec::new();
    let mut traffic_hidden = false;
    for _ in 0..if mode == Recordings::Play {
        15_000
    } else {
        7_000
    } {
        let host = &scene.gameplay_tick_state().cutscene_host;
        if host.is_playing() {
            assert!(arrived, "unexpected recording before arrival");
            let name = host.active_rep_name.as_ref().ok_or("unnamed recording")?;
            if mode == Recordings::Skip || recordings.last() != Some(name) {
                recordings.push(name.clone());
            }
            if mode == Recordings::Skip {
                scene.skip_active_cutscene();
            } else if name == "record01c.rep" {
                traffic_hidden |= !scene.city_traffic_visible();
            }
        }
        let input = if arrived {
            GameplayInputState::default()
        } else {
            driver.input(&scene, pos)
        };
        let report = tick_taxi(&mut scene, &input)?;
        pos = report.player_pos;
        check_scripts(&scene)?;
        let state = scene.gameplay_tick_state();
        let vm = &state.mission_scripts;
        assert_eq!(vm.mission_end_status, None, "script ended at {pos:?}");
        assert_eq!(scene.manual_campaign_transition_target(), None);
        let hud = || {
            telemetry_from_session(
                &scene,
                true,
                report.car_speed_kmh,
                1,
                0.0,
                pos,
                0.0,
                "MISE01",
                "Car",
                vm.tick_count,
            )
        };
        let world = &scene.loader().unwrap().content.actors.world;
        if !escaped {
            let pursuer = world.state(enemy).unwrap();
            let moved = Vec3::from_array(pursuer.pos()).distance(Vec3::from_array(start));
            let separation = Vec3::from_array(pursuer.pos())
                .distance(Vec3::from_array(world.state(taxi).unwrap().pos()));
            let objectives = scene.game_state().objectives();
            hunted |= moved > 10.0
                && objectives.contains(&1_960_001)
                && pursuer.act_state() == ACTSTATE_ACTIVE;
            if hunted && !saw_pursuer_on_radar && scene.is_player_pursuer(enemy) {
                let [x, _, z] = pursuer.pos();
                let radar = hud();
                saw_pursuer_on_radar = radar.traffic_blips.iter().any(|b| {
                    b.kind == RadarBlipKind::Pursuer
                        && (b.world_xz[0] - x).hypot(b.world_xz[1] - z) < 0.1
                });
            }
            if vm.compass_target == Some(compass)
                && objectives.contains(&1_960_002)
                && scene
                    .game_state()
                    .timer_request()
                    .is_some_and(|t| t.interval == 600)
            {
                assert!(
                    hunted && separation > 200.0,
                    "pursuit distance {separation}"
                );
                assert!(!objectives.contains(&1_960_001));
                assert_eq!(pursuer.act_state(), ACTSTATE_NONE);
                assert_eq!(world.state(finish).unwrap().act_state(), ACTSTATE_ACTIVE);
                assert!(
                    saw_pursuer_on_radar,
                    "the live chase never appeared on the radar"
                );
                assert!(!scene.is_player_pursuer(enemy));
                let goal = [destination[0], destination[2]];
                assert_eq!(state.script_waypoint, Some(goal));
                let markers = hud()
                    .traffic_blips
                    .into_iter()
                    .filter(|b| b.kind == RadarBlipKind::Objective)
                    .map(|b| b.world_xz)
                    .collect::<Vec<_>>();
                assert_eq!(markers, [goal]);
                escaped = true;
                eprintln!(
                    "MISE01 escaped at VM tick {}, separation {separation:.1} m",
                    vm.tick_count
                );
            }
        }
        if !arrived {
            assert_eq!(state.in_car, Some(taxi));
            let distance = Vec3::from_array(pos).distance(Vec3::from_array(destination));
            if distance < 40.0 {
                assert!(escaped, "reached the bar without escaping");
                arrived = true;
                eprintln!(
                    "MISE01 entered the finish area at VM tick {}",
                    vm.tick_count
                );
            }
        }
        if let Some(change) = scene.pending_mission_change() {
            assert!(state.mise01.is_complete());
            assert!(state.script_waypoint.is_none());
            assert!(arrived);
            assert!(change.entry().is_none());
            assert_eq!(change.speed_kmh(), 0.0);
            assert_eq!(recordings, ["record01b.rep", "record01c.rep"]);
            if mode == Recordings::Play {
                assert!(traffic_hidden, "record01c did not hide the city traffic");
            }
            let runtime = world
                .detector(finish)
                .unwrap()
                .program()
                .unwrap()
                .runtime()
                .unwrap();
            assert!(runtime.fields.floats.as_deref().unwrap()[0] > 1.0);
            eprintln!(
                "MISE01 VM requested {} at tick {}",
                change.target(),
                vm.tick_count
            );
            let mut next = follow(scene, "mise02a-taxi")?;
            assert!(!next.gameplay_tick_state().mise01.active);
            assert!(next.city_traffic_visible());
            assert!(next.gameplay_tick_state().script_waypoint.is_none());
            for _ in 0..32 {
                step(&mut next, false)?;
            }
            assert!(next.player_select().unwrap().player.is_some());
            return close(next);
        }
    }
    Err(format!(
        "MISE01 stalled at {pos:?}, {}",
        probe_state(&scene, &["supervisor", "Paulie", "detector_konec"])
    ))
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with MISE01"]
fn installed_campaign_vm_loses_if_the_driver_abandons_the_taxi() -> Result<(), String> {
    let (mut scene, _) = start_taxi(Recordings::Skip)?;
    let (detector, _) = scene_actor(&scene, "detector_opusteni_auta")?;
    // Stay parked past the three rollover checks before leaving. The taxi
    // must remain usable without requiring throttle or a speed override.
    for _ in 0..208 {
        tick_taxi(&mut scene, &GameplayInputState::default())?;
        check_scripts(&scene)?;
        assert_eq!(
            scene
                .gameplay_tick_state()
                .mission_scripts
                .mission_end_status,
            None
        );
    }
    let mut warned = false;
    for frame in 0..400 {
        tick_taxi(
            &mut scene,
            &GameplayInputState {
                enter_exit_car_pressed: frame == 0,
                ..Default::default()
            },
        )?;
        let state = scene.gameplay_tick_state();
        assert!(state.in_car.is_none());
        assert!(scene.next_campaign_transition_target().is_none());
        check_scripts(&scene)?;
        warned |= scene
            .loader()
            .unwrap()
            .content
            .actors
            .world
            .detector_signal(detector)
            .unwrap();
        if let Some(end) = state.mission_scripts.mission_end_status {
            assert!(warned);
            assert_eq!(end, (0, 1_980_002));
            assert_eq!(scene.mission_failure(), Some(end.1));
            assert_eq!(scene.game_state().mission_end(), 0);
            assert!(scene.requires_scene_retry());
            assert!(!can_save_session(&scene));
            let installation =
                lhr_assets::Installation::open(installation()).map_err(|why| why.to_string())?;
            let texts = load_localized_text_db(&installation).ok_or("no installed text table")?;
            let expected = texts
                .lookup_hud_text(end.1 as u32)
                .ok_or("no failure message")?;
            let hud = telemetry_from_session_with_text(
                &scene,
                Some(&texts),
                false,
                0.,
                0,
                0.,
                scene.game_state().player_pos(),
                state.player_yaw,
                "MISE01",
                "FOLLOW",
                state.tick_count,
            );
            assert!(hud.game_over && hud.campaign_failed && !hud.busted);
            assert_eq!(hud.mission_failure_text.as_deref(), Some(expected.as_str()));
            let assets = MafiaHudAssets::load(&installation);
            let image = lhr_engine::session_hud_overlay::build_hud_overlay_texture_with_assets(
                1280,
                720,
                &hud,
                Some(&assets),
            );
            assert!(image
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[0] > 170));
            if let Some(path) = std::env::var_os("LHR_TEST_FAILURE_RGBA") {
                std::fs::write(path, &image.rgba).map_err(|why| why.to_string())?;
            }
            for (key, state, repeat, synthetic) in [
                (KeyCode::Enter, ElementState::Pressed, false, false),
                (KeyCode::KeyR, ElementState::Released, false, false),
                (KeyCode::KeyR, ElementState::Pressed, true, false),
                (KeyCode::KeyR, ElementState::Pressed, false, true),
            ] {
                assert_eq!(failure_key(&mut scene, key, state, repeat, synthetic), None);
                assert_eq!(scene.game_state().mission_end(), 0);
            }
            assert_eq!(
                failure_key(
                    &mut scene,
                    KeyCode::KeyR,
                    ElementState::Pressed,
                    false,
                    false
                ),
                Some(PauseMenuAction::RestartMission)
            );
            assert_eq!(scene.game_state().mission_end(), 2);
            close(scene)?;
            let (fresh, _) = start_taxi(Recordings::Skip)?;
            assert!(!fresh.campaign_failed());
            assert_eq!(fresh.game_state().mission_end(), 0);
            assert!(fresh.gameplay_tick_state().in_car.is_some());
            return close(fresh);
        }
    }
    Err("abandoning the taxi did not end the mission".into())
}
