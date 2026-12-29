use super::*;

#[test]
fn change_weapon_rva_17f550_selects_entry_arm() {
    // GAME 0x57f550 (RVA 0x17f550).
    assert_eq!(
        change_weapon_entry(false, true),
        ChangeWeaponEntry::AlreadyChanging
    );
    assert_eq!(
        change_weapon_entry(false, false),
        ChangeWeaponEntry::StartChange
    );
    assert_eq!(
        change_weapon_entry(true, false),
        ChangeWeaponEntry::DirectModel
    );
    assert_eq!(
        change_weapon_entry(true, true),
        ChangeWeaponEntry::DirectModel
    );
}

#[test]
fn reload_rva_185b40_guards_then_scans_to_reload() {
    // GAME 0x585b40 (RVA 0x185b40).
    let table = [(0, 100), (FIRE_ACTION_RELOAD, 200), (FIRE_ACTION_END, 0)];
    assert_eq!(
        reload_fire_plan(false, false, true, WEAPON_KIND_PISTOL, 3, &table, false),
        Some(ReloadFirePlan {
            step: 0,
            time: 100,
            shell_by_shell: false,
        })
    );
    assert_eq!(
        reload_fire_plan(false, false, true, WEAPON_KIND_SMG, 1, &table, true),
        Some(ReloadFirePlan {
            step: 0,
            time: 100,
            shell_by_shell: true,
        })
    );
    // Guards refuse.
    assert_eq!(
        reload_fire_plan(true, false, true, WEAPON_KIND_PISTOL, 3, &table, false),
        None
    );
    assert_eq!(
        reload_fire_plan(false, true, true, WEAPON_KIND_PISTOL, 3, &table, false),
        None
    );
    assert_eq!(
        reload_fire_plan(false, false, false, WEAPON_KIND_PISTOL, 3, &table, false),
        None
    );
    assert_eq!(
        reload_fire_plan(false, false, true, WEAPON_KIND_FISTS, 3, &table, false),
        None
    );
    assert_eq!(
        reload_fire_plan(false, false, true, 4, 3, &table, false),
        None
    );
    assert_eq!(
        reload_fire_plan(false, false, true, WEAPON_KIND_PISTOL, 0, &table, false),
        None
    );
    assert_eq!(
        reload_fire_plan(false, false, true, WEAPON_KIND_PISTOL, 3, &[], false),
        None
    );
    // Reload at step zero keeps step zero with zero time.
    let leading = [(FIRE_ACTION_RELOAD, 50), (FIRE_ACTION_END, 0)];
    assert_eq!(
        reload_fire_plan(false, false, true, WEAPON_KIND_PISTOL, 2, &leading, false),
        Some(ReloadFirePlan {
            step: 0,
            time: 0,
            shell_by_shell: false,
        })
    );
    // No reload step: the end index is kept with zero time.
    let plain = [(0, 100), (0, 150), (FIRE_ACTION_END, 0)];
    assert_eq!(
        reload_fire_plan(false, false, true, WEAPON_KIND_PISTOL, 2, &plain, false),
        Some(ReloadFirePlan {
            step: 2,
            time: 0,
            shell_by_shell: false,
        })
    );
}

#[test]
fn play_anim_rva_185e80_clears_words_and_passes_track() {
    // GAME 0x585e80 (RVA 0x185e80).
    let live = do_play_anim_leaf(7, 1234);
    assert_eq!(live.reset.idle_time, -1);
    assert_eq!(live.reset.breath_time, -1);
    assert_eq!(live.reset.velocity, [0.0, 0.0, 0.0]);
    assert_eq!(live.reset.velocity_ramp, 0.0);
    assert!(!live.reset.test_ground);
    assert_eq!(live.reset.fall, 0.0);
    assert!(!live.reset.throw_swung);
    assert_eq!(live.action, Some(HUMAN_ACTION_TRACK));
    assert_eq!(live.length, 1234);
    let kept = do_play_anim_leaf(-1, 9);
    assert_eq!(kept.action, None);
    assert_eq!(kept.length, 9);
}

#[test]
fn jump_rva_186190_refuses_carry_and_car() {
    // GAME 0x586190 (RVA 0x186190).
    assert!(jump_entry_gate(false, false, false));
    assert!(!jump_entry_gate(true, false, false));
    assert!(!jump_entry_gate(false, true, false));
    assert!(!jump_entry_gate(false, false, true));
}

#[test]
fn climb_rva_186400_refuses_carry() {
    // GAME 0x586400 (RVA 0x186400).
    assert!(climb_entry_gate(false, false));
    assert!(!climb_entry_gate(true, false));
    assert!(!climb_entry_gate(false, true));
}

#[test]
fn set_wait_anim_inline_select_stages_wait_past_250ms() {
    // Inline C_human::SetWaitAnim (mafia-re 113b5b6
    // game/actors/C_human.h:1158-1172, working name, no RVA): only a
    // length past 250 ms stages the wait words.
    assert_eq!(set_wait_anim_select(250), None);
    assert_eq!(set_wait_anim_select(0), None);
    assert_eq!(
        set_wait_anim_select(251),
        Some(WaitAnimWords {
            action_time: 1,
            last_velocity: [0.0, 0.0, 0.0],
            velocity_ramp: 0.0,
            action_state: HUMAN_ACTION_WAIT,
        })
    );
    assert_eq!(
        set_wait_anim_select(1000),
        Some(WaitAnimWords {
            action_time: 750,
            last_velocity: [0.0, 0.0, 0.0],
            velocity_ramp: 0.0,
            action_state: HUMAN_ACTION_WAIT,
        })
    );
    assert_eq!(HUMAN_ACTION_WAIT, 5);
}

