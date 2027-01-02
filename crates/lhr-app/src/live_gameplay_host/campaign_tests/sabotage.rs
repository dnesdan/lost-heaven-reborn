//! Chapter 5 (*Fairplay — Sabotáž*) full campaign playthrough QA:
//! `MISE05-SALIERY` -> `mise05-mesto` -> `mise06-saliery`.
#![forbid(unsafe_code)]

use super::*;

const STEP_MS: u32 = 33;

fn check_scripts(s: &MissionLoadSession, allow_saliery_typo: bool) -> Result<(), String> {
    let g = s.gameplay_tick_state();
    let vm = &g.mission_scripts;
    let bad_frontier = vm.frontiers.iter().any(|f| {
        !(allow_saliery_typo
            && f.stage == lhr_engine::original_program::RuntimeStage::CompileInterrupted
            && f.actor.identity() == 54)
    });
    if vm.global_init_frontier.is_some()
        || bad_frontier
        || vm.mission_end_status.is_some()
        || g.combat.game_over
    {
        return Err(format!(
            "tick {} init={:?} errors={:?} end={:?} game_over={}",
            vm.tick_count,
            vm.global_init_frontier,
            vm.frontiers,
            vm.mission_end_status,
            g.combat.game_over
        ));
    }
    Ok(())
}

fn step_ms(s: &mut MissionLoadSession, dt_ms: u32, interact: bool) -> Result<(), String> {
    if s.gameplay_tick_state().cutscene_host.is_playing() {
        s.skip_active_cutscene();
    }
    s.tick_gameplay(
        dt_ms,
        &GameplayInputState {
            enter_exit_car_pressed: interact,
            ..Default::default()
        },
    )?;
    Ok(())
}

fn human_owner(
    s: &MissionLoadSession,
    name: &str,
) -> Result<Option<lhr_engine::script_scheduler::ActorReferenceId>, String> {
    let (actor, _) = scene_actor(s, name)?;
    let world = &s.loader().unwrap().content.actors.world;
    world
        .human_car(actor)
        .map_err(|e| format!("{name} human_car failed: {e:?}"))?
        .ok_or_else(|| format!("{name} is not a human actor"))
}

fn move_car_and_stop(
    s: &mut MissionLoadSession,
    pos: [f32; 3],
    allow_saliery_typo: bool,
) -> Result<(), String> {
    assert!(
        s.gameplay_tick_state().in_car.is_some(),
        "expected player to be in car before moving to {pos:?}"
    );
    assert!(
        s.apply_saved_player_pose(pos, 0.0),
        "failed to place player car at {pos:?}"
    );
    for _ in 0..25 {
        if s.gameplay_tick_state().cutscene_host.is_playing() {
            s.skip_active_cutscene();
        }
        s.tick_gameplay(
            STEP_MS,
            &GameplayInputState {
                sprint_or_handbrake: true,
                ..Default::default()
            },
        )?;
        check_scripts(s, allow_saliery_typo)?;
    }
    Ok(())
}

