//! Explicit installation tests, using the same boot, script, seat and cleanup
//! paths as both interactive windows. No game files or public test saves.
#![forbid(unsafe_code)]

use super::*;
use lhr_engine::frame_transform::FrameKey;

#[path = "campaign_tests/alley.rs"]
mod alley;
#[path = "campaign_tests/fairplay.rs"]
mod fairplay;
#[path = "campaign_tests/first_mission.rs"]
mod first_mission;
#[path = "campaign_tests/gallery.rs"]
mod gallery;
#[path = "campaign_tests/hotel.rs"]
mod hotel;
#[path = "campaign_tests/morello.rs"]
mod morello;
#[path = "campaign_tests/ordinary_routine.rs"]
mod ordinary_routine;
#[path = "campaign_tests/recording.rs"]
mod recording;
#[path = "campaign_tests/sabotage.rs"]
mod sabotage;
#[path = "campaign_tests/taxi.rs"]
mod taxi;

// Drive the mouse from the last displayed projection. The orbit command
// can be several frames ahead of the eye during a turn. In particular,
// never use the desired pitch or the hand as evidence of a centred shot.
fn point_at(
    s: &MissionLoadSession,
    feet: [f32; 3],
    target: [f32; 3],
    height: f32,
) -> GameplayInputState {
    use glam::Vec3;
    let state = s.gameplay_tick_state();
    let Some((eye, ray)) = state.camera_ray() else {
        return GameplayInputState::default();
    };
    let ray = Vec3::from_array(ray);
    let point = Vec3::from_array(target) + Vec3::Y * height;
    let offset = point - Vec3::from_array(eye);
    let to = point - Vec3::from_array(feet);
    let yaw = to.x.atan2(to.z) - state.player_yaw - state.camera_yaw_offset;
    let turn = yaw.sin().atan2(yaw.cos());
    let elevation = |v: Vec3| v.y.atan2(v.x.hypot(v.z));
    let pitch = elevation(ray) - elevation(offset);
    let limit = MAX_MOUSE_LOOK_DELTA_RAD;
    let fire = offset.dot(ray) > 0.0
        && offset.cross(ray).length() < 0.055
        && state.combat.fire_cooldown_ms <= 16;
    GameplayInputState {
        look_yaw_delta: if fire { 0.0 } else { turn.clamp(-limit, limit) },
        look_pitch_delta: if fire {
            0.0
        } else {
            (0.65 * pitch).clamp(-limit, limit)
        },
        fire_weapon: fire,
        ..Default::default()
    }
}

fn installation() -> PathBuf {
    PathBuf::from(std::env::var_os("LHR_GAME_ROOT").expect("set LHR_GAME_ROOT"))
}

fn boot(scene: &str, arrival: Option<&CampaignArrival>) -> Result<MissionLoadSession, String> {
    let (session, _, _) = boot_mission_session_with_change(
        &installation(),
        scene,
        &["Models".into()],
        None,
        DEFAULT_CAPTURE_VIEWPORT,
        HostMessagePumpMode::NoWindow,
        arrival,
        None,
    )?;
    Ok(session)
}

fn close(mut session: MissionLoadSession) -> Result<(), String> {
    let remaining = teardown_session(&mut session).map_err(|why| {
        let objects = session.using_object().objects();
        format!("unreleased objects {objects:?} after {why}")
    })?;
    assert_eq!(remaining, MissionOwnedCounts::default());
    Ok(())
}

fn follow(session: MissionLoadSession, expected: &str) -> Result<MissionLoadSession, String> {
    let arrival = CampaignArrival::from_session(&session)?;
    let change = arrival.change.as_ref().ok_or("no VM change requested")?;
    assert!(change.target().eq_ignore_ascii_case(expected));
    assert_eq!(
        session.next_campaign_transition_target(),
        Some(change.target())
    );
    assert_eq!(session.manual_campaign_transition_target(), None);
    let hp = session.gameplay_tick_state().combat.player_health;
    let number = change.mission_number();
    let carried = change.entry().is_some();
    let ammo = carried.then(|| player_ammo(&session));
    close(session)?;
    let next = boot(change.target(), Some(&arrival))?;
    assert_eq!(next.mission_numbers().1, number);
    if carried {
        assert!(next.player_select().unwrap().player.is_some());
        assert_eq!(next.gameplay_tick_state().combat.player_health, hp);
        assert_eq!(Some(player_ammo(&next)), ammo);
    }
    Ok(next)
}

