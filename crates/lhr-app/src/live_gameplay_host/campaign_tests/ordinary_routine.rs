//! Chapter 4 (*Běžná rutina* / Ordinary Routine) full campaign playthrough QA:
//! `MISE04-SALIERY` -> `mise04-mesto` -> `MISE04-MOTOREST` -> `mise04-krajina` -> `intermezzo02`.
#![forbid(unsafe_code)]

use super::*;

const STEP_MS: u32 = 33;

fn check_scripts(s: &MissionLoadSession) -> Result<(), String> {
    let g = s.gameplay_tick_state();
    let vm = &g.mission_scripts;
    if vm.global_init_frontier.is_some()
        || !vm.frontiers.is_empty()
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

fn actor_energy(s: &MissionLoadSession, name: &str) -> Result<f32, String> {
    let (actor, _) = scene_actor(s, name)?;
    let world = &s.loader().unwrap().content.actors.world;
    let prop = world
        .human_property(actor, lhr_engine::human_actor::HUMAN_PROPERTY_ENERGY)
        .map_err(|e| format!("{name} has no energy property: {e:?}"))?
        .ok_or_else(|| format!("{name} energy property returned None"))?;
    Ok(prop.current)
}

fn detector_signal(s: &MissionLoadSession, name: &str) -> Result<bool, String> {
    let (actor, _) = scene_actor(s, name)?;
    let world = &s.loader().unwrap().content.actors.world;
    let det = world
        .detector(actor)
        .map_err(|e| format!("{name} is not a detector: {e:?}"))?;
    Ok(det.signal)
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

fn move_car_and_stop(s: &mut MissionLoadSession, pos: [f32; 3]) -> Result<(), String> {
    assert!(
        s.gameplay_tick_state().in_car.is_some(),
        "expected player to be in car before moving to {pos:?}"
    );
    assert!(
        s.apply_saved_player_pose(pos, 0.0),
        "failed to place player car at {pos:?}"
    );
    for _ in 0..20 {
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
        check_scripts(s)?;
    }
    Ok(())
}

fn actor_world_pos(s: &MissionLoadSession, name: &str) -> Result<[f32; 3], String> {
    let (actor, fallback) = scene_actor(s, name)?;
    let world = &s.loader().unwrap().content.actors.world;
    if let Some(frame_ref) = world.state(actor).ok().and_then(|st| st.frame) {
        if let Ok(st) = s.arena().state(FrameKey(frame_ref.identity())) {
            let m = st.world;
            return Ok([m.elements[12], m.elements[13], m.elements[14]]);
        }
    }
    Ok(fallback)
}

fn eliminate_enemy_with_gunfire(s: &mut MissionLoadSession, name: &str) -> Result<(), String> {
    if actor_energy(s, name)? <= 0.0 {
        return Ok(());
    }
    if s.gameplay_tick_state().in_car.is_some() {
        step_ms(s, STEP_MS, true)?;
    }
    // Try cardinal standpoints around the target; if 3 shots from one side do
    // not reduce enemy energy (wall/cover in the way), immediately try the next side.
    // Repeat up to 4 rounds for high-HP / moving targets (like GodzMan10 or Enemy in car).
    let initial_pos = s.game_state().player_pos();
    for _round in 0..4 {
        for (dx, dz) in [
            (0.0_f32, 0.0_f32),
            (0.0, -2.0),
            (0.0, 2.0),
            (2.0, 0.0),
            (-2.0, 0.0),
            (0.0, -3.2),
            (0.0, 3.2),
            (3.2, 0.0),
            (-3.2, 0.0),
        ] {
            let target_pos = actor_world_pos(s, name)?;
            let stand = if dx == 0.0 && dz == 0.0 {
                initial_pos
            } else {
                [target_pos[0] + dx, target_pos[1], target_pos[2] + dz]
            };
            let yaw = (target_pos[0] - stand[0]).atan2(target_pos[2] - stand[2]);
            assert!(s.apply_saved_player_pose(stand, yaw));
            s.restore_player_lives(100, 100);
            for _ in 0..2 {
                s.tick_gameplay(16, &GameplayInputState::default())?;
            }
            let start_shots = s.gameplay_tick_state().combat.shots_fired;
            let start_energy = actor_energy(s, name)?;
            for _ in 0..160 {
                let energy = actor_energy(s, name)?;
                if energy <= 0.0 {
                    // Loot dropped ammo from the defeated gangster (especially Enemy08K's 50/50 Thompson).
                    let (mag, res) = player_ammo(s);
                    if name == "Enemy08K" || (mag as i32) + res < 30 {
                        let drop_pos = actor_world_pos(s, name)?;
                        assert!(s.apply_saved_player_pose(drop_pos, 0.0));
                        for _ in 0..15 {
                            step_ms(s, 16, false)?;
                        }
                        step_ms(s, 16, true)?;
                        step_ms(s, 16, false)?;
                    }
                    return Ok(());
                }
                if s.gameplay_tick_state().combat.shots_fired >= start_shots + 2
                    && (energy - start_energy).abs() < 0.01
                {
                    break;
                }
                let cur_target = actor_world_pos(s, name)?;
                let feet = s.game_state().player_pos();
                let dist = (cur_target[0] - feet[0]).hypot(cur_target[2] - feet[2]);
                if dist < 0.8 || dist > 14.0 {
                    break;
                }
                let mut input = point_at(s, feet, cur_target, 1.55);
                let (mag, reserve) = player_ammo(s);
                if mag == 0 && reserve > 0 {
                    input.reload_weapon = true;
                    input.fire_weapon = false;
                } else if mag == 0 && reserve == 0 {
                    input.cycle_weapon_delta = 1;
                    input.fire_weapon = false;
                }
                s.tick_gameplay(16, &input)?;
                check_scripts(s)?;
            }
        }
    }
    Err(format!(
        "failed to eliminate {name}, remaining energy={} ammo={:?} shots={} hits={} ray={:?}",
        actor_energy(s, name)?,
        player_ammo(s),
        s.gameplay_tick_state().combat.shots_fired,
        s.gameplay_tick_state().combat.hits_landed,
        s.gameplay_tick_state().camera_ray(),
    ))
}

#[test]
#[ignore = "requires LHR_GAME_ROOT and an optimized build"]
fn installed_campaign_chapter_04_ordinary_routine_full_playthrough() -> Result<(), String> {
    // 1. MISE04-SALIERY: briefing, Vincenzo, Ralph, board FordA with Sam & Paulie -> mise04-mesto.
    let mut s = boot("MISE04-SALIERY", None)?;
    for _ in 0..140 {
        step_ms(&mut s, 16, false)?;
        check_scripts(&s)?;
        if [4_960_011, 4_960_012, 4_960_013]
            .iter()
            .all(|o| s.game_state().objectives().contains(o))
            && !s.player_controls_locked().unwrap_or(true)
        {
            break;
        }
    }
    assert!(s.game_state().objectives().contains(&4_960_011));
    assert!(s.game_state().objectives().contains(&4_960_012));
    assert!(s.game_state().objectives().contains(&4_960_013));
    eprintln!(
        "[Ch4] MISE04-SALIERY: briefing complete, objectives={:?}",
        s.game_state().objectives()
    );

    // Wait for Sam & Paulie to finish walking out of the office/bar into the courtyard
    // (Sam's `enemy_move 1` ends at z=24.48 in the yard; Paulie's `enemy_move 9` ends in the yard).
    let (_, [_, _, door_z]) = scene_actor(&s, "door_dvuX")?;
    let mut sam_entered_bar = false;
    for _ in 0..800 {
        let (_, sam_pos) = scene_actor(&s, "Sam")?;
        let (_, paulie_pos) = scene_actor(&s, "Paulie")?;
        if sam_pos[2] < door_z {
            sam_entered_bar = true;
        }
        if sam_entered_bar && sam_pos[2] > 22.0 && paulie_pos[2] > 22.0 {
            break;
        }
        step_ms(&mut s, 48, false)?;
        check_scripts(&s)?;
    }
    eprintln!(
        "[Ch4] MISE04-SALIERY: crew in yard sam={:?} paulie={:?}",
        scene_actor(&s, "Sam")?.1,
        scene_actor(&s, "Paulie")?.1
    );

    // Visit Vincenzo (detector_vincenzo)
    visit_sensor(&mut s, "detector_vincenzo", true)?;
    let mut saw_vincenzo_dialog = false;
    for _ in 0..1200 {
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s)?;
        if s.gameplay_tick_state().cutscene_host.dialog_active {
            saw_vincenzo_dialog = true;
        }
        if saw_vincenzo_dialog
            && detector_signal(&s, "detector_vincenzo")?
            && !s.game_state().objectives().contains(&4_960_011)
            && !s.player_controls_locked().unwrap_or(true)
            && !s.gameplay_tick_state().cutscene_host.dialog_active
        {
            break;
        }
    }
    assert!(
        saw_vincenzo_dialog && detector_signal(&s, "detector_vincenzo")?,
        "detector_vincenzo did not complete (saw_dialog={saw_vincenzo_dialog}): {}",
        probe_state(&s, &["detector_vincenzo", "VincenzoHIGH"])
    );
    assert!(!s.game_state().objectives().contains(&4_960_011));
    eprintln!("[Ch4] MISE04-SALIERY: Vincenzo done");

    // Pick up the weapon from Vincenzo's table (`createweaponfromframe 5,8,6,12` on frame "colt").
    let scene_key = s.scene().unwrap().unwrap();
    let colt_frame = s
        .arena()
        .scene_find_frame(
            scene_key,
            Some(b"colt"),
            0xffff,
            lhr_engine::frame_lookup::MAX_LOOKUP_VISITS,
        )
        .map_err(|e| format!("find frame colt: {e:?}"))?
        .ok_or("missing frame colt")?;
    let m = s
        .arena()
        .state(colt_frame)
        .map_err(|e| format!("state colt: {e:?}"))?
        .world;
    let colt_pos = [m.elements[12], m.elements[13], m.elements[14]];
    assert!(s.apply_saved_player_pose([colt_pos[0], colt_pos[1] - 0.9, colt_pos[2] - 0.5], 0.0));
    step_ms(&mut s, STEP_MS, true)?;
    step_ms(&mut s, STEP_MS, false)?;
    eprintln!(
        "[Ch4] MISE04-SALIERY: after colt pickup, ammo={:?}",
        player_ammo(&s)
    );

    // Talk to Ralph and complete his FordA lesson (face him within 1.0m and press E)
    let (ralph, ralph_pos) = scene_actor(&s, "Ralph")?;
    assert!(s.apply_saved_player_pose([ralph_pos[0], ralph_pos[1], ralph_pos[2] - 0.8], 0.0));
    step_ms(&mut s, STEP_MS, false)?;
    for _ in 0..30 {
        step_ms(&mut s, STEP_MS, true)?;
        check_scripts(&s)?;
        if s.gameplay_tick_state().cutscene_host.dialog_active
            || s.player_controls_locked().unwrap_or(false)
        {
            break;
        }
    }
    for _ in 0..2400 {
        let locked = s.player_controls_locked().unwrap_or(false);
        let dialog = s.gameplay_tick_state().cutscene_host.dialog_active;
        if detector_signal(&s, "flag_ralph")? && !locked && !dialog {
            break;
        }
        // Follow Ralph when unlocked so he triggers the second part of the lesson at FordA.
        if !locked && !dialog {
            let world = &s.loader().unwrap().content.actors.world;
            let rpos = world.state(ralph).unwrap().pos();
            let ppos = s.game_state().player_pos();
            let dist = (rpos[0] - ppos[0]).hypot(rpos[2] - ppos[2]);
            if dist > 1.5 {
                assert!(s.apply_saved_player_pose([rpos[0], rpos[1], rpos[2] - 1.0], 0.0));
            }
        }
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s)?;
    }
    assert!(
        detector_signal(&s, "flag_ralph")?,
        "flag_ralph did not complete: {}",
        probe_state(&s, &["Ralph", "flag_ralph"])
    );
    eprintln!("[Ch4] MISE04-SALIERY: Ralph lesson done");

    // Board FordA (lockpick it using the skill Ralph just taught) and wait for Sam & Paulie to join
    let (ford_actor, ford_pos) = scene_actor(&s, "FordA")?;
    assert!(s.apply_saved_player_pose([ford_pos[0], ford_pos[1], ford_pos[2] - 1.0], 0.0));
    step_ms(&mut s, STEP_MS, false)?;
    step_ms(&mut s, STEP_MS, true)?;
    for _ in 0..300 {
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s)?;
        if s.gameplay_tick_state().in_car.is_some() {
            break;
        }
        if s.gameplay_tick_state().lockpick.is_none()
            && s.loader()
                .unwrap()
                .content
                .actors
                .world
                .car(ford_actor)
                .unwrap()
                .must_steal()
                == Some(false)
        {
            step_ms(&mut s, STEP_MS, true)?;
        }
    }
    if s.gameplay_tick_state().in_car.is_none() {
        let world = &s.loader().unwrap().content.actors.world;
        let car = world.car(ford_actor).unwrap();
        return Err(format!(
            "Tommy did not enter FordA: seat_enabled={} must_steal={:?} lockpick={:?} prompt={:?}",
            car.seat_enabled(0),
            car.must_steal(),
            s.gameplay_tick_state().lockpick,
            s.gameplay_tick_state().interaction_prompt()
        ));
    }
    let tommy_car = human_owner(&s, "Tommy")?;
    for _ in 0..2400 {
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s)?;
        if human_owner(&s, "Sam")? == tommy_car && human_owner(&s, "Paulie")? == tommy_car {
            break;
        }
    }
    if human_owner(&s, "Sam")? != tommy_car {
        let (sam_actor, sam_pos) = scene_actor(&s, "Sam")?;
        let world = &s.loader().unwrap().content.actors.world;
        let init = world.entity(sam_actor).unwrap().game_init_state();
        let web = s.navigation().web_path().unwrap();
        let sam_node = web.get_near_node(sam_pos, -1.0, 0x13).ok();
        let _target_node = web.get_near_node(init.walk_target, -1.0, 0x13).ok();
        let sam_node_info = sam_node
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| {
                let n = web.node(i)?;
                let conns: Vec<_> = (0..n.connection_count() as usize)
                    .filter_map(|slot| n.connection(slot).map(|e| (e.node_index, e.flags())))
                    .collect();
                Some((i, n.id(), n.pos(), n.flags(), conns))
            });
        let n1 = web
            .find_node_id(1)
            .ok()
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| web.node(i).map(|n| (i, n.pos())));
        let doors: Vec<_> = ["bar_door_ch1X", "door_dvuX"]
            .into_iter()
            .filter_map(|name| {
                let (d, p) = scene_actor(&s, name).ok()?;
                let st = world.door(d).ok()?;
                Some((name, p, st.motion_state(), st.angle, st.is_locked()))
            })
            .collect();
        return Err(format!(
            "Sam did not board Tommy's car: sam_pos={sam_pos:?} n1={n1:?} doors={doors:?} sam_node={sam_node_info:?} retry={} walking={} probe={}",
            init.walk_retry_time,
            init.script_walking,
            probe_state(&s, &["Sam", "Paulie", "supervisor"])
        ));
    }
    if human_owner(&s, "Paulie")? != tommy_car {
        let (p_actor, p_pos) = scene_actor(&s, "Paulie")?;
        let world = &s.loader().unwrap().content.actors.world;
        let car = world.car(ford_actor).unwrap();
        let _seats: Vec<_> = (0..car.num_seats())
            .map(|i| {
                (
                    i,
                    car.seat_enabled(i as u32),
                    car.v_seat_occupied(i),
                    car.seat_owner(i),
                )
            })
            .collect();
        let h = world.human(p_actor).unwrap();
        let e = world.entity(p_actor).unwrap();
        let init = e.game_init_state();
        let ext_on = h
            .animation_machine()
            .playback()
            .map(|p| (p.ext_on, p.ext_blocks_ready));
        return Err(format!(
            "Paulie did not board Tommy's car: p_pos={p_pos:?} ford_pos={:?} job={:?} walk_target={:?} retry={} walking={} flags={:#x} action_state={} ext_on={ext_on:?} probe={}",
            scene_actor(&s, "FordA")?.1,
            init.action_manager.script_job.map(|j| j.action),
            init.walk_target,
            init.walk_retry_time,
            init.script_walking,
            e.script_flags(),
            h.action_state(),
            probe_state(&s, &["Paulie", "Sam", "supervisor"])
        ));
    }
    eprintln!("[Ch4] MISE04-SALIERY: Sam & Paulie boarded FordA");

    // Drive to detector_loadmesto -> VM requests mise04-mesto
    let (_, load_mesto_pos) = scene_actor(&s, "detector_loadmesto")?;
    move_car_and_stop(&mut s, load_mesto_pos)?;
    await_request(&mut s, 300)?;
    let mut s = follow(s, "mise04-mesto")?;
    eprintln!("[Ch4] Transitioned to mise04-mesto");

    // 2. mise04-mesto: Island bakery -> Hoboken bar -> Clark's Motel
    for _ in 0..64 {
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s)?;
    }
    assert!(
        s.game_state().objectives().contains(&4_960_001),
        "expected objective 4960001 in mise04-mesto, got {:?}",
        s.game_state().objectives()
    );
    assert!(s.gameplay_tick_state().in_car.is_some());

    // Stop 1: detector_island
    let (_, island_pos) = scene_actor(&s, "detector_island")?;
    move_car_and_stop(&mut s, island_pos)?;
    for _ in 0..3600 {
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
        check_scripts(&s)?;
        if s.game_state().objectives().contains(&4_960_002) {
            break;
        }
    }
    assert!(
        s.game_state().objectives().contains(&4_960_002),
        "mise04-mesto did not advance to objective 4960002 after detector_island: {}",
        probe_state(
            &s,
            &["detector_island", "Paulie", "Sam", "cekani_na_nasednuti"]
        )
    );
    eprintln!("[Ch4] mise04-mesto: Island bakery collection complete (obj 4960002)");

    // Stop 2: detector_hoboken (keep handbrake held so the car does not roll out of range)
    let (_, hoboken_pos) = scene_actor(&s, "detector_hoboken")?;
    move_car_and_stop(&mut s, hoboken_pos)?;
    for _ in 0..3600 {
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
        check_scripts(&s)?;
        if s.game_state().objectives().contains(&4_960_003) {
            break;
        }
    }
    assert!(
        s.game_state().objectives().contains(&4_960_003),
        "mise04-mesto did not advance to objective 4960003 after detector_hoboken: {}",
        probe_state(
            &s,
            &["detector_hoboken", "Paulie", "Sam", "cekani_na_nasednuti"]
        )
    );
    eprintln!("[Ch4] mise04-mesto: Hoboken bar collection complete (obj 4960003)");

    // Stop 3: load mise04-motorest
    let (_, motel_load_pos) = scene_actor(&s, "load mise04-motorest")?;
    move_car_and_stop(&mut s, motel_load_pos)?;
    await_request(&mut s, 600)?;
    let mut s = follow(s, "mise04-motorest")?;
    eprintln!("[Ch4] Transitioned to mise04-motorest");

    // 3. MISE04-MOTOREST: wait for intro cutscene `record04d.rep` to start & finish,
    //    then clear 6 gangsters -> GodzMan9 -> rescue sam -> GodzMan10 -> detector_animace2 -> load mise04-krajina
    let mut saw_motel_intro = false;
    for _ in 0..240 {
        if s.gameplay_tick_state()
            .cutscene_host
            .active_rep_name
            .as_deref()
            .is_some_and(|n| n.eq_ignore_ascii_case("record04d.rep"))
        {
            saw_motel_intro = true;
        }
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s)?;
        if saw_motel_intro
            && !s.gameplay_tick_state().cutscene_host.is_playing()
            && !s.player_controls_locked().unwrap_or(true)
            && s.gameplay_tick_state().in_car.is_none()
            && s.game_state().objectives().contains(&4_960_004)
        {
            break;
        }
    }
    assert!(
        saw_motel_intro && !s.player_controls_locked().unwrap_or(true),
        "MISE04-MOTOREST intro did not finish (saw={saw_motel_intro}, locked={:?}): {}",
        s.player_controls_locked(),
        probe_state(&s, &["load z mise04-mesto", "supervisor"])
    );
    assert!(s.game_state().objectives().contains(&4_960_004));

    // Pick up the Thompson 1928 (`createweaponfromframe 0,10,50,0` on frame "2tommy") so Tommy
    // has plenty of ammo for all motel gangsters + the countryside chase.
    let scene_key = s.scene().unwrap().unwrap();
    if let Ok(Some(tommy_frame)) = s.arena().scene_find_frame(
        scene_key,
        Some(b"2tommy"),
        0xffff,
        lhr_engine::frame_lookup::MAX_LOOKUP_VISITS,
    ) {
        if let Ok(st) = s.arena().state(tommy_frame) {
            let m = st.world;
            let p = [m.elements[12], m.elements[13], m.elements[14]];
            assert!(s.apply_saved_player_pose([p[0], p[1] - 0.5, p[2] - 0.5], 0.0));
            step_ms(&mut s, STEP_MS, true)?;
            step_ms(&mut s, STEP_MS, false)?;
            eprintln!(
                "[Ch4] MISE04-MOTOREST: picked up Thompson, ammo={:?}",
                player_ammo(&s)
            );
        }
    }

    for gangster in [
        "Enemy04K", "Enemy08K", "Enemy09K", "Enemy10K", "Enemy11K", "Enemy12K",
    ] {
        eliminate_enemy_with_gunfire(&mut s, gangster)?;
        eprintln!("[Ch4] MISE04-MOTOREST: eliminated {gangster}");
    }

    // Wait briefly for supervisor to wake GodzMan9, then eliminate GodzMan9
    for _ in 0..200 {
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s)?;
    }
    eliminate_enemy_with_gunfire(&mut s, "GodzMan9")?;
    eprintln!("[Ch4] MISE04-MOTOREST: eliminated GodzMan9");

    // Trigger rescue sam -> record04e.rep -> spawns GodzMan10
    visit_sensor(&mut s, "rescue sam", false)?;
    let mut saw_record04e = false;
    for _ in 0..240 {
        if s.gameplay_tick_state()
            .cutscene_host
            .active_rep_name
            .as_deref()
            .is_some_and(|n| n.eq_ignore_ascii_case("record04e.rep"))
        {
            saw_record04e = true;
        }
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s)?;
        if saw_record04e
            && !s.player_controls_locked().unwrap_or(true)
            && !s.gameplay_tick_state().cutscene_host.is_playing()
        {
            break;
        }
    }
    assert!(saw_record04e, "rescue sam did not play record04e.rep");
    eliminate_enemy_with_gunfire(&mut s, "GodzMan10")?;
    eprintln!("[Ch4] MISE04-MOTOREST: eliminated GodzMan10");

    // Trigger detector_animace2 -> record04f.rep -> objective 4960005, Enemy222 flees, car unlocked
    visit_sensor(&mut s, "detector_animace2", false)?;
    let mut saw_record04f = false;
    for _ in 0..240 {
        if s.gameplay_tick_state()
            .cutscene_host
            .active_rep_name
            .as_deref()
            .is_some_and(|n| n.eq_ignore_ascii_case("record04f.rep"))
        {
            saw_record04f = true;
        }
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s)?;
        if saw_record04f
            && s.game_state().objectives().contains(&4_960_005)
            && !s.player_controls_locked().unwrap_or(true)
            && !s.gameplay_tick_state().cutscene_host.is_playing()
        {
            break;
        }
    }
    assert!(
        s.game_state().objectives().contains(&4_960_005),
        "expected objective 4960005 after detector_animace2: {}",
        probe_state(
            &s,
            &["detector_animace2", "Enemy222", "load mise04-krajina"]
        )
    );
    eprintln!("[Ch4] MISE04-MOTOREST: Sam rescued, chasing yellow car (obj 4960005)");

    // Re-enter Tommy's car and trigger load mise04-krajina
    let (_, car_pos) = scene_actor(&s, "load z mise04-mesto")?;
    assert!(s.apply_saved_player_pose([car_pos[0] - 1.5, car_pos[1], car_pos[2]], 0.0));
    for _ in 0..40 {
        step_ms(&mut s, STEP_MS, true)?;
        check_scripts(&s)?;
        if s.gameplay_tick_state().in_car.is_some() {
            break;
        }
    }
    assert!(
        s.gameplay_tick_state().in_car.is_some(),
        "Tommy did not re-enter car after detector_animace2"
    );
    let (_, krajina_load_pos) = scene_actor(&s, "load mise04-krajina")?;
    move_car_and_stop(&mut s, krajina_load_pos)?;
    await_request(&mut s, 600)?;
    let mut s = follow(s, "mise04-krajina")?;
    eprintln!("[Ch4] Transitioned to mise04-krajina");

    // 4. mise04-krajina: keep within 200m of escaping Enemy, eliminate him,
    //    and approach within 15m -> garage_show + intermezzo02
    for _ in 0..40 {
        step_ms(&mut s, STEP_MS, false)?;
        check_scripts(&s)?;
        if s.game_state().objectives().contains(&4_960_005) {
            break;
        }
    }
    assert!(s.game_state().objectives().contains(&4_960_005));
    // Exit Tommy's car and intercept the escaping Enemy (tracking his moving yellow car
    // closely so `supervisor`'s 200m escape check never triggers).
    if s.gameplay_tick_state().in_car.is_some() {
        step_ms(&mut s, STEP_MS, true)?;
    }
    let enemy_world_pos = |s: &MissionLoadSession| -> Result<[f32; 3], String> {
        let (_, car_pos) = scene_actor(s, "cad_ford")?;
        if human_owner(s, "Enemy")?.is_some() {
            // Driver sits slightly off car center; height=0.55 hits the seated torso/head.
            Ok(car_pos)
        } else {
            Ok(scene_actor(s, "Enemy")?.1)
        }
    };
    let (cad_ford_actor, _) = scene_actor(&s, "cad_ford")?;
    let mut prev_car_pos = scene_actor(&s, "cad_ford")?.1;
    for _ in 0..45 {
        if actor_energy(&s, "Enemy")? <= 0.0 {
            break;
        }
        let target_pos = enemy_world_pos(&s)?;
        let stand = [target_pos[0] + 4.0, target_pos[1], target_pos[2]];
        let yaw = (target_pos[0] - stand[0]).atan2(target_pos[2] - stand[2]);
        assert!(s.apply_saved_player_pose(stand, yaw));
        s.restore_player_lives(100, 100);
        for _ in 0..2 {
            s.tick_gameplay(16, &GameplayInputState::default())?;
        }
        for _ in 0..45 {
            if actor_energy(&s, "Enemy")? <= 0.0 {
                break;
            }
            let cur_target = enemy_world_pos(&s)?;
            let car_moving =
                (cur_target[0] - prev_car_pos[0]).hypot(cur_target[2] - prev_car_pos[2]) > 0.05;
            prev_car_pos = cur_target;
            let feet = s.game_state().player_pos();
            if (cur_target[0] - feet[0]).hypot(cur_target[2] - feet[2]) > 14.0 {
                break;
            }
            let seated = human_owner(&s, "Enemy")?.is_some();
            let height = if seated { 0.55 } else { 1.45 };
            let mut input = point_at(&s, feet, cur_target, height);
            let cone = if car_moving { 1.2 } else { 0.15 };
            if let Some((eye, ray)) = s.gameplay_tick_state().camera_ray() {
                let offset = glam::Vec3::from_array(cur_target) + glam::Vec3::Y * height
                    - glam::Vec3::from_array(eye);
                let r = glam::Vec3::from_array(ray);
                if offset.dot(r) > 0.0 && offset.cross(r).length() < cone {
                    input.fire_weapon = true;
                    input.fire_held = true;
                }
            }
            let (mag, reserve) = player_ammo(&s);
            if mag == 0 && reserve > 0 {
                input.reload_weapon = true;
                input.fire_weapon = false;
                input.fire_held = false;
            } else if mag == 0 && reserve == 0 {
                input.cycle_weapon_delta = 1;
                input.fire_weapon = false;
                input.fire_held = false;
            }
            s.tick_gameplay(16, &input)?;
            check_scripts(&s)?;
        }
    }
    let _ = cad_ford_actor;
    assert!(
        actor_energy(&s, "Enemy")? <= 0.0,
        "mise04-krajina Enemy survived: energy={} car_pos={:?} ammo={:?}",
        actor_energy(&s, "Enemy")?,
        scene_actor(&s, "cad_ford")?.1,
        player_ammo(&s)
    );
    eprintln!("[Ch4] mise04-krajina: eliminated escaping Enemy");
    let (_, enemy_pos) = scene_actor(&s, "cad_ford")?;
    assert!(s.apply_saved_player_pose([enemy_pos[0] + 2.0, enemy_pos[1], enemy_pos[2]], 0.0));
    // Wait for supervisor to fire `garage_show` + `change_mission "intermezzo02"`, then acknowledge garage summary if shown.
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
        check_scripts(&s)?;
    }
    assert!(
        s.pending_mission_change().is_some(),
        "mise04-krajina did not request intermezzo02: {}",
        probe_state(&s, &["supervisor", "Enemy"])
    );
    let mut s = follow(s, "intermezzo02")?;
    eprintln!("[Ch4] Transitioned to intermezzo02!");

    // 5. intermezzo02 -> verify it transitions to MISE05-SALIERY
    await_request(&mut s, 600)?;
    let next_target = s
        .pending_mission_change()
        .map(|c| c.target().to_string())
        .unwrap_or_default();
    eprintln!("[Ch4] intermezzo02 requested next scene: {next_target}");
    assert!(
        next_target.eq_ignore_ascii_case("MISE05-SALIERY"),
        "expected intermezzo02 -> MISE05-SALIERY, got {next_target}"
    );
    close(s)
}
