#[test]
fn milestone36_interior_spawn_rejects_exterior_cameras_and_selects_densest_interior_sector() {
    fn add_prepared_interior_sector(
        session: &mut MissionLoadSession,
        scene: SceneKey,
        name: &[u8],
        bbox: [[f32; 3]; 2],
    ) -> SectorKey {
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        let sector = session.arena.create_sector_frame().unwrap();
        session
            .arena
            .set_frame_name(sector.frame(), Some(name))
            .unwrap();
        session
            .arena
            .link_frame(sector.frame(), Some(primary), 0)
            .unwrap();
        session.arena.update_frame(sector.frame()).unwrap();
        session
            .arena
            .set_frame_bound_volume(sector.frame(), bbox)
            .unwrap();
        session
            .arena
            .scene_add_frame(scene, sector.frame())
            .unwrap();
        session.arena.release(sector.frame()).unwrap();
        session
            .arena
            .sector_add_to_scene_ring(sector, Some(scene))
            .unwrap();
        session.arena.sector_make_ready(sector).unwrap();
        sector
    }

    fn add_child_dummy(
        session: &mut MissionLoadSession,
        scene: SceneKey,
        parent: FrameKey,
        name: &[u8],
        pos: [f32; 3],
    ) -> FrameKey {
        let dummy = session.arena.create_dummy_frame().unwrap();
        session.arena.set_frame_name(dummy, Some(name)).unwrap();
        session.arena.link_frame(dummy, Some(parent), 0).unwrap();
        session.arena.set_frame_position(dummy, pos).unwrap();
        session.arena.update_frame(dummy).unwrap();
        session.arena.scene_add_frame(scene, dummy).unwrap();
        session.arena.release(dummy).unwrap();
        dummy
    }

    // --- Subtest A (02NORMANCELA pattern): exterior cameras + stray Primary detector
    //     are rejected in favor of Tier 3.5 densest prepared interior sector median ---
    {
        let fixture = TestFixture::new("m36-interior-densest-sector");
        let (mut session, scene, cam) = open_gameplay_test_session(&fixture);
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();

        // Active camera & extra named exterior camera ~490 m away in Primary sector.
        session
            .arena
            .set_frame_position(cam.frame(), [-490.0, 8.0, -410.0])
            .unwrap();
        session.arena.update_frame(cam.frame()).unwrap();
        let mut screen = InspectionScreen {
            size: [800, 600],
            viewport: [0, 0, 800, 600],
        };
        let ext_cam = session
            .driver
            .create_camera_frame(&mut session.arena, &session.resources, scene, &mut screen)
            .unwrap();
        session
            .arena
            .set_frame_name(ext_cam.frame(), Some(b"camera00"))
            .unwrap();
        session
            .arena
            .link_frame(ext_cam.frame(), Some(primary), 0)
            .unwrap();
        session
            .arena
            .set_frame_position(ext_cam.frame(), [-485.0, 6.0, -405.0])
            .unwrap();
        session.arena.update_frame(ext_cam.frame()).unwrap();
        session
            .arena
            .scene_add_frame(scene, ext_cam.frame())
            .unwrap();
        session.arena.release(ext_cam.frame()).unwrap();

        // Stray exterior Primary-sector detector.
        spawn_named_dummy_actor(
            &mut session,
            scene,
            5,
            b"stray_exterior_det",
            [60.0, 1.0, 60.0],
            [0.0, 0.0, 1.0],
        );

        // Sparse interior sector (only 1 child).
        let sparse_sector = add_prepared_interior_sector(
            &mut session,
            scene,
            b"sector SCTRsparse",
            [[10.0, -2.0, 10.0], [30.0, 8.0, 30.0]],
        );
        add_child_dummy(
            &mut session,
            scene,
            sparse_sector.frame(),
            b"crate0",
            [20.0, 0.5, 20.0],
        );

        // Densest interior sector (`sector SCTRpodl`, 5 children with median [210, 1.0, 310]).
        let dense_sector = add_prepared_interior_sector(
            &mut session,
            scene,
            b"sector SCTRpodl",
            [[200.0, -2.0, 300.0], [220.0, 8.0, 320.0]],
        );
        for (idx, pos) in [
            [204.0, 0.2, 304.0],
            [208.0, 0.8, 308.0],
            [210.0, 1.0, 310.0],
            [212.0, 1.2, 312.0],
            [218.0, 2.5, 318.0],
        ]
        .into_iter()
        .enumerate()
        {
            let name = format!("cafe_prop_{idx}");
            add_child_dummy(
                &mut session,
                scene,
                dense_sector.frame(),
                name.as_bytes(),
                pos,
            );
        }

        let r = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(
            (r.player_pos[0] - 210.0).abs() < 1e-2,
            "pos={:?}",
            r.player_pos
        );
        assert!(
            (r.player_pos[1] - 1.0).abs() < 1e-2,
            "pos={:?}",
            r.player_pos
        );
        assert!(
            (r.player_pos[2] - 310.0).abs() < 1e-2,
            "pos={:?}",
            r.player_pos
        );
        assert!(
            (r.camera_pos[1] - (1.0 + FREE_CAM_EYE_HEIGHT_M)).abs() < 1e-2,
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

    // --- Subtest B (MISE20-GALERY pattern): exterior overview camera & exterior human
    //     are rejected in favor of interior `detekce healtu playera` / `poloha playera` ---
    {
        let fixture = TestFixture::new("m36-interior-gallery-detector");
        let (mut session, scene, cam) = open_gameplay_test_session(&fixture);

        // Exterior LS3D editor overview camera in Primary sector.
        session
            .arena
            .set_frame_position(cam.frame(), [-97.0, 4.86, -78.68])
            .unwrap();
        session.arena.update_frame(cam.frame()).unwrap();

        // Exterior Human actor in Primary sector (must lose to interior detector).
        spawn_named_dummy_actor(
            &mut session,
            scene,
            27,
            b"exterior_guard",
            [80.0, 0.0, 80.0],
            [0.0, 0.0, 1.0],
        );

        // Interior prepared sector `sector Box21` containing `detekce healtu playera`.
        let box21 = add_prepared_interior_sector(
            &mut session,
            scene,
            b"sector Box21",
            [[-40.0, -2.0, 10.0], [-10.0, 8.0, 40.0]],
        );
        let (_det_actor, det_frame) = spawn_named_dummy_actor(
            &mut session,
            scene,
            5,
            b"detekce healtu playera",
            [-25.0, 0.5, 22.0],
            [0.0, 0.0, 1.0],
        );
        session
            .arena
            .link_frame(det_frame, Some(box21.frame()), 0)
            .unwrap();
        session
            .arena
            .set_frame_position(det_frame, [-25.0, 0.5, 22.0])
            .unwrap();
        session.arena.update_frame(det_frame).unwrap();

        let r = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(
            (r.player_pos[0] - (-25.0)).abs() < 1e-2,
            "pos={:?}",
            r.player_pos
        );
        assert!(
            (r.player_pos[1] - 0.5).abs() < 1e-2,
            "pos={:?}",
            r.player_pos
        );
        assert!(
            (r.player_pos[2] - 22.0).abs() < 1e-2,
            "pos={:?}",
            r.player_pos
        );

        // Firing Colt 1911 populates real 3D world endpoints on tracer and shell casing.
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
        assert_eq!(fx.tracers.len(), 1);
        assert!(fx.tracers[0].world_start.is_some());
        assert!(fx.tracers[0].world_end.is_some());
        assert_eq!(fx.casings.len(), 1);
        assert!(fx.casings[0].world_pos.is_some());
        assert!(fx.casings[0].world_vel.is_some());

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    // --- Subtest C: Interior camera inside a prepared sector IS accepted by Tier 2 ---
    {
        let fixture = TestFixture::new("m36-interior-camera-accepted");
        let (mut session, scene, cam) = open_gameplay_test_session(&fixture);

        let _room = add_prepared_interior_sector(
            &mut session,
            scene,
            b"sector SCTRroom",
            [[100.0, -2.0, 100.0], [130.0, 10.0, 130.0]],
        );
        session
            .arena
            .set_frame_position(cam.frame(), [115.0, 2.5, 115.0])
            .unwrap();
        session
            .arena
            .set_frame_direction(cam.frame(), [0.0, 0.0, 1.0], 0.0)
            .unwrap();
        session.arena.update_frame(cam.frame()).unwrap();

        let r = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(
            (r.camera_pos[0] - 115.0).abs() < 1e-2,
            "cam={:?}",
            r.camera_pos
        );
        assert!(
            (r.camera_pos[1] - 2.5).abs() < 1e-2,
            "cam={:?}",
            r.camera_pos
        );
        assert!(
            (r.camera_pos[2] - 115.0).abs() < 1e-2,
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

    // --- Subtest D: `poloha playera*` dummy inside an interior sector takes priority
    //     over exterior cameras and generic interior detectors ---
    {
        let fixture = TestFixture::new("m36-interior-poloha-playera");
        let (mut session, scene, cam) = open_gameplay_test_session(&fixture);

        // Exterior overview camera in Primary sector (must be rejected).
        session
            .arena
            .set_frame_position(cam.frame(), [-97.0, 4.86, -78.68])
            .unwrap();
        session.arena.update_frame(cam.frame()).unwrap();

        let hall = add_prepared_interior_sector(
            &mut session,
            scene,
            b"sector Box21",
            [[-30.0, -2.0, -30.0], [30.0, 10.0, 30.0]],
        );
        let (_det_actor, det_frame) = spawn_named_dummy_actor(
            &mut session,
            scene,
            5,
            b"detekce healtu playera",
            [12.0, 0.5, 12.0],
            [0.0, 0.0, 1.0],
        );
        session
            .arena
            .link_frame(det_frame, Some(hall.frame()), 0)
            .unwrap();
        session
            .arena
            .set_frame_position(det_frame, [12.0, 0.5, 12.0])
            .unwrap();
        session.arena.update_frame(det_frame).unwrap();

        add_child_dummy(
            &mut session,
            scene,
            hall.frame(),
            b"poloha playera01",
            [-8.5, 0.25, 14.0],
        );

        let r = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(
            (r.player_pos[0] - (-8.5)).abs() < 1e-2,
            "pos={:?}",
            r.player_pos
        );
        assert!(
            (r.player_pos[1] - 0.25).abs() < 1e-2,
            "pos={:?}",
            r.player_pos
        );
        assert!(
            (r.player_pos[2] - 14.0).abs() < 1e-2,
            "pos={:?}",
            r.player_pos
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
fn milestone37_crouch_jump_physics_camera_and_animation_banks() {
    let fixture = TestFixture::new("m37-crouch-jump");
    fixture.write("Models/Tommy.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
    fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/breath06a.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/walk6.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/walk7.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/jump1.5ds", &synthetic_5ds(b"base"));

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

    // Standing walk baseline.
    let r_stand = session
        .tick_gameplay(
            50,
            &GameplayInputState {
                forward: 1.0,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    let stand_dz = r_stand.player_pos[2];
    let stand_cam_y = r_stand.camera_pos[1];
    let stand_spread = session.gameplay_tick_state().crosshair_spread();
    assert!(!session.gameplay_tick_state().is_crouching());

    // Crouched walk: ~0.55x speed, camera target/eye lowered by -0.50m, tightened spread, crouch anim bank.
    let z_before_crouch = r_stand.player_pos[2];
    let r_crouch = session
        .tick_gameplay(
            50,
            &GameplayInputState {
                forward: 1.0,
                crouch: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    let crouch_dz = r_crouch.player_pos[2] - z_before_crouch;
    assert!(session.gameplay_tick_state().is_crouching());
    assert!(
        (crouch_dz / stand_dz - CROUCH_SPEED_MULTIPLIER).abs() < 0.05,
        "crouch_dz={crouch_dz} stand_dz={stand_dz}"
    );
    assert!(
        r_crouch.camera_target[1] < r_stand.camera_target[1] - 0.45,
        "crouch target_y={} stand target_y={}",
        r_crouch.camera_target[1],
        r_stand.camera_target[1]
    );
    assert!(
        session.gameplay_tick_state().crosshair_spread() < stand_spread,
        "crouching should tighten crosshair spread"
    );
    assert_eq!(
        session.gameplay_tick_state().player_anim_blender.active_key,
        Some(HumanAnimKey::new_crouched(
            HumanWeaponStance::Unarmed,
            HumanLocomotionKind::Walk,
            true
        ))
    );
    // Settle chase camera while crouched and check eye/cam Y drop.
    let mut r_crouch_settle = r_crouch;
    for _ in 0..20 {
        r_crouch_settle = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    crouch: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
    }
    assert!(
        r_crouch_settle.camera_pos[1] < stand_cam_y - 0.40,
        "crouch cam_y={} stand cam_y={stand_cam_y}",
        r_crouch_settle.camera_pos[1]
    );

    // Jump cancels crouch, launches upward with vertical_vel_mps, plays Jump anim (0x005f), and lands cleanly.
    let r_jump = session
        .tick_gameplay(
            50,
            &GameplayInputState {
                jump_pressed: true,
                crouch: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(!session.gameplay_tick_state().is_crouching());
    assert!(session.gameplay_tick_state().airborne);
    assert!(
        r_jump.player_pos[1] > 0.15,
        "jump pos={:?}",
        r_jump.player_pos
    );
    assert_eq!(
        session.gameplay_tick_state().player_anim_blender.active_key,
        Some(HumanAnimKey::new(
            HumanWeaponStance::Unarmed,
            HumanLocomotionKind::Jump
        ))
    );

    let mut peak_y = r_jump.player_pos[1];
    let mut landed = false;
    for _ in 0..30 {
        let r = session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
        peak_y = peak_y.max(r.player_pos[1]);
        if !session.gameplay_tick_state().airborne {
            landed = true;
            assert!(
                r.player_pos[1].abs() < 1e-3,
                "landed pos={:?}",
                r.player_pos
            );
            break;
        }
    }
    assert!(peak_y > 0.75, "peak_y={peak_y}");
    assert!(landed, "player should land back on ground");

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn milestone37_lockpick_progress_cancel_complete_and_reboard() {
    let fixture = TestFixture::new("m37-lockpick");
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, player_frame) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let (locked_car, _) = script_vehicle::tests::install_car(&mut session, scene);
    script_vehicle::tests::install_theft_profile(&mut session, locked_car, 2200);
    session.game_inline.set_player(Some(player));

    // Initial tick establishes spawn state with empty `unlocked_cars`.
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert!(session.gameplay_tick_state().unlocked_cars.is_empty());

    // Walk/move next to the locked car and verify prompt shows lockpick.
    session
        .arena
        .set_frame_position(player_frame, [10.0, 0.0, 20.0])
        .unwrap();
    session.arena.update_frame(player_frame).unwrap();
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert_eq!(
        session.gameplay_tick_state().interaction_prompt(),
        Some("[E] Vypáčit zámek auta")
    );

    // Press E -> starts lockpicking (INDF_THIEF shown, lockpick_progress Some).
    let r_start = session
        .tick_gameplay(
            50,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(!r_start.in_car);
    assert!(session.gameplay_tick_state().lockpick_progress().is_some());
    assert!(session.indicators().unwrap().is_shown(INDF_THIEF));

    // Advance 500ms -> progress increases cleanly.
    for _ in 0..10 {
        session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
    }
    let mid_prog = session
        .gameplay_tick_state()
        .lockpick_progress()
        .expect("lockpick still active");
    assert!(mid_prog > 0.20 && mid_prog < 0.40, "mid_prog={mid_prog}");
    assert!((session.indicators().unwrap().thief_indicator() - mid_prog).abs() < 0.05);

    // Moving cancels lockpicking and clears INDF_THIEF.
    session
        .tick_gameplay(
            50,
            &GameplayInputState {
                forward: 1.0,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert_eq!(session.gameplay_tick_state().lockpick_progress(), None);
    assert!(!session.indicators().unwrap().is_shown(INDF_THIEF));

    // The authorized model's 2200 ms includes the first input frame.
    session
        .tick_gameplay(
            50,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    for _ in 0..42 {
        let r = session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
        assert!(!r.in_car);
    }
    assert_eq!(session.gameplay_tick.lockpick.unwrap().elapsed_ms, 2150);
    assert!(
        !session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap()
            .in_car
    );
    assert_eq!(session.load_save_progress.last_stolen, None);
    assert_eq!(session.gameplay_tick_state().lockpick_progress(), None);
    assert!(!session.indicators().unwrap().is_shown(INDF_THIEF));
    assert!(session
        .gameplay_tick_state()
        .unlocked_cars
        .contains(&locked_car));

    let enter = GameplayInputState {
        enter_exit_car_pressed: true,
        ..Default::default()
    };
    assert!(session.tick_gameplay(16, &enter).unwrap().in_car);
    assert_eq!(session.gameplay_tick_state().in_car, Some(locked_car));
    assert_eq!(session.load_save_progress.last_stolen, Some(0));

    // Exit and re-board -> already unlocked, so boarding is instant!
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
    assert_eq!(
        session.gameplay_tick_state().interaction_prompt(),
        Some("[E] Nastoupit do vozu")
    );
    let r_reboard = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(r_reboard.in_car);

    script_vehicle::tests::finish(session, locked_car);
}

#[test]
fn milestone37_doors_trams_and_open_city_interior_guard() {
    // --- Part 1: Interactive C_door (unlocked swing + locked toast) & C_railway tram boarding ---
    {
        let fixture = TestFixture::new("m37-doors-trams");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        let (player, player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (door_actor, door_frame) =
            spawn_dummy_actor(&mut session, scene, 6, [1.5, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (locked_door, _locked_door_frame) =
            spawn_dummy_actor(&mut session, scene, 6, [10.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (tram_actor, tram_frame) =
            spawn_dummy_actor(&mut session, scene, 8, [20.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        {
            let world = &mut session.loader.as_mut().unwrap().content.actors.world;
            world.reset_door_links(door_actor).unwrap();
            world.reset_door_links(locked_door).unwrap();
            world.door_mut_for_test(locked_door).locked = 1;
        }
        let orig_door_rot = session.arena.graph.frame_rotation(door_frame).unwrap();

        // Prompt next to closed door says "[E] Otevřít dveře".
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().interaction_prompt(),
            Some("[E] Otevřít dveře")
        );

        // Press E -> door smoothly swings open over multiple ticks.
        session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().interaction_prompt(),
            Some("[E] Zavřít dveře")
        );
        for _ in 0..10 {
            session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
        }
        let opened_rot = session.arena.graph.frame_rotation(door_frame).unwrap();
        assert_ne!(opened_rot, orig_door_rot);
        assert_eq!(
            session.gameplay_tick_state().active_doors[0].motion,
            DoorMotionState::Open
        );

        // Move to locked door and press E -> shows Czech toast "Dveře jsou zamčené".
        session
            .arena
            .set_frame_position(player_frame, [9.0, 0.0, 0.0])
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().combat.active_toast(),
            Some("Dveře jsou zamčené")
        );

        // Move next to tram and press E -> boards tram, follows tram motion, exits right sidewalk.
        session
            .arena
            .set_frame_position(player_frame, [18.0, 0.0, 0.0])
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert_eq!(
            session.gameplay_tick_state().interaction_prompt(),
            Some("[E] Nastoupit do tramvaje")
        );
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.gameplay_tick_state().is_in_tram());
        assert_eq!(session.gameplay_tick_state().in_tram, Some(tram_actor));
        assert_eq!(
            session.arena.links(player_frame).unwrap().parent,
            Some(tram_frame)
        );
        assert_eq!(
            session.gameplay_tick_state().interaction_prompt(),
            Some("[E] Vystoupit z tramvaje")
        );

        // Advance tram position and verify Tommy follows it.
        session
            .arena
            .set_frame_position(tram_frame, [20.0, 0.0, 35.0])
            .unwrap();
        session.arena.update_frame(tram_frame).unwrap();
        let r_ride = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!((r_ride.player_pos[2] - 35.0).abs() < 1e-2);

        // Press E -> exit tram onto right sidewalk (+2.2m right of +Z -> -X side, wait: right of +Z in LH is +X or -X; check dist ~2.2m).
        let r_exit = session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(!session.gameplay_tick_state().is_in_tram());
        assert_eq!(
            session.arena.links(player_frame).unwrap().parent,
            Some(primary)
        );
        let exit_dx = r_exit.player_pos[0] - 20.0;
        let exit_dz = r_exit.player_pos[2] - 35.0;
        let exit_dist = (exit_dx * exit_dx + exit_dz * exit_dz).sqrt();
        assert!((exit_dist - TRAM_EXIT_RIGHT_OFFSET_M).abs() < 0.15);

        // Teardown restores original door rotation cleanly with zero leaks.
        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            session.arena.graph.frame_rotation(door_frame).unwrap(),
            orig_door_rot
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    // --- Part 2: Open-city road-network guard prevents freeridenoc interior cellar trap ---
    {
        use crate::road_network::{
            ROAD_LANE_FLAG_OFFSET, ROAD_LANE_NEIGHBOR_OFFSET, ROAD_LANE_STRIDE,
            ROAD_LINK_ENDPOINT_OFFSET, ROAD_LINK_SIZE, ROAD_NODE_SIZE, ROAD_VERSION,
        };

        let fixture = TestFixture::new("m37-freeride-road-guard");
        let mut n0 = [0u8; ROAD_NODE_SIZE];
        n0[0..4].copy_from_slice(&0.0f32.to_le_bytes());
        n0[ROAD_LANE_FLAG_OFFSET..ROAD_LANE_FLAG_OFFSET + 2]
            .copy_from_slice(&0x8000u16.to_le_bytes());
        n0[ROAD_LANE_NEIGHBOR_OFFSET..ROAD_LANE_NEIGHBOR_OFFSET + 2]
            .copy_from_slice(&1u16.to_le_bytes());
        for lane in 1..4 {
            let off = ROAD_LANE_NEIGHBOR_OFFSET + lane * ROAD_LANE_STRIDE;
            n0[off..off + 2].copy_from_slice(&0xffffu16.to_le_bytes());
        }
        let mut n1 = [0u8; ROAD_NODE_SIZE];
        n1[8..12].copy_from_slice(&100.0f32.to_le_bytes());
        n1[ROAD_LANE_FLAG_OFFSET..ROAD_LANE_FLAG_OFFSET + 2]
            .copy_from_slice(&0x8000u16.to_le_bytes());
        n1[ROAD_LANE_NEIGHBOR_OFFSET..ROAD_LANE_NEIGHBOR_OFFSET + 2]
            .copy_from_slice(&0u16.to_le_bytes());
        for lane in 1..4 {
            let off = ROAD_LANE_NEIGHBOR_OFFSET + lane * ROAD_LANE_STRIDE;
            n1[off..off + 2].copy_from_slice(&0xffffu16.to_le_bytes());
        }
        let mut l0 = [0u8; ROAD_LINK_SIZE];
        l0[8..12].copy_from_slice(&50.0f32.to_le_bytes());
        l0[ROAD_LINK_ENDPOINT_OFFSET..ROAD_LINK_ENDPOINT_OFFSET + 2]
            .copy_from_slice(&0u16.to_le_bytes());
        l0[ROAD_LINK_ENDPOINT_OFFSET + 2..ROAD_LINK_ENDPOINT_OFFSET + 4]
            .copy_from_slice(&1u16.to_le_bytes());

        let mut road_bin = Vec::new();
        road_bin.extend_from_slice(&ROAD_VERSION.to_le_bytes());
        road_bin.extend_from_slice(&2u32.to_le_bytes());
        road_bin.extend_from_slice(&1u32.to_le_bytes());
        road_bin.extend_from_slice(&n0);
        road_bin.extend_from_slice(&n1);
        road_bin.extend_from_slice(&l0);
        fixture.write("missions/mise01/road.bin", &road_bin);

        let (mut session, scene, cam) = open_gameplay_test_session(&fixture);
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();

        // Street-level exterior camera in Primary sector.
        session
            .arena
            .set_frame_position(cam.frame(), [50.0, 2.0, 80.0])
            .unwrap();
        session.arena.update_frame(cam.frame()).unwrap();

        // Interior shop cellar sector ("YellowPete") that must NOT trap open-city spawn!
        let shop_sector = session.arena.create_sector_frame().unwrap();
        session
            .arena
            .set_frame_name(shop_sector.frame(), Some(b"sector YellowPete"))
            .unwrap();
        session
            .arena
            .link_frame(shop_sector.frame(), Some(primary), 0)
            .unwrap();
        session.arena.update_frame(shop_sector.frame()).unwrap();
        session
            .arena
            .set_frame_bound_volume(
                shop_sector.frame(),
                [[-10.0, -5.0, -10.0], [10.0, 5.0, 10.0]],
            )
            .unwrap();
        session
            .arena
            .scene_add_frame(scene, shop_sector.frame())
            .unwrap();
        session.arena.release(shop_sector.frame()).unwrap();
        session
            .arena
            .sector_add_to_scene_ring(shop_sector, Some(scene))
            .unwrap();
        session.arena.sector_make_ready(shop_sector).unwrap();

        let r = session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(
            (r.camera_pos[0] - 50.0).abs() < 1e-2 && (r.camera_pos[2] - 80.0).abs() < 1e-2,
            "open-city map with road network must keep street camera instead of cellar: {:?}",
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
fn milestone37_hostile_3d_visuals_dropped_weapon_pickups_and_zero_leak_teardown() {
    let fixture = TestFixture::new("m37-hostile-drops");
    fixture.write(
        "Models/Gangster01.4ds",
        &four_ds(&[dummy_frame_bytes(b"base")]),
    );
    fixture.write(
        "Models/colt1911.4ds",
        &four_ds(&[dummy_frame_bytes(b"barrel")]),
    );
    fixture.write(
        "Models/thompson.4ds",
        &four_ds(&[dummy_frame_bytes(b"barrel")]),
    );
    fixture.write(
        "Models/pumpa.4ds",
        &four_ds(&[dummy_frame_bytes(b"barrel")]),
    );
    fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/breath02a.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/enm streh pis stat A.5ds", &synthetic_5ds(b"base"));
    fixture.write(
        "Anims/enm roh pis stoj fire01 L.5ds",
        &synthetic_5ds(b"base"),
    );
    fixture.write("Anims/zasah Sm bricho.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/smrt stoj bricho A.5ds", &synthetic_5ds(b"base"));

    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();

    let (player, player_frame) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));

    // Spawn 1 Tier-A scene human ("Guard01") so hostile #1 reuses it and hostile #2 spawns Tier-B Gangster01.4ds!
    let (_guard_actor, guard_frame) = spawn_named_dummy_actor(
        &mut session,
        scene,
        27,
        b"Guard01",
        [50.0, 0.0, 50.0],
        [0.0, 0.0, 1.0],
    );

    session.gameplay_tick.hostile_ai.register_shooter(
        crate::combat_gameplay::HostileCombatant::new(1, [0.0, 0.0, 8.0], 100),
    );
    session.gameplay_tick.hostile_ai.register_shooter(
        crate::combat_gameplay::HostileCombatant::new(2, [4.0, 0.0, 10.0], 100),
    );

    session
        .tick_gameplay(50, &GameplayInputState::default())
        .unwrap();
    assert_eq!(
        session.gameplay_tick_state().active_hostile_visual_count(),
        2
    );
    assert_eq!(
        session.gameplay_tick_state().hostile_visuals[0].frame,
        guard_frame
    );
    assert!(session.gameplay_tick_state().hostile_visuals[0]
        .owned_model
        .is_none());
    assert!(session.gameplay_tick_state().hostile_visuals[1]
        .owned_model
        .is_some());
    let owned_frame = session.gameplay_tick_state().hostile_visuals[1].frame;
    let owned_pos = session.arena.frame_world_position(owned_frame).unwrap();
    let live_hostile_pos = session.gameplay_tick_state().hostile_ai.shooters()[1].pos;
    assert!(
        (owned_pos[0] - live_hostile_pos[0]).abs() < 1e-3
            && (owned_pos[2] - live_hostile_pos[2]).abs() < 1e-3,
        "visual must track tactical AI hostile position: owned={owned_pos:?} ai={live_hostile_pos:?}"
    );
    assert!(
        (owned_pos[0] - 4.0).abs() < 0.25 && (owned_pos[2] - 10.0).abs() < 0.25,
        "owned_pos={owned_pos:?}"
    );

    // Defeat hostile #2 -> spawns a real 3D dropped weapon pickup at [4.0, 0.0, 10.0]!
    session.gameplay_tick.hostile_ai.remove_shooter(2);
    session
        .tick_gameplay(50, &GameplayInputState::default())
        .unwrap();
    assert_eq!(
        session.gameplay_tick_state().active_hostile_visual_count(),
        1
    );
    assert_eq!(session.gameplay_tick_state().dropped_weapon_count(), 1);
    let drop_frame = session.gameplay_tick_state().dropped_weapons[0]
        .model_frame
        .expect("dropped weapon 3D model spawned");
    let drop_slot = session.gameplay_tick_state().dropped_weapons[0].weapon_slot;
    let drop_ammo = session.gameplay_tick_state().dropped_weapons[0].ammo;
    let reserve_before = session.gameplay_tick_state().weapons.slots[drop_slot].reserve;

    // Walk over dropped weapon (< 1.25m) -> auto-collects, adds ammo, and immediately releases 3D model!
    session
        .arena
        .set_frame_position(player_frame, [4.2, 0.0, 10.2])
        .unwrap();
    session.arena.update_frame(player_frame).unwrap();
    session
        .tick_gameplay(50, &GameplayInputState::default())
        .unwrap();
    assert_eq!(session.gameplay_tick_state().dropped_weapon_count(), 0);
    assert_eq!(
        session.gameplay_tick_state().weapons.slots[drop_slot].reserve,
        reserve_before + drop_ammo
    );
    assert!(
        session.arena.frame(drop_frame).is_err(),
        "collected dropped weapon model must be immediately released"
    );

    // Also defeat hostile #1 so one uncollected dropped weapon remains for teardown verification.
    session.gameplay_tick.hostile_ai.remove_shooter(1);
    session
        .tick_gameplay(50, &GameplayInputState::default())
        .unwrap();
    assert_eq!(session.gameplay_tick_state().dropped_weapon_count(), 1);
    let remaining_drop_frame = session.gameplay_tick_state().dropped_weapons[0]
        .model_frame
        .unwrap();

    // Zero-leak teardown restores Guard01's original position [50, 0, 50], releases owned Gangster01
    // and remaining dropped weapon model, and leaves MissionOwnedCounts::default()!
    session.release_gameplay_tick_host().unwrap();
    assert_eq!(
        session.gameplay_tick_state().active_hostile_visual_count(),
        0
    );
    assert_eq!(session.gameplay_tick_state().dropped_weapon_count(), 0);
    assert!(session.arena.frame(owned_frame).is_err());
    assert!(session.arena.frame(remaining_drop_frame).is_err());
    let restored_guard = session.arena.frame_world_position(guard_frame).unwrap();
    assert!(
        (restored_guard[0] - 50.0).abs() < 1e-3 && (restored_guard[2] - 50.0).abs() < 1e-3,
        "Guard01 original pos must be restored on teardown: {restored_guard:?}"
    );

    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn milestone40_pop_staged_speech_id_and_carcyclopedia_showroom_anchors() {
    let fixture = TestFixture::new("m40-speech-and-showroom");
    let (mut session, scene, cam) = open_gameplay_test_session(&fixture);
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    let (speaker_actor, _speaker_frame) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);

    // 1. Verify pop_staged_speech_id drains FIFO and skips 0 entries.
    session.gameplay_tick.mission_scripts.staged_speech_ids = vec![
        (None, 0),
        (Some(speaker_actor), 10_010_010),
        (None, 0),
        (Some(speaker_actor), 20_020_020),
        (None, 0),
    ];
    assert_eq!(session.pop_staged_speech_id(), Some(10_010_010));
    assert_eq!(session.pop_staged_speech_id(), Some(20_020_020));
    assert_eq!(session.pop_staged_speech_id(), None);
    assert!(session
        .gameplay_tick
        .mission_scripts
        .staged_speech_ids
        .is_empty());

    // 2. Verify carcyclopedia_showroom_anchors resolves NGon02 and autosalon2 (case-insensitive).
    let ngon = session.arena.create_dummy_frame().unwrap();
    session.arena.set_frame_name(ngon, Some(b"ngon02")).unwrap();
    session.arena.link_frame(ngon, Some(primary), 0).unwrap();
    session
        .arena
        .set_frame_position(ngon, [1.5, 0.2, -3.0])
        .unwrap();
    session.arena.update_frame(ngon).unwrap();

    session
        .arena
        .set_frame_name(cam.frame(), Some(b"AutoSalon2"))
        .unwrap();
    session
        .arena
        .set_frame_position(cam.frame(), [6.5, 2.8, 2.0])
        .unwrap();
    session.arena.update_frame(cam.frame()).unwrap();

    let (turntable_pos, cam_pos) = session.carcyclopedia_showroom_anchors();
    assert_eq!(turntable_pos, Some([1.5, 0.2, -3.0]));
    assert_eq!(cam_pos, Some([6.5, 2.8, 2.0]));

    // Missing model cleanly returns false without leaking.
    assert!(!session.sync_carcyclopedia_car_model("nonexistent_car", 0, 0.5));
    assert!(session.gameplay_tick.carcyclopedia_car_model.is_none());

    session.arena.link_frame(ngon, None, 0).unwrap();
    session.arena.release(ngon).unwrap();
    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn extreme_wave2_reused_hostile_ids_reset_visual_binding_and_spawn_drops() {
    let fixture = TestFixture::new("extreme-wave2-respawn");
    fixture.write(
        "Models/Gangster01.4ds",
        &four_ds(&[dummy_frame_bytes(b"base")]),
    );
    fixture.write(
        "Models/colt1911.4ds",
        &four_ds(&[dummy_frame_bytes(b"barrel")]),
    );
    fixture.write(
        "Models/thompson.4ds",
        &four_ds(&[dummy_frame_bytes(b"barrel")]),
    );
    fixture.write(
        "Models/pumpa.4ds",
        &four_ds(&[dummy_frame_bytes(b"barrel")]),
    );
    fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/enm streh pis stat A.5ds", &synthetic_5ds(b"base"));
    fixture.write(
        "Anims/enm roh pis stoj fire01 L.5ds",
        &synthetic_5ds(b"base"),
    );
    fixture.write("Anims/zasah Sm bricho.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/smrt stoj bricho A.5ds", &synthetic_5ds(b"base"));

    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();

    let (player, _player_frame) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));

    // Wave 1: hostile ID 1 spawns with shots_fired=3 (simulating Wave 1 combat).
    let mut wave1 = crate::combat_gameplay::HostileCombatant::new(1, [0.0, 0.0, 10.0], 100);
    wave1.shots_fired = 3;
    session.gameplay_tick.hostile_ai.register_shooter(wave1);
    session
        .tick_gameplay(50, &GameplayInputState::default())
        .unwrap();
    assert_eq!(
        session.gameplay_tick_state().active_hostile_visual_count(),
        1
    );
    let hostile_frame = session.gameplay_tick_state().hostile_visuals[0].frame;

    // Defeat Wave 1 hostile ID 1 -> spawns 1st weapon drop and marks binding defeated.
    session.gameplay_tick.hostile_ai.remove_shooter(1);
    session
        .tick_gameplay(50, &GameplayInputState::default())
        .unwrap();
    assert_eq!(
        session.gameplay_tick_state().active_hostile_visual_count(),
        0
    );
    assert!(session.gameplay_tick_state().hostile_visuals[0].defeated);
    assert!(session.gameplay_tick_state().hostile_visuals[0].weapon_drop_spawned);
    assert_eq!(session.gameplay_tick_state().dropped_weapon_count(), 1);

    // Simulate frame being hidden while defeated before Wave 2 reuses ID 1.
    session.arena.set_frame_on(hostile_frame, 0).unwrap();
    assert!(!session.arena.graph.frame_is_on(hostile_frame).unwrap());

    // Wave 2: register a fresh hostile reusing ID 1 at a new location (`shots_fired = 0`).
    let mut wave2 = crate::combat_gameplay::HostileCombatant::new(1, [6.0, 0.0, 12.0], 100);
    wave2.fire_timer_ms = 5_000;
    session.gameplay_tick.hostile_ai.register_shooter(wave2);
    session
        .tick_gameplay(50, &GameplayInputState::default())
        .unwrap();
    let b = &session.gameplay_tick_state().hostile_visuals[0];
    assert!(!b.defeated, "Wave 2 respawn must clear defeated flag");
    assert!(
        !b.weapon_drop_spawned,
        "Wave 2 respawn must reset weapon_drop_spawned"
    );
    assert_eq!(b.last_shots_fired, 0);
    assert_eq!(b.last_health, 100);
    assert!(
        session.arena.graph.frame_is_on(hostile_frame).unwrap(),
        "Wave 2 respawn must re-enable frame visibility"
    );

    // Wave 2 hostile fires (shots_fired 0 -> 1) -> must trigger fire_anim_ms > 0!
    let mut wave2_fired =
        crate::combat_gameplay::HostileCombatant::new(1, [6.0, 0.0, 12.0], 100);
    wave2_fired.shots_fired = 1;
    wave2_fired.fire_timer_ms = 5_000;
    session.gameplay_tick.hostile_ai.remove_shooter(1);
    session
        .gameplay_tick
        .hostile_ai
        .register_shooter(wave2_fired);
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert!(
        session.gameplay_tick_state().hostile_visuals[0].fire_anim_ms > 0,
        "Wave 2 firing must animate cleanly"
    );

    // Wave 2 hostile takes damage (100 -> 60 HP) -> must trigger hit_anim_ms > 0!
    session
        .gameplay_tick
        .hostile_ai
        .update_shooter_pos(1, [6.0, 0.0, 12.0], 60);
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert!(
        session.gameplay_tick_state().hostile_visuals[0].hit_anim_ms > 0,
        "Wave 2 damage must trigger hit reaction animation"
    );

    // Defeat Wave 2 hostile ID 1 -> must spawn a 2nd weapon drop!
    session.gameplay_tick.hostile_ai.remove_shooter(1);
    session
        .tick_gameplay(50, &GameplayInputState::default())
        .unwrap();
    assert_eq!(
        session.gameplay_tick_state().dropped_weapon_count(),
        2,
        "Wave 2 defeat must spawn a second dropped weapon pickup"
    );

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn steamship_guard_preserves_damage_and_reconciles_hits() {
    use crate::campaign_missions::ParnikPhase;
    use crate::combat_gameplay::{
        CombatTarget, CombatTickOutput, HostileCombatant, COLT_DAMAGE, MELEE_FIST_DAMAGE,
        SLOT_COLT_1911,
    };

    // The councilman preserves damage and dies only once.
    {
        let fixture = TestFixture::new("r2b-parnik-guard-hp");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        session.enable_synthetic_parnik_mission([0.0, 0.0, 0.0], 0.0);
        let councilman_xz = session.gameplay_tick_state().mise14_parnik.councilman_xz;
        let boat_xz = session.gameplay_tick_state().mise14_parnik.boat_xz;
        // Stand 18m south of councilman (outside 12m spot/eliminate proximity radius!)
        // and aim straight at the councilman so gunfire eliminates him from range.
        let shooter_pos = [councilman_xz[0], 0.0, councilman_xz[1] - 18.0];
        session
            .arena
            .set_frame_position(player_frame, shooter_pos)
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session.gameplay_tick.player_yaw = 0.0;
        session.gameplay_tick.weapons.holstered = false;
        session.gameplay_tick.weapons.active_slot = SLOT_COLT_1911;

        // Shot 1: damages councilman (100 -> 60), phase stays FindCouncilman.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        let hp_after_shot1 = session
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|s| s.id == PARNIK_GUARD_HOSTILE_ID)
            .map(|s| s.health);
        assert_eq!(hp_after_shot1, Some(100 - COLT_DAMAGE));
        assert_eq!(
            session.gameplay_tick_state().mise14_parnik.phase,
            ParnikPhase::FindCouncilman
        );

        // Idle ticks preserve reduced HP.
        session
            .tick_gameplay(100, &GameplayInputState::default())
            .unwrap();
        let hp_after_idle = session
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|s| s.id == PARNIK_GUARD_HOSTILE_ID)
            .map(|s| s.health);
        assert_eq!(hp_after_idle, Some(100 - COLT_DAMAGE));

        // Shots 2 & 3 kill councilman -> permanently removed AND phase transitions to EscapeToBoat!
        for _ in 0..2 {
            session.gameplay_tick.combat.fire_cooldown_ms = 0;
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
        assert!(
            session
                .gameplay_tick
                .hostile_ai
                .shooters()
                .iter()
                .all(|s| s.id != PARNIK_GUARD_HOSTILE_ID),
            "defeated Parnik councilman must be removed from hostile_ai"
        );
        assert_eq!(
            session.gameplay_tick_state().mise14_parnik.phase,
            ParnikPhase::EscapeToBoat,
            "gunfire kill of councilman must advance mise14_parnik to EscapeToBoat"
        );
        let expected_boat_dist =
            dist_xz_finite([shooter_pos[0], shooter_pos[2]], boat_xz).unwrap();
        assert!(
            (session
                .gameplay_tick_state()
                .mise14_parnik
                .distance_to_target_m
                - expected_boat_dist)
                .abs()
                < 0.1
        );

        // Subsequent ticks keep councilman defeated.
        session
            .tick_gameplay(100, &GameplayInputState::default())
            .unwrap();
        assert!(session
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .all(|s| s.id != PARNIK_GUARD_HOSTILE_ID));

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    // Standalone hits, chapter gating, rollback and retry.
    {
        let fixture = TestFixture::new("r2b-reconcile-and-retry");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // 3a: Unarmed punch reduces standalone hostile HP in `hostile_ai`.
        session
            .gameplay_tick
            .hostile_ai
            .register_shooter(HostileCombatant::new(500, [0.0, 0.0, 1.8], 100));
        session.gameplay_tick.weapons.holstered = true;
        session.gameplay_tick.player_yaw = 0.0;
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        let punched_hp = session
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|s| s.id == 500)
            .map(|s| s.health);
        assert_eq!(
            punched_hp,
            Some(100 - MELEE_FIST_DAMAGE),
            "unarmed punch must sync damaged HP into hostile_ai"
        );

        // 3b: Chapter enemy reconciliation gates out non-chapter hits and restores mismatched `prev_idx`.
        session.enable_synthetic_chapter_fallback("EXTREME", [0.0, 0.0, 0.0], 0.0);
        assert!(session.gameplay_tick.campaign_chapter.active);
        let enemy0_xz = session.gameplay_tick.campaign_chapter.enemies_slice()[0].pos_xz;
        let enemy0_hp_before = session.gameplay_tick.campaign_chapter.enemies_slice()[0].hp;
        session
            .arena
            .set_frame_position(player_frame, [enemy0_xz[0], 0.0, enemy0_xz[1] - 5.0])
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session.sync_combat_targets();

        // Non-chapter hit (pedestrian) must gate `reconcile_chapter_enemy_hit` so enemy0 is untouched!
        let mut ped_out = CombatTickOutput {
            shot_fired: true,
            hit_target_id: Some(PEDESTRIAN_TARGET_ID_BASE + 7),
            ..CombatTickOutput::default()
        };
        let gated = session.reconcile_chapter_enemy_hit(
            [enemy0_xz[0], 0.0, enemy0_xz[1] - 5.0],
            0.0,
            SLOT_COLT_1911,
            COLT_DAMAGE as f32,
            75.0,
            0.5,
            &mut ped_out,
        );
        assert!(
            gated.is_none(),
            "pedestrian hit must gate campaign_chapter.find_aimed_enemy"
        );
        assert_eq!(
            session.gameplay_tick.campaign_chapter.enemies_slice()[0].hp,
            enemy0_hp_before
        );

        // Mismatched `prev_idx != enemy_idx`: simulate `step_combat` killing enemy 1 (e.g. occluded)
        // while `find_aimed_enemy` hits enemy 0 -> enemy 1's target health & kill credit must be restored!
        if session.gameplay_tick.campaign_chapter.enemy_count >= 2 {
            let prev_idx = 1usize;
            let prev_id = CHAPTER_ENEMY_TARGET_ID_BASE + prev_idx as u32;
            let prev_orig_hp = session.gameplay_tick.campaign_chapter.enemies_slice()[prev_idx]
                .hp
                .ceil()
                .max(1.0) as i32;
            if let Some(t) = session
                .gameplay_tick
                .combat_targets
                .iter_mut()
                .find(|t| t.id == prev_id)
            {
                t.health = 0;
            }
            session.gameplay_tick.combat.enemies_defeated = 1;
            let mut mismatch_out = CombatTickOutput {
                shot_fired: true,
                hit_target_id: Some(prev_id),
                enemy_defeated: true,
                ..CombatTickOutput::default()
            };
            let hit = session.reconcile_chapter_enemy_hit(
                [enemy0_xz[0], 0.0, enemy0_xz[1] - 5.0],
                0.0,
                SLOT_COLT_1911,
                COLT_DAMAGE as f32,
                75.0,
                0.5,
                &mut mismatch_out,
            );
            assert!(hit.is_some());
            let restored_hp = session
                .gameplay_tick
                .combat_targets
                .iter()
                .find(|t| t.id == prev_id)
                .map(|t| t.health);
            assert_eq!(
                restored_hp,
                Some(prev_orig_hp),
                "mismatched prev_idx target health must be restored"
            );
            assert_eq!(
                session.gameplay_tick.combat.enemies_defeated, 0,
                "stale kill credit on mismatched prev_idx must be rolled back"
            );
            assert!(!mismatch_out.enemy_defeated);
        }

        // 3c: `retry_game_over` clears stale `combat_targets`.
        session.gameplay_tick.combat_targets.push(CombatTarget {
            id: 99_999,
            pos_xz: [1.0, 2.0],
            radius_m: 1.0,
            health: 50,
        });
        session.gameplay_tick.combat.game_over = true;
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    horn_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    retry_game_over: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(
            session
                .gameplay_tick
                .combat_targets
                .iter()
                .all(|t| t.id != 99_999),
            "retry_game_over must clear stale combat_targets"
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}

fn minimal_material_bytes() -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(0u32.to_le_bytes()); // flags
    for v in [1.0f32, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0] {
        b.extend(v.to_le_bytes());
    }
    b.push(0); // empty texture name
    b
}

pub(in crate::mission_load_session) fn mesh_frame_bytes(
    parent: u16,
    pos: [f32; 3],
    name: &[u8],
    verts: &[[f32; 3]],
    tris: &[[u16; 3]],
    morph_regions_levels: Option<(u8, u8)>,
) -> Vec<u8> {
    let visual = if morph_regions_levels.is_some() {
        5u8
    } else {
        0u8
    };
    let mut b = vec![1u8, visual, 0u8, 0u8]; // kind=1 (Mesh), visual, render_flags, logic_flags
    b.extend(parent.to_le_bytes());
    for v in [pos[0], pos[1], pos[2], 1.0f32, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
        b.extend(v.to_le_bytes());
    }
    b.push(0x11); // culling (visible/on)
    b.push(u8::try_from(name.len()).unwrap());
    b.extend(name);
    b.push(0); // properties
    b.extend(0u16.to_le_bytes()); // instance_id = 0 (owns geometry)
    b.push(1); // 1 LOD
    b.extend(0.0f32.to_le_bytes()); // lod distance
    b.extend(u16::try_from(verts.len()).unwrap().to_le_bytes());
    for v in verts {
        for c in [v[0], v[1], v[2], 0.0, 1.0, 0.0, 0.0, 0.0] {
            b.extend(c.to_le_bytes());
        }
    }
    b.push(1); // 1 face group
    b.extend(u16::try_from(tris.len()).unwrap().to_le_bytes());
    for tri in tris {
        for idx in tri {
            b.extend(idx.to_le_bytes());
        }
    }
    b.extend(1u16.to_le_bytes()); // material index 1 (1-based)
    if let Some((regions, levels)) = morph_regions_levels {
        // target_count (= levels), channel_count (= regions), lod_count (= 1)
        b.push(levels);
        b.push(regions);
        b.push(1);
        for _ in 0..regions {
            // 1 morphed vertex per region (vertex 0)
            b.extend(1u16.to_le_bytes());
            for lvl in 0..levels {
                let dy = (lvl as f32) * 0.05;
                for c in [verts[0][0], verts[0][1] - dy, verts[0][2], 0.0, 1.0, 0.0] {
                    b.extend(c.to_le_bytes());
                }
            }
            b.push(1); // explicit vertex index array
            b.extend(0u16.to_le_bytes()); // vertex 0
        }
        for _ in 0..10 {
            b.extend(0u32.to_le_bytes());
        }
    }
    b
}

pub(in crate::mission_load_session) fn four_ds_with_material(frames: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = b"4DS\0".to_vec();
    bytes.extend(29u16.to_le_bytes());
    bytes.extend([0u8; 8]);
    bytes.extend(1u16.to_le_bytes()); // 1 material
    bytes.extend(minimal_material_bytes());
    bytes.extend(u16::try_from(frames.len()).unwrap().to_le_bytes());
    for frame in frames {
        bytes.extend(frame);
    }
    bytes.push(0); // LoadAnimCount
    bytes
}

pub(super) fn read_level_vertex_positions(
    session: &mut MissionLoadSession,
    mesh_frame: FrameKey,
) -> Vec<[f32; 3]> {
    let object = session
        .arena
        .frame_object_resources(mesh_frame)
        .unwrap()
        .unwrap();
    let res = session.arena.loaded_visual_resources_mut().unwrap();
    let mesh_key = res.objects().object(object).unwrap().mesh.unwrap();
    let level_key = res
        .objects()
        .managed()
        .resources()
        .mesh_object(mesh_key)
        .unwrap()
        .levels[0]
        .unwrap();
    let count = res
        .objects()
        .managed()
        .resources()
        .mesh_level(level_key)
        .unwrap()
        .num_vertices as usize;
    assert!(res.game_lock_level_vertices(level_key, 0).unwrap());
    let window = res.game_level_vertex_window(level_key).unwrap();
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let [pos, _] = res.game_vertex_position_normal(window, i).unwrap();
        out.push(pos);
    }
    res.game_unlock_frame_buffers().unwrap();
    out
}

pub(super) fn find_test_child(arena: &ModelArena, root: FrameKey, name: &[u8]) -> FrameKey {
    find_child_frame(arena, root, Some(name), ENUMF_ALL, MAX_LOOKUP_VISITS)
        .unwrap()
        .unwrap()
}

pub(super) fn spawn_model_actor(
    session: &mut MissionLoadSession,
    scene: SceneKey,
    actor_kind: u32,
    model_rel_path: &str,
    pos: [f32; 3],
    dir: [f32; 3],
) -> (ActorReferenceId, FrameKey, ModelKey) {
    let sector = session.arena.scene_primary_sector(scene).unwrap().frame();
    let model = session.arena.create_model().unwrap();
    let input_name = weapon_open_input_name(model_rel_path);
    let _opened = session
        .arena
        .open_original_static_model(model, &session.installation, &input_name)
        .unwrap();
    let _ = session
        .arena
        .load_plain_visual_resources(model, &session.installation);
    let frame = model.root();
    session.arena.link_frame(frame, Some(sector), 0).unwrap();
    session.arena.set_frame_position(frame, pos).unwrap();
    session.arena.set_frame_direction(frame, dir, 0.0).unwrap();
    session.arena.set_frame_on(frame, 1).unwrap();
    session.arena.update_frame(frame).unwrap();
    session.arena.scene_add_frame(scene, frame).unwrap();
    session.arena.release(frame).unwrap();
    let frame_ref = session.arena.lookup_reference(frame);
    let actor = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .create_mission_actor_for_test(actor_kind);
    let base = session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .base_state_mut_for_test(actor);
    base.frame = Some(frame_ref);
    base.set_pos(pos);
    base.set_dir(dir);
    (actor, frame, model)
}

#[test]
fn milestone42_car_body_vertex_deformation_and_pristine_restore() {
    let fixture = TestFixture::new("m42-car-deform");
    let body_verts = [
        // Front bumper vertices (within front crash radius)
        [-0.4, 0.5, 1.9],
        [0.0, 0.5, 1.95],
        [0.4, 0.5, 1.9],
        // Rear trunk vertices (far from front crash)
        [-0.4, 0.5, -1.9],
        [0.0, 0.5, -1.95],
        [0.4, 0.5, -1.9],
    ];
    let body_tris = [[0, 1, 2], [3, 4, 5]];
    let small_verts = [[-0.2, 0.0, 0.2], [0.2, 0.0, 0.2], [0.0, 0.3, 0.0]];
    let small_tris = [[0, 1, 2]];
    let car_4ds = four_ds_with_material(&[
        mesh_frame_bytes(
            0,
            [0.0, 0.0, 0.0],
            b"CAR_BODY",
            &body_verts,
            &body_tris,
            None,
        ),
        mesh_frame_bytes(
            0,
            [-0.8, 0.35, 1.3],
            b"WHL0",
            &small_verts,
            &small_tris,
            None,
        ),
        mesh_frame_bytes(
            0,
            [0.0, 1.0, 0.9],
            b"WINDOW_F",
            &small_verts,
            &small_tris,
            None,
        ),
    ]);
    fixture.write("Models/M42Car.4ds", &car_4ds);

    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, _) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let (_car, car_frame, _) = spawn_model_actor(
        &mut session,
        scene,
        4,
        "Models/M42Car.4ds",
        [1.8, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    session.game_inline.set_player(Some(player));

    let body_frame = find_test_child(&session.arena, car_frame, b"CAR_BODY");
    let whl_frame = find_test_child(&session.arena, car_frame, b"WHL0");
    let win_frame = find_test_child(&session.arena, car_frame, b"WINDOW_F");

    let orig_body = read_level_vertex_positions(&mut session, body_frame);
    let orig_whl = read_level_vertex_positions(&mut session, whl_frame);
    let orig_win = read_level_vertex_positions(&mut session, win_frame);

    // Board the car.
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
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

    // Trigger a front crash (speed_drop = 11.0 > 3.5, unbraked).
    session.gameplay_tick.prev_car_speed_mps = 11.0;
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();

    assert_eq!(session.gameplay_tick_state().vehicle_deform_backup.len(), 1);
    assert!(
        session
            .gameplay_tick_state()
            .ballistics_fx
            .sparks
            .iter()
            .any(|s| s.world_pos.is_some()),
        "expected 3D metal-scrape sparks on car crash"
    );

    let deformed_body = read_level_vertex_positions(&mut session, body_frame);
    let after_whl = read_level_vertex_positions(&mut session, whl_frame);
    let after_win = read_level_vertex_positions(&mut session, win_frame);

    // Front vertices deformed inward (-Z), bounded to <= 0.28m; rear vertices untouched.
    let mut front_moved = false;
    for i in 0..3 {
        let dx = deformed_body[i][0] - orig_body[i][0];
        let dy = deformed_body[i][1] - orig_body[i][1];
        let dz = deformed_body[i][2] - orig_body[i][2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        if dist > 0.01 {
            front_moved = true;
        }
        assert!(
            dist <= VEHICLE_DEFORM_MAX_DISP_M + 1e-4,
            "vertex {i} displacement {dist} exceeded 0.28m clamp"
        );
        assert!(
            deformed_body[i][2] < orig_body[i][2],
            "front vertex {i} should crush inward (-Z)"
        );
    }
    assert!(front_moved, "front bumper vertices must deform on crash");
    for i in 3..6 {
        assert_eq!(
            deformed_body[i], orig_body[i],
            "rear vertex {i} outside crash radius must stay pristine"
        );
    }
    assert_eq!(
        after_whl, orig_whl,
        "wheel mesh must be skipped by body deform"
    );
    assert_eq!(
        after_win, orig_win,
        "glass mesh must be skipped by body deform"
    );

    // Game-over retry restores pristine vertex positions and clears backup.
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
        .vehicle_deform_backup
        .is_empty());
    assert_eq!(
        read_level_vertex_positions(&mut session, body_frame),
        orig_body
    );

    // Deform again and verify `release_gameplay_tick_host` restores pristine vertices + zero leaks.
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    session.gameplay_tick.prev_car_speed_mps = 10.0;
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert_ne!(
        read_level_vertex_positions(&mut session, body_frame),
        orig_body
    );

    session.release_gameplay_tick_host().unwrap();
    assert_eq!(
        read_level_vertex_positions(&mut session, body_frame),
        orig_body
    );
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

fn fire_at_front_left_wheel(session: &mut MissionLoadSession) {
    // Start level. The stock chase camera looks down even when the
    // orbit command has zero pitch. WHL0 spans y = 0.35..0.65 at z = 5.3.
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                look_pitch_delta: -(0.4f32 / 3.6).asin(),
                ..Default::default()
            },
        )
        .unwrap();
    let report = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                select_weapon_slot: Some(1),
                look_pitch_delta: 0.20,
                fire_weapon: true,
                ..Default::default()
            },
        )
        .unwrap();
    let eye = glam::Vec3::from_array(report.camera_pos);
    let direction = glam::Vec3::from_array(report.camera_target) - eye;
    let hit = eye + direction * ((5.3 - eye.z) / direction.z);
    assert!(
        hit.x.abs() < 0.2 && (0.35..0.65).contains(&hit.y),
        "{hit:?}"
    );
    assert_eq!(report.shots_fired, 1);
}

#[test]
fn milestone42_punctured_tires_speed_cap_droop_sparks_gunfire_and_restore() {
    let fixture = TestFixture::new("m42-puncture");
    let small_verts = [[-0.2, 0.0, 0.2], [0.2, 0.0, 0.2], [0.0, 0.3, 0.0]];
    let small_tris = [[0, 1, 2]];
    let whl0_orig = [-0.8, 0.35, 1.3];
    let car_4ds = four_ds_with_material(&[
        mesh_frame_bytes(0, whl0_orig, b"WHL0", &small_verts, &small_tris, None),
        mesh_frame_bytes(
            0,
            [0.8, 0.35, 1.3],
            b"WHR0",
            &small_verts,
            &small_tris,
            None,
        ),
        mesh_frame_bytes(
            0,
            [-0.8, 0.35, -1.3],
            b"WHL1",
            &small_verts,
            &small_tris,
            None,
        ),
        mesh_frame_bytes(
            0,
            [0.8, 0.35, -1.3],
            b"WHR1",
            &small_verts,
            &small_tris,
            None,
        ),
    ]);
    fixture.write("Models/M42Wheels.4ds", &car_4ds);

    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    // Place Tommy directly behind WHL0's world X so shooting +Z passes within 0.45m of WHL0!
    // Car is at [0.8, 0.0, 4.0] facing +Z -> WHL0 world pos is [0.0, 0.35, 5.3].
    let (player, _) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let (car_actor, car_frame, _) = spawn_model_actor(
        &mut session,
        scene,
        4,
        "Models/M42Wheels.4ds",
        [0.8, 0.0, 4.0],
        [0.0, 0.0, 1.0],
    );
    session.game_inline.set_player(Some(player));

    let whl0_frame = find_test_child(&session.arena, car_frame, b"WHL0");
    assert_eq!(
        session.arena.frame_local_position(whl0_frame).unwrap(),
        whl0_orig
    );

    fire_at_front_left_wheel(&mut session);
    assert!(
        session
            .gameplay_tick_state()
            .punctured_wheels_for_car(car_frame)[0],
        "gunfire ray within 0.45m of WHL0 must puncture FL tire"
    );
    let tucked_y = session.arena.frame_local_position(whl0_frame).unwrap()[1];
    assert!(
        (tucked_y - (whl0_orig[1] + PUNCTURED_WHEEL_TUCK_Y_M)).abs() < 1e-4,
        "tucked_y={tucked_y}"
    );
    assert!(
        session
            .gameplay_tick_state()
            .punctured_wheel_world_positions()
            .is_empty(),
        "rim sparks must stay empty while on foot"
    );

    // Board the car and accelerate to verify 55% top-speed cap, flat-side steering pull, and rim sparks.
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

    let normal_top =
        VehicleDriveParams::from_session_car(&session, car_actor).max_forward_speed_mps;
    let expected_cap = normal_top * PUNCTURED_WHEEL_SPEED_CAP_FACTOR;
    let yaw_before = session.gameplay_tick_state().player_yaw;

    // Seed speed above cap and hold throttle for several ticks to verify cap & sparks.
    session.gameplay_tick.vehicle_drive.speed_mps = expected_cap + 6.0;
    session.gameplay_tick.car_speed_mps = expected_cap + 6.0;
    session.gameplay_tick.prev_car_speed_mps = expected_cap + 6.0;
    for _ in 0..20 {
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
    assert!(
        session.gameplay_tick_state().car_speed_mps <= expected_cap + 0.05,
        "speed {} exceeded 55% cap {expected_cap}",
        session.gameplay_tick_state().car_speed_mps
    );
    assert!(
        session.gameplay_tick_state().car_speed_mps > PUNCTURED_WHEEL_SPARK_MIN_SPEED_MPS,
        "car should be rolling fast enough for rim sparks"
    );
    assert!(
        !session
            .gameplay_tick_state()
            .punctured_wheel_world_positions()
            .is_empty(),
        "rolling punctured wheel must emit world contact spark positions"
    );
    // Left flat tire pulls heading toward the left (negative yaw change).
    assert!(
        session.gameplay_tick_state().player_yaw < yaw_before - 1e-3,
        "FL flat tire should pull steering left: before={yaw_before} after={}",
        session.gameplay_tick_state().player_yaw
    );

    // Stopping clears rim spark positions.
    session.gameplay_tick.vehicle_drive.speed_mps = 0.0;
    session.gameplay_tick.car_speed_mps = 0.0;
    session.gameplay_tick.prev_car_speed_mps = 0.0;
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert!(
        session
            .gameplay_tick_state()
            .punctured_wheel_world_positions()
            .is_empty(),
        "stopped car must clear punctured wheel rim sparks"
    );

    // Teardown restores pristine wheel local position and resets punctured state cleanly.
    session.release_gameplay_tick_host().unwrap();
    assert_eq!(
        session.arena.frame_local_position(whl0_frame).unwrap(),
        whl0_orig
    );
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
fn milestone42_glass_shattering_crash_gunfire_physics_and_restore() {
    let fixture = TestFixture::new("m42-glass");
    let small_verts = [[-0.2, 0.0, 0.2], [0.2, 0.0, 0.2], [0.0, 0.3, 0.0]];
    let small_tris = [[0, 1, 2]];
    let car_4ds = four_ds_with_material(&[
        mesh_frame_bytes(
            0,
            [0.0, 1.0, 0.8],
            b"WINDOW_F",
            &small_verts,
            &small_tris,
            None,
        ),
        mesh_frame_bytes(
            0,
            [-0.7, 1.0, 0.0],
            b"WINDOW_L",
            &small_verts,
            &small_tris,
            None,
        ),
    ]);
    fixture.write("Models/M42GlassCar.4ds", &car_4ds);
    let scene_win_4ds = four_ds_with_material(&[mesh_frame_bytes(
        0,
        [0.0, 0.0, 0.0],
        b"OKNO_BAR",
        &small_verts,
        &small_tris,
        None,
    )]);
    fixture.write("Models/M42SceneWin.4ds", &scene_win_4ds);

    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, _) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let (_car, car_frame, _) = spawn_model_actor(
        &mut session,
        scene,
        4,
        "Models/M42GlassCar.4ds",
        [1.5, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    // Place scene window directly ahead of Tommy's exit line (x = -0.5, y = 1.4, z = 6.0).
    let sector = session.arena.scene_primary_sector(scene).unwrap().frame();
    let win_model = session.arena.create_model().unwrap();
    let win_input = weapon_open_input_name("Models/M42SceneWin.4ds");
    let _ = session
        .arena
        .open_original_static_model(win_model, &session.installation, &win_input)
        .unwrap();
    let win_root = win_model.root();
    session.arena.link_frame(win_root, Some(sector), 0).unwrap();
    session
        .arena
        .set_frame_position(win_root, [-0.5, 1.4, 6.0])
        .unwrap();
    session.arena.set_frame_on(win_root, 1).unwrap();
    session.arena.update_frame(win_root).unwrap();
    session.arena.scene_add_frame(scene, win_root).unwrap();
    session.arena.release(win_root).unwrap();
    session.game_inline.set_player(Some(player));

    let windshield = find_test_child(&session.arena, car_frame, b"WINDOW_F");
    let side_win = find_test_child(&session.arena, car_frame, b"WINDOW_L");
    let bar_win = find_test_child(&session.arena, win_root, b"OKNO_BAR");
    assert!(session.arena.graph.frame_is_on(windshield).unwrap());
    assert!(session.arena.graph.frame_is_on(bar_win).unwrap());

    // Board car and trigger a heavy crash (speed_drop = 8.0 > 6.5).
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    session.gameplay_tick.prev_car_speed_mps = 8.0;
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();

    assert!(
        !session.arena.graph.frame_is_on(windshield).unwrap(),
        "heavy crash (> 6.5 m/s) must hide WINDOW_F"
    );
    assert!(
        session.arena.graph.frame_is_on(side_win).unwrap(),
        "side window should stay intact when windshield shatters"
    );
    assert_eq!(
        session.gameplay_tick_state().glass_shards().len(),
        GLASS_SHATTER_SHARD_COUNT
    );
    assert!(session.take_glass_shatter_audio_trigger());
    assert!(!session.take_glass_shatter_audio_trigger());

    // Tick shards under gravity + bounce and confirm finite bounded motion.
    let shard0_before = session.gameplay_tick_state().glass_shards()[0];
    for _ in 0..10 {
        session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
    }
    let shard0_after = session.gameplay_tick_state().glass_shards()[0];
    assert!(shard0_after.age_ms > shard0_before.age_ms);
    assert_ne!(shard0_after.pos, shard0_before.pos);
    assert!(shard0_after.pos.iter().all(|v| v.is_finite()));

    // Exit car and shoot OKNO_BAR directly ahead (+Z at [-0.5, 1.4, 6.0]).
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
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
    assert!(
        !session.arena.graph.frame_is_on(bar_win).unwrap(),
        "gunfire within 1.2m of OKNO_BAR must shatter and hide it"
    );
    assert!(session.take_glass_shatter_audio_trigger());
    assert!(session.gameplay_tick_state().glass_shards().len() <= MAX_GLASS_SHARDS);

    // Retry restores all shattered glass frames cleanly.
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
    assert!(session.arena.graph.frame_is_on(windshield).unwrap());
    assert!(session.arena.graph.frame_is_on(bar_win).unwrap());
    assert!(session.gameplay_tick_state().glass_shards().is_empty());

    // Shatter again and verify `release_gameplay_tick_host` restores frames + zero leaks.
    assert!(session.shatter_glass_frame(windshield, [0.0, 0.0, 1.0]));
    assert!(!session.arena.graph.frame_is_on(windshield).unwrap());
    session.release_gameplay_tick_host().unwrap();
    assert!(session.arena.graph.frame_is_on(windshield).unwrap());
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
fn milestone42_dabing_lip_sync_morph_and_jaw_fallback_zero_leaks() {
    // Part A: Real morph-capable face frame + binary `tables/dat/tommy_line.dat`.
    {
        let fixture = TestFixture::new("m42-lipsync-morph");
        let face_verts = [[0.0, 1.6, 0.0], [0.1, 1.6, 0.0], [0.0, 1.7, 0.0]];
        let face_tris = [[0, 1, 2]];
        let human_4ds = four_ds_with_material(&[mesh_frame_bytes(
            0,
            [0.0, 0.0, 0.0],
            b"HEAD_FACE",
            &face_verts,
            &face_tris,
            Some((3, 5)),
        )]);
        fixture.write("Models/M42Face.4ds", &human_4ds);

        // Build a valid 6-frame `tables/dat/tommy_line.dat` with strong mouth weights.
        let mut dat_bytes = Vec::new();
        dat_bytes.extend(7u32.to_le_bytes()); // header = 1 + 6 frames
        for _ in 0..6 {
            // [w1=240, w0=220, w2=100, w4=200, w3=180, w5=150, 0, 0]
            dat_bytes.extend([240u8, 220, 100, 200, 180, 150, 0, 0]);
        }
        fixture.write("tables/dat/tommy_line.dat", &dat_bytes);

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, player_frame, _) = spawn_model_actor(
            &mut session,
            scene,
            2,
            "Models/M42Face.4ds",
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        session.game_inline.set_player(Some(player));

        let face_frame = find_test_child(&session.arena, player_frame, b"HEAD_FACE");
        assert_eq!(session.arena.morph_region_count(face_frame).unwrap(), 3);
        assert_eq!(session.arena.morph_level_count(face_frame).unwrap(), 5);

        session.start_lip_sync_speech("tommy_line");
        assert_eq!(
            session.gameplay_tick_state().lip_sync_face_frame,
            Some(face_frame)
        );

        // Tick both gameplay and cutscene scene frame and verify morph weights activate.
        session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
        let w_gameplay = session.arena.morph_weight(face_frame, 0, 1).unwrap();
        assert!(
            w_gameplay > 0.1,
            "expected active dabing morph weight > 0.1, got {w_gameplay}"
        );
        let _ = session.tick_cutscene_scene_frame(50).unwrap();
        let w_cutscene = session.arena.morph_weight(face_frame, 0, 1).unwrap();
        assert!(
            w_cutscene > 0.1,
            "expected cutscene tick to keep driving dabing morph weight, got {w_cutscene}"
        );

        // Teardown resets morph weights to 0.0, runs recorder_close_reset, and leaves zero leaks.
        session.release_gameplay_tick_host().unwrap();
        for r in 0..3 {
            for l in 0..5 {
                assert_eq!(session.arena.morph_weight(face_frame, r, l).unwrap(), 0.0);
            }
        }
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

    // Part B: Missing `.dat` synthetic 2.5s phoneme envelope + `"jaw"` bone fallback restore.
    {
        let fixture = TestFixture::new("m42-lipsync-jaw");
        let jaw_model = four_ds(&[dummy_frame_bytes(b"tommy_jaw")]);
        fixture.write("Models/M42Jaw.4ds", &jaw_model);

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, player_frame, _) = spawn_model_actor(
            &mut session,
            scene,
            2,
            "Models/M42Jaw.4ds",
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        session.game_inline.set_player(Some(player));

        let jaw_frame = find_test_child(&session.arena, player_frame, b"tommy_jaw");
        let orig_pos = session.arena.frame_local_position(jaw_frame).unwrap();
        let orig_rot = session.arena.graph.frame_rotation(jaw_frame).unwrap();

        session.start_lip_sync_speech("missing_synthetic_speech");
        assert!(session
            .gameplay_tick_state()
            .lip_sync_fallback_jaw
            .is_some());
        assert!(session.gameplay_tick_state().lip_sync_fallback_ms >= 2000);

        session
            .tick_gameplay(60, &GameplayInputState::default())
            .unwrap();
        let animated_pos = session.arena.frame_local_position(jaw_frame).unwrap();
        let animated_rot = session.arena.graph.frame_rotation(jaw_frame).unwrap();
        assert!(
            animated_pos[1] < orig_pos[1] || animated_rot != orig_rot,
            "fallback jaw bone must articulate during speech"
        );

        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            session.arena.frame_local_position(jaw_frame).unwrap(),
            orig_pos
        );
        assert_eq!(
            session.arena.graph.frame_rotation(jaw_frame).unwrap(),
            orig_rot
        );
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
fn review_pass_b1_binary_save_restore_survives_tick1_with_in_car_extreme_and_championship() {
    // Case 1: In-car save applied BEFORE Tick 1 must NOT be clobbered by Tick 1,
    // and must board the car, restore car.pos/yaw/speed, Extreme index > 0, and reset M42 visuals.
    let fixture = TestFixture::new("pass-b1-extreme-car");
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, _player_frame) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let (_car, car_frame) =
        spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));

    // Seed dirty M42 puncture state to verify B10 resets it during binary save restore.
    session.gameplay_tick.set_wheel_punctured(car_frame, 0);
    assert!(
        session
            .gameplay_tick_state()
            .punctured_wheels_for_car(car_frame)[0]
    );

    let saved_yaw = 1.25_f32;
    let saved_car_pos = [42.5, 0.0, -18.25];
    let snap = crate::binary_savegame::BinarySaveSnapshot {
        extensions: crate::binary_savegame::BinarySaveExtensions {
            world_state: Some(Default::default()),
            ..crate::binary_savegame::BinarySaveExtensions::default()
        },
        mission_name: "EXTREME".to_string(),
        elapsed_ms: 9_876,
        chapter_phase: 0,
        cash_usd: 420,
        fares_completed: 2,
        fines_paid: 1,
        extreme_current_index: 5,
        extreme_completed_mask: 0x1f,
        extreme_challenge_accepted: true,
        police_tier: 3,
        police_progress: 0.6,
        championship_active: false,
        championship_round: 0,
        championship_points: [0; 4],
        completed_missions: vec!["MISE01".to_string()],
        player: crate::binary_savegame::BinaryPlayerState {
            pos: saved_car_pos,
            yaw: saved_yaw,
            health: 77,
            max_health: 100,
            active_slot: 1,
            holstered: false,
            in_car: true,
            weapon_slots: [(7, 21), (12, 36), (0, 0), (0, 0), (0, 0), (0, 0)],
        },
        car: Some(crate::binary_savegame::BinaryCarState {
            pos: saved_car_pos,
            yaw: saved_yaw,
            car_health: 82.0,
            car_fuel: 0.75,
            speed_mps: 0.0,
            headlights_on: true,
            speed_limiter_on: true,
        }),
        enemies: Vec::new(),
        standalone_hostiles: Vec::new(),
    };

    // Activate synthetic Extreme fallback before restoring the legacy challenge snapshot;
    // `initialized_from_scene` must still remain false before `apply_binary_save_snapshot`.
    session.enable_synthetic_chapter_fallback("EXTREME", [0.0, 0.0, 0.0], 0.0);
    assert!(!session.gameplay_tick_state().initialized_from_scene);
    session.apply_binary_save_snapshot(&snap).unwrap();
    assert!(session.gameplay_tick_state().initialized_from_scene);
    assert!(
        !session
            .gameplay_tick_state()
            .punctured_wheels_for_car(car_frame)[0],
        "B10: apply_binary_save_snapshot must clear punctured wheel state"
    );
    assert!(
        !session.gameplay_tick_state().police.roadblock_active(),
        "B8: Tier 3 save restore must keep roadblock_active=false until spawned"
    );

    // Run Tick 1 and verify restored in_car, car pose/yaw, and Extreme challenge index survive!
    let r1 = session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert!(r1.in_car, "B1: Tick 1 must preserve restored in_car=true");
    assert!(
        (r1.player_pos[0] - saved_car_pos[0]).abs() < 0.25
            && (r1.player_pos[2] - saved_car_pos[2]).abs() < 0.25,
        "B1: Tick 1 must preserve restored car position, got {:?}",
        r1.player_pos
    );
    assert!(
        (session.gameplay_tick_state().player_yaw - saved_yaw).abs() < 0.05,
        "B1: Tick 1 must preserve restored yaw={saved_yaw}, got {}",
        session.gameplay_tick_state().player_yaw
    );
    let extreme = &session.gameplay_tick_state().campaign_chapter.extreme;
    assert!(extreme.active);
    assert_eq!(extreme.current_index, 5);
    assert_eq!(extreme.completed_mask, 0x1f);
    assert!(extreme.challenge_accepted);
    assert_eq!(
        extreme.active_banner,
        Some(crate::campaign_missions::EXTREME_CHALLENGES[5].czech_banner),
        "B1: Extreme challenge #5 banner & targets must be initialized on restore"
    );

    // Now restore an on-foot snapshot (`in_car=false`) while currently seated -> must exit car!
    let mut on_foot_snap = snap.clone();
    on_foot_snap.player.in_car = false;
    on_foot_snap.player.pos = [15.0, 0.0, 22.0];
    on_foot_snap.player.yaw = -0.8;
    session.apply_binary_save_snapshot(&on_foot_snap).unwrap();
    let r2 = session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert!(
        !r2.in_car,
        "B1: restoring in_car=false must exit the car cleanly"
    );
    assert!(
        (r2.player_pos[0] - 15.0).abs() < 0.25 && (r2.player_pos[2] - 22.0).abs() < 0.25,
        "B1: on-foot restored pose must survive Tick 1, got {:?}",
        r2.player_pos
    );

    // Case 2: Restoring a Racing Championship snapshot enables championship & round/points.
    session.gameplay_tick.active_mission_name.clear();
    session.gameplay_tick.campaign_chapter = Default::default();
    let mut champ_snap = snap;
    champ_snap.mission_name = "mise06-autodrom".to_string();
    champ_snap.championship_active = true;
    champ_snap.championship_round = 1;
    champ_snap.championship_points = [10, 6, 4, 2];
    session.apply_binary_save_snapshot(&champ_snap).unwrap();
    let r3 = session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert!(r3.in_car);
    assert!(session.gameplay_tick_state().championship.active);
    assert_eq!(session.gameplay_tick_state().championship.round_index, 1);
    assert_eq!(
        session.gameplay_tick_state().championship.points_array(),
        [10, 6, 4, 2]
    );

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn review_pass_b2_civilian_traffic_does_not_trigger_police_arrest_while_poli_car_does() {
    let fixture = TestFixture::new("pass-b2-poli-filter");
    fixture.write(
        "Models/Policeman01.4ds",
        &four_ds(&[dummy_frame_bytes(b"base")]),
    );
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, _) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));

    let sector = session.arena.scene_primary_sector(scene).unwrap().frame();
    let civ_frame = session.arena.create_dummy_frame().unwrap();
    session
        .arena
        .set_frame_name(civ_frame, Some(b"fordt_civ01"))
        .unwrap();
    session
        .arena
        .link_frame(civ_frame, Some(sector), 0)
        .unwrap();
    session
        .arena
        .set_frame_position(civ_frame, [2.0, 0.0, 0.0])
        .unwrap();
    session.arena.update_frame(civ_frame).unwrap();

    let poli_frame = session.arena.create_dummy_frame().unwrap();
    session
        .arena
        .set_frame_name(poli_frame, Some(b"poli_cruiser01"))
        .unwrap();
    session
        .arena
        .link_frame(poli_frame, Some(sector), 0)
        .unwrap();
    session
        .arena
        .set_frame_position(poli_frame, [2.0, 0.0, 0.0])
        .unwrap();
    session.arena.update_frame(poli_frame).unwrap();

    // Initialize gameplay and enter Tier 2 Arrest pursuit.
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    // Keep synthetic traffic_cars entries intact across ticks without a road graph.
    session.traffic_car_statics.scipni_vcil = true;
    session
        .gameplay_tick
        .police
        .restore_from_save(crate::police_pursuit::PoliceTier::Arrest.as_u8(), 0.9);

    // 1. Civilian car 2 m away must NOT advance arrest_progress.
    session
        .gameplay_tick
        .city_tick
        .traffic_cars
        .push(city_tick::ActiveTrafficCarState {
            pool_index: 0,
            frame: civ_frame,
            car_actor: None,
            from_id: 0,
            to_id: 1,
            seg_progress: 0.0,
            seg_length: 10.0,
            pos: [2.0, 0.0, 0.0],
            dir: [0.0, 0.0, 1.0],
            speed_mps: 0.0,
            target_speed_mps: 0.0,
            lane_offset_m: 0.0,
            wheel_spin_rad: 0.0,
            wheel_frames: Vec::new(),
        });
    for _ in 0..8 {
        session
            .tick_gameplay(100, &GameplayInputState::default())
            .unwrap();
    }
    assert_eq!(
        session.gameplay_tick_state().police_arrest_progress(),
        0.0,
        "B2: civilian traffic car without 'POLI' in frame name must never trigger arrest"
    );

    // 2. Police cruiser ("POLI") 2 m away MUST fill arrest_progress while player is stationary.
    session.gameplay_tick.city_tick.traffic_cars.clear();
    session
        .gameplay_tick
        .city_tick
        .traffic_cars
        .push(city_tick::ActiveTrafficCarState {
            pool_index: 1,
            frame: poli_frame,
            car_actor: None,
            from_id: 0,
            to_id: 1,
            seg_progress: 0.0,
            seg_length: 10.0,
            pos: [2.0, 0.0, 0.0],
            dir: [0.0, 0.0, 1.0],
            speed_mps: 0.0,
            target_speed_mps: 0.0,
            lane_offset_m: 0.0,
            wheel_spin_rad: 0.0,
            wheel_frames: Vec::new(),
        });
    for _ in 0..6 {
        session
            .tick_gameplay(100, &GameplayInputState::default())
            .unwrap();
    }
    assert!(
        session.gameplay_tick_state().police_arrest_progress() > 0.15,
        "B2: police cruiser ('POLI') within arrest proximity must advance arrest meter, got {}",
        session.gameplay_tick_state().police_arrest_progress()
    );

    session.gameplay_tick.city_tick.traffic_cars.clear();
    session.arena.link_frame(civ_frame, None, 0).unwrap();
    session.arena.release(civ_frame).unwrap();
    session.arena.link_frame(poli_frame, None, 0).unwrap();
    session.arena.release(poli_frame).unwrap();
    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn review_pass_b3_b12_championship_inits_nonzero_yaw_suppresses_cutscenes_and_reverses_round2()
{
    let fixture = TestFixture::new("pass-b3-b12-champ");
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let initial_dir = direction_from_yaw(1.1);
    let (player, _) =
        spawn_dummy_actor(&mut session, scene, 2, [20.0, 0.0, -35.0], initial_dir);
    let (car_actor, _) =
        spawn_dummy_actor(&mut session, scene, 4, [20.0, 0.0, -35.0], initial_dir);
    session.game_inline.set_player(Some(player));
    if let Some(loader) = session.loader.as_mut() {
        loader
            .content
            .actors
            .world
            .human_mut(player)
            .unwrap()
            .set_car(Some(car_actor));
    }

    // Queue a pending story cutscene command before enabling Championship mode.
    session
        .gameplay_tick
        .mission_scripts
        .pending_cutscene_commands
        .push_back(mission_script_tick::CutsceneScriptCommand::LoadFull {
            name: "missions/mise06-autodrom/story.rep".to_string(),
        });

    // Enable Championship BEFORE Tick 1: must initialize from scene and pick up non-zero yaw!
    session.enable_racing_championship().unwrap();
    assert!(session.gameplay_tick_state().initialized_from_scene);
    assert!(
        (session.gameplay_tick_state().championship.track_yaw - 1.1).abs() < 0.05,
        "B3: Championship grid yaw must come from initialized scene car (1.1), got {}",
        session.gameplay_tick_state().championship.track_yaw
    );
    assert!(
        session
            .gameplay_tick_state()
            .mission_scripts
            .pending_cutscene_commands
            .is_empty(),
        "B3: enabling Championship must clear pending story cutscene commands"
    );
    assert!(
        !session.try_start_rep_cutscene("missions/mise06-autodrom/story.rep"),
        "B3: try_start_rep_cutscene must be suppressed while Championship is active"
    );

    // Start Round 1 (forward) and verify player faces track_yaw.
    session.championship_confirm_or_advance().unwrap();
    assert!(
        (session.gameplay_tick_state().player_yaw - 1.1).abs() < 0.05,
        "Round 1 must face forward track_yaw (1.1), got {}",
        session.gameplay_tick_state().player_yaw
    );

    // Advance to Round 2 (`reversed: true`) and verify B12 faces `wrap_angle(track_yaw + PI)`!
    session.gameplay_tick.championship.phase =
        crate::racing_championship::ChampionshipPhase::RoundStandings;
    session.championship_confirm_or_advance().unwrap();
    assert_eq!(session.gameplay_tick_state().championship.round_index, 1);
    let expected_rev_yaw = wrap_angle(1.1 + PI);
    assert!(
        wrap_angle(session.gameplay_tick_state().player_yaw - expected_rev_yaw).abs() < 0.05,
        "B12: Round 2 reversed grid must face track_yaw + PI ({expected_rev_yaw}), got {}",
        session.gameplay_tick_state().player_yaw
    );

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn review_pass_b4_puncturing_vehicle_a_tire_does_not_puncture_vehicle_b() {
    let fixture = TestFixture::new("pass-b4-per-car-tires");
    let small_verts = [[-0.2, 0.0, 0.2], [0.2, 0.0, 0.2], [0.0, 0.3, 0.0]];
    let small_tris = [[0, 1, 2]];
    let car_4ds = four_ds_with_material(&[
        mesh_frame_bytes(
            0,
            [-0.8, 0.35, 1.3],
            b"WHL0",
            &small_verts,
            &small_tris,
            None,
        ),
        mesh_frame_bytes(
            0,
            [0.8, 0.35, 1.3],
            b"WHR0",
            &small_verts,
            &small_tris,
            None,
        ),
        mesh_frame_bytes(
            0,
            [-0.8, 0.35, -1.3],
            b"WHL1",
            &small_verts,
            &small_tris,
            None,
        ),
        mesh_frame_bytes(
            0,
            [0.8, 0.35, -1.3],
            b"WHR1",
            &small_verts,
            &small_tris,
            None,
        ),
    ]);
    fixture.write("Models/B4Car.4ds", &car_4ds);

    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    // Tommy at [0, 0, 0] facing +Z; Car A's WHL0 is at [0.0, 0.35, 5.3]; Car B is parked to the side.
    let (player, _) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let (_car_a, car_a_frame, _) = spawn_model_actor(
        &mut session,
        scene,
        4,
        "Models/B4Car.4ds",
        [0.8, 0.0, 4.0],
        [0.0, 0.0, 1.0],
    );
    let (car_b, car_b_frame, _) = spawn_model_actor(
        &mut session,
        scene,
        4,
        "Models/B4Car.4ds",
        [-12.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    session.game_inline.set_player(Some(player));
    session.gameplay_tick.unlocked_cars.push(car_b);

    fire_at_front_left_wheel(&mut session);
    assert!(
        session
            .gameplay_tick_state()
            .punctured_wheels_for_car(car_a_frame)[0],
        "B4: Car A's FL tire must be punctured"
    );
    assert_eq!(
        session
            .gameplay_tick_state()
            .punctured_wheels_for_car(car_b_frame),
        [false; 4],
        "B4: puncturing Car A must NOT affect Car B's tires"
    );

    // Move next to Car B, board it, and drive fast -> zero rim sparks!
    assert!(session.apply_saved_player_pose([-10.5, 0.0, 0.0], 0.0));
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
    assert_eq!(session.gameplay_tick_state().in_car, Some(car_b));
    session.gameplay_tick.vehicle_drive.speed_mps = 12.0;
    session.gameplay_tick.car_speed_mps = 12.0;
    session
        .tick_gameplay(
            50,
            &GameplayInputState {
                forward: 1.0,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(
        session
            .gameplay_tick_state()
            .punctured_wheel_world_positions()
            .is_empty(),
        "B4: driving intact Car B must produce zero punctured-tire rim sparks"
    );

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn m47_m48_m49_sniper_scope_gas_refuel_and_save_v3_roundtrip() {
    let fixture = TestFixture::new("m47_m48_m49_wiring");
    let (mut session, scene, cam) = open_gameplay_test_session(&fixture);
    let station_pos = crate::city_services::RETAIL_GAS_STATIONS[0].pos;
    let (player, _) = spawn_dummy_actor(&mut session, scene, 2, station_pos, [0.0, 0.0, 1.0]);
    let (car, _) = spawn_dummy_actor(
        &mut session,
        scene,
        4,
        [station_pos[0] + 1.0, station_pos[1], station_pos[2]],
        [0.0, 0.0, 1.0],
    );
    session.game_inline.set_player(Some(player));
    session.gameplay_tick.unlocked_cars.push(car);

    // Set known initial camera FOV.
    let initial_fov = 1.0_f32;
    session.arena.camera_set_fov(cam, initial_fov).unwrap();

    // 1. Equip Mosin-Nagant (id=14) and verify Rifle stance + sniper scope toggle/FOV narrow.
    assert!(session
        .gameplay_tick
        .weapons
        .equip_item_id(crate::combat_gameplay::GAMEITEM_MOSIN_NAGANT, true));
    assert!(session.gameplay_tick.weapons.active_is_rifle());
    assert!(session.gameplay_tick.weapons.active_has_scope());

    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                toggle_sniper_scope_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(session.gameplay_tick_state().sniper_scope_active);
    assert_eq!(
        session.gameplay_tick_state().sniper_saved_fov,
        Some((cam, initial_fov))
    );
    let scoped_fov = session.arena.camera_fov(cam).unwrap().unwrap();
    assert!(
        (scoped_fov - crate::player_actor::SNIPER_CAMERA_FOV).abs() < 1e-5,
        "expected narrowed sniper FOV, got {scoped_fov}"
    );

    // Holster auto-disables scope and restores original FOV.
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                toggle_holster: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(!session.gameplay_tick_state().sniper_scope_active);
    assert_eq!(session.gameplay_tick_state().sniper_saved_fov, None);
    let restored_fov = session.arena.camera_fov(cam).unwrap().unwrap();
    assert!((restored_fov - initial_fov).abs() < 1e-5);

    // Re-draw Mosin-Nagant, enable scope, then cycle weapon -> auto-disables scope.
    assert!(session
        .gameplay_tick
        .weapons
        .equip_item_id(crate::combat_gameplay::GAMEITEM_MOSIN_NAGANT, false));
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                toggle_sniper_scope_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(session.gameplay_tick_state().sniper_scope_active);
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                cycle_weapon_delta: 1,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(!session.gameplay_tick_state().sniper_scope_active);
    assert!((session.arena.camera_fov(cam).unwrap().unwrap() - initial_fov).abs() < 1e-5);

    // 2. Gas station refueling in Freeride: enter car at pump with low fuel.
    session.gameplay_tick.freeride_economy.active = true;
    session.gameplay_tick.freeride_economy.cash_usd = 200;
    session.gameplay_tick.combat.car_fuel = 0.4;
    let r_enter = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(r_enter.in_car);
    let prompt = session
        .gameplay_tick_state()
        .city_service_prompt
        .as_deref()
        .expect("expected gas station prompt near Works Quarter pump");
    assert!(
        prompt.contains("[G] Natankovat"),
        "unexpected gas prompt: {prompt}"
    );

    // Press G (`use_medkit_pressed`) -> refills car_fuel to 1.0 and deducts $25.
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                use_medkit_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!((session.gameplay_tick_state().combat.car_fuel - 1.0).abs() < 1e-5);
    assert_eq!(
        session.gameplay_tick_state().freeride_economy.cash_usd,
        200 - crate::city_services::GAS_REFUEL_COST_USD
    );

    // 3. BinarySaveSnapshot v3 round-trip of GAR1 (garage_cars) & ARS1 (arsenal).
    assert!(session.gameplay_tick.salieri_garage.park_car("bolt_v8"));
    assert!(session
        .gameplay_tick
        .salieri_garage
        .park_car("lassiter_v16"));
    assert!(session
        .gameplay_tick
        .weapons
        .equip_item_id(crate::combat_gameplay::GAMEITEM_MOSIN_NAGANT, true));
    let expected_mask = session.gameplay_tick.weapons.unlocked_weapons_mask;
    let expected_slots = session.gameplay_tick.weapons.slot_item_ids;

    let snap = session.capture_binary_save_snapshot("freeride", &[]);
    assert_eq!(
        snap.extensions.garage_cars,
        vec!["bolt_v8".to_string(), "lassiter_v16".to_string()]
    );
    assert_eq!(snap.extensions.unlocked_weapons_mask, expected_mask);
    assert_eq!(snap.extensions.slot_weapon_ids, expected_slots);

    crate::binary_savegame::save_binary_slot(&fixture.0, 0, "Tommy", 1, &snap).unwrap();
    let decoded = crate::binary_savegame::load_binary_slot(&fixture.0, 0, 1).unwrap();

    // Wipe in-memory garage & arsenal, then restore from decoded v3 snapshot.
    session.gameplay_tick.salieri_garage.stored_cars.clear();
    session.gameplay_tick.weapons = LiveWeaponInventory::default();
    session.apply_binary_save_snapshot(&decoded).unwrap();
    assert_eq!(
        session.gameplay_tick_state().salieri_garage.stored_cars,
        vec!["bolt_v8".to_string(), "lassiter_v16".to_string()]
    );
    assert_eq!(
        session.gameplay_tick_state().weapons.unlocked_weapons_mask,
        expected_mask
    );
    assert_eq!(
        session.gameplay_tick_state().weapons.slot_item_ids,
        expected_slots
    );

    // 4. Enable scope again and verify release_gameplay_tick_host restores FOV & zero_leaks=true.
    session.gameplay_tick.in_car = None;
    assert!(session
        .gameplay_tick
        .weapons
        .equip_item_id(crate::combat_gameplay::GAMEITEM_MOSIN_NAGANT, false));
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                toggle_sniper_scope_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(session.gameplay_tick_state().sniper_scope_active);

    session.release_gameplay_tick_host().unwrap();
    assert!((session.arena.camera_fov(cam).unwrap().unwrap() - initial_fov).abs() < 1e-5);
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn m47_m48_m49_amo1_save_roundtrip_and_garage_vehicle_spawn_zero_leaks() {
    let fixture = TestFixture::new("m51d_amo1_garage");
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, _) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();

    // 1. Verify AMO1 (off-slot item_ammo + medkit_used + parnik_phase) round-trips
    //    through capture_binary_save_snapshot -> save/load -> apply_binary_save_snapshot.
    let off_slot_idx = crate::combat_gameplay::mafia_weapon_spec_index(
        crate::combat_gameplay::GAMEITEM_MOSIN_NAGANT,
    )
    .expect("Mosin-Nagant must have a valid weapon spec index");
    session.gameplay_tick.weapons.item_ammo[off_slot_idx] = Some((4, 19));
    session.gameplay_tick.campaign_chapter.medkit_used = true;
    session.gameplay_tick.mise14_parnik.active = true;
    session.gameplay_tick.mise14_parnik.phase =
        crate::campaign_missions::ParnikPhase::EscapeToBoat;

    let snap = session.capture_binary_save_snapshot("freeride", &[]);
    assert_eq!(snap.extensions.item_ammo[off_slot_idx], Some((4, 19)));
    assert!(snap.extensions.medkit_used);
    assert_eq!(
        snap.extensions.parnik_phase,
        crate::campaign_missions::ParnikPhase::EscapeToBoat as u8
    );

    crate::binary_savegame::save_binary_slot(&fixture.0, 0, "Tommy", 2, &snap).unwrap();
    let decoded = crate::binary_savegame::load_binary_slot(&fixture.0, 0, 2).unwrap();

    // Reset in-memory state before applying decoded snapshot.
    session.gameplay_tick.weapons.item_ammo = [None; 15];
    session.gameplay_tick.campaign_chapter.medkit_used = false;
    session.gameplay_tick.mise14_parnik.phase =
        crate::campaign_missions::ParnikPhase::FindCouncilman;

    session.apply_binary_save_snapshot(&decoded).unwrap();
    assert_eq!(
        session.gameplay_tick_state().weapons.item_ammo[off_slot_idx],
        Some((4, 19))
    );
    assert!(session.gameplay_tick_state().campaign_chapter.medkit_used);
    assert_eq!(
        session.gameplay_tick_state().mise14_parnik.phase,
        crate::campaign_missions::ParnikPhase::EscapeToBoat
    );

    // 2. Verify spawn_garage_vehicle returns Ok(false) cleanly with zero leaks when models are absent.
    assert!(!session.spawn_garage_vehicle("bolt_v8").unwrap());
    assert!(session.gameplay_tick_state().garage_spawned_car.is_none());
    assert!(session
        .gameplay_tick_state()
        .garage_spawned_car_name
        .is_none());

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}