fn player_ammo(s: &MissionLoadSession) -> (u32, i32) {
    let id = s.player_select().unwrap().player.unwrap();
    s.loader()
        .unwrap()
        .content
        .actors
        .world
        .human(id)
        .unwrap()
        .inventory()
        .get_ammo()
}

fn step(s: &mut MissionLoadSession, interact: bool) -> Result<(), String> {
    if s.gameplay_tick_state().cutscene_host.is_playing() {
        s.skip_active_cutscene();
    }
    s.tick_gameplay(
        16,
        &GameplayInputState {
            enter_exit_car_pressed: interact,
            ..Default::default()
        },
    )?;
    Ok(())
}

fn await_request(s: &mut MissionLoadSession, ticks: usize) -> Result<(), String> {
    for _ in 0..ticks {
        if s.pending_mission_change().is_some() {
            return Ok(());
        }
        step(s, false)?;
    }
    let state = &s.gameplay_tick_state().mission_scripts;
    Err(format!(
        "scene did not request a change, end={:?}, interrupted={:?}",
        state.mission_end_status, state.frontiers
    ))
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with the original story scenes"]
fn installed_campaign_vm_changes_scene_after_the_recording() -> Result<(), String> {
    let mut scene = boot("mise02-saliery", None)?;
    for target in ["mise03-saliery", "mise03-morello"] {
        await_request(&mut scene, 300)?;
        assert!(scene.pending_mission_change().unwrap().entry().is_none());
        assert!(scene
            .gameplay_tick_state()
            .mission_scripts
            .frontiers
            .is_empty());
        eprintln!("VM selected {target}");
        scene = follow(scene, target)?;
    }
    for _ in 0..32 {
        step(&mut scene, false)?;
    }
    assert!(scene.player_select().unwrap().player.is_some());
    close(scene)
}

// Position the test player at an actual entry sensor. This isolates the
// transfer from driving and combat. Only the VM is allowed to select a scene.
fn scene_actor(
    s: &MissionLoadSession,
    name: &str,
) -> Result<(lhr_engine::script_scheduler::ActorReferenceId, [f32; 3]), String> {
    let world = &s.loader().unwrap().content.actors.world;
    world
        .owned_actor_references()
        .find_map(|actor| {
            let state = world.state(actor).ok()?;
            let key = FrameKey(state.frame?.identity());
            let current = s.arena().frame_name_or_empty(key).ok()?;
            let current = std::str::from_utf8(current).ok()?.trim_end_matches('\0');
            current
                .eq_ignore_ascii_case(name)
                .then_some((actor, state.pos()))
        })
        .ok_or_else(|| format!("missing scene actor {name}"))
}

fn probe_state(s: &MissionLoadSession, names: &[&str]) -> String {
    let world = &s.loader().unwrap().content.actors.world;
    let states = names
        .iter()
        .filter_map(|&name| {
            let (actor, _) = scene_actor(s, name).ok()?;
            let program = world
                .inspect_detector(actor)
                .and_then(|d| d.program())
                .or_else(|| world.inspect_entity(actor).and_then(|e| e.program()))?;
            let runtime = program.runtime()?;
            Some((
                name,
                world.state(actor).ok()?.act_state(),
                runtime.fields.program_counter(),
                runtime.fields.floats.as_deref(),
            ))
        })
        .collect::<Vec<_>>();
    let vm = &s.gameplay_tick_state().mission_scripts;
    format!(
        "{states:?} end={:?} errors={:?}",
        vm.mission_end_status, vm.frontiers
    )
}

fn visit_sensor(s: &mut MissionLoadSession, name: &str, use_key: bool) -> Result<(), String> {
    let (actor, pos) = scene_actor(s, name)?;
    if use_key {
        for _ in 0..900 {
            if s.gameplay_tick_state()
                .mission_scripts
                .waiting_for_use
                .iter()
                .any(|d| d.actor == actor)
            {
                break;
            }
            step(s, false)?;
        }
        if !s
            .gameplay_tick_state()
            .mission_scripts
            .waiting_for_use
            .iter()
            .any(|d| d.actor == actor)
        {
            return Err(format!(
                "no use gate for {name}, {}",
                probe_state(s, &[name])
            ));
        }
    }
    if s.gameplay_tick_state().in_car.is_some() {
        step(s, true)?;
    }
    assert!(s.gameplay_tick_state().in_car.is_none());
    let mut start = pos;
    if use_key {
        start[1] -= 0.9;
        start[2] -= 0.8;
    }
    assert!(s.apply_saved_player_pose(start, 0.0));
    step(s, use_key)
}

fn approach(s: &mut MissionLoadSession, destination: &str, use_key: bool) -> Result<(), String> {
    visit_sensor(s, &format!("load {destination}"), use_key)?;
    await_request(s, 1500)?;
    assert!(s.pending_mission_change().unwrap().entry().is_some());
    Ok(())
}

#[test]
#[ignore = "requires LHR_GAME_ROOT, loads city and two interiors"]
fn installed_campaign_vm_carries_player_through_hotel_and_church() -> Result<(), String> {
    let mut scene = boot("mise08-mesto", None)?;
    for _ in 0..64 {
        step(&mut scene, false)?;
    }
    assert!(!can_save_session(&scene));
    scene.restore_player_lives(73, 100);
    for (destination, use_key) in [("mise08-hotel", true), ("mise08-kostel", false)] {
        approach(&mut scene, destination, use_key)?;
        scene = follow(scene, destination)?;
        for _ in 0..64 {
            step(&mut scene, false)?;
        }
        let state = scene.gameplay_tick_state();
        assert!(!state.combat.game_over);
        assert_ne!(
            state.mission_scripts.mission_end_status.map(|e| e.0),
            Some(0)
        );
        eprintln!(
            "VM reached {destination}, health={}",
            state.combat.player_health
        );
    }
    close(scene)
}
#[test]
#[ignore = "requires LHR_GAME_ROOT, loads the city and gallery"]
fn installed_campaign_vm_carries_player_to_the_gallery() -> Result<(), String> {
    let mut scene = boot("mise20-pauli", None)?;
    for (destination, use_key) in [("mise20-mesto", false), ("mise20-galery", true)] {
        for _ in 0..64 {
            step(&mut scene, false)?;
        }
        approach(&mut scene, destination, use_key)?;
        scene = follow(scene, destination)?;
        eprintln!("VM reached {destination}");
    }
    for _ in 0..64 {
        step(&mut scene, false)?;
    }
    assert!(scene.player_select().unwrap().player.is_some());
    assert!(!scene.gameplay_tick_state().combat.game_over);
    close(scene)
}

#[test]
#[ignore = "requires LHR_GAME_ROOT, loads the final city and the gunsmith"]
fn installed_campaign_gunsmith_uses_live_stock_and_returns_to_the_caller() -> Result<(), String> {
    let mut room = boot("mise20-pauli", None)?;
    for _ in 0..64 {
        step(&mut room, false)?;
    }
    approach(&mut room, "mise20-mesto", false)?;
    let mut s = follow(room, "mise20-mesto")?;
    let actors = [
        "1dvere u peteho",
        "1AsisPZ",
        "1prichod do mistnosti u peteho",
        "1ProdZ",
        "aktivace dedka",
    ];
    for _ in 0..80 {
        step(&mut s, false)?;
    }
    let (door, _) = scene_actor(&s, "Box24")?;
    let door_open = |s: &MissionLoadSession| {
        let d = s.loader().unwrap().content.actors.world.door(door).unwrap();
        !d.is_locked() && d.motion_state() == Some(lhr_engine::door_actor::DoorMotionState::Open)
    };
    assert!(!door_open(&s));
    visit_sensor(&mut s, actors[0], true)?;
    for _ in 0..2400 {
        if door_open(&s) {
            break;
        }
        step(&mut s, false)?;
    }
    assert!(door_open(&s), "{}", probe_state(&s, &actors));
    visit_sensor(&mut s, actors[2], false)?;
    // The assistant calls the shopkeeper over. Wait until his greeting
    // has finished and the use detector is actually armed.
    let (counter, _) = scene_actor(&s, actors[4])?;
    for _ in 0..750 {
        let vm = &s.gameplay_tick_state().mission_scripts;
        if vm.waiting_for_use.iter().any(|d| d.actor == counter) {
            break;
        }
        step(&mut s, false)?;
    }
    visit_sensor(&mut s, actors[4], true)?;
    assert!(
        !s.gameplay_tick_state()
            .mission_scripts
            .waiting_for_use
            .iter()
            .any(|d| d.actor == counter),
        "{}",
        probe_state(&s, &actors)
    );
    for _ in 0..4000 {
        if s.gun_shop_request().is_some() {
            break;
        }
        step(&mut s, false)?;
    }
    let stock = s
        .gun_shop_request()
        .ok_or_else(|| format!("no gun shop {}", probe_state(&s, &actors)))?;
    assert_eq!(stock.weapons, [4, 6, 7, 8, 9, 10, 11, 13]);
    let player = stock.player;
    let mut ui = script_menu::MenuController::default();
    ui.refresh(&mut s);
    assert!(ui.is_open());
    let install = lhr_assets::Installation::open(installation()).map_err(|e| e.to_string())?;
    let texts = load_localized_text_db(&install);
    let menu = ui.overlay(&s, texts.as_ref())?;
    assert_eq!(menu.items.len(), 8);
    let assets = MafiaHudAssets::load(&install);
    let rendered = menu.build_texture([1280, 720], Some(&assets));
    assert!(rendered.rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 0));
    if let Some(path) = std::env::var_os("LHR_TEST_GUN_SHOP_RGBA") {
        std::fs::write(path, &rendered.rgba).map_err(|why| why.to_string())?;
    }

    assert!(s.player_controls_locked()?);
    let owns = |s: &MissionLoadSession, id| {
        s.loader()
            .unwrap()
            .content
            .actors
            .world
            .human(player)
            .unwrap()
            .inventory()
            .system()
            .is_in(id, false)
    };
    let mut press = |s: &mut MissionLoadSession, key: KeyCode, repeat| {
        ui.handle_key(s, key, ElementState::Pressed, repeat, false)
    };
    assert!(!owns(&s, 4));
    press(&mut s, KeyCode::Enter, true)?;
    assert!(!owns(&s, 4));
    press(&mut s, KeyCode::Enter, false)?;
    assert!(owns(&s, 4));
    press(&mut s, KeyCode::Tab, false)?;
    press(&mut s, KeyCode::Enter, true)?;
    assert!(owns(&s, 4));
    press(&mut s, KeyCode::Enter, false)?;
    assert!(!owns(&s, 4));
    press(&mut s, KeyCode::Tab, false)?;
    press(&mut s, KeyCode::ArrowDown, false)?;
    press(&mut s, KeyCode::Enter, false)?;
    assert!(owns(&s, 6));
    press(&mut s, KeyCode::Escape, false)?;
    assert!(!ui.is_open() && s.gun_shop_request().is_none());

    // The first conversation stores and clears the inventory temporarily
    // before restoring it, unlocking the player and rearming the counter.
    let mut taken_away = false;
    for _ in 0..1500 {
        step(&mut s, false)?;
        taken_away |= !owns(&s, 6);
        if !s.player_controls_locked()?
            && s.gameplay_tick_state()
                .mission_scripts
                .waiting_for_use
                .iter()
                .any(|d| d.actor == counter)
        {
            break;
        }
    }
    assert!(taken_away && owns(&s, 6) && !owns(&s, 4));
    assert!(!s.player_controls_locked()?);
    let vm = &s.gameplay_tick_state().mission_scripts;
    assert!(vm.waiting_for_use.iter().any(|d| d.actor == counter));
    assert!(vm.frontiers.is_empty(), "{}", probe_state(&s, &actors));
    close(s)
}

