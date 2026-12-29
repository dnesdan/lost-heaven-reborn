#[test]
fn m53b_vms1_live_entity_and_detector_vm_state_survives_binary_save_load() {
    fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
        [
            kind.to_le_bytes().as_slice(),
            &u32::try_from(payload.len() + 6).unwrap().to_le_bytes(),
            payload,
        ]
        .concat()
    }
    fn object_chunk(kind: u32, name: &[u8], fields: &[u8]) -> Vec<u8> {
        let mut zname = name.to_vec();
        zname.push(0);
        chunk(
            0x4010,
            &[
                chunk(0x4011, &kind.to_le_bytes()),
                chunk(0x10, &zname),
                fields.to_vec(),
            ]
            .concat(),
        )
    }
    fn program_record(name: &[u8], source: &[u8]) -> Vec<u8> {
        chunk(
            0xae51,
            &[
                vec![0u8],
                (name.len() as u32).to_le_bytes().to_vec(),
                name.to_vec(),
                (source.len() as u32).to_le_bytes().to_vec(),
                source.to_vec(),
            ]
            .concat(),
        )
    }
    fn actor_record(name: &[u8], kind: u32, data: &[u8]) -> Vec<u8> {
        let mut zname = name.to_vec();
        zname.push(0);
        chunk(
            0xae21,
            &[
                chunk(0xae23, &zname),
                chunk(0xae22, &kind.to_le_bytes()),
                chunk(0xae24, data),
            ]
            .concat(),
        )
    }

    let fixture = TestFixture::new("m53b_vms1_live_roundtrip");
    fixture.write("tables/version.txt", b"en");
    let mut language = vec![0; 56 + 256 * 2];
    language[..4].copy_from_slice(b"Lang");
    language[4..6].copy_from_slice(b"en");
    fixture.write("tables/lang_en.def", &language);
    fixture.write("missions/mise01/scene.4ds", &four_ds(&[]));

    let mut body = Vec::new();
    // Entity program: sets flt[0], flt[1] on tick 1 and advances PC past commandblock 0.
    body.extend(chunk(0x4000, &object_chunk(9, b"ent_vm", &[])));
    let ent_prog = program_record(
        b"ent_vm_prog",
        b"commandblock 1\ndim_flt 3\nlet flt[0] = 42.5\nlet flt[1] = -7.25\ncommandblock 0\ncommandblock 1\nlet flt[2] = 99.0\ncommandblock 0",
    );
    let ent_data = [
        vec![6u8],
        1u32.to_le_bytes().to_vec(),
        0u32.to_le_bytes().to_vec(),
        vec![0u8; 64],
        vec![0u8],
        ent_prog[6..].to_vec(),
    ]
    .concat();
    body.extend(chunk(0xae20, &actor_record(b"ent_vm", 27, &ent_data)));

    // Detector program: sets flt[0] on tick 1 and advances PC past commandblock 0.
    body.extend(chunk(0x4000, &object_chunk(9, b"det_vm", &[])));
    let det_prog = program_record(
        b"det_vm_prog",
        b"commandblock 1\ndim_flt 2\nlet flt[0] = 13.75\ncommandblock 0\ncommandblock 1\nlet flt[1] = 2.5\ncommandblock 0",
    );
    let det_data = [
        vec![0u8],
        9u32.to_le_bytes().to_vec(),
        det_prog[6..].to_vec(),
    ]
    .concat();
    body.extend(chunk(0xae20, &actor_record(b"det_vm", 5, &det_data)));

    let scene2_bytes = chunk(0x4c53, &[chunk(1, &[5, 0, 1, 0]), body].concat());
    fixture.write("missions/mise01/scene2.bin", &scene2_bytes);

    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut session =
        MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
    session
        .install_indicators(IndicatorsState::constructed(TimerClock {
            hour: 9,
            minute: 0,
            second: 0,
        }))
        .unwrap();
    session.select_loading_menu_startup_language().unwrap();
    session.create_loading_indicator_assets().unwrap();
    let mut screen = InspectionScreen {
        size: [800, 600],
        viewport: [0, 0, 800, 600],
    };
    assert_eq!(
        session.open_source_in_order(
            &mut OpenAttempt::default(),
            "mise01",
            false,
            &[b"Models"],
            GameCameraProjection {
                global_mode: 0,
                screen_flag_46f4: false,
            },
            &mut screen,
            &mut DummyDevice,
        ),
        Ok(OpenResult::Opened)
    );
    let scene = session.scene().unwrap().unwrap();
    let cam = session
        .driver
        .create_camera_frame(&mut session.arena, &session.resources, scene, &mut screen)
        .unwrap();
    session
        .arena
        .scene_set_active_camera(scene, Some(cam))
        .unwrap();
    session.arena.release(cam.frame()).unwrap();
    let (player, _) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));

    // Tick 1: initializes and executes the first commandblock of both entity & detector.
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();

    let snap = session.capture_binary_save_snapshot("freeride", &[]);
    let ent_saved = snap
        .extensions
        .vm_programs
        .iter()
        .find(|p| p.kind == 0)
        .expect("entity VM program state must be captured")
        .clone();
    let det_saved = snap
        .extensions
        .vm_programs
        .iter()
        .find(|p| p.kind == 1)
        .expect("detector VM program state must be captured")
        .clone();
    assert!(ent_saved.program_counter > 0);
    assert_eq!(ent_saved.floats, vec![42.5, -7.25, 0.0]);
    assert!(det_saved.program_counter > 0);
    assert_eq!(det_saved.floats, vec![13.75, 0.0]);

    // Persist through encrypted binary save/load.
    crate::binary_savegame::save_binary_slot(&fixture.0, 0, "Tommy", 3, &snap).unwrap();
    let decoded = crate::binary_savegame::load_binary_slot(&fixture.0, 0, 3).unwrap();
    assert_eq!(decoded.extensions.vm_programs, snap.extensions.vm_programs);

    // Tick 2 mutates both programs' PC and float banks (flt[2]=99.0, flt[1]=2.5).
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    let after_tick2 = session.capture_vm_program_states();
    let ent_t2 = after_tick2.iter().find(|p| p.kind == 0).unwrap();
    let det_t2 = after_tick2.iter().find(|p| p.kind == 1).unwrap();
    assert_eq!(ent_t2.floats, vec![42.5, -7.25, 99.0]);
    assert_eq!(det_t2.floats, vec![13.75, 2.5]);

    // Restore from decoded snapshot -> both entity & detector revert to exact Tick 1 state.
    session.apply_binary_save_snapshot(&decoded).unwrap();
    let restored = session.capture_vm_program_states();
    let ent_restored = restored.iter().find(|p| p.kind == 0).unwrap();
    let det_restored = restored.iter().find(|p| p.kind == 1).unwrap();
    assert_eq!(ent_restored, &ent_saved);
    assert_eq!(det_restored, &det_saved);

    // Verify out-of-bounds PC in a crafted snapshot clamps safely (< instruction_count).
    let mut oob_snap = decoded.clone();
    for p in &mut oob_snap.extensions.vm_programs {
        p.program_counter = 999_999;
    }
    session.apply_binary_save_snapshot(&oob_snap).unwrap();
    let clamped = session.capture_vm_program_states();
    for p in &clamped {
        assert!(
            p.program_counter < 999_999,
            "PC must be clamped below active instruction count"
        );
    }

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn m56b_empty_fuel_stalls_vehicle_and_throttles_czech_toast() {
    let fixture = TestFixture::new("m56b_fuel_stall");
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, _) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let (_car, _) = spawn_dummy_actor(&mut session, scene, 4, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));

    // Board car and drain fuel tank to 0.0.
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
    session.gameplay_tick.combat.car_fuel = 0.0;

    // Press full throttle with empty tank: car must not accelerate, RPM stalls to 0.0,
    // and Czech toast appears without spamming every tick.
    let r_stall = session
        .tick_gameplay(
            50,
            &GameplayInputState {
                forward: 1.0,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert_eq!(r_stall.audio_input.car_speed_mps, 0.0);
    assert_eq!(session.gameplay_tick_state().car_rpm, 0.0);
    assert_eq!(
        session.gameplay_tick_state().combat.active_toast(),
        Some("Došlo palivo! Natankuj u čerpací stanice [G].")
    );
    let toast_ms_after_first = session
        .gameplay_tick_state()
        .combat
        .status_toast
        .as_ref()
        .unwrap()
        .1;

    for _ in 0..10 {
        let r = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(r.audio_input.car_speed_mps, 0.0);
        assert_eq!(session.gameplay_tick_state().car_rpm, 0.0);
    }
    // Toast timer decayed instead of being re-triggered every tick.
    let toast_ms_later = session
        .gameplay_tick_state()
        .combat
        .status_toast
        .as_ref()
        .map_or(0, |(_, ms)| *ms);
    assert!(
        toast_ms_later < toast_ms_after_first,
        "empty-fuel toast must be throttled ({toast_ms_later} vs {toast_ms_after_first})"
    );

    // Refuel -> car immediately resumes normal acceleration.
    session.gameplay_tick.combat.car_fuel = 1.0;
    let mut refueled_speed = 0.0;
    for _ in 0..20 {
        let r = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        refueled_speed = r.audio_input.car_speed_mps;
    }
    assert!(
        refueled_speed > 1.5,
        "refueled car must accelerate cleanly, got {refueled_speed}"
    );

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn m56b_rifle_dispatch_3d_vertical_aiming_and_shotgun_pellets_in_game_tick() {
    use crate::combat_gameplay::{
        CombatTarget, HitZone, GAMEITEM_COLT_1911, GAMEITEM_MOSIN_NAGANT,
        GAMEITEM_PUMP_SHOTGUN, GAMEITEM_SAWED_OFF, GAMEITEM_SPRINGFIELD,
        GAMEITEM_THOMPSON_1928,
    };

    let fixture = TestFixture::new("m56b_combat_3d");
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, _) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));

    // 1. Rifle dispatch by active_item_id(): Springfield (950ms, 80 dmg) & Mosin (1050ms, 100 dmg)
    //    differ from Thompson (90ms, 25 dmg) despite sharing SLOT_THOMPSON_1928.
    session.gameplay_tick.combat_targets.push(CombatTarget {
        id: 9001,
        pos_xz: [0.0, 14.0],
        radius_m: 0.7,
        health: 100,
    });
    assert!(session
        .gameplay_tick
        .weapons
        .equip_item_id(GAMEITEM_SPRINGFIELD, true));
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                fire_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert_eq!(session.gameplay_tick_state().combat.fire_cooldown_ms, 950);
    assert_eq!(
        session
            .gameplay_tick
            .combat_targets
            .iter()
            .find(|t| t.id == 9001)
            .unwrap()
            .health,
        20
    );

    // Mosin-Nagant deals 100 dmg with 1050ms cooldown.
    session.gameplay_tick.combat.fire_cooldown_ms = 0;
    session.gameplay_tick.combat_targets[0].health = 100;
    assert!(session
        .gameplay_tick
        .weapons
        .equip_item_id(GAMEITEM_MOSIN_NAGANT, true));
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                fire_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert_eq!(session.gameplay_tick_state().combat.fire_cooldown_ms, 1050);
    assert_eq!(session.gameplay_tick.combat_targets[0].health, 0);

    // Thompson still deals 25 dmg with 90ms cooldown.
    session.gameplay_tick.combat.fire_cooldown_ms = 0;
    session.gameplay_tick.combat_targets[0].health = 100;
    assert!(session
        .gameplay_tick
        .weapons
        .equip_item_id(GAMEITEM_THOMPSON_1928, true));
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                fire_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert_eq!(session.gameplay_tick_state().combat.fire_cooldown_ms, 90);
    assert_eq!(session.gameplay_tick.combat_targets[0].health, 75);

    // 2. True 3D vertical aiming: sky shot misses street target; torso hits Body (40 dmg);
    //    headshot hits Head (60 dmg); elevated balcony target requires aiming up.
    session.gameplay_tick.combat.fire_cooldown_ms = 0;
    session.gameplay_tick.combat.recoil_pitch_rad = 0.0;
    session.gameplay_tick.combat_targets.clear();
    session.gameplay_tick.combat_targets.push(CombatTarget {
        id: 9002,
        pos_xz: [0.0, 12.0],
        radius_m: 0.6,
        health: 100,
    });
    session.gameplay_tick.set_combat_target_y(9002, 0.0);
    assert!(session
        .gameplay_tick
        .weapons
        .equip_item_id(GAMEITEM_COLT_1911, true));

    // Aim up into the sky -> misses street target completely.
    session.gameplay_tick.camera_pitch = -0.45;
    let hits_before = session.gameplay_tick_state().combat.hits_landed;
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
        session.gameplay_tick_state().combat.hits_landed,
        hits_before
    );
    assert_eq!(session.gameplay_tick.combat_targets[0].health, 100);

    // Aim level at torso (y = 1.35m) -> HitZone::Body (1.0x -> 40 dmg -> 60 HP).
    session.gameplay_tick.combat.fire_cooldown_ms = 0;
    session.gameplay_tick.combat.recoil_pitch_rad = 0.0;
    session.gameplay_tick.camera_pitch = 0.0;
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
        session.gameplay_tick_state().last_shot_hit_zone,
        Some(HitZone::Body)
    );
    assert_eq!(session.gameplay_tick.combat_targets[0].health, 60);

    // Aim at head height (y = 1.65m at z = 12.0m) -> HitZone::Head (1.5x -> 60 dmg -> 0 HP).
    session.gameplay_tick.combat.fire_cooldown_ms = 0;
    session.gameplay_tick.combat.recoil_pitch_rad = 0.0;
    session.gameplay_tick.camera_pitch = -((1.65_f32 - 1.35_f32) / 12.0_f32).atan();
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
        session.gameplay_tick_state().last_shot_hit_zone,
        Some(HitZone::Head)
    );
    assert_eq!(session.gameplay_tick.combat_targets[0].health, 0);

    // Elevated balcony target at feet_y = 4.0: level shot misses, aimed-up shot hits Head!
    session.gameplay_tick.combat_targets.clear();
    session.gameplay_tick.combat_targets.push(CombatTarget {
        id: 9003,
        pos_xz: [0.0, 12.0],
        radius_m: 0.6,
        health: 100,
    });
    session.gameplay_tick.set_combat_target_y(9003, 4.0);
    session.gameplay_tick.combat.fire_cooldown_ms = 0;
    session.gameplay_tick.combat.recoil_pitch_rad = 0.0;
    session.gameplay_tick.camera_pitch = 0.0;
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
        session.gameplay_tick.combat_targets[0].health, 100,
        "level shot must miss target standing on 4m balcony"
    );

    session.gameplay_tick.combat.fire_cooldown_ms = 0;
    session.gameplay_tick.combat.recoil_pitch_rad = 0.0;
    session.gameplay_tick.camera_pitch = -((5.65_f32 - 1.35_f32) / 12.0_f32).atan();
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
        session.gameplay_tick_state().last_shot_hit_zone,
        Some(HitZone::Head)
    );
    assert_eq!(session.gameplay_tick.combat_targets[0].health, 40);

    // 3. Pump Shotgun fans 5 distinct 3D pellet rays in plan_player_gunshot, and Sawed-Off
    //    hits side-by-side targets simultaneously in one shot.
    assert!(session
        .gameplay_tick
        .weapons
        .equip_item_id(GAMEITEM_PUMP_SHOTGUN, true));
    session.gameplay_tick.camera_pitch = 0.0;
    let planned = session
        .plan_player_gunshot([0.0, 0.0, 0.0], 0.0, 28.0, 0.5)
        .unwrap();
    assert_eq!(planned.total_pellets, 5);
    assert_eq!(planned.pellet_dirs.len(), 5);

    session.gameplay_tick.combat.fire_cooldown_ms = 0;
    session.gameplay_tick.combat.recoil_pitch_rad = 0.0;
    session.gameplay_tick.combat_targets.clear();
    session.gameplay_tick.combat_targets.push(CombatTarget {
        id: 9004,
        pos_xz: [-0.65, 14.0],
        radius_m: 0.45,
        health: 100,
    });
    session.gameplay_tick.combat_targets.push(CombatTarget {
        id: 9005,
        pos_xz: [0.65, 14.0],
        radius_m: 0.45,
        health: 100,
    });
    session.gameplay_tick.set_combat_target_y(9004, 0.0);
    session.gameplay_tick.set_combat_target_y(9005, 0.0);
    assert!(session
        .gameplay_tick
        .weapons
        .equip_item_id(GAMEITEM_SAWED_OFF, true));
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                fire_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(
        session.gameplay_tick.combat_targets[0].health < 100
            && session.gameplay_tick.combat_targets[1].health < 100,
        "spread pellets must damage both side-by-side targets: {:?}",
        session.gameplay_tick.combat_targets
    );

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn m56b_salieri_garage_spawns_real_drivable_car_actor_and_installation_arc_zero_leaks() {
    let fixture = TestFixture::new("m56b_garage_car_actor");
    let small_verts = [[-0.2, 0.0, 0.2], [0.2, 0.0, 0.2], [0.0, 0.3, 0.0]];
    let small_tris = [[0, 1, 2]];
    let car_4ds = four_ds_with_material(&[
        mesh_frame_bytes(
            0,
            [0.0, 0.5, 0.0],
            b"CAR_BODY",
            &small_verts,
            &small_tris,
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
    fixture.write("Models/fordt00.4ds", &car_4ds);

    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    // Verify installation_arc() contract exposes the active installation.
    let inst = session.installation_arc();
    assert!(inst.read_optional("models/fordt00.4ds").unwrap().is_some());

    let (player, _) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();

    // Spawn a Salieri's Garage vehicle: must bind a real boardable `ActorVtable::Car`.
    assert!(session.spawn_garage_vehicle("bolt_ace").unwrap());
    let first_actor = session
        .gameplay_tick_state()
        .garage_spawned_car_actor
        .expect("garage spawn must bind a real ActorVtable::Car actor");
    assert_eq!(
        session
            .loader()
            .unwrap()
            .content
            .actors
            .world
            .state(first_actor)
            .unwrap()
            .vtable,
        ActorVtable::Car
    );

    // Immediately discoverable by `find_nearest_boardable_car` and boardable with [E].
    let (found_actor, _) = session
        .find_nearest_boardable_car([0.0, 0.0, 0.0])
        .expect("garage car spawned 4.5m ahead must be boardable");
    assert_eq!(found_actor, first_actor);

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
    assert_eq!(session.gameplay_tick_state().in_car, Some(first_actor));

    // Drive the garage car forward to prove full drivetrain physics work on it.
    let mut max_speed = 0.0_f32;
    for _ in 0..20 {
        let r = session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        max_speed = max_speed.max(r.audio_input.car_speed_mps);
    }
    assert!(
        max_speed > 1.5,
        "garage-spawned ActorVtable::Car must drive normally, got {max_speed}"
    );

    // Re-spawn a second garage vehicle while seated in the first -> clean exit + teardown!
    assert!(session.spawn_garage_vehicle("fordt00").unwrap());
    assert_eq!(session.gameplay_tick_state().in_car, None);
    let second_actor = session
        .gameplay_tick_state()
        .garage_spawned_car_actor
        .expect("second garage spawn must bind a new ActorVtable::Car actor");
    assert_ne!(second_actor, first_actor);

    // Full zero-leak teardown through release_gameplay_tick_host + discard_terminal.
    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn m60c_vms2_and_wrl1_live_session_roundtrip_and_zero_leaks() {
    use crate::binary_savegame::{load_binary_slot, save_binary_slot};
    use crate::indicators::{IndicatorsState, TimerClock, INDF_TIMER};
    use crate::native_precision::Pc24PrecisionState;
    use crate::original_program::RuntimeReferenceSlot;
    use crate::session_vehicle_audio_bridge::tests::make_pcm16_wav;

    fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
        [
            kind.to_le_bytes().as_slice(),
            &u32::try_from(payload.len() + 6).unwrap().to_le_bytes(),
            payload,
        ]
        .concat()
    }
    fn object_chunk(kind: u32, name: &[u8], fields: &[u8]) -> Vec<u8> {
        let mut zname = name.to_vec();
        zname.push(0);
        chunk(
            0x4010,
            &[
                chunk(0x4011, &kind.to_le_bytes()),
                chunk(0x10, &zname),
                fields.to_vec(),
            ]
            .concat(),
        )
    }
    fn program_record(name: &[u8], source: &[u8]) -> Vec<u8> {
        chunk(
            0xae51,
            &[
                vec![0u8],
                (name.len() as u32).to_le_bytes().to_vec(),
                name.to_vec(),
                (source.len() as u32).to_le_bytes().to_vec(),
                source.to_vec(),
            ]
            .concat(),
        )
    }
    fn actor_record(name: &[u8], kind: u32, data: &[u8]) -> Vec<u8> {
        let mut zname = name.to_vec();
        zname.push(0);
        chunk(
            0xae21,
            &[
                chunk(0xae23, &zname),
                chunk(0xae22, &kind.to_le_bytes()),
                chunk(0xae24, data),
            ]
            .concat(),
        )
    }

    let fixture = TestFixture::new("m60c_vms2_wrl1_roundtrip");
    fixture.write("tables/version.txt", b"en");
    let mut language = vec![0; 56 + 256 * 2];
    language[..4].copy_from_slice(b"Lang");
    language[4..6].copy_from_slice(b"en");
    fixture.write("tables/lang_en.def", &language);

    fixture.write("missions/mise01/scene.4ds", &four_ds(&[]));
    fixture.write(
        "sounds/00001111.wav",
        &make_pcm16_wav(44_100, &vec![4_000; 8_820]),
    );

    let mut body = Vec::new();
    body.extend(chunk(0x4000, &object_chunk(9, b"ent_vm", &[])));
    let ent_prog = program_record(
        b"ent_vm_prog",
        b"commandblock 1\ndim_flt 3\ndim_act 2\ndim_frm 2\nlet flt[0] = 42.5\nlet flt[1] = -7.25\nfindactor 0,\"det_vm\"\nfindframe 0,\"window_bar\"\ngosub 10\ncommandblock 0\nlabel 10\nlet flt[2] = 99.0\ncommandblock 0\nreturn",
    );
    let ent_data = [
        vec![6u8],
        1u32.to_le_bytes().to_vec(),
        0u32.to_le_bytes().to_vec(),
        vec![0u8; 64],
        vec![0u8],
        ent_prog[6..].to_vec(),
    ]
    .concat();
    body.extend(chunk(0xae20, &actor_record(b"ent_vm", 27, &ent_data)));

    body.extend(chunk(0x4000, &object_chunk(9, b"det_vm", &[])));
    let det_prog = program_record(
        b"det_vm_prog",
        b"commandblock 1\ndim_flt 2\nlet flt[0] = 13.75\ncommandblock 0\ncommandblock 1\nlet flt[1] = 2.5\ncommandblock 0",
    );
    let det_data = [
        vec![0u8],
        9u32.to_le_bytes().to_vec(),
        det_prog[6..].to_vec(),
    ]
    .concat();
    body.extend(chunk(0xae20, &actor_record(b"det_vm", 5, &det_data)));

    let scene2_bytes = chunk(0x4c53, &[chunk(1, &[5, 0, 1, 0]), body].concat());
    fixture.write("missions/mise01/scene2.bin", &scene2_bytes);

    let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
    let mut session =
        MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
    session
        .install_indicators(IndicatorsState::constructed(TimerClock {
            hour: 9,
            minute: 0,
            second: 0,
        }))
        .unwrap();
    session.select_loading_menu_startup_language().unwrap();
    session.create_loading_indicator_assets().unwrap();
    let mut screen = InspectionScreen {
        size: [800, 600],
        viewport: [0, 0, 800, 600],
    };
    assert_eq!(
        session.open_source_in_order(
            &mut OpenAttempt::default(),
            "mise01",
            false,
            &[b"Models"],
            GameCameraProjection {
                global_mode: 0,
                screen_flag_46f4: false,
            },
            &mut screen,
            &mut DummyDevice,
        ),
        Ok(OpenResult::Opened)
    );
    let scene = session.scene().unwrap().unwrap();
    let cam = session
        .driver
        .create_camera_frame(&mut session.arena, &session.resources, scene, &mut screen)
        .unwrap();
    session
        .arena
        .scene_set_active_camera(scene, Some(cam))
        .unwrap();
    session.arena.release(cam.frame()).unwrap();

    let (player, _) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));
    let (door_actor, door_frame) =
        spawn_dummy_actor(&mut session, scene, 6, [3.0, 0.0, 4.0], [0.0, 0.0, 1.0]);
    session
        .arena
        .set_frame_name(door_frame, Some(b"bar_door"))
        .unwrap();
    let (car_actor, car_frame) =
        spawn_dummy_actor(&mut session, scene, 4, [8.0, 0.0, 2.0], [0.0, 0.0, 1.0]);
    session
        .arena
        .set_frame_name(car_frame, Some(b"salieri_car"))
        .unwrap();
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    let glass_frame = session.arena.create_dummy_frame().unwrap();
    session
        .arena
        .link_frame(glass_frame, Some(primary), 0)
        .unwrap();
    session
        .arena
        .set_frame_name(glass_frame, Some(b"window_bar"))
        .unwrap();
    session.arena.set_frame_on(glass_frame, 1).unwrap();
    session.arena.update_frame(glass_frame).unwrap();
    session.arena.scene_add_frame(scene, glass_frame).unwrap();
    session.arena.release(glass_frame).unwrap();

    session.enable_mise01_mission("MISE01", [0.0, 0.0, 0.0], 0.0);
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();

    // Locate ent_vm and det_vm actors.
    let (ent_actor, det_actor) = {
        let world = &session.loader.as_ref().unwrap().content.actors.world;
        let mut ent = None;
        let mut det = None;
        for src in [
            ActorSource::Primary,
            ActorSource::Static,
            ActorSource::Active,
        ] {
            for slot in world.source(src) {
                if let Some(a) = *slot {
                    if let Some(name) = resolve_actor_stable_name(world, &session.arena, a) {
                        if name == "ent_vm" {
                            ent = Some(a);
                        } else if name == "det_vm" {
                            det = Some(a);
                        }
                    }
                }
            }
        }
        (ent.expect("ent_vm"), det.expect("det_vm"))
    };

    // Configure rich live WRL1 + VMS2 state to capture.
    {
        let world = &mut session.loader.as_mut().unwrap().content.actors.world;
        world.set_door_locked(door_actor, true).unwrap();
        world.set_detector_signal(det_actor, true).unwrap();
        world
            .set_detector_collision_flags(
                det_actor,
                crate::script_lookup::DetectorCollisionFlags {
                    wait_for_hit: true,
                    dyn_colls: false,
                },
            )
            .unwrap();
        world
            .set_human_property(ent_actor, crate::human_actor::HUMAN_PROPERTY_ENERGY, 63.5)
            .unwrap();
        world.human_mut(ent_actor).unwrap().set_weapon_kind(7);
        world.set_human_car(ent_actor, Some(car_actor)).unwrap();
        {
            let gi = world.entity_mut(ent_actor).unwrap().game_init_state_mut();
            gi.ai_state = 12;
            gi.ai_substate = 4;
        }
        let ent_frame = session.resolve_live_actor_frame(ent_actor).unwrap();
        session
            .arena
            .set_frame_position(ent_frame, [11.25, 0.5, -6.5])
            .unwrap();
        session
            .arena
            .set_frame_direction(ent_frame, direction_from_yaw(0.75), 0.0)
            .unwrap();
        session.arena.update_frame(ent_frame).unwrap();
    }
    // Swing door open, shatter window_bar glass, stage objectives, countdown timer, unbreakable car.
    session.gameplay_tick.active_doors.push(ActiveDoorState {
        actor: door_actor,
        frame: door_frame,
        orig_rot: session.arena.graph.frame_rotation(door_frame).unwrap(),
        base_rot: session.arena.graph.frame_rotation(door_frame).unwrap(),
        angle: 1.15,
        max_angle: std::f32::consts::FRAC_PI_2,
        open_speed: 0.004,
        close_speed: 0.004,
        reverse: false,
        motion: DoorMotionState::Open,
    });
    assert!(session.shatter_glass_frame(glass_frame, [0.0, 0.0, 1.0]));
    assert!(!session.arena.graph.frame_is_on(glass_frame).unwrap());
    session.game_inline.mission_objectives_clear();
    session.game_inline.mission_objectives_add(1_960_001);
    session.game_inline.mission_objectives_add(1_960_002);
    if let Some(hud) = session.indicators.as_mut() {
        hud.add_flags(INDF_TIMER);
        hud.timer_set_interval(45_000);
    }
    session
        .gameplay_tick
        .mission_scripts
        .unbreakable_cars
        .insert(car_actor.identity());

    // Capture full VMS2 + WRL1 snapshot and persist through encrypted disk codec.
    let snap = session.capture_binary_save_snapshot("MISE01", &[]);
    assert!(snap.has_vm_or_world_state());
    snap.validate_gameplay_restore().unwrap();
    let ent_vms2 = snap
        .extensions
        .vm_programs_full
        .iter()
        .find(|p| p.kind == 0 && p.owner_name == "ent_vm")
        .expect("ent_vm VMS2 record");
    assert!(
        !ent_vms2.gosub_stack.is_empty(),
        "gosub_stack must be captured in VMS2"
    );
    assert_eq!(ent_vms2.floats, vec![42.5, -7.25, 99.0]);
    assert_eq!(
        ent_vms2.actor_reg_names.first().and_then(Option::as_deref),
        Some("det_vm")
    );
    assert_eq!(
        ent_vms2.frame_reg_names.first().and_then(Option::as_deref),
        Some("window_bar")
    );
    let ws = snap
        .extensions
        .world_state
        .as_ref()
        .expect("WRL1 world_state must be populated");
    assert!(ws.doors.iter().any(|d| d.frame_name == "bar_door"
        && d.open
        && d.locked
        && (d.angle - 1.15).abs() < 1e-3));
    assert!(ws.entities.iter().any(|e| {
        e.frame_name == "ent_vm"
            && (e.health - 63.5).abs() < 1e-2
            && e.ai_state == 12
            && e.ai_substate == 4
            && e.active_weapon_id == 7
            && e.in_car_name.as_deref() == Some("salieri_car")
    }));
    assert!(ws
        .detectors
        .iter()
        .any(|d| d.frame_name == "det_vm" && d.signal == 1 && d.wait_for_hit));
    assert!(ws.broken_world_glass.iter().any(|g| g == "window_bar"));
    assert_eq!(ws.mission_objectives, vec![1_960_001, 1_960_002]);
    assert_eq!(ws.active_timer_ms, Some(45_000));
    assert_eq!(ws.unbreakable_cars, vec!["salieri_car".to_string()]);

    save_binary_slot(&fixture.0, 0, "Tommy", 1, &snap).unwrap();
    let decoded = load_binary_slot(&fixture.0, 0, 1).unwrap();
    assert_eq!(decoded, snap);

    // Mutate live world + VM registers so restore genuinely proves round-trip.
    {
        let world = &mut session.loader.as_mut().unwrap().content.actors.world;
        world.set_door_locked(door_actor, false).unwrap();
        world.set_detector_signal(det_actor, false).unwrap();
        world
            .set_detector_collision_flags(
                det_actor,
                crate::script_lookup::DetectorCollisionFlags {
                    wait_for_hit: false,
                    dyn_colls: false,
                },
            )
            .unwrap();
        world
            .set_human_property(ent_actor, crate::human_actor::HUMAN_PROPERTY_ENERGY, 10.0)
            .unwrap();
        world.human_mut(ent_actor).unwrap().set_weapon_kind(0);
        world.set_human_car(ent_actor, None).unwrap();
        world.set_actor_dead(ent_actor, true).unwrap();
        let gi = world.entity_mut(ent_actor).unwrap().game_init_state_mut();
        gi.ai_state = 0;
        gi.ai_substate = 0;
        if let Ok(Some(mut prog)) = world.take_entity_program(ent_actor) {
            let empty_snap = crate::original_program::FullVmProgramSnapshot::default();
            assert!(prog.restore_full_vm_state(&empty_snap, |_| None, |_| None));
            world.return_entity_program(ent_actor, Some(prog)).unwrap();
        }
    }
    session.restore_active_doors();
    session.restore_shattered_glass_frames();
    assert!(session.arena.graph.frame_is_on(glass_frame).unwrap());
    session.game_inline.mission_objectives_clear();
    if let Some(hud) = session.indicators.as_mut() {
        hud.remove_flags(INDF_TIMER);
    }
    session
        .gameplay_tick
        .mission_scripts
        .unbreakable_cars
        .clear();

    // Restore full VMS2 + WRL1 snapshot onto active MISE01 session.
    session.apply_binary_save_snapshot(&decoded).unwrap();

    // Verify VM registers, gosub_stack, actor/frame register re-resolution, and world state!
    {
        let world = &session.loader.as_ref().unwrap().content.actors.world;
        let ent_rt = world
            .entity(ent_actor)
            .unwrap()
            .program()
            .unwrap()
            .runtime()
            .unwrap();
        assert_eq!(ent_rt.fields.gosub_stack, ent_vms2.gosub_stack);
        assert_eq!(
            ent_rt.fields.floats.as_deref(),
            Some(&[42.5, -7.25, 99.0][..])
        );
        assert_eq!(
            ent_rt.fields.actors.as_deref().and_then(|b| b.first()),
            Some(&RuntimeReferenceSlot::Reference(det_actor))
        );
        assert_eq!(
            ent_rt.fields.frames.as_deref().and_then(|b| b.first()),
            Some(&RuntimeReferenceSlot::Reference(
                session.arena.lookup_reference(glass_frame)
            ))
        );
        assert!(world.door(door_actor).unwrap().is_locked());
        assert!(world.detector_signal(det_actor).unwrap());
        assert!(
            world
                .detector_collision_flags(det_actor)
                .unwrap()
                .wait_for_hit
        );
        assert!(!world.actor_dead(ent_actor).unwrap());
        assert!(
            (world
                .human(ent_actor)
                .unwrap()
                .current_properties
                .float_component(crate::human_actor::HUMAN_PROPERTY_ENERGY)
                - 63.5)
                .abs()
                < 1e-2
        );
        assert_eq!(world.human(ent_actor).unwrap().weapon_kind(), 7);
        assert_eq!(world.human_car(ent_actor).unwrap(), Some(Some(car_actor)));
        let gi = world.entity(ent_actor).unwrap().game_init_state();
        assert_eq!((gi.ai_state, gi.ai_substate), (12, 4));
    }
    assert!(session
        .gameplay_tick
        .active_doors
        .iter()
        .any(|d| d.actor == door_actor && d.motion == DoorMotionState::Open));
    assert!(
        !session.arena.graph.frame_is_on(glass_frame).unwrap(),
        "broken world glass must be re-hidden on restore"
    );
    assert!(
        session
            .gameplay_tick
            .shattered_glass_frames
            .iter()
            .any(|&(f, orig)| f == glass_frame && orig == 1),
        "re-hidden glass must save original frame state for zero-leak teardown"
    );
    assert_eq!(session.game_inline.objectives(), &[1_960_001, 1_960_002]);
    assert!(session.indicators.as_ref().unwrap().is_shown(INDF_TIMER));
    assert_eq!(
        session.indicators.as_ref().unwrap().timer_get_interval(),
        45_000
    );
    assert!(session
        .gameplay_tick
        .mission_scripts
        .unbreakable_cars
        .contains(&car_actor.identity()));

    // Zero-leak teardown restores hidden glass frame and releases all owners cleanly.
    session.release_gameplay_tick_host().unwrap();
    assert!(
        session.arena.graph.frame_is_on(glass_frame).unwrap(),
        "release_gameplay_tick_host must restore hidden glass frame"
    );
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn m60c_active_speech_pool_animates_multiple_speakers_concurrently_on_session() {
    use crate::human_actor::{ACTOR_ENTITY, ACTOR_PLAYER};
    use crate::session_vehicle_audio_bridge::tests::make_pcm16_wav;

    let fixture = TestFixture::new("m60c_live_active_speech_pool");
    let face_frame = mesh_frame_bytes(
        0,
        [0.0; 3],
        b"base",
        &[[0.0, 1.6, 0.0], [0.1, 1.6, 0.0], [0.0, 1.7, 0.0]],
        &[[0, 1, 2]],
        Some((3, 5)),
    );
    fixture.write("Models/Face.4ds", &four_ds_with_material(&[face_frame]));
    for speech in [1111u32, 2222] {
        let stem = format!("{speech:08}");
        fixture.write(
            &format!("sounds/{stem}.wav"),
            &make_pcm16_wav(44_100, &vec![6_000; 22_050]),
        );
        let mut data = 11u32.to_le_bytes().to_vec();
        data.extend([0; 4]);
        for _ in 0..10 {
            data.extend([220, 200, 40, 60, 180, 140, 0, 0]);
        }
        fixture.write(&format!("tables/dat/{stem}.dat"), &data);
    }

    let (mut session, scene, _) = open_gameplay_test_session(&fixture);
    let (tommy, tommy_model, _) = spawn_model_actor(
        &mut session,
        scene,
        ACTOR_PLAYER,
        "Models/Face.4ds",
        [0.0; 3],
        [0.0, 0.0, 1.0],
    );
    let tommy_face = find_test_child(&session.arena, tommy_model, b"base");
    session.game_inline.set_player(Some(tommy));

    let (paulie, paulie_model, _) = spawn_model_actor(
        &mut session,
        scene,
        ACTOR_ENTITY,
        "Models/Face.4ds",
        [2.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    let paulie_face = find_test_child(&session.arena, paulie_model, b"base");

    session
        .gameplay_tick
        .mission_scripts
        .staged_speech_ids
        .extend([(Some(tommy), 1111), (Some(paulie), 2222)]);

    let mut bridge = GameplayAudioBridge::default();
    assert!(session.play_pending_speech(&mut bridge));
    assert_eq!(session.gameplay_tick.active_speech.len(), 1);
    session.tick_lip_sync(40);
    assert!(session.arena.morph_weight(tommy_face, 0, 1).unwrap() > 0.0);

    // Second speaker starts while first is still active -> both animate concurrently!
    assert!(session.play_pending_speech(&mut bridge));
    assert_eq!(session.gameplay_tick.active_speech.len(), 2);
    let mut mixed = vec![0.0_f32; 1764 * 2];
    assert_eq!(bridge.mix_music_into(&mut mixed), 1764);
    session.tick_lip_sync(40);
    assert!(
        session.arena.morph_weight(tommy_face, 0, 1).unwrap() > 0.0,
        "Tommy's face must keep animating after Paulie begins speaking"
    );
    assert!(
        session.arena.morph_weight(paulie_face, 0, 1).unwrap() > 0.0,
        "Paulie's face must animate concurrently"
    );

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[derive(Clone, Copy)]
struct M61cKlzTri {
    verts: [[f32; 3]; 3],
    normal: [f32; 3],
    props: u32,
}

fn build_m61c_klz_collision(raw_tris: &[M61cKlzTri]) -> crate::game_collision::GameCollision {
    build_m61c_klz_collision_with_dynamic(raw_tris, false)
}

fn build_m61c_klz_collision_with_dynamic(
    raw_tris: &[M61cKlzTri],
    dynamic: bool,
) -> crate::game_collision::GameCollision {
    use crate::game_collision::{
        CollisionLevelScene, LoadCollisionOutcome, LodVertexBuffer, KLZ_LEVEL_VERTICES,
        KLZ_MAGIC,
    };
    use lhr_assets::klz::PrimitiveKind;
    use std::convert::Infallible;

    struct StaticKlzScene {
        bytes: Vec<u8>,
    }
    impl CollisionLevelScene for StaticKlzScene {
        type Error = Infallible;
        fn read_source(&mut self, _name: &str) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(Some(self.bytes.clone()))
        }
        fn find_frame_fast(&mut self, _name: &[u8]) -> Result<Option<FrameKey>, Self::Error> {
            Ok(None)
        }
        fn frame_type(&mut self, _frame: FrameKey) -> Result<u32, Self::Error> {
            Ok(0)
        }
        fn set_visual_space_world(&mut self, _frame: FrameKey) -> Result<(), Self::Error> {
            Ok(())
        }
        fn lock_lod0_vertices(
            &mut self,
            _frame: FrameKey,
        ) -> Result<Option<LodVertexBuffer>, Self::Error> {
            Ok(None)
        }
    }

    let mut tris: Vec<M61cKlzTri> = raw_tris
        .iter()
        .map(|t| {
            let mut v = t.verts;
            v.sort_by(|a, b| a[0].total_cmp(&b[0]));
            let n = t.normal;
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
            M61cKlzTri {
                verts: v,
                normal: [n[0] / len, n[1] / len, n[2] / len],
                props: t.props,
            }
        })
        .collect();
    tris.sort_by(|a, b| a.verts[0][0].total_cmp(&b.verts[0][0]));

    let push_u32 = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
    let push_f32 = |out: &mut Vec<u8>, v: f32| out.extend_from_slice(&v.to_le_bytes());

    let face_count = tris.len() as u32;
    let vertex_count = face_count * 3;
    let mut data = Vec::new();
    push_f32(&mut data, -50.0);
    push_f32(&mut data, -50.0);
    push_f32(&mut data, 50.0);
    push_f32(&mut data, 50.0);
    push_f32(&mut data, 100.0);
    push_f32(&mut data, 100.0);
    push_u32(&mut data, 1);
    push_u32(&mut data, 1);
    push_f32(&mut data, 100.0);
    for _ in 0..3 {
        push_u32(&mut data, 0);
    }
    push_u32(&mut data, face_count);
    for _ in 0..11 {
        push_u32(&mut data, 0);
    }
    push_u32(&mut data, vertex_count);
    push_u32(&mut data, 0);
    assert_eq!(data.len(), 0x68);
    data.resize(data.len() + 20, 0);

    for (idx, tri) in tris.iter().enumerate() {
        let v_base = (idx * 3) as u32;
        let stored_n = [-tri.normal[0], -tri.normal[1], -tri.normal[2]];
        let p0 = tri.verts[0];
        let d = -(stored_n[0] * p0[0] + stored_n[1] * p0[1] + stored_n[2] * p0[2]);
        push_u32(&mut data, tri.props);
        push_u32(&mut data, (u32::from(KLZ_LEVEL_VERTICES) << 16) | v_base);
        push_u32(&mut data, v_base + 1);
        push_u32(&mut data, v_base + 2);
        push_f32(&mut data, stored_n[0]);
        push_f32(&mut data, stored_n[1]);
        push_f32(&mut data, stored_n[2]);
        push_f32(&mut data, d);
    }
    for tri in &tris {
        for v in tri.verts {
            push_f32(&mut data, v[0]);
            push_f32(&mut data, v[1]);
            push_f32(&mut data, v[2]);
        }
    }
    push_u32(&mut data, 0);
    push_u32(&mut data, face_count);
    push_u32(&mut data, 0);
    push_u32(&mut data, 0);
    push_f32(&mut data, 20.0);
    for idx in 0..tris.len() {
        let offset = (idx * 32) as u32;
        push_u32(
            &mut data,
            (u32::from(PrimitiveKind::Triangle.tag()) << 24) | offset,
        );
    }
    let pad = face_count as usize + (((4 - (face_count & 3)) & 3) as usize);
    data.resize(data.len() + pad, 0);

    let mut file = Vec::new();
    push_u32(&mut file, KLZ_MAGIC);
    push_u32(&mut file, 5);
    push_u32(&mut file, 0x18);
    push_u32(&mut file, 0);
    push_u32(&mut file, 0);
    push_u32(&mut file, 0);
    file.extend_from_slice(&data);

    let mut collision = crate::game_collision::GameCollision::default();
    let mut scene = StaticKlzScene { bytes: file };
    assert_eq!(
        collision.load_collision("m61c_test.klz", dynamic, &mut scene),
        Ok(LoadCollisionOutcome::Installed)
    );
    collision
}

fn m61c_quad(
    p0: [f32; 3],
    p1: [f32; 3],
    p2: [f32; 3],
    p3: [f32; 3],
    normal: [f32; 3],
    props: u32,
) -> [M61cKlzTri; 2] {
    [
        M61cKlzTri {
            verts: [p0, p1, p2],
            normal,
            props,
        },
        M61cKlzTri {
            verts: [p0, p2, p3],
            normal,
            props,
        },
    ]
}

#[test]
fn m61c_6dof_vehicle_physics_flip_recovery_skidmarks_and_dynamic_tram_impulse() {
    let fixture = TestFixture::new("m61c-6dof-tram-flip");
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, _player_frame) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let (_car, car_frame) = spawn_named_dummy_actor(
        &mut session,
        scene,
        4,
        b"poli00",
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    // Live C_railway tram wagon (actor kind 8) positioned ahead at z=40.0 so the
    // car can accelerate freely, test handbrake skidmarks + flip recovery, and then
    // test DynamicObstacleObb -> resolve_vehicle_against_dynamic_obstacles -> apply_external_impulse.
    let (_tram, _tram_frame) = spawn_named_dummy_actor(
        &mut session,
        scene,
        8,
        b"tram_wagon01",
        [0.0, 0.0, 40.0],
        [0.0, 0.0, 1.0],
    );
    session.game_inline.set_player(Some(player));

    // Board the police cruiser and toggle police siren (`KeyK`) + manual turn signals (`<`/`>`).
    let board = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                siren_toggle_pressed: true,
                turn_signal_delta: -1,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(board.in_car);
    assert!(session.gameplay_tick_state().player_police_siren_active);
    assert!(session.gameplay_tick_state().police_siren_active());
    assert_eq!(session.gameplay_tick_state().player_turn_signal, -1);

    // Accelerate using 6-DOF vehicle dynamics, then induce handbrake skid to emit 3D skidmarks.
    for _ in 0..24 {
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
    assert!(session.gameplay_tick_state().vehicle_drive.speed_mps > 6.0);
    session
        .tick_gameplay(
            50,
            &GameplayInputState {
                forward: 0.5,
                right: 1.0,
                sprint_or_handbrake: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(
        !session.gameplay_tick_state().world_decals.is_empty(),
        "hard handbrake drift on ground must emit 3D tire skidmark decals"
    );

    // Simulate flipped rollover -> Czech recovery prompt, then press R (`reload_pressed`) to right.
    session.gameplay_tick.vehicle_drive.flipped = true;
    session.gameplay_tick.vehicle_drive.rollover_angle_rad = std::f32::consts::PI;
    session
        .tick_gameplay(16, &GameplayInputState::default())
        .unwrap();
    assert_eq!(
        session.gameplay_tick_state().combat.active_toast(),
        Some("Vozidlo převráceno — stiskni [R] pro postavení na kola.")
    );
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                reload_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(!session.gameplay_tick_state().vehicle_drive.flipped);
    assert!(
        session
            .gameplay_tick_state()
            .vehicle_drive
            .rollover_angle_rad
            .abs()
            < 1e-4
    );

    // Position cruiser directly in front of the live C_railway tram at z=40.0 at high speed so
    // dynamic OBB resolution delivers an external impulse knockback + crash damage.
    session
        .arena
        .set_frame_position(car_frame, [0.0, 0.0, 34.2])
        .unwrap();
    session
        .arena
        .set_frame_direction(car_frame, [0.0, 0.0, 1.0], 0.0)
        .unwrap();
    session.arena.update_frame(car_frame).unwrap();
    session.gameplay_tick.player_yaw = 0.0;
    session.gameplay_tick.car_speed_mps = 22.0;
    session.gameplay_tick.vehicle_drive.speed_mps = 22.0;
    let health_before = session.gameplay_tick_state().combat.car_health;
    let mut tram_hit = false;
    for _ in 0..8 {
        session
            .tick_gameplay(
                33,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        if session.gameplay_tick_state().combat.car_health < health_before
            || session.gameplay_tick_state().vehicle_drive.speed_mps < 15.0
        {
            tram_hit = true;
            break;
        }
    }
    assert!(
        tram_hit,
        "driving into live C_railway tram OBB must apply impact impulse / damage (speed={}, health={})",
        session.gameplay_tick_state().vehicle_drive.speed_mps,
        session.gameplay_tick_state().combat.car_health
    );

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn m61c_water_drowning_and_do_jump_ledge_vaulting() {
    use crate::car_actor_methods::MAT_WATER_DEATH;

    // --- Subtest A: On-foot submersion below detected_water_plane_y - 1.15 m drowns Tommy ---
    {
        let fixture = TestFixture::new("m61c-drown-on-foot");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _pf) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, -1.30, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));
        session
            .gameplay_tick_state_mut()
            .set_detected_water_plane_y(Some(0.0));
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert_eq!(session.gameplay_tick_state().combat.player_health, 0);
        assert!(session.gameplay_tick_state().combat.game_over);
        assert_eq!(
            session.gameplay_tick_state().combat.active_toast(),
            Some(on_foot::DROWN_TOAST_CZ)
        );
        assert!(session
            .gameplay_tick_state()
            .player_death_anim_code
            .is_some());
        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    // --- Subtest B: Driving a car below detected_water_plane_y - 1.40 m stalls & drowns ---
    {
        let fixture = TestFixture::new("m61c-drown-in-car");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _pf) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, -1.60, 0.0], [0.0, 0.0, 1.0]);
        let (_car, _cf) =
            spawn_dummy_actor(&mut session, scene, 4, [0.0, -1.60, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.gameplay_tick_state().in_car.is_some());
        session
            .gameplay_tick_state_mut()
            .set_detected_water_plane_y(Some(0.0));
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert_eq!(session.gameplay_tick_state().combat.player_health, 0);
        assert!(session.gameplay_tick_state().combat.game_over);
        assert_eq!(session.gameplay_tick_state().car_speed_mps, 0.0);
        assert_eq!(
            session.gameplay_tick_state().combat.active_toast(),
            Some(on_foot::DROWN_TOAST_CZ)
        );
        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    // --- Subtest C: MAT_WATER_DEATH KLZ collision material triggers drowning ---
    {
        let fixture = TestFixture::new("m61c-drown-klz-mat");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _pf) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.05, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));
        let water_props = (MAT_WATER_DEATH as u32) << 24;
        let tris = m61c_quad(
            [-20.0, 0.0, -20.0],
            [-20.0, 0.0, 20.0],
            [20.0, 0.0, 20.0],
            [20.0, 0.0, -20.0],
            [0.0, 1.0, 0.0],
            water_props,
        );
        session.collision = build_m61c_klz_collision(&tris);
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert_eq!(session.gameplay_tick_state().combat.player_health, 0);
        assert!(session.gameplay_tick_state().combat.game_over);
        assert_eq!(
            session.gameplay_tick_state().combat.active_toast(),
            Some(on_foot::DROWN_TOAST_CZ)
        );
        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    // --- Subtest D: Do_Jump waist-high ledge vault accepts 0.80m ledge and rejects 2.20m wall ---
    {
        let fixture = TestFixture::new("m61c-ledge-vault");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _pf) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        let mut tris = Vec::new();
        // Flat ground at y = 0.0.
        tris.extend(m61c_quad(
            [-20.0, 0.0, -20.0],
            [-20.0, 0.0, 20.0],
            [20.0, 0.0, 20.0],
            [20.0, 0.0, -20.0],
            [0.0, 1.0, 0.0],
            0,
        ));
        // Waist-high crate ahead (+Z): front face at z=0.55, top surface at y=0.80 (z in [0.55, 2.2]).
        tris.extend(m61c_quad(
            [-2.0, 0.0, 0.55],
            [-2.0, 0.80, 0.55],
            [2.0, 0.80, 0.55],
            [2.0, 0.0, 0.55],
            [0.0, 0.0, -1.0],
            0,
        ));
        tris.extend(m61c_quad(
            [-2.0, 0.80, 0.55],
            [-2.0, 0.80, 2.20],
            [2.0, 0.80, 2.20],
            [2.0, 0.80, 0.55],
            [0.0, 1.0, 0.0],
            0,
        ));
        // Tall wall behind (-Z): front face at z=-0.55 up to y=2.20 (must NOT vault).
        tris.extend(m61c_quad(
            [-2.0, 0.0, -0.55],
            [-2.0, 2.20, -0.55],
            [2.0, 2.20, -0.55],
            [2.0, 0.0, -0.55],
            [0.0, 0.0, 1.0],
            0,
        ));
        session.collision = build_m61c_klz_collision(&tris);

        // Helper accepts the 0.80 m ledge ahead (+Z, yaw=0) and rejects the 2.20 m wall (-Z, yaw=PI).
        let target =
            on_foot::detect_ledge_vault_target(&session.collision, [0.0, 0.0, 0.0], 0.0)
                .expect("0.80m waist-high crate must be vaultable");
        assert!((target[1] - 0.80).abs() < 0.05, "target={target:?}");
        assert!(
            on_foot::detect_ledge_vault_target(
                &session.collision,
                [0.0, 0.0, 0.0],
                std::f32::consts::PI
            )
            .is_none(),
            "2.20m tall wall must not be vaultable"
        );

        // Live tick: pressing Jump initiates Do_Jump ledge vault and lands smoothly at y=0.80.
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    jump_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(
            session.gameplay_tick_state().ledge_vault.is_some(),
            "Jump facing waist-high ledge must activate LedgeVaultState"
        );
        let mut last = GameTickReport::default();
        for _ in 0..8 {
            last = session
                .tick_gameplay(50, &GameplayInputState::default())
                .unwrap();
        }
        assert!(session.gameplay_tick_state().ledge_vault.is_none());
        assert!(
            (last.player_pos[1] - 0.80).abs() < 0.08 && last.player_pos[2] > 0.65,
            "Tommy must land cleanly atop the 0.80m ledge: pos={:?}",
            last.player_pos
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
fn m61c_los_checked_melee_block_death_anim_and_equipped_weapon_drop() {
    use crate::combat_gameplay::{
        HitZone, HostileCombatant, GAMEITEM_THOMPSON_1928, SLOT_THOMPSON_1928,
    };
    use crate::human_anim_blender::{death_anim_id_for_hit, HumanAnimKey, HumanLocomotionKind};

    let fixture = TestFixture::new("m61c-melee-los-death");
    fixture.write("Models/Tommy.4ds", &four_ds(&[dummy_frame_bytes(b"base")]));
    fixture.write("Anims/boj HPT box L direct.5ds", &synthetic_5ds(b"base"));
    fixture.write("Anims/breath01a.5ds", &synthetic_5ds(b"base"));
    fixture.write(
        "Models/Gangster01.4ds",
        &four_ds(&[dummy_frame_bytes(b"base")]),
    );
    fixture.write(
        "Models/thompson.4ds",
        &four_ds(&[dummy_frame_bytes(b"base")]),
    );
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    session
        .select_host_message_pump(HostMessagePumpMode::NoWindow)
        .unwrap();
    let (player, _player_frame, _) = spawn_model_actor(
        &mut session,
        scene,
        2,
        "Models/Tommy.4ds",
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    session.game_inline.set_player(Some(player));

    // Build a solid wall at z = 1.0 between Tommy (z = 0.0) and hostile (z = 1.8, < 2.5 m).
    let mut tris = Vec::new();
    tris.extend(m61c_quad(
        [-20.0, 0.0, -20.0],
        [-20.0, 0.0, 20.0],
        [20.0, 0.0, 20.0],
        [20.0, 0.0, -20.0],
        [0.0, 1.0, 0.0],
        0,
    ));
    tris.extend(m61c_quad(
        [-4.0, 0.0, 1.0],
        [-4.0, 3.0, 1.0],
        [4.0, 3.0, 1.0],
        [4.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
        0,
    ));
    session.collision = build_m61c_klz_collision(&tris);

    // Register a hostile at 1.8 m behind the wall (within melee reach < 2.5 m, NO LOS!).
    session
        .gameplay_tick
        .hostile_ai
        .register_shooter(HostileCombatant::new(42, [0.0, 0.0, 1.8], 100));

    // 1. Swing Baseball Bat (slot 4) into the wall: must NOT clip through and hit hostile!
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                select_weapon_slot: Some(4),
                fire_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert_eq!(
        session.gameplay_tick_state().hostile_ai.shooters()[0].health,
        100,
        "melee strike under 2.5 m must be blocked by intervening static wall"
    );

    // 2. Let the swing animation expire, then hold melee block (`KeyB`/RMB) while
    //    holding bat -> MeleeBlock state + anim key!
    for _ in 0..10 {
        session
            .tick_gameplay(
                50,
                &GameplayInputState {
                    melee_block_held: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
    }
    assert!(session.gameplay_tick_state().combat.melee_blocking);
    assert_eq!(
        session.gameplay_tick_state().player_anim_blender.active_key,
        Some(HumanAnimKey::new(
            HumanWeaponStance::Unarmed,
            HumanLocomotionKind::MeleeBlock
        ))
    );

    // 3. Fire Colt 1911 into the static wall -> emits a bullet-hole decal into world_decals!
    let decals_before_wall = session.gameplay_tick_state().world_decals.len();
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
        session.gameplay_tick_state().world_decals.len() > decals_before_wall,
        "static wall bullet hit must emit a persistent 3D bullet-hole decal"
    );

    // 4. Tag hostile's equipped weapon as Thompson 1928, step around the wall with clear LOS,
    //    kill hostile, and verify directional `death_anim_id_for_hit` + equipped weapon drop + blood decal!
    if let Some(vis) = session.gameplay_tick.hostile_visuals.first_mut() {
        vis.weapon_item_id = Some(GAMEITEM_THOMPSON_1928);
        vis.last_hit_zone = HitZone::Head;
        vis.last_hit_from_front = true;
        vis.last_crouching = false;
    }
    // Position Tommy + chase camera directly behind the hostile (clear LOS on the far side of wall z=1.0).
    let hostile_pos = session.gameplay_tick.hostile_ai.shooters()[0].pos;
    assert!(session.apply_saved_player_pose(
        [hostile_pos[0], 0.0, hostile_pos[2] + 1.6],
        std::f32::consts::PI,
    ));
    session.gameplay_tick.combat.fire_cooldown_ms = 0;
    // Also reduce hostile HP so one shot from Thompson kills it cleanly.
    session.gameplay_tick.hostile_ai.shooters_mut()[0].health = 10;
    let decals_before_kill = session.gameplay_tick_state().world_decals.len();
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                select_weapon_slot: Some(2),
                fire_weapon: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(
        session
            .gameplay_tick_state()
            .hostile_ai
            .shooters()
            .is_empty(),
        "clear-LOS shot behind wall must defeat the hostile"
    );
    assert!(
        session.gameplay_tick_state().world_decals.len() > decals_before_kill,
        "shooting a living hostile must emit a 3D ground blood decal"
    );
    assert_eq!(session.gameplay_tick_state().dropped_weapon_count(), 1);
    let drop = &session.gameplay_tick_state().dropped_weapons[0];
    assert_eq!(
        drop.weapon_item_id,
        Some(GAMEITEM_THOMPSON_1928),
        "defeated hostile must drop its actual equipped weapon_item_id instead of hostile_id % 3"
    );
    assert_eq!(drop.weapon_slot, SLOT_THOMPSON_1928);

    // Verify directional death animation selection helper returns distinct authentic Mafia 1 codes.
    assert_ne!(
        death_anim_id_for_hit(HitZone::Head, false, true),
        death_anim_id_for_hit(HitZone::Body, false, false)
    );
    assert_ne!(
        death_anim_id_for_hit(HitZone::Body, true, true),
        death_anim_id_for_hit(HitZone::Body, false, true)
    );

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn m61c_spike_strip_puncture_and_left_door_exit_obstruction_fallback() {
    let fixture = TestFixture::new("m61c-spikes-and-exit-wall");
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, _pf) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let (_car, car_frame) =
        spawn_dummy_actor(&mut session, scene, 4, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));

    // Board car facing +Z.
    session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(session.gameplay_tick_state().in_car.is_some());

    // Deploy a Tier 3 police roadblock spike strip across the road at z = 5.0.
    assert!(session
        .gameplay_tick
        .police
        .deploy_spike_strip([0.0, 0.0, 5.0]));
    assert!(session.gameplay_tick_state().police.spike_strip_active);

    // Drive across z = 5.0 -> check_spike_strip_puncture punctures both front tires (0 & 1)!
    session.gameplay_tick.car_speed_mps = 14.0;
    session.gameplay_tick.vehicle_drive.speed_mps = 14.0;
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
        let punctured = session
            .gameplay_tick_state()
            .punctured_wheels_for_car(car_frame);
        if punctured[0] && punctured[1] {
            break;
        }
    }
    let punctured = session
        .gameplay_tick_state()
        .punctured_wheels_for_car(car_frame);
    assert!(
        punctured[0] && punctured[1],
        "crossing deployed roadblock spike strip must puncture front wheels: {punctured:?}"
    );
    assert_eq!(
        session.gameplay_tick_state().combat.active_toast(),
        Some("PŘEJETÍ HŘEBÍKOVÉHO PÁSU — PRORAŽENÉ PNEUMATIKY!")
    );

    // Now place a solid static wall immediately along the left/driver side (x = -1.2)
    // of the stopped car at [0, 0, 0] facing +Z (`left = -X`, `right = +X`).
    let mut tris = Vec::new();
    tris.extend(m61c_quad(
        [-20.0, 0.0, -20.0],
        [-20.0, 0.0, 20.0],
        [20.0, 0.0, 20.0],
        [20.0, 0.0, -20.0],
        [0.0, 1.0, 0.0],
        0,
    ));
    tris.extend(m61c_quad(
        [-1.2, 0.0, -5.0],
        [-1.2, 3.0, -5.0],
        [-1.2, 3.0, 5.0],
        [-1.2, 0.0, 5.0],
        [1.0, 0.0, 0.0],
        0,
    ));
    session.collision = build_m61c_klz_collision(&tris);
    session
        .arena
        .set_frame_position(car_frame, [0.0, 0.0, 0.0])
        .unwrap();
    session
        .arena
        .set_frame_direction(car_frame, [0.0, 0.0, 1.0], 0.0)
        .unwrap();
    session.arena.update_frame(car_frame).unwrap();
    session.gameplay_tick.player_yaw = 0.0;
    session.gameplay_tick.car_speed_mps = 0.0;
    session.gameplay_tick.vehicle_drive.speed_mps = 0.0;

    // Exit the car -> left-door TestLineV wall check must fall back to the right/passenger side (+X)!
    let exit_report = session
        .tick_gameplay(
            16,
            &GameplayInputState {
                enter_exit_car_pressed: true,
                ..GameplayInputState::default()
            },
        )
        .unwrap();
    assert!(!exit_report.in_car);
    assert!(
        exit_report.player_pos[0] > 1.0,
        "blocked left door must fall back to passenger/right side (+X): pos={:?}",
        exit_report.player_pos
    );
    // Smooth CarEntryTransition runs and clears cleanly within ~250ms.
    for _ in 0..8 {
        session
            .tick_gameplay(40, &GameplayInputState::default())
            .unwrap();
    }
    assert!(session.gameplay_tick_state().car_entry_transition.is_none());

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn reviewer_b_tunnel_safe_water_drowning_and_strict_ledge_vault_clearing() {
    use crate::car_actor_methods::MAT_WATER_DEATH;

    // 1. Dry tunnel beneath water_y = 0.0 (floor at y = -6.0, roof at y = -2.0): NEVER drowns!
    let mut tunnel_tris = Vec::new();
    tunnel_tris.extend(m61c_quad(
        [-10.0, -6.0, -10.0],
        [-10.0, -6.0, 10.0],
        [10.0, -6.0, 10.0],
        [10.0, -6.0, -10.0],
        [0.0, 1.0, 0.0],
        0,
    ));
    tunnel_tris.extend(m61c_quad(
        [-10.0, -2.0, -10.0],
        [10.0, -2.0, -10.0],
        [10.0, -2.0, 10.0],
        [-10.0, -2.0, 10.0],
        [0.0, -1.0, 0.0],
        0,
    ));
    let tunnel_coll = build_m61c_klz_collision(&tunnel_tris);
    assert!(
        !on_foot::check_water_drowning(&tunnel_coll, [0.0, -6.0, 0.0], Some(0.0), false),
        "dry sub-water tunnel on foot must NOT drown"
    );
    assert!(
        !on_foot::check_water_drowning(&tunnel_coll, [0.0, -6.0, 0.0], Some(0.0), true),
        "dry sub-water tunnel in car must NOT drown"
    );

    // 2. Open-sky dry walkable road below water_y = 0.0 (floor at y = -3.0, NO roof): NEVER drowns!
    let dry_road_tris = m61c_quad(
        [-10.0, -3.0, -10.0],
        [-10.0, -3.0, 10.0],
        [10.0, -3.0, 10.0],
        [10.0, -3.0, -10.0],
        [0.0, 1.0, 0.0],
        0,
    );
    let dry_road_coll = build_m61c_klz_collision(&dry_road_tris);
    assert!(
        !on_foot::check_water_drowning(&dry_road_coll, [0.0, -3.0, 0.0], Some(0.0), false),
        "dry walkable ground within 1.5m beneath feet must suppress global water-plane fallback"
    );

    // 3. Dry road/ceiling > 14m above feet (outside is_camera_under_roof) between pos[1] and water_y:
    //    player at y = -20.0, dry road deck at y = -2.0, water_y = 0.0 -> must NOT drown!
    let high_deck_tris = m61c_quad(
        [-10.0, -2.0, -10.0],
        [10.0, -2.0, -10.0],
        [10.0, -2.0, 10.0],
        [-10.0, -2.0, 10.0],
        [0.0, -1.0, 0.0],
        0,
    );
    let high_deck_coll = build_m61c_klz_collision(&high_deck_tris);
    assert!(
        !on_foot::check_water_drowning(&high_deck_coll, [0.0, -20.0, 0.0], Some(0.0), false),
        "dry overhead road/ceiling between pos[1] and water_y must suppress water-plane fallback"
    );

    // 4. MAT_WATER_DEATH (31) beneath feet ALWAYS drowns immediately even under a bridge roof!
    let water_props = (MAT_WATER_DEATH as u32) << 24;
    let mut under_bridge_water = Vec::new();
    under_bridge_water.extend(m61c_quad(
        [-10.0, -6.0, -10.0],
        [-10.0, -6.0, 10.0],
        [10.0, -6.0, 10.0],
        [10.0, -6.0, -10.0],
        [0.0, 1.0, 0.0],
        water_props,
    ));
    under_bridge_water.extend(m61c_quad(
        [-10.0, -2.0, -10.0],
        [10.0, -2.0, -10.0],
        [10.0, -2.0, 10.0],
        [-10.0, -2.0, 10.0],
        [0.0, -1.0, 0.0],
        0,
    ));
    let under_bridge_coll = build_m61c_klz_collision(&under_bridge_water);
    assert!(
        on_foot::check_water_drowning(&under_bridge_coll, [0.0, -5.95, 0.0], Some(0.0), false),
        "MAT_WATER_DEATH must always drown immediately even under an overhead bridge/roof"
    );

    // 5. Strict detect_ledge_vault_target rejects open elevated landing with NO waist-height face!
    let mut open_shelf_tris = Vec::new();
    open_shelf_tris.extend(m61c_quad(
        [-20.0, 0.0, -20.0],
        [-20.0, 0.0, 20.0],
        [20.0, 0.0, 20.0],
        [20.0, 0.0, -20.0],
        [0.0, 1.0, 0.0],
        0,
    ));
    // Floating/open upper landing at y=0.80, z in [0.55, 2.2] with NO waist-height obstacle face!
    open_shelf_tris.extend(m61c_quad(
        [-2.0, 0.80, 0.55],
        [-2.0, 0.80, 2.20],
        [2.0, 0.80, 2.20],
        [2.0, 0.80, 0.55],
        [0.0, 1.0, 0.0],
        0,
    ));
    let open_shelf_coll = build_m61c_klz_collision(&open_shelf_tris);
    assert!(
        on_foot::detect_ledge_vault_target(&open_shelf_coll, [0.0, 0.0, 0.0], 0.0).is_none(),
        "detect_ledge_vault_target must require a waist-height static obstacle hit"
    );

    // 6. ledge_vault clears cleanly on apply_saved_player_pose and on tram boarding!
    let fixture = TestFixture::new("reviewer-b-ledge-clear");
    let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
    let (player, player_frame) =
        spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let (tram, tram_frame) =
        spawn_dummy_actor(&mut session, scene, 8, [0.0, 0.0, 1.5], [0.0, 0.0, 1.0]);
    session.game_inline.set_player(Some(player));

    session.gameplay_tick.ledge_vault = Some(on_foot::LedgeVaultState::new(
        [0.0, 0.0, 0.0],
        [0.0, 0.8, 1.0],
    ));
    assert!(session.apply_saved_player_pose([1.0, 0.0, 2.0], 0.0));
    assert!(
        session.gameplay_tick_state().ledge_vault.is_none(),
        "apply_saved_player_pose must clear active ledge_vault"
    );

    session.gameplay_tick.ledge_vault = Some(on_foot::LedgeVaultState::new(
        [0.0, 0.0, 0.0],
        [0.0, 0.8, 1.0],
    ));
    assert!(session
        .board_tram(Some(player), tram, tram_frame, player_frame)
        .unwrap());
    assert!(
        session.gameplay_tick_state().ledge_vault.is_none(),
        "board_tram must clear active ledge_vault"
    );

    session.release_gameplay_tick_host().unwrap();
    session.discard_terminal().unwrap();
    assert_eq!(
        session.owned_counts().unwrap(),
        MissionOwnedCounts::default()
    );
}

#[test]
fn reviewer_b_commit_pending_shot_3d_hitzone_and_shotgun_pellets() {
    use crate::combat_gameplay::{HostileCombatant, GAMEITEM_COLT_1911, GAMEITEM_PUMP_SHOTGUN};

    // --- Subtest A: Live dynamic_grid() pending headshot (1.8x) vs legshot (0.7x) ---
    {
        let fixture = TestFixture::new("reviewer-b-pending-hitzone");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _pf) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        let floor = m61c_quad(
            [-25.0, 0.0, -25.0],
            [-25.0, 0.0, 25.0],
            [25.0, 0.0, 25.0],
            [25.0, 0.0, -25.0],
            [0.0, 1.0, 0.0],
            0,
        );
        session.collision = build_m61c_klz_collision_with_dynamic(&floor, true);
        assert!(
            session.collision.dynamic_grid().is_some(),
            "test requires active dynamic_grid() to exercise PendingTrace -> commit_pending_shot"
        );

        // Register two targets: one at z = 6.0 (we'll headshot it), then a second we'll legshot.
        session
            .gameplay_tick
            .hostile_ai
            .register_shooter(HostileCombatant::new(501, [0.0, 0.0, 6.0], 100));
        // Align camera_pitch to strike head (~1.62 m high from eye at 1.35 m -> dy = +0.27 over 6 m).
        session.gameplay_tick.camera_pitch = -(0.27_f32 / 6.0_f32).atan();
        session.gameplay_tick.weapons.holstered = false;
        session.gameplay_tick.weapons.active_slot = 0;
        session.gameplay_tick.weapons.slot_item_ids[0] = GAMEITEM_COLT_1911;

        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();

        let head_hp = session
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|s| s.id == 501)
            .expect("headshot target survives with 40 HP")
            .health;
        assert_eq!(
            head_hp, 40,
            "live commit_pending_shot headshot (Colt 40 * 1.5 = 60) must leave 40 HP, got {head_hp}"
        );

        // Reset target to 100 HP and pitch downward to hit legs (~0.35 m high -> dy = -1.0 over 6 m).
        session.gameplay_tick.hostile_ai.shooters_mut()[0].health = 100;
        session.gameplay_tick.combat.fire_cooldown_ms = 0;
        session.gameplay_tick.camera_pitch = (1.0_f32 / 6.0_f32).atan();

        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();

        let leg_hp = session
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|s| s.id == 501)
            .expect("legshot target survives with 80 HP")
            .health;
        assert_eq!(
            leg_hp, 80,
            "live commit_pending_shot legshot (Colt 40 * 0.5 = 20) must leave 80 HP, got {leg_hp}"
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    // --- Subtest B: Live dynamic_grid() shotgun multi-target spread hits + occluded pellet pruning ---
    {
        let fixture = TestFixture::new("reviewer-b-pending-shotgun");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _pf) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        let mut tris = Vec::new();
        tris.extend(m61c_quad(
            [-25.0, 0.0, -25.0],
            [-25.0, 0.0, 25.0],
            [25.0, 0.0, 25.0],
            [25.0, 0.0, -25.0],
            [0.0, 1.0, 0.0],
            0,
        ));
        // Solid pillar/wall on the right side (x in [0.9, 3.0], z = 5.0) occluding target 603 behind it.
        tris.extend(m61c_quad(
            [0.9, 0.0, 5.0],
            [0.9, 3.0, 5.0],
            [3.0, 3.0, 5.0],
            [3.0, 0.0, 5.0],
            [0.0, 0.0, -1.0],
            0,
        ));
        session.collision = build_m61c_klz_collision_with_dynamic(&tris, true);
        assert!(session.collision.dynamic_grid().is_some());

        // Target 601 (left-center) and 602 (center-left) unobstructed; 603 behind wall at x = 1.4, z = 7.0.
        session
            .gameplay_tick
            .hostile_ai
            .register_shooter(HostileCombatant::new(601, [-0.55, 0.0, 8.0], 100));
        session
            .gameplay_tick
            .hostile_ai
            .register_shooter(HostileCombatant::new(602, [0.55, 0.0, 8.0], 100));
        session
            .gameplay_tick
            .hostile_ai
            .register_shooter(HostileCombatant::new(603, [1.4, 0.0, 7.0], 100));
        session.gameplay_tick.weapons.holstered = false;
        session.gameplay_tick.weapons.active_slot = 2;
        session.gameplay_tick.weapons.slot_item_ids[2] = GAMEITEM_PUMP_SHOTGUN;
        session.gameplay_tick.weapons.slots[2].loaded = 8;
        session.gameplay_tick.camera_pitch = 0.0;

        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();

        let hp_601 = session
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|s| s.id == 601)
            .map_or(0, |s| s.health);
        let hp_602 = session
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|s| s.id == 602)
            .map_or(0, |s| s.health);
        let hp_603 = session
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|s| s.id == 603)
            .map_or(0, |s| s.health);
        assert!(
            hp_601 < 100 && hp_602 < 100,
            "live commit_pending_shot shotgun blast must damage BOTH visible adjacent targets: hp_601={hp_601}, hp_602={hp_602}"
        );
        assert_eq!(
            hp_603, 100,
            "occluded target behind static wall must be pruned from pending shotgun pellets"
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
fn reviewer_b_collision_clamped_hostile_strafing_and_id_police_suppression() {
    use crate::combat_gameplay::HostileCombatant;
    use crate::police_pursuit::POLICE_HOSTILE_ID_BASE;

    // --- Subtest A: Wall beside strafing hostile clamps move & flips tactical_strafe_dir ---
    {
        let fixture = TestFixture::new("reviewer-b-strafe-wall");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _pf) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        let mut tris = Vec::new();
        tris.extend(m61c_quad(
            [-20.0, 0.0, -20.0],
            [-20.0, 0.0, 20.0],
            [20.0, 0.0, 20.0],
            [20.0, 0.0, -20.0],
            [0.0, 1.0, 0.0],
            0,
        ));
        // Solid wall along x = 1.0 facing -X (blocks strafing toward +X).
        tris.extend(m61c_quad(
            [1.0, 0.0, -10.0],
            [1.0, 3.0, -10.0],
            [1.0, 3.0, 20.0],
            [1.0, 0.0, 20.0],
            [-1.0, 0.0, 0.0],
            0,
        ));
        session.collision = build_m61c_klz_collision(&tris);

        // Shooter at z = 10.0 facing player at z = 0.0: to_player = (0, -1), right = (to_z, -to_x) = (-1, 0).
        // So strafe_sign = -1.0 moves toward +X (right into the x = 1.0 wall!).
        let mut shooter = HostileCombatant::new(71, [0.50, 0.0, 10.0], 100);
        shooter.tactical_strafe_dir = -1.0;
        shooter.fire_timer_ms = 5_000;
        session.gameplay_tick.hostile_ai.register_shooter(shooter);

        session
            .tick_gameplay(100, &GameplayInputState::default())
            .unwrap();

        let s = &session.gameplay_tick.hostile_ai.shooters()[0];
        assert!(
            s.pos[0] < 0.95,
            "strafing hostile must never clip through x = 1.0 wall: pos={:?}",
            s.pos
        );
        assert!(
            s.tactical_strafe_dir > 0.0,
            "wall-blocked strafing hostile must flip tactical_strafe_dir: dir={}",
            s.tactical_strafe_dir
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    // --- Subtest B: Steep drop-off beside elevated ledge clamps move & flips strafe_dir ---
    {
        let fixture = TestFixture::new("reviewer-b-strafe-dropoff");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _pf) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 5.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // Elevated narrow rooftop ledge at y = 5.0 spanning x in [-5.0, 0.60]; sheer drop beyond x > 0.60!
        let ledge = m61c_quad(
            [-5.0, 5.0, -5.0],
            [-5.0, 5.0, 15.0],
            [0.60, 5.0, 15.0],
            [0.60, 5.0, -5.0],
            [0.0, 1.0, 0.0],
            0,
        );
        session.collision = build_m61c_klz_collision(&ledge);

        // Shooter at x = 0.52, y = 5.0 strafing +X (strafe_sign = -1.0) past x = 0.60 edge.
        let mut shooter = HostileCombatant::new(72, [0.52, 5.0, 10.0], 100);
        shooter.tactical_strafe_dir = -1.0;
        shooter.fire_timer_ms = 5_000;
        session.gameplay_tick.hostile_ai.register_shooter(shooter);

        session
            .tick_gameplay(100, &GameplayInputState::default())
            .unwrap();

        let s = &session.gameplay_tick.hostile_ai.shooters()[0];
        assert!(
            s.pos[0] <= 0.60 && (s.pos[1] - 5.0).abs() < 0.1,
            "strafing hostile must not step off steep drop-off edge: pos={:?}",
            s.pos
        );
        assert!(
            s.tactical_strafe_dir > 0.0,
            "drop-off-blocked strafing hostile must flip tactical_strafe_dir: dir={}",
            s.tactical_strafe_dir
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    // --- Subtest C: Tier 2 police ID suppression must NOT silence adjacent non-police hostile ---
    {
        let fixture = TestFixture::new("reviewer-b-id-police-suppress");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _pf) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // Police officer in Tier 2 (non-lethal) standing within 1 cm of gangster id 77!
        session
            .gameplay_tick
            .police
            .restore_from_save(crate::police_pursuit::PoliceTier::Arrest.as_u8(), 0.5);
        let mut cop = HostileCombatant::new(POLICE_HOSTILE_ID_BASE, [0.0, 0.0, 10.0], 85);
        cop.fire_timer_ms = 1;
        let mut gangster = HostileCombatant::new(77, [0.01, 0.0, 10.01], 80);
        gangster.fire_timer_ms = 1;
        session.gameplay_tick.hostile_ai.register_shooter(cop);
        session.gameplay_tick.hostile_ai.register_shooter(gangster);

        session
            .tick_gameplay(100, &GameplayInputState::default())
            .unwrap();

        let cop_shots = session
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|s| s.id == POLICE_HOSTILE_ID_BASE)
            .unwrap()
            .shots_fired;
        let gangster_shots = session
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|s| s.id == 77)
            .unwrap()
            .shots_fired;
        assert_eq!(cop_shots, 0, "Tier 2 police officer must stay non-lethal");
        assert_eq!(
            gangster_shots, 1,
            "adjacent non-police hostile within 5 cm of Tier 2 officer must still fire"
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
fn reviewer_b_fresh_vm_bootstrap_world_restore_carjack_slip_and_ped_punch() {
    use crate::binary_savegame::{
        BinaryDoorState, BinaryEntityActorState, BinaryVmProgramFullState,
        BinaryWorldActorState,
    };
    use crate::indicators::{IndicatorsState, TimerClock};
    use crate::native_precision::Pc24PrecisionState;

    fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
        [
            kind.to_le_bytes().as_slice(),
            &u32::try_from(payload.len() + 6).unwrap().to_le_bytes(),
            payload,
        ]
        .concat()
    }
    fn object_chunk(kind: u32, name: &[u8], fields: &[u8]) -> Vec<u8> {
        let mut zname = name.to_vec();
        zname.push(0);
        chunk(
            0x4010,
            &[
                chunk(0x4011, &kind.to_le_bytes()),
                chunk(0x10, &zname),
                fields.to_vec(),
            ]
            .concat(),
        )
    }
    fn program_record(name: &[u8], source: &[u8]) -> Vec<u8> {
        chunk(
            0xae51,
            &[
                vec![0u8],
                (name.len() as u32).to_le_bytes().to_vec(),
                name.to_vec(),
                (source.len() as u32).to_le_bytes().to_vec(),
                source.to_vec(),
            ]
            .concat(),
        )
    }
    fn actor_record(name: &[u8], kind: u32, data: &[u8]) -> Vec<u8> {
        let mut zname = name.to_vec();
        zname.push(0);
        chunk(
            0xae21,
            &[
                chunk(0xae23, &zname),
                chunk(0xae22, &kind.to_le_bytes()),
                chunk(0xae24, data),
            ]
            .concat(),
        )
    }

    // --- Subtest A: Fresh session (NEVER ticked!) restores VMS2 + skips GameInitStart + WRL1 ---
    {
        let fixture = TestFixture::new("reviewer-b-fresh-vm-restore");
        fixture.write("tables/version.txt", b"en");
        let mut language = vec![0; 56 + 256 * 2];
        language[..4].copy_from_slice(b"Lang");
        language[4..6].copy_from_slice(b"en");
        fixture.write("tables/lang_en.def", &language);
        fixture.write("missions/mise01/scene.4ds", &four_ds(&[]));

        let mut body = Vec::new();
        // Global GameInitStart program: if Tick 1 wrongly re-ran it, it would add objective 999999!
        body.extend(chunk(
            0xae50,
            &program_record(
                b"GameInitStart",
                b"commandblock 1\nmission_objectives 999999\ncommandblock 0\nend",
            ),
        ));
        body.extend(chunk(0x4000, &object_chunk(9, b"ent_fresh", &[])));
        let ent_prog = program_record(
            b"ent_fresh_prog",
            b"commandblock 1\ndim_flt 2\nlet flt[0] = 1.0\nwait 999999\ncommandblock 0",
        );
        let ent_data = [
            vec![6u8],
            1u32.to_le_bytes().to_vec(),
            0u32.to_le_bytes().to_vec(),
            vec![0u8; 64],
            vec![0u8],
            ent_prog[6..].to_vec(),
        ]
        .concat();
        body.extend(chunk(0xae20, &actor_record(b"ent_fresh", 27, &ent_data)));
        let scene2_bytes = chunk(0x4c53, &[chunk(1, &[5, 0, 1, 0]), body].concat());
        fixture.write("missions/mise01/scene2.bin", &scene2_bytes);

        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let mut session =
            MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
        session
            .install_indicators(IndicatorsState::constructed(TimerClock {
                hour: 9,
                minute: 0,
                second: 0,
            }))
            .unwrap();
        session.select_loading_menu_startup_language().unwrap();
        session.create_loading_indicator_assets().unwrap();
        let mut screen = InspectionScreen {
            size: [800, 600],
            viewport: [0, 0, 800, 600],
        };
        assert_eq!(
            session.open_source_in_order(
                &mut OpenAttempt::default(),
                "mise01",
                false,
                &[b"Models"],
                GameCameraProjection {
                    global_mode: 0,
                    screen_flag_46f4: false,
                },
                &mut screen,
                &mut DummyDevice,
            ),
            Ok(OpenResult::Opened)
        );
        let scene = session.scene().unwrap().unwrap();
        let cam = session
            .driver
            .create_camera_frame(&mut session.arena, &session.resources, scene, &mut screen)
            .unwrap();
        session
            .arena
            .scene_set_active_camera(scene, Some(cam))
            .unwrap();
        session.arena.release(cam.frame()).unwrap();
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (car_actor, car_frame) = spawn_named_dummy_actor(
            &mut session,
            scene,
            4,
            b"fresh_car",
            [4.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        let (door_actor, _door_frame) = spawn_named_dummy_actor(
            &mut session,
            scene,
            6,
            b"fresh_door",
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
        );
        session.game_inline.set_player(Some(player));
        session.enable_mise01_mission("MISE01", [0.0, 0.0, 0.0], 0.0);

        // Confirm fresh state: NO tick has run, bootstrapped=false, game_init_programs.initialized=false!
        assert!(!session.gameplay_tick.mission_scripts.bootstrapped);
        assert!(!session.game_init_programs.initialized);

        let mut snap = session.capture_binary_save_snapshot("MISE01", &[]);
        snap.extensions
            .vm_programs_full
            .push(BinaryVmProgramFullState {
                kind: 0,
                owner_id: 0,
                owner_name: "ent_fresh".to_string(),
                pc: 2,
                elapsed: 120,
                command_time: 500,
                event_time: 0,
                event_command_time: 0,
                continuation: false,
                in_block: true,
                block_mode: 0,
                ai_priority: 50,
                gosub_stack: vec![1],
                floats: vec![77.5, -12.25],
                actor_reg_names: Vec::new(),
                frame_reg_names: Vec::new(),
            });
        snap.extensions.world_state = Some(BinaryWorldActorState {
            doors: vec![BinaryDoorState {
                frame_name: "fresh_door".to_string(),
                open: false,
                locked: false,
                usable: false,
                angle: 0.0,
            }],
            entities: vec![BinaryEntityActorState {
                frame_name: "ent_fresh".to_string(),
                pos: [4.0, 0.0, 0.0],
                yaw: 0.0,
                health: 0.0,
                ai_state: 0,
                ai_substate: 0,
                active_weapon_id: 0,
                dead: true,
                in_car_name: Some("fresh_car".to_string()),
            }],
            detectors: Vec::new(),
            broken_world_glass: Vec::new(),
            mission_objectives: vec![123_456],
            active_timer_ms: None,
            unbreakable_cars: Vec::new(),
        });

        // Apply snapshot directly onto FRESH never-ticked session!
        session.apply_binary_save_snapshot(&snap).unwrap();

        assert!(session.gameplay_tick.mission_scripts.bootstrapped);
        assert!(session.game_init_programs.initialized);
        assert!(!session.actor_lists.needs_mission_init());

        // Verify VMS2 restored onto newly bootstrapped entity runtime + WRL1 actor/door state!
        let ent_actor = {
            let world = &session.loader.as_ref().unwrap().content.actors.world;
            let ent = world
                .owned_actor_references()
                .find(|&a| {
                    resolve_actor_stable_name(world, &session.arena, a).as_deref()
                        == Some("ent_fresh")
                })
                .expect("ent_fresh actor");
            let rt = world
                .entity(ent)
                .unwrap()
                .program()
                .unwrap()
                .runtime()
                .expect("fresh entity runtime must be compiled before VMS2 restore");
            assert_eq!(rt.fields.floats.as_deref(), Some(&[77.5, -12.25][..]));
            assert_eq!(rt.fields.gosub_stack, vec![1]);
            assert!(world.actor_dead(ent).unwrap());
            assert!(!world.human(ent).unwrap().alive());
            assert_eq!(world.actor_act_state_word(ent), Ok(ACTSTATE_NONE));
            assert_eq!(world.human_car(ent).unwrap(), Some(Some(car_actor)));
            ent
        };
        let ent_frame = session.resolve_live_actor_frame(ent_actor).unwrap();
        assert_eq!(
            session.arena.links(ent_frame).unwrap().parent,
            Some(car_frame),
            "restoring in_car_name must re-parent entity frame under car frame"
        );
        assert!(
            session.find_nearest_usable_door([0.0, 0.0, 0.5]).is_none(),
            "non-GameInit door with restored usable=false must not be usable"
        );
        assert_eq!(
            session
                .gameplay_tick
                .restored_door_usable
                .get(&door_actor.identity()),
            Some(&false)
        );

        // Tick 1 MUST NOT re-run GameInitStart (999999 must NOT be added to objectives)!
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(
            !session.game_inline.objectives().contains(&999_999),
            "Tick 1 after fresh-session VMS2 restore must NOT re-run GameInitStart"
        );

        // Restoring entity as alive + unseated (in_car_name = None) restores ACTSTATE_ACTIVE & unlinks!
        let mut snap_unseat = snap.clone();
        snap_unseat
            .extensions
            .world_state
            .as_mut()
            .unwrap()
            .entities[0]
            .dead = false;
        snap_unseat
            .extensions
            .world_state
            .as_mut()
            .unwrap()
            .entities[0]
            .in_car_name = None;
        session.apply_binary_save_snapshot(&snap_unseat).unwrap();
        {
            let world = &session.loader.as_ref().unwrap().content.actors.world;
            assert!(!world.actor_dead(ent_actor).unwrap());
            assert!(world.human(ent_actor).unwrap().alive());
            assert_eq!(world.actor_act_state_word(ent_actor), Ok(ACTSTATE_ACTIVE));
            assert_eq!(world.human_car(ent_actor).unwrap(), Some(None));
        }
        assert_ne!(
            session.arena.links(ent_frame).unwrap().parent,
            Some(car_frame),
            "restoring in_car_name = None must unseat entity frame from car frame"
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    // --- Subtest B: restore_carjacked_drivers + moving tram vel_xz + wall slip damp + ped punch LOS/Y ---
    {
        let fixture = TestFixture::new("reviewer-b-carjack-tram-punch");
        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _pf) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (_car, car_frame) =
            spawn_dummy_actor(&mut session, scene, 4, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (tram_actor, _tram_frame) =
            spawn_dummy_actor(&mut session, scene, 8, [0.0, 0.0, 20.0], [0.0, 0.0, -1.0]);
        session.game_inline.set_player(Some(player));

        // 1. Moving tram runtime drive_speed populates DynamicObstacleObb.vel_xz!
        {
            let world = &mut session.loader.as_mut().unwrap().content.actors.world;
            let rt = world
                .railway_mut(tram_actor)
                .unwrap()
                .init_runtime_from_loaded();
            rt.drive_speed = 9.5;
        }
        let obbs = session.collect_dynamic_obstacle_obbs();
        let tram_obb = obbs
            .iter()
            .find(|o| o.id == tram_actor.identity())
            .expect("moving tram OBB");
        assert!(
            (tram_obb.vel_xz[1] - (-9.5)).abs() < 1e-3,
            "tram DynamicObstacleObb.vel_xz must reflect drive_speed * forward dir: {:?}",
            tram_obb.vel_xz
        );

        // 2. restore_carjacked_drivers restores orig_parent, orig_local_pos, orig_local_rot, and driver_out=false!
        let driver_frame = session.arena.create_dummy_frame().unwrap();
        let orig_rot = SQuat::try_make_axis_angle_reduced([0.0, 1.0, 0.0], 0.45).unwrap();
        session
            .arena
            .link_frame(driver_frame, Some(car_frame), 0)
            .unwrap();
        session
            .arena
            .set_frame_position(driver_frame, [0.35, 0.8, 0.1])
            .unwrap();
        session
            .arena
            .graph
            .assign_rotation(driver_frame, orig_rot)
            .unwrap();
        session.arena.update_frame(driver_frame).unwrap();
        session.traffic_car_statics.v_elems_external.push(
            crate::traffic_car_actor::TrafficCarElement {
                driver_model: Some(driver_frame),
                driver_out: true,
                ..crate::traffic_car_actor::TrafficCarElement::default()
            },
        );
        let primary_sector = session.arena.scene_primary_sector(scene).unwrap().frame();
        session
            .arena
            .link_frame(driver_frame, Some(primary_sector), 0)
            .unwrap();
        session
            .arena
            .set_frame_position(driver_frame, [-2.5, 0.0, 0.0])
            .unwrap();
        session
            .gameplay_tick
            .carjacked_drivers
            .push(CarjackedDriverState {
                pool_index: 0,
                frame: driver_frame,
                orig_parent: Some(car_frame),
                orig_local_pos: [0.35, 0.8, 0.1],
                orig_local_rot: orig_rot,
                pos: [-2.5, 0.0, 0.0],
                flee_dir: [-1.0, 0.0],
                panic_remaining_ms: 1000,
            });
        session.restore_carjacked_drivers();
        assert_eq!(
            session.arena.links(driver_frame).unwrap().parent,
            Some(car_frame)
        );
        assert_eq!(
            session.arena.frame_local_position(driver_frame).unwrap(),
            [0.35, 0.8, 0.1]
        );
        let restored_rot = session.arena.graph.frame_rotation(driver_frame).unwrap();
        for (a, b) in restored_rot.wxyz.iter().zip(orig_rot.wxyz.iter()) {
            assert!(
                (a - b).abs() < 1e-5,
                "restored rotation mismatch: {restored_rot:?} vs {orig_rot:?}"
            );
        }
        assert!(!session.traffic_car_statics.v_elems_external[0].driver_out);
        session.traffic_car_statics.v_elems_external.clear();
        session.arena.link_frame(driver_frame, None, 0).unwrap();
        session.arena.release(driver_frame).unwrap();

        // 3. Unarmed punch rejects pedestrian behind static wall & pedestrian on high overpass (|dy| > 2.2m)!
        let mut tris = Vec::new();
        tris.extend(m61c_quad(
            [-20.0, 0.0, -20.0],
            [-20.0, 0.0, 20.0],
            [20.0, 0.0, 20.0],
            [20.0, 0.0, -20.0],
            [0.0, 1.0, 0.0],
            0,
        ));
        tris.extend(m61c_quad(
            [-3.0, 0.0, 0.9],
            [-3.0, 3.0, 0.9],
            [3.0, 3.0, 0.9],
            [3.0, 0.0, 0.9],
            [0.0, 0.0, -1.0],
            0,
        ));
        session.collision = build_m61c_klz_collision(&tris);
        session.gameplay_tick.weapons.holstered = true;
        // Register a wall-occluded pedestrian at z = 1.5 and an overpass pedestrian at z = -1.5, y = 4.0.
        let wall_ped = session.arena.create_dummy_frame().unwrap();
        let high_ped = session.arena.create_dummy_frame().unwrap();
        session.gameplay_tick.city_tick.pedestrians.push(
            crate::session_city_tick::ActivePedestrianState {
                generator: player,
                element_index: 0,
                frame: wall_ped,
                origin: [0.0, 0.0, 1.5],
                waypoints: Vec::new(),
                waypoint_idx: 0,
                pos: [0.0, 0.0, 1.5],
                yaw: 0.0,
                speed_mps: 0.0,
                is_walking_anim: false,
                defeated: false,
                hit_anim_ms: 0,
            },
        );
        session.gameplay_tick.city_tick.pedestrians.push(
            crate::session_city_tick::ActivePedestrianState {
                generator: player,
                element_index: 1,
                frame: high_ped,
                origin: [0.0, 4.0, -1.5],
                waypoints: Vec::new(),
                waypoint_idx: 0,
                pos: [0.0, 4.0, -1.5],
                yaw: 0.0,
                speed_mps: 0.0,
                is_walking_anim: false,
                defeated: false,
                hit_anim_ms: 0,
            },
        );
        // Punch facing +Z toward wall_ped -> blocked by z = 0.9 static wall!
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
        assert_eq!(
            session.gameplay_tick.combat.hits_landed, 0,
            "unarmed punch must NOT hit pedestrian through static wall"
        );
        // Punch facing -Z toward high_ped at y = 4.0 (|dy| = 4.0 > 2.2m) -> rejected!
        session.gameplay_tick.player_yaw = std::f32::consts::PI;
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
        assert_eq!(
            session.gameplay_tick.combat.hits_landed, 0,
            "unarmed punch must NOT hit pedestrian with |dy| > 2.2m"
        );
        session.gameplay_tick.city_tick.pedestrians.clear();
        session.arena.release(wall_ped).unwrap();
        session.arena.release(high_ped).unwrap();

        // 4. Wall collision damps vehicle_drive.lateral_slip_mps against impact_normal_xz!
        let mut wall_right_tris = Vec::new();
        wall_right_tris.extend(m61c_quad(
            [-20.0, 0.0, -20.0],
            [-20.0, 0.0, 20.0],
            [20.0, 0.0, 20.0],
            [20.0, 0.0, -20.0],
            [0.0, 1.0, 0.0],
            0,
        ));
        wall_right_tris.extend(m61c_quad(
            [1.0, 0.0, -10.0],
            [1.0, 3.0, -10.0],
            [1.0, 3.0, 10.0],
            [1.0, 0.0, 10.0],
            [-1.0, 0.0, 0.0],
            0,
        ));
        session.collision = build_m61c_klz_collision(&wall_right_tris);
        session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    enter_exit_car_pressed: true,
                    ..GameplayInputState::default()
                },
            )
            .unwrap();
        assert!(session.gameplay_tick.in_car.is_some());
        session.gameplay_tick.player_yaw = 0.0;
        session.gameplay_tick.vehicle_drive.speed_mps = 4.0;
        session.gameplay_tick.vehicle_drive.lateral_slip_mps = 12.0;
        session
            .tick_gameplay(50, &GameplayInputState::default())
            .unwrap();
        assert!(
            session.gameplay_tick.vehicle_drive.lateral_slip_mps.abs() < 3.0,
            "drifting sideways into x = 1.0 wall must damp lateral_slip_mps strongly, got {}",
            session.gameplay_tick.vehicle_drive.lateral_slip_mps
        );

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}
