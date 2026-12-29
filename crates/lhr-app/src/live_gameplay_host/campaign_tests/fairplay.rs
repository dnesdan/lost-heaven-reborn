//! Installation QA for both visits to the city. The race has its own test.
//! QA positioning shortens cross-city journeys only. The player still crosses
//! each sensor on foot or at the wheel of the stolen car.
#![forbid(unsafe_code)]

use super::*;
use lhr_engine::{
    actor_world::ActorWorld,
    ai_entity_core::{ENTITY_STATE_POLICE, ENTITY_SUB_POLICE_ACTION},
    door_actor::DoorMotionState,
    human_actor::HUMAN_ACTION_STEAL,
    indicators::{INDF_SYMBOL, INDF_THIEF, INDF_TIMER},
    mission_load_session::MissionScriptTickState,
    police_bulletin::POLICEACT_ARREST_FOOT,
    police_pursuit::PoliceTier,
    script_scheduler::ActorReferenceId,
};

const CITY: &str = "mise06-mesto";
const BAR: &str = "mise07-saliery";
const HOME: &str = "load do mise07-sara";
const THEFT: &str = "detector_subquest";
const PARK: &str = "detector_dovezlauto";
const GUARD: &str = "hlidac_parkoviste";
const OFFICER: &str = "polda_parkoviste";
const WATCH: &str = "detector_vidikradez";
const TO_TRACK: u32 = 6_960_001;
const STEAL_I: u32 = 1 << (b'I' - b'A');

fn world(s: &MissionLoadSession) -> &ActorWorld {
    &s.loader().unwrap().content.actors.world
}

fn vm(s: &MissionLoadSession) -> &MissionScriptTickState {
    &s.gameplay_tick_state().mission_scripts
}

fn check(s: &MissionLoadSession) -> Result<(), String> {
    check_vm(s)?;
    assert!(!s.gameplay_tick_state().combat.game_over && !s.campaign_failed());
    Ok(())
}

fn check_vm(s: &MissionLoadSession) -> Result<(), String> {
    let state = s.gameplay_tick_state();
    let scripts = vm(s);
    if scripts.mission_end_status.is_some()
        || !scripts.frontiers.is_empty()
        || scripts.global_init_frontier.is_some()
        || scripts.diagnostic_beeps != 0
    {
        return Err(format!(
            "{} tick {} init={:?} beeps={} game_over={} {}",
            state.active_mission_name,
            scripts.tick_count,
            scripts.global_init_frontier,
            scripts.diagnostic_beeps,
            state.combat.game_over,
            probe_state(s, &[])
        ));
    }
    assert!(s.manual_campaign_transition_target().is_none());
    assert!(!s.campaign_finished());
    Ok(())
}

fn wait(
    s: &mut MissionLoadSession,
    ready: impl Fn(&MissionLoadSession) -> bool,
) -> Result<(), String> {
    until(s, None, ready)
}

fn until(
    s: &mut MissionLoadSession,
    input: Option<GameplayInputState>,
    ready: impl Fn(&MissionLoadSession) -> bool,
) -> Result<(), String> {
    for _ in 0..1000 {
        check(s)?;
        if ready(s) {
            return Ok(());
        }
        if s.pending_mission_change().is_some() {
            break;
        }
        if let Some(keys) = &input {
            s.tick_gameplay(60, keys)?;
        } else {
            step(s, false)?;
        }
    }
    Err(format!(
        "at {:?}, objectives={:?}, {}",
        s.game_state().player_pos(),
        s.game_state().objectives(),
        probe_state(s, &["load autodrom", "compassoff", THEFT, PARK, HOME])
    ))
}

fn transition(
    s: &mut MissionLoadSession,
    target: &str,
    entry: Option<&str>,
    number: i32,
    speed: f32,
) -> Result<(), String> {
    wait(s, |s| s.pending_mission_change().is_some())?;
    let request = s.pending_mission_change().unwrap();
    assert!(s.game_state().mission_passed());
    assert_eq!(request.target(), target);
    assert_eq!(request.entry(), entry);
    assert_eq!(
        (request.mission_number(), request.speed_kmh()),
        (number, speed)
    );
    Ok(())
}