const TRACK: &str = "mise06-autodrom";

pub(super) fn check_race_enter(s: &MissionLoadSession, target: Option<&str>) {
    for key in [KeyCode::Enter, KeyCode::NumpadEnter] {
        let mut action = None;
        let consumed = handle_next_chapter_enter_key(
            s.manual_campaign_transition_target(),
            false,
            false,
            false,
            &mut action,
            key,
            ElementState::Pressed,
            false,
            false,
        );
        assert_eq!(consumed, target.is_some());
        assert_eq!(
            action,
            target.map(|scene| PauseMenuAction::NextMission(scene.to_owned()))
        );
    }
}

fn start_story_grid(story: &CampaignArrival) -> Result<MissionLoadSession, String> {
    let mut s = boot(TRACK, Some(story))?;
    assert!(s.gameplay_tick_state().story_race());
    assert!(s.gameplay_tick_state().race_course_stats().is_none());
    check_race_enter(&s, None);
    assert!(!can_save_session(&s));
    for _ in 0..600 {
        step(&mut s, false)?;
        if s.gameplay_tick_state().race_course_stats().is_some() {
            break;
        }
    }
    let gt = s.gameplay_tick_state();
    let (gates, _, rivals, _) = gt.race_course_stats().ok_or_else(|| {
        format!(
            "no scripted race, end={:?}, interrupted={:?}",
            gt.mission_scripts.mission_end_status, gt.mission_scripts.frontiers
        )
    })?;
    assert_eq!(
        (
            gates,
            rivals,
            gt.race_total_laps(),
            gt.race_competitor_count()
        ),
        (27, 12, 5, 13)
    );
    eprintln!(
        "story grid bound after {} VM ticks",
        gt.mission_scripts.tick_count
    );
    assert!(can_save_session(&s));
    assert!(!gt.race_retry_available());
    check_race_enter(&s, None);
    Ok(s)
}

