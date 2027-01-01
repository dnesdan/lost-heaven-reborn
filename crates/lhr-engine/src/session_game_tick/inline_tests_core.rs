#[test]
fn on_foot_wasd_movement_yaw_and_camera_chase_follow() {
    let fixture = TestFixture::new("on-foot");
    let (mut session, scene, cam) = open_gameplay_test_session(&fixture);
    let (player, player_frame) =
        spawn_dummy_actor(&mut session, scene, 2, [10.0, 0.0, 20.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));

    // Tick 1 with zero input snaps chase camera behind Tommy.
    let r1 = session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert_eq!(r1.tick_count, 1);
    assert_eq!(r1.dt_ms, 16);
    assert!(!r1.in_car);
    assert!((r1.player_pos[0] - 10.0).abs() < 1e-4);
    assert!((r1.player_pos[2] - 20.0).abs() < 1e-4);
    assert!(r1.camera_pos[2] < 20.0, "cam_pos={:?}", r1.camera_pos);
    assert!(r1.camera_pos[1] > 1.5, "cam_pos={:?}", r1.camera_pos);

    // dt_ms clamping: 500 -> 83ms, 0 -> 1ms.
    let r_clamp_hi = session
        .tick_gameplay(500, &GameplayInputState::default())
        .unwrap();
    assert_eq!(r_clamp_hi.dt_ms, 83);
    let r_clamp_lo = session
        .tick_gameplay(0, &GameplayInputState::default())
        .unwrap();
    assert_eq!(r_clamp_lo.dt_ms, 1);

    // Walk forward (+Z) for 10 ticks @ 50ms (= 0.5s @ 1.75 m/s -> ~0.875m).
    let walk_input = GameplayInputState {
        forward: 1.0,
        ..GameplayInputState::default()
    };
    let mut last = r_clamp_lo;
    for _ in 0..10 {
        last = session.tick_gameplay(50, &walk_input).unwrap();
    }
    assert!(
        last.player_pos[2] > 20.7 && last.player_pos[2] < 21.05,
        "walked pos={:?}",
        last.player_pos
    );
    let cam_world = session.arena.frame_world_position(cam.frame()).unwrap();
    assert!(cam_world[2] < last.player_pos[2]);

    // Sprint forward (+Z) covers ~4.35 m/s (= ~2.175m over 0.5s).
    let z_before_sprint = last.player_pos[2];
    let sprint_input = GameplayInputState {
        forward: 1.0,
        sprint_or_handbrake: true,
        ..GameplayInputState::default()
    };
    for _ in 0..10 {
        last = session.tick_gameplay(50, &sprint_input).unwrap();
    }
    assert!(
        last.player_pos[2] - z_before_sprint > 2.0,
        "sprint delta={}",
        last.player_pos[2] - z_before_sprint
    );

    // Pure strafe right (+X) sidesteps +X while keeping facing aligned with camera.
    let x_before_right = last.player_pos[0];
    let right_input = GameplayInputState {
        right: 1.0,
        ..GameplayInputState::default()
    };
    for _ in 0..5 {
        last = session.tick_gameplay(50, &right_input).unwrap();
    }
    assert!(last.player_pos[0] > x_before_right + 0.3);
    assert!(
        last.player_yaw.abs() < 0.05,
        "strafe yaw={}",
        last.player_yaw
    );

    // Diagonal forward-right walk turns yaw smoothly positive and continues +X.
    let diag_input = GameplayInputState {
        forward: 1.0,
        right: 1.0,
        ..GameplayInputState::default()
    };
    for _ in 0..5 {
        last = session.tick_gameplay(50, &diag_input).unwrap();
    }
    assert!(last.player_yaw > 0.1, "yaw={}", last.player_yaw);
    let live_pos = session.arena.frame_world_position(player_frame).unwrap();
    assert!((live_pos[0] - last.player_pos[0]).abs() < 1e-4);

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn boarding_exiting_car_driving_forward_and_hud_update() {
    let fixture = TestFixture::new("car-drive");
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, player_frame) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let (car, car_frame) =
        spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));

    // Attach a synthetic front wheel `WHL0` child frame to verify steering animation.
    let wheel_fl = session.arena.create_dummy_frame().unwrap();
    session
        .arena
        .set_frame_name(wheel_fl, Some(b"car.WHL0"))
        .unwrap();
    session
        .arena
        .link_frame(wheel_fl, Some(car_frame), 0)
        .unwrap();
    session.arena.scene_add_frame(scene, wheel_fl).unwrap();
    session.arena.release(wheel_fl).unwrap();

    // Tick 1 on foot.
    let r0 = session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert!(!r0.in_car);
    assert!(!session.indicators().unwrap().is_shown(INDF_TACHOMETR));

    // Board the nearby car (2.0m away <= 4.0m).
    let board_input = GameplayInputState {
        enter_exit_car_pressed: true,
        ..GameplayInputState::default()
    };
    let r_board = session.tick_gameplay(16, &board_input).unwrap();
    assert!(r_board.in_car);
    assert_eq!(session.gameplay_tick_state().in_car, Some(car));
    assert!(session.arena.graph.frame_is_on(player_frame).unwrap());
    assert_eq!(session.camera_runtime.car_frame(), Some(car_frame));
    assert_eq!(session.indicators().unwrap().radar_player_car(), Some(car));
    assert!(session.indicators().unwrap().is_shown(INDF_TACHOMETR));

    // Drive forward while steering slightly right.
    let drive_input = GameplayInputState {
        forward: 1.0,
        right: 0.4,
        ..GameplayInputState::default()
    };
    let mut r_drive = r_board;
    for _ in 0..25 {
        r_drive = session.tick_gameplay(50, &drive_input).unwrap();
    }
    assert!(r_drive.in_car);
    assert!(
        r_drive.car_speed_kmh > 15.0,
        "kmh={}",
        r_drive.car_speed_kmh
    );
    assert!(r_drive.car_gear >= 1, "gear={}", r_drive.car_gear);
    assert!(
        r_drive.player_pos[2] > 2.0,
        "car_pos={:?}",
        r_drive.player_pos
    );
    assert!(r_drive.player_yaw > 0.05, "car_yaw={}", r_drive.player_yaw);

    let (hud_speed_kmh, hud_rpm, _) = session.indicators().unwrap().tachometer_values();
    assert!(hud_speed_kmh > 15.0, "hud_speed_kmh={hud_speed_kmh}");
    assert!(hud_rpm > 0.15, "hud_rpm={hud_rpm}");

    assert!(
        session.gameplay_tick.car_steer_rad > 0.05,
        "car_steer_rad={}",
        session.gameplay_tick.car_steer_rad
    );
    let wheel_rot = session.arena.graph.frame_rotation(wheel_fl).unwrap();
    let [w, x, y, z] = wheel_rot.wxyz;
    // Row-vector local +X axle rotated by steer (right turn pushes axle toward -Z).
    let wheel_axle_z = 2.0 * (x * z - w * y);
    assert!(
        wheel_axle_z < -0.05,
        "wheel_rot={wheel_rot:?} axle_z={wheel_axle_z}"
    );
    // Rolling spin around local X must also advance while driving forward.
    assert!(
        session.gameplay_tick.vehicle_drive.wheel_spin_rad.abs() > 0.5,
        "wheel_spin_rad={}",
        session.gameplay_tick.vehicle_drive.wheel_spin_rad
    );

    // Exit the car: Tommy becomes visible 2.0m to the left and tachometer hides.
    let car_pos_before_exit = session.arena.frame_world_position(car_frame).unwrap();
    let exit_input = GameplayInputState {
        enter_exit_car_pressed: true,
        ..GameplayInputState::default()
    };
    let r_exit = session.tick_gameplay(16, &exit_input).unwrap();
    assert!(!r_exit.in_car);
    assert!(session.arena.graph.frame_is_on(player_frame).unwrap());
    assert_eq!(session.camera_runtime.car_frame(), None);
    assert_eq!(session.indicators().unwrap().radar_player_car(), None);
    assert!(!session.indicators().unwrap().is_shown(INDF_TACHOMETR));
    let exit_dx = r_exit.player_pos[0] - car_pos_before_exit[0];
    let exit_dz = r_exit.player_pos[2] - car_pos_before_exit[2];
    let exit_dist = (exit_dx * exit_dx + exit_dz * exit_dz).sqrt();
    assert!((exit_dist - 2.0).abs() < 0.2, "exit_dist={exit_dist}");

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn camera_cycling_and_free_look_orbit() {
    let fixture = TestFixture::new("camera-orbit");
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, _) = spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));

    // Mode 0: normal behind (~3.6m behind).
    let r0 = session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert_eq!(session.gameplay_tick_state().camera_distance_mode, 0);
    let dist0 = (r0.camera_pos[0].powi(2) + r0.camera_pos[2].powi(2)).sqrt();
    assert!((dist0 - 3.6).abs() < 0.1, "dist0={dist0}");

    // Cycle -> Mode 1: far behind (~5.2m behind).
    let cycle = GameplayInputState {
        camera_cycle_pressed: true,
        ..GameplayInputState::default()
    };
    let r1 = session.tick_gameplay(16, &cycle).unwrap();
    assert_eq!(session.gameplay_tick_state().camera_distance_mode, 1);
    let dist1 = (r1.camera_pos[0].powi(2) + r1.camera_pos[2].powi(2)).sqrt();
    assert!(dist1 > dist0 + 1.0, "dist0={dist0} dist1={dist1}");

    // Cycle -> Mode 2: close / eye-level.
    let r2 = session.tick_gameplay(16, &cycle).unwrap();
    assert_eq!(session.gameplay_tick_state().camera_distance_mode, 2);
    let dist2 = (r2.camera_pos[0].powi(2) + r2.camera_pos[2].powi(2)).sqrt();
    assert!(dist2 < 0.5, "dist2={dist2}");

    // Cycle -> wraps back to Mode 0.
    let _r3 = session.tick_gameplay(16, &cycle).unwrap();
    assert_eq!(session.gameplay_tick_state().camera_distance_mode, 0);

    // Orbit +90 degrees yaw and +0.25 rad pitch around stationary player.
    let orbit_input = GameplayInputState {
        look_yaw_delta: FRAC_PI_2,
        look_pitch_delta: 0.25,
        ..GameplayInputState::default()
    };
    let mut r_orbit = session.tick_gameplay(50, &orbit_input).unwrap();
    for _ in 0..8 {
        r_orbit = session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
    }
    assert!((session.gameplay_tick_state().camera_yaw_offset - FRAC_PI_2).abs() < 1e-4);
    assert!((session.gameplay_tick_state().camera_pitch - 0.25).abs() < 1e-4);
    // Camera is now behind +X (so at negative X) and elevated by pitch.
    assert!(r_orbit.camera_pos[0] < -2.0, "cam={:?}", r_orbit.camera_pos);
    assert!(r_orbit.camera_pos[1] > 2.2, "cam={:?}", r_orbit.camera_pos);
    // Player's own heading remained 0.
    assert!(r_orbit.player_yaw.abs() < 1e-4);

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn release_gameplay_tick_host_and_discard_terminal_zero_leaks() {
    let fixture = TestFixture::new("zero-leaks");
    fixture.write("Models/Tommy.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
    fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/walk1.5ds", &synthetic_5ds(b"base"));

    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();

    // Create Tommy as a real loaded `I3D_model` so `.5ds` animations bind & tick.
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    let player = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .create_mission_actor_for_test(2);
    let player_model = session
        .driver
        .create_model_frame(&mut session.arena, &session.resources, scene)
        .unwrap();
    assert_eq!(
        session
            .caches
            .open_static_model(
                &mut session.arena,
                &session.installation,
                player_model,
                b"Tommy.i3d",
                &mut session.cache_memory,
            )
            .unwrap(),
        0
    );
    let player_frame = player_model.root();
    session
        .arena
        .link_frame(player_frame, Some(primary), 0)
        .unwrap();
    session
        .arena
        .set_frame_position(player_frame, [0.0, 0.0, 0.0])
        .unwrap();
    session
        .arena
        .set_frame_direction(player_frame, [0.0, 0.0, 1.0], 0.0)
        .unwrap();
    session.arena.update_frame(player_frame).unwrap();
    session.arena.scene_add_frame(scene, player_frame).unwrap();
    session.arena.release(player_frame).unwrap();
    let player_ref = session.arena.lookup_reference(player_frame);
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .base_state_mut_for_test(player)
        .frame = Some(player_ref);
    session.game_inline.set_player(Some(player));

    // Nearby car so we also exercise teardown while seated inside a car.
    let (_car, _car_frame) =
        spawn_dummy_actor(&mut session, scene, 4, [1.5, 0.0, 0.0], [0.0, 0.0, 1.0]);

    // Tick 1: idle animation loads and ticks immediately on Tommy's model.
    let r_idle = session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert!(r_idle.player_anim_ticked);
    assert!(session.gameplay_tick_state().player_idle_anim_set.is_some());
    assert!(session.gameplay_tick_state().player_walk_anim_set.is_some());
    assert_eq!(session.gameplay_tick_state().active_player_anim_kind, 1);

    // Tick 2: walking switches to walk animation and ticks.
    let r_walk = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                forward: 1.0,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(r_walk.player_anim_ticked);
    assert_eq!(session.gameplay_tick_state().active_player_anim_kind, 2);

    // Tick 3: board car (sets `player_pre_car_parent` and hides Tommy under car).
    let r_car = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(r_car.in_car);

    // Host release restores Tommy's parent, releases all animation sets, and resets state.
    session.release_gameplay_tick_host().unwrap();
    assert_eq!(
        *session.gameplay_tick_state(),
        GameplaySessionState::default()
    );
    assert!(session.arena.graph.frame_is_on(player_frame).unwrap());
    assert_eq!(
        session.arena.links(player_frame).unwrap().parent,
        Some(primary)
    );

    // Terminal disposal leaves zero leaked frames, animation sets, or cache allocations.
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn extended_radius_car_boarding_and_live_brake_lights_restore_with_zero_leaks() {
    let fixture = TestFixture::new("brake-lights");
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, _player_frame) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    // Car placed 5.5m away: within new 6.0m boarding radius (> old 4.0m).
    let (car, car_frame) =
        spawn_dummy_actor(&mut session, scene, 4, [5.5, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));

    // Attach synthetic `STOP`, `LIGHTBR0`, nested `BILLBOARD`, and unrelated `LIGHTLI0` frames (all initially OFF).
    let mut attach_off = |parent: FrameKey, name: &[u8]| -> FrameKey {
        let child = session.arena.create_dummy_frame().unwrap();
        session.arena.set_frame_name(child, Some(name)).unwrap();
        session.arena.link_frame(child, Some(parent), 0).unwrap();
        session.arena.set_frame_on(child, 0).unwrap();
        session.arena.scene_add_frame(scene, child).unwrap();
        session.arena.release(child).unwrap();
        child
    };
    let stop_frame = attach_off(car_frame, b"taxi.STOP_L");
    let lightbr_frame = attach_off(car_frame, b"taxi.LIGHTBR0");
    let lightbr_bb = attach_off(lightbr_frame, b"BILLBOARD");
    let headlight_frame = attach_off(car_frame, b"taxi.LIGHTLI0");

    // Board the car at 5.5m away.
    let r_board = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(r_board.in_car);
    assert_eq!(session.gameplay_tick_state().in_car, Some(car));
    assert!(!session.arena.graph.frame_is_on(stop_frame).unwrap());
    assert!(!session.arena.graph.frame_is_on(lightbr_frame).unwrap());
    assert!(!session.arena.graph.frame_is_on(lightbr_bb).unwrap());
    assert!(!session.arena.graph.frame_is_on(headlight_frame).unwrap());

    // Press brake/reverse: brake lights + billboard turn ON, headlights untouched.
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                backward: 1.0,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(session.arena.graph.frame_is_on(stop_frame).unwrap());
    assert!(session.arena.graph.frame_is_on(lightbr_frame).unwrap());
    assert!(session.arena.graph.frame_is_on(lightbr_bb).unwrap());
    assert!(!session.arena.graph.frame_is_on(headlight_frame).unwrap());

    // Release brake: brake lights turn OFF.
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                forward: 1.0,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(!session.arena.graph.frame_is_on(stop_frame).unwrap());
    assert!(!session.arena.graph.frame_is_on(lightbr_frame).unwrap());
    assert!(!session.arena.graph.frame_is_on(lightbr_bb).unwrap());

    // Press handbrake: brake lights turn ON again.
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                sprint_or_handbrake: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(session.arena.graph.frame_is_on(stop_frame).unwrap());
    assert!(session.arena.graph.frame_is_on(lightbr_frame).unwrap());
    assert!(session.arena.graph.frame_is_on(lightbr_bb).unwrap());

    // Teardown while braking restores original OFF states cleanly with 0 leaks.
    session.release_gameplay_tick_host().unwrap();
    assert!(!session.arena.graph.frame_is_on(stop_frame).unwrap());
    assert!(!session.arena.graph.frame_is_on(lightbr_frame).unwrap());
    assert!(!session.arena.graph.frame_is_on(lightbr_bb).unwrap());
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn weapons_police_alerts_headlights_toggle_and_tram_radar_telemetry_zero_leaks() {
    use crate::session_hud_overlay::{telemetry_from_session_with_text, RadarBlipKind};

    let fixture = TestFixture::new("weapons-police-lights");
    fixture.write("Models/poli00.4ds", &four_ds(&[dummy_frame_bytes(b"body")]));
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, _player_frame) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let (_car, car_frame) =
        spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    // Spawn a synthetic C_railway tram actor (kind 8 -> ActorVtable::Railway) to verify radar blip collection.
    let (_tram, _tram_frame) =
        spawn_dummy_actor(&mut session, scene, 8, [25.0, 0.0, 40.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));
    session.game_inline.set_night_mission(false);

    let headlight = session.arena.create_dummy_frame().unwrap();
    session
        .arena
        .set_frame_name(headlight, Some(b"cab.LIGHTLI0"))
        .unwrap();
    session
        .arena
        .link_frame(headlight, Some(car_frame), 0)
        .unwrap();
    session.arena.set_frame_on(headlight, 0).unwrap();
    session.arena.scene_add_frame(scene, headlight).unwrap();
    session.arena.release(headlight).unwrap();

    // Initial state: Colt 1911 holstered, no police alert, headlights off.
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert!(session.gameplay_tick_state().weapons.holstered);
    assert_eq!(
        session.gameplay_tick_state().weapons.active().label,
        "COLT 1911"
    );
    assert_eq!(
        session.gameplay_tick_state().police_alert,
        PoliceAlertKind::None
    );
    assert!(!session.headlights_active());

    // Firing while holstered is a no-op.
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                fire_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert_eq!(session.gameplay_tick_state().weapons.active().loaded, 7);
    assert_eq!(
        session.gameplay_tick_state().police_alert,
        PoliceAlertKind::None
    );

    // Select slot 1 (Colt 1911) and fire: decrements ammo and triggers Wanted.
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                select_weapon_slot: Some(1),
                fire_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(!session.gameplay_tick_state().weapons.holstered);
    assert_eq!(session.gameplay_tick_state().weapons.active().loaded, 6);
    assert_eq!(session.gameplay_tick_state().weapons.active().reserve, 42);
    assert_eq!(
        session.gameplay_tick_state().police_alert,
        PoliceAlertKind::Wanted
    );
    assert!((session.gameplay_tick_state().police_progress - 1.0).abs() < 1e-6);

    // Fire remaining 6 rounds (respecting Colt 1911 240ms cooldown) to empty
    // magazine, then trigger auto-reload on empty fire and let the 900ms reload finish.
    for _ in 0..6 {
        for _ in 0..4 {
            session
                .tick_gameplay(80, &GameplayInputState::default())
                .unwrap();
        }
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
    }
    assert_eq!(session.gameplay_tick_state().weapons.active().loaded, 0);
    // Pulling trigger on empty mag starts timed reload.
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                fire_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(session.gameplay_tick_state().combat.is_reloading());
    for _ in 0..15 {
        session
            .tick_gameplay(80, &GameplayInputState::default())
            .unwrap();
    }
    assert!(!session.gameplay_tick_state().combat.is_reloading());
    assert_eq!(session.gameplay_tick_state().weapons.active().loaded, 7);
    assert_eq!(session.gameplay_tick_state().weapons.active().reserve, 35);

    // Select slot 2 (Thompson 1928) and verify telemetry snapshot.
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                select_weapon_slot: Some(2),
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    let telem_wpn = telemetry_from_session_with_text(
        &session, None, false, 0.0, 0, 0.0, [0.0; 3], 0.0, "FREERIDE", "FOLLOW", 10,
    );
    assert_eq!(telem_wpn.weapon_label.as_deref(), Some("THOMPSON 1928"));
    assert_eq!(telem_wpn.weapon_ammo, Some((50, 150)));
    assert!(!telem_wpn.weapon_holstered);
    assert_eq!(telem_wpn.police_alert, PoliceAlertKind::Wanted);
    assert!(
        telem_wpn.traffic_blips.iter().any(|b| {
            b.kind == RadarBlipKind::RailwayTram
                && (b.world_xz[0] - 25.0).abs() < 1e-3
                && (b.world_xz[1] - 40.0).abs() < 1e-3
        }),
        "expected RailwayTram blip in telemetry: {:?}",
        telem_wpn.traffic_blips
    );

    // Holster (`Q`), evade > 95 m away from the Tier 3 police roadblock, and let
    // the 45 s Shootout wanted timer drain back to Clear (`PoliceAlertKind::None`).
    session
        .tick_gameplay(
            50,
            &GameplayInputState {
                toggle_holster: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(session.gameplay_tick_state().weapons.holstered);
    assert!(session
        .gameplay_tick_state()
        .police_roadblock_pos()
        .is_some());
    // Move Tommy > 95 m behind the roadblock (at [0, 0, -120]) to evade pursuit.
    assert!(session.apply_saved_player_pose([0.0, 0.0, -120.0], 0.0));
    for _ in 0..600 {
        session
            .tick_gameplay(80, &GameplayInputState::default())
            .unwrap();
        if session.gameplay_tick_state().police_alert == PoliceAlertKind::None {
            break;
        }
    }
    assert_eq!(
        session.gameplay_tick_state().police_alert,
        PoliceAlertKind::None
    );
    assert_eq!(session.gameplay_tick_state().police_progress, 0.0);
    assert!(session
        .gameplay_tick_state()
        .police_roadblock_pos()
        .is_none());

    // Move Tommy back next to the parked car, place a witnessing police patrol
    // cruiser along the avenue (within 70 m witness range), board the car, toggle
    // headlights ON in daytime (`L`), and sustain > 50 km/h (below 65 km/h flee
    // threshold) for >= 800 ms to trigger Tier 1 `Speeding` (`PoliceTier::Ticket`).
    let (_patrol_witness, _patrol_witness_frame) = spawn_named_dummy_actor(
        &mut session,
        scene,
        4,
        b"poli00",
        [12.0, 0.0, 45.0],
        [0.0, 0.0, 1.0],
    );
    assert!(session.apply_saved_player_pose([0.0, 0.0, 0.0], 0.0));
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                toggle_headlights: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(session.headlights_active());
    assert!(session.arena.graph.frame_is_on(headlight).unwrap());

    let mut last_report = GameTickReport::default();
    for _ in 0..160 {
        let throttle = if last_report.car_speed_kmh < 57.0 {
            1.0
        } else {
            0.0
        };
        last_report = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    forward: throttle,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        if session.gameplay_tick_state().police_alert == PoliceAlertKind::Speeding
            && session.gameplay_tick_state().police_progress > 0.0
        {
            break;
        }
    }
    assert!(
        last_report.car_speed_kmh >= crate::police_pursuit::SPEEDING_THRESHOLD_KMH,
        "car_speed_kmh={}",
        last_report.car_speed_kmh
    );
    assert_eq!(
        session.gameplay_tick_state().police_alert,
        PoliceAlertKind::Speeding
    );
    assert!(session.gameplay_tick_state().police_progress > 0.0);

    let telem_car = telemetry_from_session_with_text(
        &session,
        None,
        true,
        last_report.car_speed_kmh,
        last_report.car_gear,
        0.5,
        last_report.player_pos,
        last_report.player_yaw,
        "FREERIDE",
        "FOLLOW",
        last_report.tick_count,
    );
    assert!(telem_car.headlights_on);
    assert_eq!(telem_car.police_alert, PoliceAlertKind::Speeding);
    assert!(telem_car.police_progress.is_finite() && telem_car.police_progress > 0.0);

    // Toggle headlights OFF (`L`) restores headlight frame cleanly.
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                toggle_headlights: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(!session.headlights_active());
    assert!(!session.arena.graph.frame_is_on(headlight).unwrap());

    // Teardown leaves zero leaks.
    session.release_gameplay_tick_host().unwrap();
    assert!(!session.arena.graph.frame_is_on(headlight).unwrap());
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn speed_limiter_toggle_caps_forward_speed_at_60_kmh() {
    let fixture = TestFixture::new("speed-limiter");
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, _player_frame) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let (_car, _car_frame) =
        spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));

    // Board car and enable the F5 speed limiter.
    let r_board = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                toggle_speed_limiter: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(r_board.in_car);
    assert!(r_board.speed_limiter_enabled);
    assert!(session.gameplay_tick_state().speed_limiter_enabled);

    // Hold full throttle long enough to easily exceed 60 km/h without the limiter.
    let mut max_limited_kmh = 0.0_f32;
    for _ in 0..200 {
        let report = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(report.speed_limiter_enabled);
        max_limited_kmh = max_limited_kmh.max(report.car_speed_kmh);
    }
    assert!(
        (59.5..=60.05).contains(&max_limited_kmh),
        "expected speed limiter to cap forward speed at ~60 km/h, got {max_limited_kmh}"
    );

    // Toggle speed limiter OFF and verify the car accelerates past 60 km/h.
    let r_off = session
        .tick_gameplay(
            50,
            &GameplayInputState {
                forward: 1.0,
                toggle_speed_limiter: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(!r_off.speed_limiter_enabled);
    assert!(!session.gameplay_tick_state().speed_limiter_enabled);

    let mut unlimited_kmh = r_off.car_speed_kmh;
    for _ in 0..80 {
        let report = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        unlimited_kmh = unlimited_kmh.max(report.car_speed_kmh);
    }
    assert!(
        unlimited_kmh > 65.0,
        "expected car to exceed 65 km/h with speed limiter off, got {unlimited_kmh}"
    );

    // Re-enable speed limiter while exceeding 60 km/h -> smoothly decelerates back to 60 km/h.
    let r_reengage = session
        .tick_gameplay(
            50,
            &GameplayInputState {
                forward: 1.0,
                toggle_speed_limiter: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(r_reengage.speed_limiter_enabled);
    assert!(
        r_reengage.car_speed_kmh < unlimited_kmh,
        "expected smooth deceleration on re-engage: before={unlimited_kmh} after={}",
        r_reengage.car_speed_kmh
    );
    let mut final_kmh = r_reengage.car_speed_kmh;
    for _ in 0..40 {
        let report = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        final_kmh = report.car_speed_kmh;
    }
    assert!(
        (final_kmh - 60.0).abs() <= 0.1,
        "expected smooth settle at 60 km/h, got {final_kmh}"
    );

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn milestone26_combat_reload_game_over_retry_and_freeride_hud_bridge() {
    use crate::combat_gameplay::CombatTarget;
    use crate::session_hud_overlay::{telemetry_from_session_with_text, RadarBlipKind};

    let fixture = TestFixture::new("m26-combat-eco");
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, _player_frame) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));

    // Activate Freeride economy via enable_mise01_mission("free_day", ...).
    session.enable_mise01_mission("free_day", [0.0, 0.0, 0.0], 0.0);
    assert!(session.gameplay_tick_state().freeride_economy.active);

    // Place a combat target directly ahead (+Z) at 15m with 70 HP.
    session.gameplay_tick.combat_targets.push(CombatTarget {
        id: 77,
        pos_xz: [0.0, 15.0],
        radius_m: 1.5,
        health: 70,
    });

    // Draw Colt 1911 and fire shot 1 (40 dmg -> target 30 HP).
    let r1 = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                select_weapon_slot: Some(1),
                fire_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert_eq!(r1.shots_fired, 1);
    assert_eq!(r1.hits_landed, 1);
    assert_eq!(r1.enemies_defeated, 0);
    assert_eq!(r1.cash_usd, 500);
    assert!(!r1.game_over);

    // HUD telemetry reflects muzzle flash, cash, freeride objective, and objective radar blip.
    let hud1 = telemetry_from_session_with_text(
        &session, None, false, 0.0, 0, 0.0, [0.0; 3], 0.0, "FREERIDE", "CHASE", 1,
    );
    assert!(hud1.muzzle_flash_alpha > 0.5);
    assert_eq!(hud1.cash_usd, Some(500));
    assert!(hud1.objective_text.is_some());
    assert!(hud1.objective_distance_m.is_some());
    assert!(hud1
        .traffic_blips
        .iter()
        .any(|b| b.kind == RadarBlipKind::Objective));
    assert_eq!(hud1.status_toast.as_deref(), Some("ZÁSAH!"));

    // Wait out Colt 1911 cooldown (240ms) and fire shot 2 to defeat target.
    for _ in 0..4 {
        session
            .tick_gameplay(80, &GameplayInputState::default())
            .unwrap();
    }
    let r2 = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                fire_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert_eq!(r2.shots_fired, 2);
    assert_eq!(r2.hits_landed, 2);
    assert_eq!(r2.enemies_defeated, 1);
    assert_eq!(session.gameplay_tick_state().weapons.active().loaded, 5);

    // Manual reload via R (`reload_weapon = true`).
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                reload_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(session.gameplay_tick_state().combat.is_reloading());
    let hud_reload = telemetry_from_session_with_text(
        &session, None, false, 0.0, 0, 0.0, [0.0; 3], 0.0, "FREERIDE", "CHASE", 6,
    );
    assert!(hud_reload.reloading);
    for _ in 0..15 {
        session
            .tick_gameplay(80, &GameplayInputState::default())
            .unwrap();
    }
    assert!(!session.gameplay_tick_state().combat.is_reloading());
    assert_eq!(session.gameplay_tick_state().weapons.active().loaded, 7);
    assert_eq!(session.gameplay_tick_state().weapons.active().reserve, 40);

    // Apply lethal damage -> game over freezes movement & reports game_over in HUD + report.
    session.gameplay_tick.combat.apply_player_damage(100);
    let pos_before_freeze = session.game_inline.player_pos();
    let r_dead = session
        .tick_gameplay(
            50,
            &GameplayInputState {
                forward: 1.0,
                fire_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(r_dead.game_over);
    assert!((r_dead.player_pos[2] - pos_before_freeze[2]).abs() < 1e-4);
    assert_eq!(session.indicators().unwrap().lives(), 0);
    let hud_dead = telemetry_from_session_with_text(
        &session, None, false, 0.0, 0, 0.0, [0.0; 3], 0.0, "FREERIDE", "CHASE", 22,
    );
    assert!(hud_dead.game_over);
    assert_eq!(hud_dead.health, 0);

    // Retry resets combat, health, weapons, and police alert.
    let r_retry = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                retry_game_over: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(!r_retry.game_over);
    assert_eq!(session.gameplay_tick_state().combat.player_health, 100);
    assert_eq!(session.indicators().unwrap().lives(), 100);
    assert_eq!(
        session.gameplay_tick_state().police_alert,
        PoliceAlertKind::None
    );
    assert!(session.gameplay_tick_state().weapons.holstered);
    assert_eq!(session.gameplay_tick_state().weapons.active().loaded, 7);
    assert_eq!(session.gameplay_tick_state().weapons.active().reserve, 42);

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
#[ignore]
fn real_mise01_car_boarding_driving_brake_lights_and_zero_leaks() {
    use crate::game_init_order::{InitStep, PresentedFrame};
    use crate::game_loadsave_controls::profile_bindings_after_load_save_init;
    use crate::game_loadsave_lifecycle::ProfileFileIntake;
    use crate::mission_new_game_order::{NewMissionAttempt, NewMissionRequest, NewMissionResult};
    use crate::scene_render::SceneSnapshotSequence;
    use crate::session_input::KeyboardMouseInput;

    struct RealOpenDevice;
    impl LoadingScreenDevice for RealOpenDevice {
        fn set_alpha_blend_state(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn present_loading_screen(&mut self, _: LoadingScreenFrame<'_>) -> Result<(), String> {
            Ok(())
        }
    }
    impl SceneRenderBackend for RealOpenDevice {
        fn render_scene(&mut self, arena: &ModelArena, scene: SceneKey) -> Result<u32, ModelError> {
            match arena.scene_active_camera(scene)? {
                None => Ok(0x8000_0005),
                Some(_) => Err(ModelError::Asset("unexpected camera".into())),
            }
        }
    }

    let Some(root_os) = std::env::var_os("LHR_GAME_ROOT") else {
        return;
    };
    let root = std::path::PathBuf::from(root_os);
    if !root.exists() {
        return;
    }

    let installation = lhr_assets::Installation::open(&root).unwrap();
    let mut session =
        MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();
    session
        .install_indicators(IndicatorsState::constructed(TimerClock {
            hour: 12,
            minute: 0,
            second: 0,
        }))
        .unwrap();
    session.run_startup_prefix().unwrap();
    session
        .adopt_load_save_profile(ProfileFileIntake::NoProfileFile)
        .unwrap();
    let bindings = profile_bindings_after_load_save_init(ProfileFileIntake::NoProfileFile).unwrap();
    let input = KeyboardMouseInput::from_profile(bindings).unwrap();
    session.adopt_keyboard_mouse_input(input).unwrap();

    let mut screen = InspectionScreen {
        size: [800, 600],
        viewport: [0, 0, 800, 600],
    };
    let mut open_device = RealOpenDevice;
    let mut seq = SceneSnapshotSequence::default();
    let dirs: &[&[u8]] = &[b"Models"];
    let proj = GameCameraProjection {
        global_mode: 0,
        screen_flag_46f4: false,
    };
    let mut attempt = NewMissionAttempt::default();
    let req = NewMissionRequest {
        mission: "MISE01",
        model_directories: dirs,
        projection: proj,
    };
    let res = session
        .start_new_game_mission_presented(
            &mut attempt,
            req,
            &mut screen,
            &mut open_device,
            [800, 600],
            &mut seq,
            |_: PresentedFrame<'_>| Ok(()),
        )
        .unwrap();
    assert_eq!(res, NewMissionResult::InitReturned);
    assert_eq!(attempt.init().last(), Some(InitStep::MarkInitialized));

    // Diagnostic telemetry: inspect Tommy's spawn position & nearest cars.
    let p_actor = session.resolve_gameplay_player_actor();
    let p_frame = session.resolve_gameplay_player_frame(p_actor);
    let p_pos = p_frame
        .and_then(|f| session.arena.frame_world_position(f).ok())
        .unwrap_or([0.0; 3]);
    eprintln!("MISE01 spawn player={p_actor:?} pos={p_pos:?}");
    if let Some(loader) = session.loader.as_ref() {
        let world = &loader.content.actors.world;
        let mut cars_info = Vec::new();
        for source in [
            ActorSource::Primary,
            ActorSource::Static,
            ActorSource::Active,
        ] {
            for slot in world.source(source) {
                let Some(actor) = *slot else { continue };
                let Ok(st) = world.state(actor) else { continue };
                if !matches!(st.vtable, ActorVtable::Car | ActorVtable::CarEx) {
                    continue;
                }
                let frame = session.resolve_live_actor_frame(actor);
                let on = frame
                    .and_then(|f| session.arena.graph.frame_is_on(f).ok())
                    .unwrap_or(false);
                let pos = frame.and_then(|f| session.arena.frame_world_position(f).ok());
                let name = frame
                    .and_then(|f| session.arena.frame_name_or_empty(f).ok())
                    .map(|b| String::from_utf8_lossy(b).into_owned())
                    .unwrap_or_default();
                let dist = pos.map(|cp| {
                    ((cp[0] - p_pos[0]).powi(2)
                        + (cp[1] - p_pos[1]).powi(2)
                        + (cp[2] - p_pos[2]).powi(2))
                    .sqrt()
                });
                cars_info.push((dist.unwrap_or(f32::INFINITY), source, actor, name, on, pos));
            }
        }
        cars_info.sort_by(|a, b| a.0.total_cmp(&b.0));
        for entry in cars_info.iter().take(8) {
            eprintln!(
                "  car dist={:.2}m src={:?} actor={:?} name='{}' on={} pos={:?}",
                entry.0, entry.1, entry.2, entry.3, entry.4, entry.5
            );
        }
    }

    // Tick 0: press E to board nearby taxi/car.
    let r0 = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    eprintln!(
        "MISE01 after E: in_car={} pos={:?} kmh={:.1}",
        r0.in_car, r0.player_pos, r0.car_speed_kmh
    );
    assert!(r0.in_car, "expected MISE01 E press to board nearby car");

    // Drive forward for 30 ticks, then brake for 10 ticks, then exit car.
    let mut last = r0;
    for _ in 0..30 {
        last = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
    }
    eprintln!(
        "MISE01 after driving: in_car={} kmh={:.1} gear={}",
        last.in_car, last.car_speed_kmh, last.car_gear
    );
    assert!(last.in_car);
    assert!(last.car_speed_kmh > 1.0, "kmh={}", last.car_speed_kmh);

    let r_brake = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                backward: 1.0,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    let brake_lights_count = session
        .gameplay_tick_state()
        .active_car_brake_lights
        .as_ref()
        .map_or(0, |(_, v)| v.len());
    eprintln!(
        "MISE01 braking: in_car={} brake_lights={brake_lights_count} kmh={:.1}",
        r_brake.in_car, r_brake.car_speed_kmh
    );

    let r_exit = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(!r_exit.in_car);
    assert_eq!(r_exit.mission_scripts.total_isolated_actors, 0);

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn weather_particles_default_and_mission_init_follow_rain_setting() {
    let mut state = GameplaySessionState::default();
    assert!(state.rain_effects_enabled);
    assert!(!state.weather_particles.rain_scene);
    assert_eq!(state.weather_particles.rain_intensity, 0.0);

    state.enable_freeride_economy("freekrajinanoc", [0.0, 0.0, 0.0], 0.0);
    assert!(state.weather_particles.rain_scene);
    assert!((state.weather_particles.rain_intensity - 0.65).abs() < 1e-6);

    state.enable_mise01_mission("mise01", [0.0, 0.0, 0.0], 0.0);
    assert!(!state.weather_particles.rain_scene);
    assert_eq!(state.weather_particles.rain_intensity, 0.0);
}

#[test]
fn milestone29_blended_stance_locomotion_visible_driver_cutscene_and_zero_leaks() {
    let fixture = TestFixture::new("m29-anim-blend");
    fixture.write("Models/Tommy.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
    fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/walk1.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/run1.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/back1.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/strafL1.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/strafR1.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/AutoRidicStativ.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/smrt stoj bricho A.5ds", &synthetic_5ds(b"base"));

    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();

    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    let player = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .create_mission_actor_for_test(2);
    let player_model = session
        .driver
        .create_model_frame(&mut session.arena, &session.resources, scene)
        .unwrap();
    assert_eq!(
        session
            .caches
            .open_static_model(
                &mut session.arena,
                &session.installation,
                player_model,
                b"Tommy.i3d",
                &mut session.cache_memory,
            )
            .unwrap(),
        0
    );
    let player_frame = player_model.root();
    session
        .arena
        .link_frame(player_frame, Some(primary), 0)
        .unwrap();
    session
        .arena
        .set_frame_position(player_frame, [0.0, 0.0, 0.0])
        .unwrap();
    session
        .arena
        .set_frame_direction(player_frame, [0.0, 0.0, 1.0], 0.0)
        .unwrap();
    session.arena.update_frame(player_frame).unwrap();
    session.arena.scene_add_frame(scene, player_frame).unwrap();
    session.arena.release(player_frame).unwrap();
    let player_ref = session.arena.lookup_reference(player_frame);
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .base_state_mut_for_test(player)
        .frame = Some(player_ref);
    session.game_inline.set_player(Some(player));

    let (_car, car_frame) =
        spawn_dummy_actor(&mut session, scene, 4, [1.5, 0.0, 0.0], [0.0, 0.0, 1.0]);

    // Cutscene helper ticks standing humans without T-pose.
    let cutscene_animated = session.tick_cutscene_animations(16).unwrap();
    assert!(cutscene_animated >= 1);

    // Tick 1: unarmed idle on slot 0.
    let r_idle = session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert!(r_idle.player_anim_ticked);
    assert_eq!(
        session.gameplay_tick_state().player_anim_blender.active_key,
        Some(HumanAnimKey::new(
            HumanWeaponStance::Unarmed,
            HumanLocomotionKind::Idle
        ))
    );

    // Tick 2: draw Pistol & walk forward -> initiates 2-slot cross-fade.
    let r_walk = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                select_weapon_slot: Some(1),
                forward: 1.0,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(r_walk.player_anim_ticked);
    assert_eq!(
        session.gameplay_tick_state().player_anim_blender.active_key,
        Some(HumanAnimKey::new(
            HumanWeaponStance::Pistol,
            HumanLocomotionKind::Walk
        ))
    );
    assert!(session.gameplay_tick_state().player_anim_blender.blending);

    // Finish cross-fade (~250ms total) and verify outgoing slot stops cleanly.
    for _ in 0..6 {
        session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
    }
    assert!(!session.gameplay_tick_state().player_anim_blender.blending);

    // With Pistol drawn, strafing right moves +X at ~FOOT_STRAFE_SPEED_MPS
    // while keeping Tommy facing cam_yaw (~0 rad instead of turning right).
    let x_before_strafe = session.game_inline.player_pos()[0];
    for _ in 0..4 {
        session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    right: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
    }
    let strafe_dx = session.game_inline.player_pos()[0] - x_before_strafe;
    assert!(
        (strafe_dx - FOOT_STRAFE_SPEED_MPS * 0.2).abs() < 0.08,
        "strafe_dx={strafe_dx}"
    );
    assert!(
        session.gameplay_tick_state().player_yaw.abs() < 0.05,
        "weapon-drawn yaw should face cam_yaw, got {}",
        session.gameplay_tick_state().player_yaw
    );
    assert_eq!(
        session.gameplay_tick_state().player_anim_blender.active_key,
        Some(HumanAnimKey::new(
            HumanWeaponStance::Pistol,
            HumanLocomotionKind::StrafeRight
        ))
    );

    // Switch to SMG and walk backward at ~FOOT_BACK_SPEED_MPS.
    let z_before_back = session.game_inline.player_pos()[2];
    for _ in 0..4 {
        session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    select_weapon_slot: Some(2),
                    backward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
    }
    let back_dz = z_before_back - session.game_inline.player_pos()[2];
    assert!(
        (back_dz - FOOT_BACK_SPEED_MPS * 0.2).abs() < 0.08,
        "back_dz={back_dz}"
    );
    assert_eq!(
        session.gameplay_tick_state().player_anim_blender.active_key,
        Some(HumanAnimKey::new(
            HumanWeaponStance::Smg,
            HumanLocomotionKind::Back
        ))
    );

    // Board car: Tommy stays visible inside cab at driver seat with CarDriver anim ticking.
    let r_car = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(r_car.in_car);
    assert!(r_car.player_anim_ticked);
    assert!(session.arena.graph.frame_is_on(player_frame).unwrap());
    assert_eq!(
        session.arena.links(player_frame).unwrap().parent,
        Some(car_frame)
    );
    let seat_pos = session.arena.frame_local_position(player_frame).unwrap();
    for (a, b) in seat_pos.iter().zip(DRIVER_SEAT_LOCAL_OFFSET) {
        assert!((a - b).abs() < 1e-4, "seat_pos={seat_pos:?}");
    }
    assert_eq!(
        session.gameplay_tick_state().player_anim_blender.active_key,
        Some(HumanAnimKey::new(
            HumanWeaponStance::Unarmed,
            HumanLocomotionKind::CarDriver
        ))
    );

    // Teardown leaves zero leaked frames or animation sets.
    session.release_gameplay_tick_host().unwrap();
    assert_eq!(
        *session.gameplay_tick_state(),
        GameplaySessionState::default()
    );
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn milestone30_crash_impact_engine_smoke_and_crosshair_telemetry() {
    use crate::combat_gameplay::CombatTarget;

    let fixture = TestFixture::new("m30-crash-smoke-aim");
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, _player_frame) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let (_car, _car_frame) =
        spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));

    // Initial telemetry: zero crosshair spread, hit flash, shake, and smoke.
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert_eq!(session.gameplay_tick_state().crosshair_spread(), 0.0);
    assert_eq!(session.gameplay_tick_state().crosshair_hit_flash(), 0.0);
    assert_eq!(session.gameplay_tick_state().crash_shake_ms, 0);
    assert_eq!(session.gameplay_tick_state().engine_smoke_alpha, 0.0);
    assert!(!session.gameplay_tick_state().player_moving);

    // Moving on foot raises player_moving and crosshair_spread to >= 0.25.
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                forward: 1.0,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(session.gameplay_tick_state().player_moving);
    assert!(
        (session.gameplay_tick_state().crosshair_spread() - 0.25).abs() < 1e-5,
        "spread={}",
        session.gameplay_tick_state().crosshair_spread()
    );

    // Camera-aligned aiming: place target to the right (+X) while Tommy faces +Z,
    // orbit camera +90 deg and draw+fire Colt 1911 on the same tick.
    let cur_pos = session.game_inline.player_pos();
    session.gameplay_tick.combat_targets.push(CombatTarget {
        id: 301,
        pos_xz: [cur_pos[0] + 15.0, cur_pos[2]],
        radius_m: 1.2,
        health: 100,
    });
    let r_shot = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                select_weapon_slot: Some(1),
                look_yaw_delta: FRAC_PI_2,
                fire_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert_eq!(r_shot.shots_fired, 1);
    assert_eq!(r_shot.hits_landed, 1);
    assert_eq!(session.gameplay_tick_state().crosshair_hit_flash_ms, 220);
    assert!((session.gameplay_tick_state().crosshair_hit_flash() - 1.0).abs() < 1e-6);
    assert!(
        session.gameplay_tick_state().crosshair_spread() > 0.2,
        "recoil spread={}",
        session.gameplay_tick_state().crosshair_spread()
    );

    // Hit flash decays smoothly to 0.0 over 250ms.
    for _ in 0..5 {
        session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
    }
    assert_eq!(session.gameplay_tick_state().crosshair_hit_flash_ms, 0);
    assert_eq!(session.gameplay_tick_state().crosshair_hit_flash(), 0.0);

    // Non-finite recoil guard keeps crosshair_spread finite.
    session.gameplay_tick.combat.recoil_pitch_rad = f32::NAN;
    assert!(session.gameplay_tick_state().crosshair_spread().is_finite());
    session.gameplay_tick.combat.recoil_pitch_rad = 0.0;

    // Board car for crash impact & engine smoke tests.
    let r_board = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(r_board.in_car);
    assert!(!session.gameplay_tick_state().player_moving);
    let initial_car_hp = session.gameplay_tick_state().combat.car_health;
    assert!((initial_car_hp - 100.0).abs() < 1e-4);

    // Hard braking alone (without collision) must NOT trigger crash damage.
    session.gameplay_tick.prev_car_speed_mps = 10.0;
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                backward: 1.0,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!((session.gameplay_tick_state().combat.car_health - initial_car_hp).abs() < 1e-4);
    assert_eq!(session.gameplay_tick_state().crash_shake_ms, 0);

    // Sudden unbraked speed drop (> 3.5 m/s) deals crash damage, sets shake, and shows "NÁRAZ!" toast.
    let cam_before_crash = session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap()
        .camera_pos;
    session.gameplay_tick.prev_car_speed_mps = 12.0;
    let r_crash = session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    let hp_after_crash = session.gameplay_tick_state().combat.car_health;
    // speed_drop = 12.0 -> damage = (12.0 * 3.2).clamp(4.0, 28.0) = 28.0.
    assert!(
        (initial_car_hp - hp_after_crash - 28.0).abs() < 0.1,
        "hp_before={initial_car_hp} hp_after={hp_after_crash}"
    );
    assert_eq!(session.gameplay_tick_state().crash_shake_ms, 280);
    assert!(
        (0.95..=1.0).contains(&session.gameplay_tick_state().crash_shake_intensity),
        "intensity={}",
        session.gameplay_tick_state().crash_shake_intensity
    );
    assert_eq!(
        session.gameplay_tick_state().combat.active_toast(),
        Some("NÁRAZ!")
    );
    assert!(r_crash.camera_pos.iter().all(|c| c.is_finite()));
    assert!(r_crash.camera_target.iter().all(|c| c.is_finite()));
    let shake_delta = ((r_crash.camera_pos[0] - cam_before_crash[0]).powi(2)
        + (r_crash.camera_pos[1] - cam_before_crash[1]).powi(2)
        + (r_crash.camera_pos[2] - cam_before_crash[2]).powi(2))
    .sqrt();
    assert!(
        shake_delta > 0.005 && shake_delta < 0.30,
        "expected bounded camera shake delta, got {shake_delta}"
    );

    // Car health is 72.0 (>= 45.0): engine smoke remains inactive.
    assert_eq!(session.gameplay_tick_state().engine_smoke_alpha, 0.0);

    // Crash shake decays cleanly to 0 over 300ms.
    for _ in 0..6 {
        session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
    }
    assert_eq!(session.gameplay_tick_state().crash_shake_ms, 0);
    assert_eq!(session.gameplay_tick_state().crash_shake_intensity, 0.0);

    // Drop car health below 45% (e.g., to 20.0) and verify engine_smoke_alpha rises smoothly
    // toward ((45.0 - 20.0) / 45.0) ~= 0.5556.
    session.gameplay_tick.combat.car_health = 20.0;
    for _ in 0..20 {
        session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
    }
    let expected_smoke = ((45.0_f32 - 20.0) / 45.0).clamp(0.20, 0.85);
    assert!(
        (session.gameplay_tick_state().engine_smoke_alpha - expected_smoke).abs() < 0.02,
        "smoke={} expected={expected_smoke}",
        session.gameplay_tick_state().engine_smoke_alpha
    );

    // Exiting the car clears engine_smoke_alpha back to 0.0.
    let r_exit = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(!r_exit.in_car);
    assert_eq!(session.gameplay_tick_state().engine_smoke_alpha, 0.0);

    // Teardown leaves zero leaks.
    session.release_gameplay_tick_host().unwrap();
    assert_eq!(
        *session.gameplay_tick_state(),
        GameplaySessionState::default()
    );
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn standalone_race_and_script_taxi_have_separate_progress_and_release_cleanly() {
    {
        let fixture = TestFixture::new("m31-autodrom");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (_car, car_frame) =
            spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        session.enable_mise01_mission("mise06-autodrom", [0.0, 0.0, 0.0], 0.0);
        assert!(session.gameplay_tick_state().autodrom_race.active);
        assert!(!session.gameplay_tick_state().mise01.active);
        let initial_rival0 = session.gameplay_tick_state().autodrom_race.rival_progress[0];

        // Board the race car and tick once -> race clock and AI rivals advance.
        let r_board = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_board.in_car);
        assert_eq!(
            session.gameplay_tick_state().autodrom_race.race_elapsed_ms,
            50
        );
        assert!(session.gameplay_tick_state().autodrom_race.rival_progress[0] > initial_rival0);

        // Drive onto checkpoint 0 and verify checkpoint advancement.
        let cp0 = session
            .gameplay_tick_state()
            .autodrom_race
            .next_checkpoint_xz()
            .expect("checkpoint 0 active");
        session
            .arena
            .set_frame_position(car_frame, [cp0[0], 0.0, cp0[1]])
            .unwrap();
        session.arena.update_frame(car_frame).unwrap();
        session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
        assert_eq!(
            session
                .gameplay_tick_state()
                .autodrom_race
                .checkpoints_passed,
            1
        );
        assert_eq!(
            session.gameplay_tick_state().autodrom_race.checkpoint_index,
            1
        );
        assert_eq!(
            session.gameplay_tick_state().autodrom_race.race_elapsed_ms,
            100
        );

        // Release and discard with zero leaks.
        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    // Driving to the old host distances without a script must not award
    // cash, post a destination or advance the campaign.
    {
        let fixture = TestFixture::new("m31-mise02a-taxi");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (_car, car_frame) =
            spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        session.enable_mise01_mission("mise02a-taxi", [0.0, 0.0, 0.0], 0.0);
        assert!(!session.gameplay_tick_state().campaign_chapter.active);
        assert!(!session.gameplay_tick_state().autodrom_race.active);
        assert!(!session.gameplay_tick_state().mise01.active);
        let cash_before = session.gameplay_tick_state().freeride_economy.cash_usd;

        let r_board = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(r_board.in_car);
        for distance in [75.0, 180.0, 265.0, 370.0] {
            session
                .arena
                .set_frame_position(car_frame, [0.0, 0.0, distance])
                .unwrap();
            session.arena.update_frame(car_frame).unwrap();
            session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
            let state = session.gameplay_tick_state();
            assert_eq!(state.freeride_economy.cash_usd, cash_before);
            assert!(state.script_waypoint.is_none());
            assert_eq!(session.next_campaign_transition_target(), None);
        }
        // Release and discard with zero leaks.
        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}

#[test]
fn milestone32_3d_weapon_attach_slide_kickback_melee_and_zero_leaks() {
    use crate::combat_gameplay::{CombatTarget, BAT_DAMAGE, MELEE_FIST_DAMAGE, SHOTGUN_DAMAGE};
    use crate::weapon_models::{
        GAMEITEM_BASEBALL_BAT, GAMEITEM_COLT_1911, GAMEITEM_SHOTGUN, GAMEITEM_THOMPSON,
        ITEM_DEF_RECORD_BYTES,
    };

    let fixture = TestFixture::new("m32-3d-weapons");

    // Build synthetic `tables/predmety.def` with authentic GAMEITEM_* indices.
    let mut predmety = vec![0u8; (GAMEITEM_SHOTGUN + 1) * ITEM_DEF_RECORD_BYTES];
    let write_item = |buf: &mut [u8], id: usize, name: &[u8], model: &[u8]| {
        let base = id * ITEM_DEF_RECORD_BYTES;
        buf[base..base + name.len()].copy_from_slice(name);
        buf[base + 0x24..base + 0x24 + model.len()].copy_from_slice(model);
    };
    write_item(
        &mut predmety,
        GAMEITEM_BASEBALL_BAT,
        b"Baseballka",
        b"baseball.i3d",
    );
    write_item(
        &mut predmety,
        GAMEITEM_COLT_1911,
        b"Colt 1911",
        b"colt1911.i3d",
    );
    write_item(
        &mut predmety,
        GAMEITEM_THOMPSON,
        b"Thompson 1928",
        b"thompson.i3d",
    );
    write_item(&mut predmety, GAMEITEM_SHOTGUN, b"Pumpa", b"pumpa.i3d");
    fixture.write("tables/predmety.def", &predmety);

    // Synthetic 3D `.4ds` models: Tommy with `r_hand`, Colt 1911 with `zaver1` slide,
    // plus Thompson, Pump Shotgun, and Baseball Bat.
    fixture.write(
        "Models/Tommy.4ds",
        &four_ds(&[dummy_frame_bytes(b"base"), dummy_frame_bytes(b"r_hand")]),
    );
    fixture.write(
        "Models/colt1911.4ds",
        &four_ds(&[dummy_frame_bytes(b"zaver1")]),
    );
    fixture.write(
        "Models/thompson.4ds",
        &four_ds(&[dummy_frame_bytes(b"body")]),
    );
    fixture.write("Models/pumpa.4ds", &four_ds(&[dummy_frame_bytes(b"body")]));
    fixture.write(
        "Models/baseball.4ds",
        &four_ds(&[dummy_frame_bytes(b"body")]),
    );

    // Synthetic `.5ds` clips so idle & MeleeSwing animations bind and tick.
    fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/boj basb z LH.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/boj box L direct.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/AutoRidicStativ.5ds", &synthetic_5ds(b"base"));

    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();

    // Spawn Tommy as a real loaded `I3D_model` containing the `r_hand` bone.
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    let player = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .create_mission_actor_for_test(2);
    let player_model = session
        .driver
        .create_model_frame(&mut session.arena, &session.resources, scene)
        .unwrap();
    assert_eq!(
        session
            .caches
            .open_static_model(
                &mut session.arena,
                &session.installation,
                player_model,
                b"Tommy.i3d",
                &mut session.cache_memory,
            )
            .unwrap(),
        0
    );
    let player_frame = player_model.root();
    session
        .arena
        .link_frame(player_frame, Some(primary), 0)
        .unwrap();
    session
        .arena
        .set_frame_position(player_frame, [0.0, 0.0, 0.0])
        .unwrap();
    session
        .arena
        .set_frame_direction(player_frame, [0.0, 0.0, 1.0], 0.0)
        .unwrap();
    session.arena.update_frame(player_frame).unwrap();
    session.arena.scene_add_frame(scene, player_frame).unwrap();
    session.arena.release(player_frame).unwrap();
    let player_ref = session.arena.lookup_reference(player_frame);
    session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .base_state_mut_for_test(player)
        .frame = Some(player_ref);
    session.game_inline.set_player(Some(player));

    let r_hand = find_child_frame(
        &session.arena,
        player_frame,
        Some(b"r_hand"),
        ENUMF_ALL,
        MAX_LOOKUP_VISITS,
    )
    .unwrap()
    .expect("Tommy model must contain r_hand bone");

    // Nearby car for in-car detach/re-attach verification.
    let (_car, _car_frame) =
        spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);

    // Verify 6-slot inventory defaults (4 core slots + Molotov & Frag Grenade).
    let inv = session.gameplay_tick_state().weapons;
    assert_eq!(inv.slots.len(), 6);
    assert_eq!(inv.slots[0].label, "COLT 1911");
    assert_eq!(
        (
            inv.slots[0].loaded,
            inv.slots[0].reserve,
            inv.slots[0].mag_size
        ),
        (7, 42, 7)
    );
    assert_eq!(inv.slots[1].label, "THOMPSON 1928");
    assert_eq!(
        (
            inv.slots[1].loaded,
            inv.slots[1].reserve,
            inv.slots[1].mag_size
        ),
        (50, 150, 50)
    );
    assert_eq!(inv.slots[2].label, "PUMP SHOTGUN");
    assert_eq!(
        (
            inv.slots[2].loaded,
            inv.slots[2].reserve,
            inv.slots[2].mag_size
        ),
        (8, 32, 8)
    );
    assert_eq!(inv.slots[3].label, "BASEBALLKA");
    assert_eq!(
        (
            inv.slots[3].loaded,
            inv.slots[3].reserve,
            inv.slots[3].mag_size
        ),
        (0, 0, 0)
    );

    // Tick 1 (holstered): predmety.def loads lazily, no 3D weapon attached.
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert!(session.gameplay_tick_state().weapon_visual.items_loaded);
    assert_eq!(
        session.gameplay_tick_state().weapon_visual.items.len(),
        GAMEITEM_SHOTGUN + 1
    );
    assert_eq!(
        session.gameplay_tick_state().weapon_visual.attached_slot,
        None
    );
    assert_eq!(
        session
            .gameplay_tick_state()
            .weapon_visual
            .weapon_model_frame,
        None
    );

    // Select slot 1 (Colt 1911) and fire: attaches to `r_hand`, caches `zaver1`, kicks slide back -0.04m!
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                select_weapon_slot: Some(1),
                fire_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert_eq!(
        session.gameplay_tick_state().weapon_visual.attached_slot,
        Some(0)
    );
    let colt_frame = session
        .gameplay_tick_state()
        .weapon_visual
        .weapon_model_frame
        .expect("Colt 1911 3D model attached");
    assert_eq!(
        session.arena.links(colt_frame).unwrap().parent,
        Some(r_hand)
    );
    let slide_frame = session
        .gameplay_tick_state()
        .weapon_visual
        .slide_frame
        .expect("Colt 1911 zaver1 slide cached");
    assert_eq!(
        session.gameplay_tick_state().weapon_visual.slide_kick_ms,
        120
    );
    let slide_pos_kick = session.arena.frame_local_position(slide_frame).unwrap();
    assert!(
        (slide_pos_kick[2] - (-0.04)).abs() < 1e-5,
        "slide_pos_kick={slide_pos_kick:?}"
    );

    // Decay slide kickback over 60ms -> halfway (-0.02m), then another 60ms -> back to 0.0m.
    session
        .tick_gameplay(60, &GameplayInputState::default())
        .unwrap();
    assert_eq!(
        session.gameplay_tick_state().weapon_visual.slide_kick_ms,
        60
    );
    let slide_pos_mid = session.arena.frame_local_position(slide_frame).unwrap();
    assert!(
        (slide_pos_mid[2] - (-0.02)).abs() < 1e-5,
        "slide_pos_mid={slide_pos_mid:?}"
    );
    session
        .tick_gameplay(60, &GameplayInputState::default())
        .unwrap();
    assert_eq!(session.gameplay_tick_state().weapon_visual.slide_kick_ms, 0);
    let slide_pos_rest = session.arena.frame_local_position(slide_frame).unwrap();
    assert!(
        slide_pos_rest[2].abs() < 1e-5,
        "slide_pos_rest={slide_pos_rest:?}"
    );

    // Switch to slot 2 (Thompson 1928): old Colt model cleanly released, Thompson attached to `r_hand`.
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                select_weapon_slot: Some(2),
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(session.arena.frame(colt_frame).is_err());
    assert_eq!(
        session.gameplay_tick_state().weapon_visual.attached_slot,
        Some(1)
    );
    assert_eq!(
        session.gameplay_tick_state().weapon_visual.slide_frame,
        None
    );
    let thompson_frame = session
        .gameplay_tick_state()
        .weapon_visual
        .weapon_model_frame
        .expect("Thompson 3D model attached");
    assert_eq!(
        session.arena.links(thompson_frame).unwrap().parent,
        Some(r_hand)
    );

    // Switch to slot 3 (Pump Shotgun) and verify rifle firing stance + 65 dmg hitscan within 28m.
    session.gameplay_tick.combat_targets.push(CombatTarget {
        id: 320,
        pos_xz: [0.0, 10.0],
        radius_m: 1.2,
        health: 100,
    });
    for _ in 0..4 {
        session
            .tick_gameplay(80, &GameplayInputState::default())
            .unwrap();
    }
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                select_weapon_slot: Some(3),
                fire_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(session.arena.frame(thompson_frame).is_err());
    assert_eq!(
        session.gameplay_tick_state().weapon_visual.attached_slot,
        Some(2)
    );
    let shotgun_frame = session
        .gameplay_tick_state()
        .weapon_visual
        .weapon_model_frame
        .expect("Pump Shotgun 3D model attached");
    assert_eq!(
        session.arena.links(shotgun_frame).unwrap().parent,
        Some(r_hand)
    );
    assert_eq!(session.gameplay_tick_state().weapons.active().loaded, 7);
    assert_eq!(
        session.gameplay_tick_state().player_anim_blender.active_key,
        Some(HumanAnimKey::new(
            HumanWeaponStance::Rifle,
            HumanLocomotionKind::Firing
        ))
    );
    let target_hp = session
        .gameplay_tick
        .combat_targets
        .iter()
        .find(|t| t.id == 320)
        .unwrap()
        .health;
    assert_eq!(target_hp, 100 - SHOTGUN_DAMAGE);

    // Switch to slot 4 (Baseball Bat): melee slot can fire without ammo, cannot reload.
    // Wait out shotgun fire cooldown (650ms) before swinging.
    for _ in 0..10 {
        session
            .tick_gameplay(70, &GameplayInputState::default())
            .unwrap();
    }
    // Slot 3 shares the idle locomotion key with the Thompson. The clip
    // selector still uses the shotgun item to resolve the rifle stance.
    let idle = HumanAnimKey::new(HumanWeaponStance::Smg, HumanLocomotionKind::Idle);
    assert_eq!(
        session.gameplay_tick_state().player_anim_blender.active_key,
        Some(idle)
    );
    assert_eq!(
        session.effective_player_anim_key(idle),
        HumanAnimKey::new(HumanWeaponStance::Rifle, HumanLocomotionKind::Idle)
    );
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                select_weapon_slot: Some(4),
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(session.arena.frame(shotgun_frame).is_err());
    assert_eq!(
        session.gameplay_tick_state().weapon_visual.attached_slot,
        Some(3)
    );
    let bat_frame = session
        .gameplay_tick_state()
        .weapon_visual
        .weapon_model_frame
        .expect("Baseball Bat 3D model attached");
    assert_eq!(session.arena.links(bat_frame).unwrap().parent, Some(r_hand));
    assert!(session.gameplay_tick_state().weapons.can_fire_now());
    assert!(!session.gameplay_tick_state().weapons.can_reload_now());

    // Place close melee target 2.0m ahead (+Z) and swing Baseball Bat.
    session.gameplay_tick.combat_targets.push(CombatTarget {
        id: 321,
        pos_xz: [0.0, 2.0],
        radius_m: 1.0,
        health: 100,
    });
    let shots_before_bat = session.gameplay_tick_state().combat.shots_fired;
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                fire_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert_eq!(
        session.gameplay_tick_state().combat.shots_fired,
        shots_before_bat
    );
    assert!(session.gameplay_tick_state().combat.is_melee_swinging());
    assert_eq!(
        session.gameplay_tick_state().player_anim_blender.active_key,
        Some(HumanAnimKey::new(
            HumanWeaponStance::Unarmed,
            HumanLocomotionKind::MeleeSwing
        ))
    );
    let melee_hp_after_bat = session
        .gameplay_tick
        .combat_targets
        .iter()
        .find(|t| t.id == 321)
        .unwrap()
        .health;
    assert_eq!(melee_hp_after_bat, 100 - BAT_DAMAGE);

    // Holster (`Q`): detaches Baseball Bat cleanly. Wait out melee cooldown, then unarmed punch!
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                toggle_holster: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(session.arena.frame(bat_frame).is_err());
    assert_eq!(
        session.gameplay_tick_state().weapon_visual.attached_slot,
        None
    );
    assert_eq!(
        session
            .gameplay_tick_state()
            .weapon_visual
            .weapon_model_frame,
        None
    );
    for _ in 0..8 {
        session
            .tick_gameplay(60, &GameplayInputState::default())
            .unwrap();
    }
    assert!(!session.gameplay_tick_state().combat.is_melee_swinging());

    // Unarmed fist punch while holstered hits target within 2.4m for MELEE_FIST_DAMAGE (20).
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                fire_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(session.gameplay_tick_state().combat.is_melee_swinging());
    assert_eq!(
        session.gameplay_tick_state().player_anim_blender.active_key,
        Some(HumanAnimKey::new(
            HumanWeaponStance::Unarmed,
            HumanLocomotionKind::MeleeSwing
        ))
    );
    let melee_hp_after_punch = session
        .gameplay_tick
        .combat_targets
        .iter()
        .find(|t| t.id == 321)
        .unwrap()
        .health;
    assert_eq!(melee_hp_after_punch, 100 - BAT_DAMAGE - MELEE_FIST_DAMAGE);

    // Equip Colt 1911, board car -> weapon detaches while driving; exit car -> re-attaches!
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                select_weapon_slot: Some(1),
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert_eq!(
        session.gameplay_tick_state().weapon_visual.attached_slot,
        Some(0)
    );
    let colt_before_car = session
        .gameplay_tick_state()
        .weapon_visual
        .weapon_model_frame
        .unwrap();

    let r_car = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(r_car.in_car);
    assert!(session.arena.frame(colt_before_car).is_err());
    assert_eq!(
        session.gameplay_tick_state().weapon_visual.attached_slot,
        None
    );

    let r_foot = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(!r_foot.in_car);
    assert_eq!(
        session.gameplay_tick_state().weapon_visual.attached_slot,
        Some(0)
    );
    let colt_final = session
        .gameplay_tick_state()
        .weapon_visual
        .weapon_model_frame
        .expect("Colt re-attached after car exit");
    assert_eq!(
        session.arena.links(colt_final).unwrap().parent,
        Some(r_hand)
    );

    // Teardown while weapon is still attached must leave strictly zero leaks!
    session.release_gameplay_tick_host().unwrap();
    assert!(session.arena.frame(colt_final).is_err());
    assert_eq!(
        *session.gameplay_tick_state(),
        GameplaySessionState::default()
    );
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn ballistics_and_steamship_tick_release_cleanly() {
    use crate::campaign_missions::ParnikPhase;
    use crate::combat_gameplay::CombatTarget;

    // --- Part 1: Gunshot ballistics FX (casings, tracers, impact sparks, muzzle star, retry clear) ---
    {
        let fixture = TestFixture::new("m33-ballistics-fx");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // Place target directly ahead so Colt 1911 shot lands and spawns 5 impact sparks.
        session.gameplay_tick.combat_targets.push(CombatTarget {
            id: 330,
            pos_xz: [0.0, 10.0],
            radius_m: 1.5,
            health: 100,
        });

        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(1),
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();

        let fx = &session.gameplay_tick_state().ballistics_fx;
        assert_eq!(fx.casings.len(), 1);
        assert!(!fx.casings[0].is_shotgun_hull);
        assert_eq!(fx.tracers.len(), 1);
        assert!(!fx.tracers[0].is_pellet);
        assert_eq!(fx.sparks.len(), 5);
        assert_eq!(fx.muzzle_star_ms, 75);
        assert!((fx.muzzle_star_scale - 1.0).abs() < 1e-6);

        // Advance time so muzzle star and tracers expire, while casing remains briefly.
        for _ in 0..4 {
            session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
        }
        assert_eq!(
            session.gameplay_tick_state().ballistics_fx.muzzle_star_ms,
            0
        );
        assert!(session
            .gameplay_tick_state()
            .ballistics_fx
            .tracers
            .is_empty());

        // Clear targets and fire Pump Shotgun (slot 3): spawns red hull + 5 buckshot pellet tracers.
        session.gameplay_tick.combat_targets.clear();
        for _ in 0..4 {
            session
                .tick_gameplay(70, &GameplayInputState::default())
                .unwrap();
        }
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(3),
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();

        let fx_shotgun = &session.gameplay_tick_state().ballistics_fx;
        assert!(fx_shotgun.casings.iter().any(|c| c.is_shotgun_hull));
        assert_eq!(fx_shotgun.tracers.len(), 5);
        assert!(fx_shotgun.tracers.iter().all(|t| t.is_pellet));
        assert_eq!(fx_shotgun.muzzle_star_ms, 75);
        assert!((fx_shotgun.muzzle_star_scale - 1.6).abs() < 1e-6);

        // Retry from game over must clear all active ballistics FX.
        session.gameplay_tick.combat.game_over = true;
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    retry_game_over: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        let fx_cleared = &session.gameplay_tick_state().ballistics_fx;
        assert!(fx_cleared.casings.is_empty());
        assert!(fx_cleared.tracers.is_empty());
        assert!(fx_cleared.sparks.is_empty());
        assert_eq!(fx_cleared.muzzle_star_ms, 0);

        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    // Story `mise14-parnik` is natively owned by `scene2.bin` VM; the synthetic host
    // steamship fallback activates only when explicitly opted into.
    {
        let fixture = TestFixture::new("m33-mise14-parnik");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        session.enable_mise01_mission("mise14-parnik", [0.0, 0.0, 0.0], 0.0);
        assert!(
            !session.gameplay_tick_state().mise14_parnik.active,
            "story mise14-parnik must default to native VM ownership"
        );
        session.enable_synthetic_parnik_mission([0.0, 0.0, 0.0], 0.0);
        assert!(session.gameplay_tick_state().mise14_parnik.active);
        assert!(!session.gameplay_tick_state().mise01.active);
        assert_eq!(
            session.gameplay_tick_state().mise14_parnik.phase,
            ParnikPhase::FindCouncilman
        );

        // Approach the councilman on the upper deck stage -> EliminateCouncilman.
        let councilman = session.gameplay_tick_state().mise14_parnik.councilman_xz;
        session
            .arena
            .set_frame_position(player_frame, [councilman[0], 0.0, councilman[1] - 8.0])
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().mise14_parnik.phase,
            ParnikPhase::EliminateCouncilman
        );

        // Fire Colt 1911 at the councilman -> spawns ballistics FX & transitions to EscapeToBoat.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(1),
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(session.gameplay_tick_state().ballistics_fx.casings.len(), 1);
        assert_eq!(
            session.gameplay_tick_state().mise14_parnik.phase,
            ParnikPhase::EscapeToBoat
        );

        // Reach Paulie's stern escape boat -> MissionComplete.
        let boat = session
            .gameplay_tick_state()
            .mise14_parnik
            .active_waypoint_xz()
            .expect("boat waypoint active");
        session
            .arena
            .set_frame_position(player_frame, [boat[0], 0.0, boat[1]])
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().mise14_parnik.phase,
            ParnikPhase::MissionComplete
        );
        assert!(session
            .gameplay_tick_state()
            .mise14_parnik
            .mission_banner()
            .is_some());

        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}

fn spawn_named_dummy_actor(
    session: &mut MissionLoadSession,
    scene: SceneKey,
    actor_kind: u32,
    name: &[u8],
    pos: [f32; 3],
    dir: [f32; 3],
) -> (ActorReferenceId, FrameKey) {
    let (actor, frame) = spawn_dummy_actor(session, scene, actor_kind, pos, dir);
    session.arena.set_frame_name(frame, Some(name)).unwrap();
    (actor, frame)
}

#[test]
fn milestone34_fallback_spawn_priority_tommy_free_walk_and_zero_leaks() {
    let fixture = TestFixture::new("m34-fallback-tommy");
    let (mut session, scene, cam) = open_gameplay_test_session(&fixture);

    // Place competing candidates: active camera, EnergyMeter, interior detector, and Tommy entity.
    session
        .arena
        .set_frame_position(cam.frame(), [100.0, 7.0, 150.0])
        .unwrap();
    session
        .arena
        .set_frame_direction(cam.frame(), [0.0, 0.0, 1.0], 0.0)
        .unwrap();
    session.arena.update_frame(cam.frame()).unwrap();

    spawn_named_dummy_actor(
        &mut session,
        scene,
        5,
        b"EnergyMeter",
        [900.0, 50.0, 900.0],
        [0.0, 0.0, 1.0],
    );
    spawn_named_dummy_actor(
        &mut session,
        scene,
        5,
        b"recepc_hotel",
        [200.0, 2.0, 300.0],
        [0.0, 0.0, 1.0],
    );
    spawn_named_dummy_actor(
        &mut session,
        scene,
        27,
        b"Tommy_hotel",
        [-531.8, 5.5, -437.9],
        [1.0, 0.0, 0.0],
    );

    // Tick 1: Tier 1 Tommy* entity must win over active camera and detectors.
    let r1 = session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert!(session.gameplay_tick_state().free_camera_anchor_active);
    assert_eq!(session.gameplay_tick_state().camera_distance_mode, 2);
    assert!(
        (r1.player_pos[0] - (-531.8)).abs() < 1e-3,
        "pos={:?}",
        r1.player_pos
    );
    assert!(
        (r1.player_pos[1] - 5.5).abs() < 1e-3,
        "pos={:?}",
        r1.player_pos
    );
    assert!(
        (r1.player_pos[2] - (-437.9)).abs() < 1e-3,
        "pos={:?}",
        r1.player_pos
    );
    assert!(
        (r1.player_yaw - FRAC_PI_2).abs() < 1e-3,
        "yaw={}",
        r1.player_yaw
    );
    assert!(
        (r1.camera_pos[1] - (5.5 + FREE_CAM_EYE_HEIGHT_M)).abs() < 1e-2,
        "cam_pos={:?}",
        r1.camera_pos
    );
    assert!(
        r1.camera_target[0] > r1.camera_pos[0] + 5.0,
        "cam_pos={:?} cam_target={:?}",
        r1.camera_pos,
        r1.camera_target
    );

    // WASD free-walk + Mouse-Look exploration works cleanly inside the scene.
    let walk_look = GameplayInputState {
        forward: 1.0,
        look_yaw_delta: 0.05,
        look_pitch_delta: -0.02,
        ..GameplayInputState::default()
    };
    let mut last = r1.clone();
    for _ in 0..8 {
        last = session.tick_gameplay(50, &walk_look).unwrap();
    }
    assert!(
        last.player_pos[0] > r1.player_pos[0] + 0.4,
        "start={:?} walked={:?}",
        r1.player_pos,
        last.player_pos
    );
    assert!(
        last.player_yaw > r1.player_yaw + 0.2,
        "yaw before={} after={}",
        r1.player_yaw,
        last.player_yaw
    );
    assert!(
        last.camera_target[1] > last.camera_pos[1] + 0.5,
        "pitch up look: cam={:?} target={:?}",
        last.camera_pos,
        last.camera_target
    );

    session.release_gameplay_tick_host().unwrap();
    assert_eq!(
        *session.gameplay_tick_state(),
        GameplaySessionState::default()
    );
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn milestone34_fallback_spawn_tiers_camera_detector_default_and_actor_player_unchanged() {
    // --- Tier 2a: Active camera wins when Tommy* is at/near origin, beating detectors & EnergyMeter ---
    {
        let fixture = TestFixture::new("m34-fallback-active-cam");
        let (mut session, scene, cam) = open_gameplay_test_session(&fixture);

        // Origin and near-origin Tommy entities (len_sq <= 0.25) must be skipped.
        spawn_named_dummy_actor(
            &mut session,
            scene,
            27,
            b"Tommy_origin",
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        spawn_named_dummy_actor(
            &mut session,
            scene,
            27,
            b"Player_tiny",
            [0.1, 0.1, 0.1],
            [0.0, 0.0, 1.0],
        );
        spawn_named_dummy_actor(
            &mut session,
            scene,
            5,
            b"EnergyMeter",
            [50.0, 5.0, 50.0],
            [0.0, 0.0, 1.0],
        );
        spawn_named_dummy_actor(
            &mut session,
            scene,
            5,
            b"bar_saliery",
            [-1783.0, -5.5, 20.0],
            [0.0, 0.0, 1.0],
        );

        session
            .arena
            .set_frame_position(cam.frame(), [-120.0, 4.2, 85.0])
            .unwrap();
        session
            .arena
            .set_frame_direction(cam.frame(), [-1.0, 0.0, 0.0], 0.0)
            .unwrap();
        session.arena.update_frame(cam.frame()).unwrap();

        let r = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(
            (r.camera_pos[0] - (-120.0)).abs() < 1e-3,
            "cam={:?}",
            r.camera_pos
        );
        assert!(
            (r.camera_pos[1] - 4.2).abs() < 1e-3,
            "cam={:?}",
            r.camera_pos
        );
        assert!(
            (r.camera_pos[2] - 85.0).abs() < 1e-3,
            "cam={:?}",
            r.camera_pos
        );
        assert!(
            r.camera_target[0] < r.camera_pos[0] - 5.0,
            "cam={:?} target={:?}",
            r.camera_pos,
            r.camera_target
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    // --- Tier 2b: Named "intro_cam" frame wins when active_camera is at origin ---
    {
        let fixture = TestFixture::new("m34-fallback-named-cam");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();

        let intro_cam = session.arena.create_dummy_frame().unwrap();
        session
            .arena
            .set_frame_name(intro_cam, Some(b"intro_cam"))
            .unwrap();
        session
            .arena
            .link_frame(intro_cam, Some(primary), 0)
            .unwrap();
        session
            .arena
            .set_frame_position(intro_cam, [42.0, 3.0, -77.0])
            .unwrap();
        session
            .arena
            .set_frame_direction(intro_cam, [0.0, 0.0, -1.0], 0.0)
            .unwrap();
        session.arena.update_frame(intro_cam).unwrap();
        session.arena.scene_add_frame(scene, intro_cam).unwrap();
        session.arena.release(intro_cam).unwrap();

        spawn_named_dummy_actor(
            &mut session,
            scene,
            5,
            b"bar_start",
            [300.0, 1.0, 300.0],
            [0.0, 0.0, 1.0],
        );

        let r = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(
            (r.camera_pos[0] - 42.0).abs() < 1e-3,
            "cam={:?}",
            r.camera_pos
        );
        assert!(
            (r.camera_pos[1] - 3.0).abs() < 1e-3,
            "cam={:?}",
            r.camera_pos
        );
        assert!(
            (r.camera_pos[2] - (-77.0)).abs() < 1e-3,
            "cam={:?}",
            r.camera_pos
        );
        assert!(
            r.camera_target[2] < r.camera_pos[2] - 5.0,
            "cam={:?} target={:?}",
            r.camera_pos,
            r.camera_target
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    // --- Tier 3: Named interior detector wins over generic detector & skips EnergyMeter ---
    {
        let fixture = TestFixture::new("m34-fallback-detector");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);

        spawn_named_dummy_actor(
            &mut session,
            scene,
            5,
            b"EnergyMeter",
            [500.0, 20.0, 500.0],
            [0.0, 0.0, 1.0],
        );
        spawn_named_dummy_actor(
            &mut session,
            scene,
            5,
            b"misc_trigger",
            [80.0, 1.0, 80.0],
            [0.0, 0.0, 1.0],
        );
        spawn_named_dummy_actor(
            &mut session,
            scene,
            5,
            b"saliery_bar_main",
            [-1783.0, -5.5, 20.0],
            [0.0, 0.0, 1.0],
        );

        let r = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(
            (r.player_pos[0] - (-1783.0)).abs() < 1e-2,
            "pos={:?}",
            r.player_pos
        );
        assert!(
            (r.player_pos[1] - (-5.5)).abs() < 1e-2,
            "pos={:?}",
            r.player_pos
        );
        assert!(
            (r.player_pos[2] - 20.0).abs() < 1e-2,
            "pos={:?}",
            r.player_pos
        );
        assert!(
            (r.camera_pos[1] - (-5.5 + FREE_CAM_EYE_HEIGHT_M)).abs() < 1e-2,
            "cam={:?}",
            r.camera_pos
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    // --- Tier 4: Default [10.0, 5.0, 10.0] when only EnergyMeter & non-finite/origin actors exist ---
    {
        let fixture = TestFixture::new("m34-fallback-default");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);

        spawn_named_dummy_actor(
            &mut session,
            scene,
            5,
            b"EnergyMeter",
            [500.0, 20.0, 500.0],
            [0.0, 0.0, 1.0],
        );
        let (_bad_actor, bad_frame) = spawn_named_dummy_actor(
            &mut session,
            scene,
            27,
            b"Tommy_nan",
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        let _ = session
            .arena
            .set_frame_position(bad_frame, [f32::NAN, 1.0, 2.0]);

        let r = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert_eq!(r.player_pos, FALLBACK_DEFAULT_SPAWN_POS);
        assert!(r.camera_pos.iter().all(|v| v.is_finite()));
        assert!(r.camera_target.iter().all(|v| v.is_finite()));

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    // --- Guardrail: Real ACTOR_PLAYER scenes are completely unaffected ---
    {
        let fixture = TestFixture::new("m34-actor-player-unchanged");
        let (mut session, scene, cam) = open_gameplay_test_session(&fixture);

        // Real ACTOR_PLAYER at origin [0, 0, 0] must NOT trigger fallback spawn!
        let (player, _player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // Add tempting fallback candidates that must be completely ignored.
        session
            .arena
            .set_frame_position(cam.frame(), [100.0, 7.0, 150.0])
            .unwrap();
        session.arena.update_frame(cam.frame()).unwrap();
        spawn_named_dummy_actor(
            &mut session,
            scene,
            27,
            b"Tommy_cutscene",
            [-531.8, 5.5, -437.9],
            [1.0, 0.0, 0.0],
        );
        spawn_named_dummy_actor(
            &mut session,
            scene,
            5,
            b"recepc_hotel",
            [200.0, 2.0, 300.0],
            [0.0, 0.0, 1.0],
        );

        let r = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(!session.gameplay_tick_state().free_camera_anchor_active);
        assert_eq!(session.gameplay_tick_state().camera_distance_mode, 0);
        assert_eq!(r.player_pos, [0.0, 0.0, 0.0]);
        assert!(
            (r.camera_pos[2] - (-3.6)).abs() < 0.1,
            "cam={:?}",
            r.camera_pos
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}

#[test]
fn throwables_hostile_return_fire_medkit_and_campaign_transition_release_cleanly() {
    use crate::campaign_missions::ChapterPhase;
    use crate::combat_gameplay::{
        GRENADE_COOLDOWN_MS, GRENADE_INITIAL_AMMO, GRENADE_LABEL, MOLOTOV_COOLDOWN_MS,
        MOLOTOV_INITIAL_AMMO, MOLOTOV_LABEL, SLOT_GRENADE, SLOT_MOLOTOV,
    };
    use crate::grenade_explosions::{ThrowableKind, MOLOTOV_SMALL_FIRE_COUNT};

    // Exercise the standalone host loadout, both models, flight and impact.
    {
        let fixture = TestFixture::new("m35-throwables-freeride");
        fixture.write(
            "Models/Tommy.4ds",
            &four_ds(&[dummy_frame_bytes(b"base"), dummy_frame_bytes(b"r_hand")]),
        );
        fixture.write("Models/2mol.4ds", &four_ds(&[dummy_frame_bytes(b"bottle")]));
        fixture.write(
            "Models/2grenade.4ds",
            &four_ds(&[dummy_frame_bytes(b"body")]),
        );
        fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
        fixture.write("Anims/boj basb z LH.5ds", &synthetic_5ds(b"base"));

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        session
            .select_host_message_pump(HostMessagePumpMode::NoWindow)
            .unwrap();

        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        let player = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(2);
        let player_model = session
            .driver
            .create_model_frame(&mut session.arena, &session.resources, scene)
            .unwrap();
        assert_eq!(
            session
                .caches
                .open_static_model(
                    &mut session.arena,
                    &session.installation,
                    player_model,
                    b"Tommy.i3d",
                    &mut session.cache_memory,
                )
                .unwrap(),
            0
        );
        let player_frame = player_model.root();
        session
            .arena
            .link_frame(player_frame, Some(primary), 0)
            .unwrap();
        session
            .arena
            .set_frame_position(player_frame, [0.0, 0.0, 0.0])
            .unwrap();
        session
            .arena
            .set_frame_direction(player_frame, [0.0, 0.0, 1.0], 0.0)
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session.arena.scene_add_frame(scene, player_frame).unwrap();
        session.arena.release(player_frame).unwrap();
        let player_ref = session.arena.lookup_reference(player_frame);
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(player)
            .frame = Some(player_ref);
        session.game_inline.set_player(Some(player));

        let r_hand = find_child_frame(
            &session.arena,
            player_frame,
            Some(b"r_hand"),
            ENUMF_ALL,
            MAX_LOOKUP_VISITS,
        )
        .unwrap()
        .expect("Tommy model has r_hand bone");

        // Verify 6-slot weapon inventory defaults for Molotov (slot 4) & Frag Grenade (slot 5).
        let inv = session.gameplay_tick_state().weapons;
        assert_eq!(inv.slots.len(), 6);
        assert_eq!(inv.slots[SLOT_MOLOTOV].label, MOLOTOV_LABEL);
        assert_eq!(inv.slots[SLOT_MOLOTOV].loaded, MOLOTOV_INITIAL_AMMO as u16);
        assert_eq!(inv.slots[SLOT_MOLOTOV].reserve, 0);
        assert_eq!(inv.slots[SLOT_MOLOTOV].cooldown_ms, MOLOTOV_COOLDOWN_MS);
        assert!(inv.slots[SLOT_MOLOTOV].is_throwable);
        assert_eq!(inv.slots[SLOT_GRENADE].label, GRENADE_LABEL);
        assert_eq!(inv.slots[SLOT_GRENADE].loaded, GRENADE_INITIAL_AMMO as u16);
        assert_eq!(inv.slots[SLOT_GRENADE].reserve, 0);
        assert_eq!(inv.slots[SLOT_GRENADE].cooldown_ms, GRENADE_COOLDOWN_MS);
        assert!(inv.slots[SLOT_GRENADE].is_throwable);

        session.enable_mise01_mission("free_day", [0.0, 0.0, 0.0], 0.0);
        assert_eq!(
            session.gameplay_tick_state().active_mission_name,
            "free_day"
        );
        assert!(session.gameplay_tick_state().freeride_economy.active);
        assert!(session.uses_host_weapons());
        assert!(!session.gameplay_tick_state().campaign_chapter.active);
        assert_eq!(session.gameplay_tick_state().hostile_ai.active_count(), 0);
        assert_eq!(session.next_campaign_transition_target(), None);

        let car0 = [-5.0, 16.0];
        session
            .arena
            .set_frame_position(player_frame, [car0[0], 0.0, car0[1] - 13.0])
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();

        // Select slot 5 (Molotov) -> attaches models/2mol.4ds to r_hand, cannot reload.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(5),
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().weapon_visual.attached_slot,
            Some(SLOT_MOLOTOV)
        );
        let mol_frame = session
            .gameplay_tick_state()
            .weapon_visual
            .weapon_model_frame
            .expect("Molotov 3D model attached");
        assert_eq!(session.arena.links(mol_frame).unwrap().parent, Some(r_hand));
        assert!(!session.gameplay_tick_state().weapons.can_reload_now());

        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().weapons.slots[SLOT_MOLOTOV].loaded,
            MOLOTOV_INITIAL_AMMO as u16 - 1
        );
        assert_eq!(
            session
                .gameplay_tick_state()
                .grenade_explosions
                .projectiles
                .len(),
            1
        );
        assert_eq!(
            session.gameplay_tick_state().grenade_explosions.projectiles[0].kind,
            ThrowableKind::Molotov
        );
        assert!(session.gameplay_tick_state().combat.is_melee_swinging());

        let mut shook = false;
        for _ in 0..35 {
            session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
            if session.gameplay_tick_state().crash_shake_ms >= 280
                && session.gameplay_tick_state().crash_shake_intensity >= 0.65
            {
                shook = true;
            }
            if !session
                .gameplay_tick_state()
                .grenade_explosions
                .fire_zones
                .is_empty()
            {
                break;
            }
        }
        assert!(shook, "Molotov detonation should trigger explosion shake");
        assert_eq!(
            session
                .gameplay_tick_state()
                .grenade_explosions
                .fire_zones
                .len(),
            1 + MOLOTOV_SMALL_FIRE_COUNT
        );
        assert!(session.manual_campaign_transition_target().is_none());

        // Switch to slot 6 (Frag Grenade) -> old Molotov model released, 2grenade.4ds attached.
        for _ in 0..12 {
            session
                .tick_gameplay(70, &GameplayInputState::default())
                .unwrap();
        }
        let car1 = [5.0, 26.0];
        session
            .arena
            .set_frame_position(player_frame, [car1[0], 0.0, car1[1] - 13.0])
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(6),
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.arena.frame(mol_frame).is_err());
        assert_eq!(
            session.gameplay_tick_state().weapon_visual.attached_slot,
            Some(SLOT_GRENADE)
        );
        let grn_frame = session
            .gameplay_tick_state()
            .weapon_visual
            .weapon_model_frame
            .expect("Frag Grenade 3D model attached");
        assert_eq!(session.arena.links(grn_frame).unwrap().parent, Some(r_hand));
        assert_eq!(
            session.gameplay_tick_state().weapons.slots[SLOT_GRENADE].loaded,
            GRENADE_INITIAL_AMMO as u16 - 1
        );
        assert_eq!(
            session
                .gameplay_tick_state()
                .grenade_explosions
                .projectiles
                .len(),
            1
        );
        assert_eq!(
            session.gameplay_tick_state().grenade_explosions.projectiles[0].kind,
            ThrowableKind::FragGrenade
        );

        // Wait for the fuse and verify the blast, without inventing target cars.
        for _ in 0..80 {
            session
                .tick_gameplay(70, &GameplayInputState::default())
                .unwrap();
            if session
                .gameplay_tick_state()
                .grenade_explosions
                .projectiles
                .is_empty()
            {
                break;
            }
        }
        assert!(session
            .gameplay_tick_state()
            .grenade_explosions
            .projectiles
            .is_empty());
        assert!(
            !session
                .gameplay_tick_state()
                .grenade_explosions
                .smoke_trails
                .is_empty(),
            "Frag Grenade blast must spawn rising smoke trails"
        );

        assert!(session.next_campaign_transition_target().is_none());
        assert_eq!(session.gameplay_tick_state().hostile_ai.active_count(), 0);
        session.release_gameplay_tick_host().unwrap();
        assert!(session.arena.frame(grn_frame).is_err());
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    // --- Part 2: campaign_chapter (EXTREME + TUTORIAL) hostile return-fire, headshot multiplier, Medkit heal, completion ---
    {
        let fixture = TestFixture::new("m35-campaign-chapter");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        session.enable_synthetic_chapter_fallback("EXTREME", [0.0, 0.0, 0.0], 0.0);
        assert!(session.gameplay_tick_state().campaign_chapter.active);
        assert_eq!(
            session.gameplay_tick_state().campaign_chapter.enemy_count,
            3
        );
        assert_eq!(session.gameplay_tick_state().hostile_ai.active_count(), 3);
        assert_eq!(session.next_campaign_transition_target(), None);

        // Accept the first Extreme waving-man beacon so target_xz becomes the combat zone.
        let beacon = session
            .gameplay_tick_state()
            .campaign_chapter
            .extreme
            .waving_man_beacon_xz()
            .expect("EXTREME waving-man beacon");
        session
            .arena
            .set_frame_position(player_frame, [beacon[0], 0.0, beacon[1]])
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(
            session
                .gameplay_tick_state()
                .campaign_chapter
                .extreme
                .challenge_accepted
        );

        // Step into engagement range (< 32 m) and let hostile AI open return fire.
        let mut saw_enemy_tracer = false;
        let mut saw_blood_splash = false;
        for _ in 0..50 {
            session
                .tick_gameplay(60, &GameplayInputState::default())
                .unwrap();
            if session
                .gameplay_tick_state()
                .ballistics_fx
                .tracers
                .iter()
                .any(|t| t.is_enemy)
            {
                saw_enemy_tracer = true;
            }
            if session.gameplay_tick_state().combat.blood_splash_ms > 0 {
                saw_blood_splash = true;
            }
            if saw_enemy_tracer
                && saw_blood_splash
                && session.gameplay_tick_state().combat.player_health < 100
            {
                break;
            }
        }
        assert!(
            saw_enemy_tracer,
            "hostile AI must spawn incoming enemy tracers"
        );
        assert!(saw_blood_splash, "hostile hits must trigger blood splash");
        let damaged_hp = session.gameplay_tick_state().combat.player_health;
        assert!(
            damaged_hp < 100,
            "player should have taken return-fire damage"
        );

        // Blood splash timer decays across ticks.
        let splash_before = session.gameplay_tick_state().combat.blood_splash_ms;
        session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
        assert!(session.gameplay_tick_state().combat.blood_splash_ms < splash_before);

        // Move to wall Medkit station and press G (`use_medkit_pressed`) -> heals up to +50 HP.
        let medkit = session
            .gameplay_tick_state()
            .campaign_chapter
            .medkit_blip()
            .expect("EXTREME has wall Medkit");
        session.restore_player_lives(35, 100);
        session
            .arena
            .set_frame_position(player_frame, [medkit[0], 0.0, medkit[1]])
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    use_medkit_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.gameplay_tick_state().campaign_chapter.medkit_used);
        assert_eq!(session.gameplay_tick_state().combat.player_health, 85);

        // Reach objective waypoint -> transitions ActiveObjective -> EliminateHostiles.
        let target_xz = session.gameplay_tick_state().campaign_chapter.target_xz;
        session
            .arena
            .set_frame_position(player_frame, [target_xz[0], 0.0, target_xz[1]])
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().campaign_chapter.phase,
            ChapterPhase::EliminateHostiles
        );

        // Aim at head level (`camera_pitch = -0.10`) with Colt 1911 (40 * 1.5 = 60 dmg):
        // 1 shot leaves nearest hostile at 40 HP; 2nd shot eliminates it!
        session.gameplay_tick.camera_pitch = -0.10;
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: Some(1),
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(
            session
                .gameplay_tick_state()
                .campaign_chapter
                .alive_enemy_count(),
            3
        );
        assert!(
            session
                .gameplay_tick_state()
                .campaign_chapter
                .enemies_slice()
                .iter()
                .any(|e| (e.hp - 40.0).abs() < 1e-3),
            "headshot 1.5x multiplier should drop 100 HP hostile to 40 HP"
        );

        // Wait out Colt cooldown and finish the first hostile.
        for _ in 0..4 {
            session
                .tick_gameplay(70, &GameplayInputState::default())
                .unwrap();
        }
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(
            session
                .gameplay_tick_state()
                .campaign_chapter
                .alive_enemy_count(),
            2
        );
        assert_eq!(session.gameplay_tick_state().hostile_ai.active_count(), 2);

        // Finish remaining 2 hostiles with a Frag Grenade blast at the objective -> ReachExit!
        session.gameplay_tick.grenade_explosions.throw_projectile(
            ThrowableKind::FragGrenade,
            [target_xz[0], 0.5, target_xz[1]],
            [0.0, 0.0, 1.0],
            0.0,
        );
        if let Some(proj) = session
            .gameplay_tick
            .grenade_explosions
            .projectiles
            .last_mut()
        {
            proj.pos = [target_xz[0], 0.12, target_xz[1]];
            proj.vel = [0.0; 3];
            proj.at_rest = true;
            proj.fuse_remaining_ms = 50;
        }
        session
            .tick_gameplay(60, &GameplayInputState::default())
            .unwrap();
        assert_eq!(
            session
                .gameplay_tick_state()
                .campaign_chapter
                .alive_enemy_count(),
            0
        );
        assert_eq!(session.gameplay_tick_state().hostile_ai.active_count(), 0);
        assert_eq!(
            session.gameplay_tick_state().campaign_chapter.phase,
            ChapterPhase::ReachExit
        );

        // Reach exit waypoint -> completes challenge 0 and unlocks Crazy Horse prototype.
        let exit_xz = session.gameplay_tick_state().campaign_chapter.exit_xz;
        session
            .arena
            .set_frame_position(player_frame, [exit_xz[0], 0.0, exit_xz[1]])
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(session
            .gameplay_tick_state()
            .campaign_chapter
            .extreme
            .is_completed(0));

        // Also verify TUTORIAL synthetic fallback completes cleanly.
        session.enable_synthetic_chapter_fallback("TUTORIAL", [0.0, 0.0, 0.0], 0.0);
        assert!(session.gameplay_tick_state().campaign_chapter.active);
        let tut_target = session.gameplay_tick_state().campaign_chapter.target_xz;
        session
            .arena
            .set_frame_position(player_frame, [tut_target[0], 0.0, tut_target[1]])
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        session
            .gameplay_tick
            .campaign_chapter
            .apply_explosion_damage([tut_target[0], 0.0, tut_target[1]], 15.0, 250.0);
        let tut_exit = session.gameplay_tick_state().campaign_chapter.exit_xz;
        session
            .arena
            .set_frame_position(player_frame, [tut_exit[0], 0.0, tut_exit[1]])
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().campaign_chapter.phase,
            ChapterPhase::Complete
        );
        assert_eq!(session.next_campaign_transition_target(), None);

        // Retry from game over clears grenade_explosions and resets chapter cleanly.
        session.gameplay_tick.combat.game_over = true;
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    retry_game_over: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session
            .gameplay_tick_state()
            .grenade_explosions
            .projectiles
            .is_empty());
        assert!(session
            .gameplay_tick_state()
            .grenade_explosions
            .fire_zones
            .is_empty());
        assert_eq!(
            session.gameplay_tick_state().campaign_chapter.phase,
            ChapterPhase::ActiveObjective
        );

        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}