fn recording(s: &mut MissionLoadSession, name: &str) -> Result<(), String> {
    wait(s, |s| s.gameplay_tick_state().cutscene_host.is_playing())?;
    let host = &s.gameplay_tick_state().cutscene_host;
    assert_eq!(host.active_rep_name.as_deref(), Some(name));
    Ok(())
}

fn checkpoint(s: &MissionLoadSession, id: u32, full: bool) {
    let saves = &s.game_state().autosave_log().saves;
    let last = saves.last().expect("missing checkpoint");
    assert_eq!((last.head.mission_name_id, last.full), (id, full));
}

fn compass(s: &MissionLoadSession, name: &str) -> Result<(), String> {
    let id = scene_actor(s, name)?.0;
    let frame = world(s).state(id).unwrap().frame.unwrap();
    assert_eq!(vm(s).compass_target, Some(frame));
    Ok(())
}

fn walk(s: &mut MissionLoadSession, [x, _, z]: [f32; 3], reach: f32) -> Result<(), String> {
    for _ in 0..160 {
        check(s)?;
        if s.pending_mission_change().is_some() {
            return Ok(());
        }
        let [px, _, pz] = s.game_state().player_pos();
        let g = s.gameplay_tick_state();
        let yaw = (x - px).atan2(z - pz) - g.player_yaw - g.camera_yaw_offset;
        let turn = yaw.sin().atan2(yaw.cos());
        let facing = turn.abs() < MAX_MOUSE_LOOK_DELTA_RAD;
        let arrived = facing && (x - px).hypot(z - pz) < reach;
        let input = GameplayInputState {
            look_yaw_delta: turn.clamp(-MAX_MOUSE_LOOK_DELTA_RAD, MAX_MOUSE_LOOK_DELTA_RAD),
            forward: if facing && !arrived { 1.0 } else { 0.0 },
            sprint_or_handbrake: facing && !arrived,
            ..Default::default()
        };
        s.tick_gameplay(48, &input)?;
        if arrived {
            return check(s);
        }
    }
    Err(format!(
        "blocked at {:?} approaching {x}, {z}",
        s.game_state().player_pos()
    ))
}

// QA omits cross-city travel. Start outside the range and approach on foot.
fn approach_on_foot(
    s: &mut MissionLoadSession,
    name: &str,
    offset: [f32; 3],
    reach: f32,
) -> Result<(), String> {
    let (_, target @ [x, y, z]) = scene_actor(s, name)?;
    let [dx, dy, dz] = offset;
    assert!(s.gameplay_tick_state().in_car.is_none());
    assert!(s.apply_saved_player_pose([x + dx, y + dy, z + dz], (-dx).atan2(-dz)));
    walk(s, target, reach)
}

fn open_door(s: &mut MissionLoadSession, door: ActorReferenceId) -> Result<(), String> {
    let motion = |s: &MissionLoadSession| world(s).door(door).unwrap().motion_state();
    assert_eq!(motion(s), Some(DoorMotionState::Closed));
    step(s, true)?;
    assert_eq!(motion(s), Some(DoorMotionState::Opening));
    wait(s, |s| motion(s) == Some(DoorMotionState::Open))
}

fn leave_bar(s: &mut MissionLoadSession) -> Result<(), String> {
    recording(s, "record06a.rep")?;
    assert!(s.player_controls_locked()?);
    wait(s, |s| s.game_state().objectives() == [TO_TRACK])?;
    checkpoint(s, 5095, false);
    // Both doors swing into the route. Stay clear of each open leaf.
    let inner = scene_actor(s, "bar_door_ch1X")?.0;
    let (door, [x, y, z]) = scene_actor(s, "door_dvuX")?;
    walk(s, [x - 1.22, y, z - 5.65], 0.28)?;
    open_door(s, inner)?;
    walk(s, [x - 1.3, y, z - 2.8], 0.28)?;
    walk(s, [x - 0.55, y, z + 0.55], 0.28)?;
    open_door(s, door)?;
    walk(s, [x - 0.65, y, z + 0.7], 0.15)?;
    walk(s, [x + 1.9, y, z + 0.62], 0.28)?;
    walk(s, [x + 2.2, y, z + 6.45], 0.28)?;
    // Round the workshop and head south through the driveway.
    let (_, exit @ [x, y, z]) = scene_actor(s, "load do mise06-mesto")?;
    for dx in [-5.7, 0.] {
        walk(s, [x + dx, y, z + 24.8], 0.28)?;
    }
    assert!(s.pending_mission_change().is_none());
    walk(s, exit, 6.)?;
    transition(s, CITY, Some("load z mise06-saliery"), 0, 4.)
}