#[test]
#[ignore = "requires LHR_GAME_ROOT and an optimized build"]
fn installed_campaign_fairplay_death_stops_the_race_without_a_transition() -> Result<(), String> {
    use lhr_engine::combat_gameplay::VehicleCondition;
    use lhr_engine::game_housekeeping::{RACE6_STATE_END, RACE6_STATE_RUNNING};

    let mut s = start_story_grid(&CampaignArrival::default())?;
    let idle = GameplayInputState::default();
    assert!(s.tick_gameplay(16, &idle)?.in_car);
    assert_eq!(s.game_state().get_race6_state(), RACE6_STATE_RUNNING);
    // Let the running game's fuse and blast kill the seated driver.
    let mut burning = s.capture_binary_save_snapshot(TRACK, &[]);
    let car = burning
        .extensions
        .vehicles
        .iter_mut()
        .find(|v| v.tracked)
        .unwrap();
    car.health = 0.0;
    car.condition = VehicleCondition::Burning { remaining_ms: 1 };
    burning.car.as_mut().unwrap().car_health = 0.0;
    s.apply_binary_save_snapshot(&burning)?;
    assert!(s.tick_gameplay(16, &idle)?.game_over);
    let state = s.gameplay_tick_state();
    assert!(!state.autodrom_race.finished && !state.autodrom_race.won);
    assert_eq!(state.combat.player_health, 0);
    assert_eq!(s.game_state().get_race6_state(), RACE6_STATE_END);
    assert!(s.campaign_failed() && s.requires_scene_retry());
    assert!(!can_save_session(&s));
    let elapsed = state.autodrom_race.race_elapsed_ms;
    assert!(s.tick_gameplay(16, &idle)?.game_over);
    assert_eq!(
        s.gameplay_tick_state().autodrom_race.race_elapsed_ms,
        elapsed
    );
    assert!(s.next_campaign_transition_target().is_none());
    check_race_enter(&s, None);
    close(s)
}