#[test]
fn inline_strike_car_shot_stubs_pin_working_names() {
    // Inline C_human::SetFreeBoxingAnim, C_human::ShootingInCar and
    // C_human::TestShotCollision (mafia-re 113b5b6
    // game/actors/C_human.h:606-608 and :683-688, working names, no
    // RVA): explicit unsupported stubs while the animation-cache,
    // car/frame/shot and shot-skeleton owners stay DEFERRED.
    set_free_boxing_anim_unsupported();
    shooting_in_car_unsupported();
    test_shot_collision_unsupported();
}

#[test]
fn human_savegame_rva_16f9e0_sums_staged_words() {
    // GAME 0x56f9e0 (RVA 0x16f9e0) C_human::SaveGameGetSize (mafia-re
    // 113b5b6 game/actors/C_human.cpp:1417-1425): base + 0x17e human
    // words + staged car/using-car/inventory words.
    assert_eq!(human_savegame_size(13, 8, 8, 0), 13 + 0x17e + 16);
    assert_eq!(human_savegame_size(0, 0, 0, 0), 0x17e);
    assert_eq!(
        human_savegame_size(100, 9, 10, 11),
        100 + 0x17e + 9 + 10 + 11
    );
}

#[test]
fn side_jump_rva_187040_selects_base_and_side() {
    // GAME 0x587040 (RVA 0x187040).
    assert_eq!(
        side_jump_select(
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            0,
            false,
            false
        ),
        Some(ANIM_USKOK_LEFT_BACK)
    );
    assert_eq!(
        side_jump_select(
            [1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            0,
            false,
            false
        ),
        Some(ANIM_USKOK_RIGHT_FRONT)
    );
    assert_eq!(
        side_jump_select(
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            0,
            false,
            false
        ),
        Some(ANIM_USKOK_BACK_RIGHT)
    );
    assert_eq!(
        side_jump_select(
            [1.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            0,
            false,
            false
        ),
        Some(ANIM_USKOK_FRONT_LEFT)
    );
    // Line side below the track bumps the id by one.
    assert_eq!(
        side_jump_select(
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
            [0.0, 0.0, 0.0],
            0,
            false,
            false
        ),
        Some(ANIM_USKOK_LEFT_BACK + 1)
    );
    // Carry and in-flight ids refuse.
    assert_eq!(
        side_jump_select(
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            0,
            true,
            false
        ),
        None
    );
    assert_eq!(
        side_jump_select(
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            0,
            false,
            true
        ),
        None
    );
    assert_eq!(
        side_jump_select(
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            ANIM_USKOK_LEFT_BACK,
            false,
            false
        ),
        None
    );
}

#[test]
fn climb_seat_rva_181eb0_pairs_and_gates_occupancy() {
    // GAME 0x581eb0 (RVA 0x181eb0).
    assert_eq!(climb_seat_target(0, true, true, false), Some(1));
    assert_eq!(climb_seat_target(1, true, true, false), Some(0));
    assert_eq!(climb_seat_target(2, true, true, false), Some(3));
    assert_eq!(climb_seat_target(3, true, true, false), Some(2));
    assert_eq!(climb_seat_target(0, true, true, true), None);
    assert_eq!(climb_seat_target(0, false, true, false), None);
    assert_eq!(climb_seat_target(0, true, false, false), None);
    assert_eq!(climb_seat_target(-1, true, true, false), None);
}

#[test]
fn shoot_rva_183590_refuses_carry() {
    // GAME 0x583590 (RVA 0x183590).
    assert!(shoot_entry_gate(false, false));
    assert!(!shoot_entry_gate(true, false));
    assert!(!shoot_entry_gate(false, true));
}

#[test]
fn throw_grenade_rva_183f40_gates_ready_item_and_latches_dir() {
    // GAME 0x583f40 (RVA 0x183f40).
    let dir = [0.0, 1.0, 0.0];
    assert_eq!(throw_grenade_throw_dir(false, GAMEITEM_MOLOTOV, dir), None);
    assert_eq!(throw_grenade_throw_dir(true, 0, dir), None);
    assert_eq!(
        throw_grenade_throw_dir(true, GAMEITEM_MOLOTOV, dir),
        Some(dir)
    );
    assert_eq!(
        throw_grenade_throw_dir(true, GAMEITEM_GRENADE, dir),
        Some(dir)
    );
}

#[test]
fn fucking_box_rva_189140_gates_frame_carry_and_hand() {
    // GAME 0x589140 (RVA 0x189140).
    assert!(fucking_box_entry_gate(true, false, false, true));
    assert!(fucking_box_entry_gate(false, true, false, true));
    assert!(!fucking_box_entry_gate(true, false, true, true));
    assert!(!fucking_box_entry_gate(true, true, false, true));
    assert!(!fucking_box_entry_gate(false, false, false, true));
    assert!(!fucking_box_entry_gate(true, false, false, false));
}

#[test]
fn fucking_box_cancel_rva_189680_needs_box_and_hand() {
    // GAME 0x589680 (RVA 0x189680).
    assert!(fucking_box_cancel_entry_gate(true, true));
    assert!(!fucking_box_cancel_entry_gate(false, true));
    assert!(!fucking_box_cancel_entry_gate(true, false));
}

#[test]
fn dead_body_rva_189c20_gates_frame_carry_and_hand() {
    // GAME 0x589c20 (RVA 0x189c20).
    assert!(dead_body_entry_gate(true, false, false, true));
    assert!(dead_body_entry_gate(false, false, true, true));
    assert!(!dead_body_entry_gate(true, true, false, true));
    assert!(!dead_body_entry_gate(true, false, true, true));
    assert!(!dead_body_entry_gate(false, false, false, true));
    assert!(!dead_body_entry_gate(true, false, false, false));
}