fn find_frank(s: &mut MissionLoadSession) -> Result<(), String> {
    wait(s, |s| s.game_state().timer_request().is_some())?;
    assert_eq!(s.game_state().objectives(), [TO_TRACK]);
    checkpoint(s, 5100, false);
    compass(s, "Frank")?;
    let timer = s.game_state().timer_request().unwrap();
    assert_eq!(
        (timer.hour, timer.minute, timer.second, timer.interval),
        (11, 35, 0, 300)
    );
    assert!(s.indicators().unwrap().is_shown(INDF_TIMER));
    approach_on_foot(s, "load autodrom", [14., 0., 4.], 5.)?;
    transition(s, TRACK, None, 0, -1.)?;
    assert!(s.game_state().timer_request().is_none() && vm(s).compass_target.is_none());
    assert!(!s.indicators().unwrap().is_shown(INDF_TIMER));
    Ok(())
}

// Dispose the active scene on input errors and failed assertions alike.
fn play(
    mut scene: MissionLoadSession,
    exercise: impl FnOnce(&mut MissionLoadSession) -> Result<(), String>,
) -> Result<MissionLoadSession, String> {
    use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
    match catch_unwind(AssertUnwindSafe(|| exercise(&mut scene))) {
        Ok(Ok(())) => Ok(scene),
        Ok(Err(why)) => {
            close(scene)?;
            Err(why)
        }
        Err(panic) => {
            close(scene)?;
            resume_unwind(panic)
        }
    }
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with the original Fairplay scenes"]
fn installed_campaign_vm_walks_from_salieri_to_the_fairplay_prelude() -> Result<(), String> {
    let bar = play(boot("mise06-saliery", None)?, leave_bar)?;
    let city = play(follow(bar, CITY)?, find_frank)?;
    let track = play(follow(city, TRACK)?, |s| {
        recording(s, "record06b.rep")?;
        checkpoint(s, 5105, false);
        assert!(s.gameplay_tick_state().story_race());
        Ok(())
    })?;
    close(track)
}

fn find_lucas(s: &mut MissionLoadSession) -> Result<(), String> {
    let exit = scene_actor(s, HOME)?.0;
    wait(s, |s| {
        s.game_state().objectives() == [6_960_002] && vm(s).compass_target.is_some()
    })?;
    checkpoint(s, 5110, false);
    compass(s, "compassoff")?;
    assert!(s.game_state().timer_request().is_none() && !vm(s).is_waiting_for_use(exit));
    let before = s.garage_roster().steal_cars;
    assert_eq!(before & STEAL_I, 0);
    approach_on_foot(s, "compassoff", [-27., 0., 0.], 22.5)?;
    recording(s, "record06d.rep")?;
    assert!(s.player_controls_locked()?);
    wait(s, |s| s.game_state().objectives() == [6_960_003])?;
    checkpoint(s, 5115, true);
    compass(s, THEFT)?;
    assert!(vm(s).is_waiting_for_use(exit) && vm(s).console_text_ids.contains(&3455));
    assert_eq!(s.garage_roster().steal_cars, before | STEAL_I);
    Ok(())
}

#[derive(Clone, Copy)]
enum Witness {
    Guard,
    Officer,
}

fn begin_lockpick(
    s: &mut MissionLoadSession,
    witness: Option<Witness>,
) -> Result<ActorReferenceId, String> {
    let (car, [car_x, _, _]) = scene_actor(s, "subquest_car")?;
    let model = world(s).car(car).unwrap().model_name().unwrap();
    assert!(model.eq_ignore_ascii_case(b"CAD_PHAETON"));
    let guard = scene_actor(s, GUARD)?.0;
    let officer = scene_actor(s, OFFICER)?.0;
    // The guard walks east, the officer west. Approach from the side
    // facing the witness while the two patrols are still converging.
    until(s, Some(GameplayInputState::default()), |s| {
        let dx = |id| world(s).state(id).unwrap().pos()[0] - car_x;
        match witness {
            Some(Witness::Guard) => (-15.0..-10.0).contains(&dx(guard)),
            Some(Witness::Officer) => dx(officer) < 16.5 && dx(guard) > 8.,
            // A clean theft also requires the patrols to pass each other.
            None => dx(guard) > 20. && dx(officer) < -22.,
        }
    })
    .map_err(|why| {
        let patrol = [guard, officer].map(|id| {
            let ai = world(s).inspect_entity(id)?.game_init_state();
            Some((
                world(s).state(id).ok()?.pos(),
                ai.walk_target,
                ai.walk_retry_time,
            ))
        });
        format!("waiting for guard and officer (position, target, retry ms) {patrol:?}, {why}")
    })?;
    assert_eq!(world(s).car(car).unwrap().must_steal(), Some(true));
    let side = if matches!(witness, Some(Witness::Officer)) {
        7.
    } else {
        -7.
    };
    approach_on_foot(s, THEFT, [side, -0.6, 0.], 2.)?;
    wait(s, |s| vm(s).compass_target.is_none())?;
    assert!(s.ai_manager().police.actions().is_empty());
    assert_eq!(
        s.gameplay_tick_state().police_tier(),
        PoliceTier::Clear.as_u8()
    );
    step(s, true)?;
    let action = s
        .gameplay_tick_state()
        .lockpick
        .ok_or("no lockpick action")?;
    assert_eq!((action.car_actor, action.duration_ms), (car, 6000));
    assert!(s.indicators().unwrap().is_shown(INDF_THIEF));
    Ok(car)
}

fn return_car(s: &mut MissionLoadSession) -> Result<(), String> {
    let car = begin_lockpick(s, None)?;
    let model = world(s).car(car).unwrap().model_name().unwrap();
    let index = s.car_database().get_idx_by_model(model);
    assert_eq!(s.car_database().get_car(index).steal_mask, STEAL_I);
    let found = scene_actor(s, THEFT)?.0;
    let taken = |s: &MissionLoadSession| world(s).detector_signal(found).unwrap();
    let patrol = [scene_actor(s, GUARD)?.0, scene_actor(s, OFFICER)?.0];
    until(s, Some(GameplayInputState::default()), |s| {
        // Stay outside the sighting detector's 20 m range for the whole pick.
        let [x, _, z] = s.game_state().player_pos();
        for id in patrol {
            let [px, _, pz] = world(s).state(id).unwrap().pos();
            assert!((x - px).hypot(z - pz) > 20.);
        }
        s.gameplay_tick_state().lockpick.is_none()
    })?;
    assert_eq!(world(s).car(car).unwrap().must_steal(), Some(false));
    assert!(!s.indicators().unwrap().is_shown(INDF_THIEF));
    assert!(s.ai_manager().police.actions().is_empty());
    assert!(s.gameplay_tick_state().in_car.is_none() && !taken(s));
    assert!(s.load_save_progress().last_stolen.is_none());
    step(s, true)?;
    assert_eq!(s.gameplay_tick_state().in_car, Some(car));
    assert!(s.load_save_progress().last_stolen.is_some());
    wait(s, taken)?;
    assert_eq!(s.game_state().objectives(), [3_960_002]);
    compass(s, HOME)?;
    park_in_yard(s)?;
    assert_eq!(s.gameplay_tick_state().in_car, Some(car));
    assert_eq!(s.gameplay_tick_state().combat.car_health, 100.);
    step(s, true)?;
    assert!(s.gameplay_tick_state().in_car.is_none());
    let (_, [x, y, z]) = scene_actor(s, PARK)?;
    walk(s, [x, y, z + 6.8], 0.3)?;
    let (_, door @ [x, y, z]) = scene_actor(s, HOME)?;
    walk(s, [x + 3.2, y, z], 0.22)?;
    walk(s, door, 1.4)?;
    assert!(s.garage_summary().is_none() && s.pending_mission_change().is_none());
    let race_cars = s.garage_roster().race_cars | s.car_database().get_car(index).race_cars;
    step(s, true)?;
    transition(s, BAR, None, 0, -1.)?;
    assert_eq!(s.garage_roster().race_cars, race_cars);
    confirm_garage(s, index)
}

fn park_in_yard(s: &mut MissionLoadSession) -> Result<(), String> {
    let (sensor, [x, y, z]) = scene_actor(s, PARK)?;
    let delivered = |s: &MissionLoadSession| world(s).detector_signal(sensor).unwrap();
    assert!(!delivered(s));
    // QA resumes on the street, outside the 30 m delivery sensor. Drive
    // through the gate and stop in the yard, still in the same car.
    assert!(s.apply_saved_player_pose([x + 10., y, z - 31.], 0.));
    let gas = GameplayInputState {
        forward: 1.,
        ..Default::default()
    };
    until(s, Some(gas), |s| s.game_state().player_pos()[2] >= z + 2.5)?;
    let brake = GameplayInputState {
        handbrake: true,
        ..Default::default()
    };
    until(s, Some(brake), |s| {
        s.gameplay_tick_state().car_speed_mps == 0.
    })?;
    wait(s, delivered)
}

fn confirm_garage(s: &mut MissionLoadSession, index: u32) -> Result<(), String> {
    let changes = s.garage_summary().ok_or("missing garage summary")?;
    assert_eq!(changes.added.len(), 1);
    let added = changes.added[0];
    assert_eq!(added & lhr_engine::car_database::CAR_INDEX_MASK, index);
    assert!(!s.garage_roster().shown_cars.contains(&added));
    let mut ui = script_menu::MenuController::default();
    ui.refresh(s);
    assert!(ui.is_open() && changes.removed.is_empty());
    let name = String::from_utf8_lossy(s.car_database().get_car_name(added));
    let menu = ui.overlay(s, None)?;
    assert_eq!(menu.items.len(), 1);
    assert!(!name.is_empty() && menu.items[0].ends_with(name.as_ref()));
    ui.handle_key(s, KeyCode::Enter, ElementState::Pressed, false, false)?;
    assert!(!ui.is_open() && s.garage_summary().is_none());
    let garage = s.garage_roster();
    assert!(garage.cars.contains(&added) && s.load_save_progress().last_stolen.is_none());
    assert_eq!(garage.steal_cars & STEAL_I, STEAL_I);
    assert_eq!(garage.cars, garage.shown_cars);
    Ok(())
}

fn visit_lucas() -> Result<MissionLoadSession, String> {
    let party = play(boot("mise06-oslava", None)?, |s| {
        recording(s, "record06c.rep")?;
        assert!(s.player_controls_locked()?);
        transition(s, CITY, Some("placement_2load"), 1, -1.)
    })?;
    play(follow(party, CITY)?, find_lucas)
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with Fairplay and the next chapter"]
fn installed_campaign_vm_brings_the_phaeton_home_after_fairplay() -> Result<(), String> {
    let city = play(visit_lucas()?, return_car)?;
    let garage = city.garage_roster();
    let next = play(follow(city, BAR)?, |s| {
        assert_eq!(s.garage_roster(), garage);
        assert!(s.garage_summary().is_none());
        recording(s, "record07a.rep")?;
        checkpoint(s, 5125, false);
        transition(s, "mise07-sara", None, 0, -1.)
    })?;
    close(next)
}

fn check_arrest_orders(
    s: &MissionLoadSession,
    player: ActorReferenceId,
    witness: Witness,
) -> Result<(), String> {
    // Each branch sends both orders. The two END instructions in the original
    // detector distinguish the guard's sighting from the officer's.
    let watch = scene_actor(s, WATCH)?.0;
    let detector = world(s).inspect_detector(watch).unwrap();
    let pc = detector
        .program()
        .unwrap()
        .runtime()
        .unwrap()
        .fields
        .program_counter();
    let expected = match witness {
        Witness::Guard => 16,
        Witness::Officer => 26,
    };
    assert_eq!(pc, expected);

    let patrol = [scene_actor(s, GUARD)?.0, scene_actor(s, OFFICER)?.0];
    let group = s
        .ai_manager()
        .groups
        .groups()
        .iter()
        .find(|g| {
            patrol
                .iter()
                .all(|&id| g.members.iter().any(|m| m.entity == id))
        })
        .ok_or("officers do not share a group")?;
    let actions = s.ai_manager().police.actions();
    assert_eq!(actions.len(), 2);
    for id in patrol {
        let ai = world(s).inspect_entity(id).unwrap().game_init_state();
        assert_eq!(ai.group_id, group.id);
        assert_eq!(
            (ai.ai_state, ai.ai_substate),
            (ENTITY_STATE_POLICE, ENTITY_SUB_POLICE_ACTION)
        );
        let action = actions
            .iter()
            .find(|a| a.id == ai.police_action_id)
            .ok_or("missing officer assignment")?;
        assert_eq!(action.members, [id]);
        assert_eq!(
            (action.suspect, action.state),
            (Some(player), POLICEACT_ARREST_FOOT)
        );
    }
    Ok(())
}

fn witnessed_theft(witness: Witness) -> Result<(), String> {
    let city = play(visit_lucas()?, |s| {
        let car = begin_lockpick(s, Some(witness))?;
        until(s, Some(GameplayInputState::default()), |s| {
            s.ai_manager().police.actions().len() >= 2 || s.gameplay_tick_state().lockpick.is_none()
        })?;
        let state = s.gameplay_tick_state();
        let pick = state.lockpick.ok_or("no arrest order during lockpicking")?;
        let player = s.player_select().unwrap().player.unwrap();
        let human = world(s).human(player).unwrap();
        assert_eq!(human.action_state(), HUMAN_ACTION_STEAL);
        assert_eq!(human.runtime.stealing_car, Some(car));
        assert_eq!((pick.player_actor, pick.car_actor), (player, car));
        assert!(pick.elapsed_ms > 0 && pick.elapsed_ms < pick.duration_ms);
        check_arrest_orders(s, player, witness)?;
        let hud = s.indicators().unwrap();
        assert!(hud.is_shown(INDF_SYMBOL) && hud.is_shown(INDF_THIEF));
        assert_eq!(hud.symbol().0, 2);
        assert_eq!(state.police_tier(), PoliceTier::Arrest.as_u8());
        assert_eq!(state.police_arrest_progress(), 0.);
        await_arrest(s, car)
    })?;
    close(city)
}

// Stand still and let the host's on-foot pursuit and surrender meter run.
fn await_arrest(s: &mut MissionLoadSession, car: ActorReferenceId) -> Result<(), String> {
    let mut filling = false;
    for _ in 0..250 {
        check_vm(s)?;
        let state = s.gameplay_tick_state();
        assert!(state.in_car.is_none() && s.pending_mission_change().is_none());
        let progress = state.police_arrest_progress();
        if state.is_busted() {
            assert!(filling && progress == 1.);
            assert!(
                state.combat.game_over && state.combat.player_health > 0 && s.campaign_failed()
            );
            assert!(s.requires_scene_retry() && !can_save_session(s));
            assert_eq!(world(s).car(car).unwrap().must_steal(), Some(true));
            assert!(s.load_save_progress().last_stolen.is_none() && s.garage_summary().is_none());
            assert_eq!(s.game_state().objectives(), [6_960_003]);
            return Ok(());
        }
        assert!(!state.combat.game_over && !s.campaign_failed());
        filling |= progress > 0. && progress < 1.;
        s.tick_gameplay(60, &GameplayInputState::default())?;
    }
    Err(format!(
        "no arrest, {}",
        probe_state(s, &[WATCH, GUARD, OFFICER])
    ))
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with the original Fairplay scenes"]
fn installed_campaign_vm_guard_sees_phaeton_lockpicking() -> Result<(), String> {
    witnessed_theft(Witness::Guard)
}

#[test]
#[ignore = "requires LHR_GAME_ROOT with the original Fairplay scenes"]
fn installed_campaign_vm_officer_sees_phaeton_lockpicking() -> Result<(), String> {
    witnessed_theft(Witness::Officer)
}