#[test]
#[ignore = "requires LHR_GAME_ROOT and an optimized build"]
fn installed_campaign_script_starts_and_resumes_fairplay() -> Result<(), String> {
    use lhr_engine::binary_savegame::{load_binary_slot, save_binary_slot};
    use race_capture::CaptureDriver;

    let story = CampaignArrival::default();
    let mut s = start_story_grid(&story)?;
    let gt = s.gameplay_tick_state();
    let mut frozen_at = gt.mission_scripts.tick_count;
    let mut driver = CaptureDriver::from_grid(&s)?;
    let mut last = s.tick_gameplay(16, &GameplayInputState::default())?;
    let mut resumed = false;
    for _ in 0..56_250 {
        let state = s.gameplay_tick_state();
        if state.autodrom_race.finished {
            break;
        }
        assert_eq!(state.mission_scripts.tick_count, frozen_at);
        assert!(last.in_car && !state.combat.game_over);
        if !resumed && state.autodrom_race.checkpoints_passed >= 5 {
            let before = s.capture_binary_save_snapshot(TRACK, &[]);
            assert_eq!(before.script_race_settings(), Some((5, 12, 0, 44)));
            let stats = state.race_course_stats();
            let elapsed = state.autodrom_race.race_elapsed_ms;
            let dir = race_capture::tests::Scratch::new();
            save_binary_slot(&dir.0, 1, "QA", 1, &before)?;
            close(s)?;
            let saved = load_binary_slot(&dir.0, 1, 1)?;
            assert_eq!(saved, before);
            s = boot(TRACK, Some(&story))?;
            s.apply_binary_save_snapshot(&saved)?;
            driver = CaptureDriver::from_grid(&s)?;
            let loaded = s.gameplay_tick_state();
            assert_eq!(loaded.race_course_stats(), stats);
            assert_eq!(loaded.autodrom_race.race_elapsed_ms, elapsed);
            assert!(s.next_campaign_transition_target().is_none());
            frozen_at = loaded.mission_scripts.tick_count;
            resumed = true;
        }
        let input = driver.input(&s, last.player_pos);
        last = s.tick_gameplay(16, &input)?;
    }
    let race = &s.gameplay_tick_state().autodrom_race;
    eprintln!(
        "story Fairplay place={} elapsed={}ms checkpoints={}",
        race.position, race.race_elapsed_ms, race.checkpoints_passed
    );
    assert!(resumed && race.finished && race.won);
    check_race_enter(&s, None);
    await_request(&mut s, 450)?;
    // A real VM target is never a manual shortcut, even on the winning frame.
    check_race_enter(&s, None);
    let mut next = follow(s, "mise06-oslava")?;
    for _ in 0..16 {
        step(&mut next, false)?;
    }
    close(next)
}