#[test]
#[ignore = "requires LHR_GAME_ROOT and an optimized build"]
fn installed_campaign_chapter_05_fairplay_sabotage_full_playthrough() -> Result<(), String> {
    // 1. MISE05-SALIERY: briefing `record05a.rep` -> Ralph lesson on `chevrolet`
    //    -> lockpick & board `chevrolet` -> `detector_loadmesto` -> `mise05-mesto`.
    let mut s = boot("MISE05-SALIERY", None)?;
    let mut saw_intro = false;
    for _ in 0..320 {
        if s.gameplay_tick_state()
            .cutscene_host
            .active_rep_name
            .as_deref()
            .is_some_and(|n| n.eq_ignore_ascii_case("record05a.rep"))
        {
            saw_intro = true;
        }
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s, true)?;
        if saw_intro
            && !s.gameplay_tick_state().cutscene_host.is_playing()
            && !s.player_controls_locked().unwrap_or(true)
            && s.game_state().objectives().contains(&5_960_004)
        {
            break;
        }
    }
    assert!(saw_intro && s.game_state().objectives().contains(&5_960_004));
    eprintln!("[Ch5] MISE05-SALIERY: briefing complete (obj 5960004)");

    // Approach detector_ralph to trigger Ralph's 2-part Chevrolet lesson.
    let (ralph, _) = scene_actor(&s, "Ralph")?;
    let (_, det_ralph_pos) = scene_actor(&s, "detector_ralph")?;
    assert!(s.apply_saved_player_pose(det_ralph_pos, 0.0));
    for _ in 0..4800 {
        let locked = s.player_controls_locked().unwrap_or(false);
        let dialog = s.gameplay_tick_state().cutscene_host.dialog_active;
        if s.game_state().objectives().contains(&5_960_001) && !locked && !dialog {
            break;
        }
        if !locked && !dialog {
            let world = &s.loader().unwrap().content.actors.world;
            let rpos = world.state(ralph).unwrap().pos();
            let ppos = s.game_state().player_pos();
            if (rpos[0] - ppos[0]).hypot(rpos[2] - ppos[2]) > 2.2 {
                assert!(s.apply_saved_player_pose([rpos[0] + 1.0, rpos[1], rpos[2] + 1.2], 0.0));
            }
        }
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s, true)?;
    }
    assert!(
        s.game_state().objectives().contains(&5_960_001),
        "Ralph lesson did not complete in MISE05-SALIERY: {} locked={:?} dialog={} rpos={:?} ppos={:?} objs={:?}",
        probe_state(&s, &["Ralph", "detector_ralph", "detector_loadmesto"]),
        s.player_controls_locked(),
        s.gameplay_tick_state().cutscene_host.dialog_active,
        s.loader().unwrap().content.actors.world.state(ralph).unwrap().pos(),
        s.game_state().player_pos(),
        s.game_state().objectives()
    );
    eprintln!("[Ch5] MISE05-SALIERY: Ralph Chevrolet lesson done (obj 5960001)");

    // Lockpick & enter `chevrolet`
    let (chevy_actor, chevy_pos) = scene_actor(&s, "chevrolet")?;
    assert!(s.apply_saved_player_pose([chevy_pos[0], chevy_pos[1], chevy_pos[2] - 1.0], 0.0));
    step_ms(&mut s, STEP_MS, false)?;
    step_ms(&mut s, STEP_MS, true)?;
    for _ in 0..320 {
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s, true)?;
        if s.gameplay_tick_state().in_car.is_some() {
            break;
        }
        if s.gameplay_tick_state().lockpick.is_none()
            && s.loader()
                .unwrap()
                .content
                .actors
                .world
                .car(chevy_actor)
                .unwrap()
                .must_steal()
                == Some(false)
        {
            step_ms(&mut s, STEP_MS, true)?;
        }
    }
    assert!(
        s.gameplay_tick_state().in_car.is_some(),
        "Tommy did not enter chevrolet in MISE05-SALIERY"
    );
    let (_, load_mesto_pos) = scene_actor(&s, "detector_loadmesto")?;
    move_car_and_stop(&mut s, load_mesto_pos, true)?;
    await_request(&mut s, 300)?;
    let mut s = follow(s, "mise05-mesto")?;
    eprintln!("[Ch5] Transitioned to mise05-mesto");

    // 2. mise05-mesto: drive to Bobby (`detector_hlidac`), talk to Bobby, drive Bobby to
    //    autodrom garage (`detector_autodrom`), trigger `detector_auto` (obj 5960002),
    //    drive `alfa2` to Bertone (`detector_bertone`, obj 5960003), return `alfa2` to
    //    `detector_formula` (obj 5960005), return to Salieri (`detector_konecmise`) -> `mise06-saliery`.
    // Give HlidacBob time (~10s, as in normal driving from Salieri's bar) to sit down
    // and enter `{ down label 101 }` before arriving at `detector_hlidac`.
    for _ in 0..300 {
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s, false)?;
    }
    assert!(s.game_state().objectives().contains(&5_960_001));

    // Drive to `detector_hlidac`
    let (_, hlidac_pos) = scene_actor(&s, "detector_hlidac")?;
    move_car_and_stop(&mut s, hlidac_pos, false)?;

    // Wait for HlidacBob to stand up and walk out to the gate, then interact (`use_ab`)
    for _ in 0..600 {
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s, false)?;
    }
    // Exit car to talk to Bob, then re-enter car so Bob boards as passenger.
    for _ in 0..20 {
        if s.gameplay_tick_state().in_car.is_none() {
            break;
        }
        step_ms(&mut s, STEP_MS, true)?;
        check_scripts(&s, false)?;
    }
    assert!(s.gameplay_tick_state().in_car.is_none());
    let (nedovol, _) = scene_actor(&s, "nedovol_odjet")?;
    for _ in 0..10 {
        let (_, bob_pos) = scene_actor(&s, "HlidacBob")?;
        assert!(s.apply_saved_player_pose([bob_pos[0], bob_pos[1], bob_pos[2] - 0.8], 0.0));
        step_ms(&mut s, STEP_MS, false)?;
        step_ms(&mut s, STEP_MS, true)?;
        for _ in 0..15 {
            step_ms(&mut s, STEP_MS, false)?;
            check_scripts(&s, false)?;
        }
        if s.loader()
            .unwrap()
            .content
            .actors
            .world
            .state(nedovol)
            .unwrap()
            .act_state()
            == lhr_engine::actor_world::ACTSTATE_ACTIVE
        {
            break;
        }
    }
    assert_eq!(
        s.loader()
            .unwrap()
            .content
            .actors
            .world
            .state(nedovol)
            .unwrap()
            .act_state(),
        lhr_engine::actor_world::ACTSTATE_ACTIVE,
        "use_ab did not trigger HlidacBob: probe={}",
        probe_state(&s, &["HlidacBob", "detector_hlidac", "nedovol_odjet"])
    );
    eprintln!("[Ch5] mise05-mesto: triggered HlidacBob dialog");
    // Re-enter Tommy's car (`chevrolet` / carried car)
    let (_, chevy_pos) = scene_actor(&s, "chevrolet")?;
    assert!(s.apply_saved_player_pose([chevy_pos[0] + 1.0, chevy_pos[1], chevy_pos[2]], 0.0));
    for _ in 0..20 {
        step_ms(&mut s, STEP_MS, true)?;
        check_scripts(&s, false)?;
        if s.gameplay_tick_state().in_car.is_some() {
            break;
        }
    }
    assert!(s.gameplay_tick_state().in_car.is_some());
    let tommy_car = human_owner(&s, "Tommy")?;
    // Wait for Bob to open the barrier and board Tommy's car.
    for _ in 0..2400 {
        if s.gameplay_tick_state().cutscene_host.is_playing() {
            s.skip_active_cutscene();
        }
        s.tick_gameplay(
            STEP_MS,
            &GameplayInputState {
                sprint_or_handbrake: true,
                ..Default::default()
            },
        )?;
        check_scripts(&s, false)?;
        if human_owner(&s, "HlidacBob")? == tommy_car {
            break;
        }
    }
    assert_eq!(
        human_owner(&s, "HlidacBob")?,
        tommy_car,
        "HlidacBob did not board Tommy's car: bob_pos={:?} probe={}",
        scene_actor(&s, "HlidacBob")?.1,
        probe_state(&s, &["HlidacBob", "detector_hlidac", "detector_autodrom"])
    );
    eprintln!("[Ch5] mise05-mesto: HlidacBob boarded Tommy's car");

    // Drive to `detector_autodrom` and stop so Bob unlocks the garage and activates `detector_auto`.
    let (_, autodrom_pos) = scene_actor(&s, "detector_autodrom")?;
    move_car_and_stop(&mut s, autodrom_pos, false)?;
    for _ in 0..2400 {
        if s.gameplay_tick_state().cutscene_host.is_playing() {
            s.skip_active_cutscene();
        }
        s.tick_gameplay(
            STEP_MS,
            &GameplayInputState {
                sprint_or_handbrake: true,
                ..Default::default()
            },
        )?;
        check_scripts(&s, false)?;
        let (det_auto, _) = scene_actor(&s, "detector_auto")?;
        if s.loader()
            .unwrap()
            .content
            .actors
            .world
            .state(det_auto)
            .unwrap()
            .act_state()
            == lhr_engine::actor_world::ACTSTATE_ACTIVE
        {
            break;
        }
    }
    // Exit car and step into `detector_auto` to trigger Bob's garage dialog (`event 203`).
    visit_sensor(&mut s, "detector_auto", false)?;
    for _ in 0..2400 {
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s, false)?;
        if s.game_state().objectives().contains(&5_960_002)
            && !s.player_controls_locked().unwrap_or(true)
            && !s.gameplay_tick_state().cutscene_host.dialog_active
        {
            break;
        }
    }
    assert!(
        s.game_state().objectives().contains(&5_960_002),
        "detector_auto did not advance to obj 5960002: {}",
        probe_state(&s, &["HlidacBob", "detector_auto", "detector_bertone"])
    );
    eprintln!("[Ch5] mise05-mesto: race car unlocked (obj 5960002)");

    // Board `alfa2` (the race car) and drive to `detector_bertone` -> `record05b.rep` -> obj 5960003.
    let (alfa_actor, alfa_pos) = scene_actor(&s, "alfa2")?;
    assert!(s.apply_saved_player_pose([alfa_pos[0] + 1.0, alfa_pos[1], alfa_pos[2]], 0.0));
    for _ in 0..30 {
        step_ms(&mut s, STEP_MS, true)?;
        check_scripts(&s, false)?;
        if s.gameplay_tick_state().in_car == Some(alfa_actor) {
            break;
        }
    }
    assert_eq!(
        s.gameplay_tick_state().in_car,
        Some(alfa_actor),
        "Tommy did not board alfa2"
    );
    let (_, bertone_pos) = scene_actor(&s, "detector_bertone")?;
    move_car_and_stop(&mut s, bertone_pos, false)?;
    for _ in 0..600 {
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s, false)?;
        if s.game_state().objectives().contains(&5_960_003)
            && !s.player_controls_locked().unwrap_or(true)
            && !s.gameplay_tick_state().cutscene_host.is_playing()
        {
            break;
        }
    }
    assert!(
        s.game_state().objectives().contains(&5_960_003),
        "detector_bertone did not advance to obj 5960003: {}",
        probe_state(&s, &["detector_bertone", "detector_formula"])
    );
    eprintln!("[Ch5] mise05-mesto: Bertone sabotaged alfa2 (obj 5960003)");

    // Drive `alfa2` back to `detector_formula` -> Bob's outro dialog (`event 204`) -> obj 5960005.
    let (_, formula_pos) = scene_actor(&s, "detector_formula")?;
    move_car_and_stop(&mut s, formula_pos, false)?;
    for _ in 0..3000 {
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s, false)?;
        if s.game_state().objectives().contains(&5_960_005)
            && !s.player_controls_locked().unwrap_or(true)
            && !s.gameplay_tick_state().cutscene_host.dialog_active
        {
            break;
        }
    }
    assert!(
        s.game_state().objectives().contains(&5_960_005),
        "detector_formula did not advance to obj 5960005: {}",
        probe_state(&s, &["detector_formula", "HlidacBob", "detector_konecmise"])
    );
    eprintln!("[Ch5] mise05-mesto: returned sabotaged alfa2 (obj 5960005)");

    // Return to Salieri's bar (`detector_konecmise`, use_key=true) -> `garage_show` -> `mise06-saliery`.
    visit_sensor(&mut s, "detector_konecmise", true)?;
    for _ in 0..600 {
        if s.pending_mission_change().is_some() {
            break;
        }
        if s.garage_summary().is_some() {
            let mut ui = script_menu::MenuController::default();
            ui.refresh(&mut s);
            if ui.is_open() {
                ui.handle_key(&mut s, KeyCode::Enter, ElementState::Pressed, false, false)?;
            }
        }
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s, false)?;
    }
    assert!(
        s.pending_mission_change().is_some(),
        "mise05-mesto did not request mise06-saliery: {}",
        probe_state(&s, &["detector_konecmise", "detector_konecmise2"])
    );
    let mut s = follow(s, "mise06-saliery")?;
    for _ in 0..16 {
        step_ms(&mut s, STEP_MS, false)?;
    }
    eprintln!("[Ch5] Transitioned to mise06-saliery!");
    close(s)
}