#[test]
#[ignore = "requires LHR_GAME_ROOT and an optimized build"]
fn installed_campaign_fairplay_loss_restarts_at_the_prelude() -> Result<(), String> {
    let story = CampaignArrival::default();
    let mut session = start_story_grid(&story)?;
    let driver = race_capture::CaptureDriver::from_grid(&session)?;
    let idle = GameplayInputState::default();
    // Give the pack five minutes on track, then complete every gate on the
    // normal driving path. No lap counters or competitor times are edited.
    for _ in 0..7500 {
        session.tick_gameplay(40, &idle)?;
    }
    let mut last = session.tick_gameplay(16, &idle)?;
    for _ in 0..56_250 {
        if session.gameplay_tick_state().autodrom_race.finished {
            break;
        }
        let input = driver.input(&session, last.player_pos);
        last = session.tick_gameplay(16, &input)?;
    }
    let state = session.gameplay_tick_state();
    let race = &state.autodrom_race;
    eprintln!(
        "story loss place={} elapsed={}ms",
        race.position, race.race_elapsed_ms
    );
    assert!(race.finished && !race.won && race.position > 1);
    check_race_enter(&session, None);
    assert!(state.race_retry_available());
    for _ in 0..450 {
        step(&mut session, false)?;
        assert!(session.next_campaign_transition_target().is_none());
        if session
            .gameplay_tick_state()
            .mission_scripts
            .mission_end_status
            .is_some()
        {
            break;
        }
    }
    let state = session.gameplay_tick_state();
    assert_eq!(
        state.mission_scripts.mission_end_status.map(|end| end.0),
        Some(0),
        "race result did not reach the loss branch, {:?}",
        state.mission_scripts.frontiers
    );
    assert!(!can_save_session(&session));
    assert!(session.campaign_failed());
    assert_eq!(session.game_state().mission_end(), 0);
    assert_eq!(
        failure_key(
            &mut session,
            KeyCode::KeyR,
            ElementState::Pressed,
            false,
            false
        ),
        Some(PauseMenuAction::RestartMission)
    );
    assert_eq!(session.game_state().mission_end(), 2);
    close(session)?;

    // Both window hosts restart from the incoming scene, without reapplying a save.
    let restart = start_story_grid(&story)?;
    let state = restart.gameplay_tick_state();
    assert_eq!(state.autodrom_race.checkpoints_passed, 0);
    assert!(!state.autodrom_race.finished);
    assert!(state.mission_scripts.mission_end_status.is_none());
    close(restart)
}
