use super::*;

#[test]
fn change_weapon_anim_names_cover_how_and_stance() {
    // Working names: no RVA claimed (inline switch, C_human.cpp:6021-6040).
    assert_eq!(
        change_weapon_anim_name(HUMAN_WEAPON_ON_OFF, false),
        Some("gun stoj on off.i3d")
    );
    assert_eq!(
        change_weapon_anim_name(HUMAN_WEAPON_ON_OFF, true),
        Some("gun drep on off.i3d")
    );
    assert_eq!(
        change_weapon_anim_name(HUMAN_WEAPON_THROW_AWAY, false),
        Some("gun stoj zahozeni.i3d")
    );
    assert_eq!(
        change_weapon_anim_name(HUMAN_WEAPON_THROW_AWAY, true),
        Some("gun drep zahozeni.i3d")
    );
    assert_eq!(change_weapon_anim_name(2, false), None);
    assert_eq!(change_weapon_anim_name(-1, true), None);
}

#[test]
fn change_weapon_latch_reset_clears_deterministic_words() {
    // Working name: no RVA claimed (inline clears, C_human.cpp:5992-6013).
    let reset = change_weapon_latch_reset();
    assert!(reset.changing);
    assert!(!reset.aimed);
    assert!(!reset.fire_held);
    assert!(!reset.throw_swung);
    assert!(!reset.reloading);
    assert!(!reset.reload_forced);
    assert!(!reset.loading_shells);
    assert!(!reset.reload_effects);
    assert_eq!(reset.strike_anim_time, -1);
    assert_eq!(reset.fire_step, 0);
    assert_eq!(reset.fire_time, 0);
}

#[test]
fn reload_latch_select_claims_forced_and_shell_gates() {
    // Working name: no RVA claimed (inline writes, C_human.cpp:7539-7549).
    let plain = reload_latch_select(false, false, false);
    assert!(plain.reload_forced);
    assert!(plain.reload_effects);
    assert!(!plain.loading_shells);
    assert!(!plain.weapon_displaced);
    let shell = reload_latch_select(true, true, false);
    assert!(shell.loading_shells);
    assert!(!shell.weapon_displaced);
    let displaced = reload_latch_select(true, true, true);
    assert!(displaced.loading_shells);
    assert!(displaced.weapon_displaced);
    assert!(!reload_latch_select(true, false, true).loading_shells);
    assert!(!reload_latch_select(false, true, true).loading_shells);
}

#[test]
fn strike_index_advances_within_window_and_wraps() {
    // Working name: no RVA claimed (inline update, C_human.cpp:7015-7022).
    assert_eq!(shoot_strike_index_next(0, 0), 1);
    assert_eq!(shoot_strike_index_next(2, 1199), 3);
    assert_eq!(shoot_strike_index_next(3, 0), 0);
    assert_eq!(shoot_strike_index_next(1, 1200), 0);
    assert_eq!(shoot_strike_index_next(3, 5000), 0);
    assert_eq!(shoot_strike_index_next(-1, 0), 0);
}

#[test]
fn backswing_gate_needs_bat_and_fresh_strike() {
    // Working name: no RVA claimed (inline gate, C_human.cpp:7025-7037).
    assert!(shoot_backswing_gate(true, false, 201));
    assert!(!shoot_backswing_gate(true, false, 200));
    assert!(!shoot_backswing_gate(true, true, 500));
    assert!(!shoot_backswing_gate(false, false, 500));
    assert!(!shoot_backswing_gate(true, false, 0));
}

#[test]
fn throw_hold_clamps_between_release_and_cap() {
    // Working name: no RVA claimed (inline window, C_human.cpp:7053-7056).
    assert_eq!(throw_hold_clamp(0), None);
    assert_eq!(throw_hold_clamp(400), None);
    assert_eq!(throw_hold_clamp(401), Some(401));
    assert_eq!(throw_hold_clamp(2000), Some(2000));
    assert_eq!(throw_hold_clamp(5000), Some(2000));
}

#[test]
fn holster_model_change_tracks_item_id() {
    // Working name: no RVA claimed (inline compare, C_human.cpp:7563-7565).
    assert!(!holster_needs_model_change(7, 7));
    assert!(holster_needs_model_change(7, 8));
    assert!(holster_needs_model_change(0, 1));
}

#[test]
fn drop_out_guard_needs_hands_and_items() {
    // Working name: no RVA claimed (inline guard, C_human.cpp:6148-6151).
    assert!(drop_out_items_gate(true, true, 1));
    assert!(!drop_out_items_gate(false, true, 1));
    assert!(!drop_out_items_gate(true, false, 1));
    assert!(!drop_out_items_gate(true, true, 0));
}

#[test]
fn jump_anim_select_covers_run_stance_strafe_and_miss() {
    // Working name: no RVA claimed (inline branch, C_human.cpp:7650-7710).
    assert_eq!(
        jump_anim_select(ANIM_RUN1, WEAPON_KIND_PISTOL, false),
        JumpAnimSelect::RunClimbAttempt
    );
    assert_eq!(
        jump_anim_select(ANIM_RUN1, WEAPON_KIND_PISTOL, true),
        JumpAnimSelect::NoJump
    );
    assert_eq!(
        jump_anim_select(ANIM_WALK1, WEAPON_KIND_FISTS, false),
        JumpAnimSelect::StanceClimbAttempt
    );
    assert_eq!(
        jump_anim_select(ANIM_BREATH01C, WEAPON_KIND_FISTS, false),
        JumpAnimSelect::StanceClimbAttempt
    );
    assert_eq!(
        jump_anim_select(ANIM_WALK1, WEAPON_KIND_FISTS, true),
        JumpAnimSelect::NoJump
    );
    assert_eq!(
        jump_anim_select(ANIM_STRAFL1, WEAPON_KIND_PISTOL, false),
        JumpAnimSelect::LeftStrafe {
            anim_id: ANIM_JUMPL1,
            ff_direction: core::f32::consts::PI / 2.0,
        }
    );
    assert_eq!(
        jump_anim_select(ANIM_STRAFRL1, WEAPON_KIND_SMG, false),
        JumpAnimSelect::LeftStrafe {
            anim_id: ANIM_JUMPL3,
            ff_direction: core::f32::consts::PI / 2.0,
        }
    );
    assert_eq!(
        jump_anim_select(ANIM_STRAFR1, WEAPON_KIND_RIFLE, false),
        JumpAnimSelect::RightStrafe {
            anim_id: ANIM_JUMPR3,
            ff_direction: core::f32::consts::PI * 3.0 / 2.0,
        }
    );
    assert_eq!(
        jump_anim_select(ANIM_STRAFRR1, WEAPON_KIND_FISTS, true),
        JumpAnimSelect::RightStrafe {
            anim_id: ANIM_JUMPR1,
            ff_direction: core::f32::consts::PI * 3.0 / 2.0,
        }
    );
    assert_eq!(
        jump_anim_select(ANIM_JUMP1, WEAPON_KIND_PISTOL, false),
        JumpAnimSelect::NoJump
    );
    assert_eq!(
        jump_anim_select(0x7f, WEAPON_KIND_PISTOL, false),
        JumpAnimSelect::NoJump
    );
}

#[test]
fn climb_reach_select_threshold_at_half_metre() {
    // Working name: no RVA claimed (inline select, C_human.cpp:7818-7819).
    assert_eq!(climb_reach_select(0.0), 1.0);
    assert_eq!(climb_reach_select(0.49), 1.0);
    assert_eq!(climb_reach_select(0.5), 1.25);
    assert_eq!(climb_reach_select(1.0), 2.5);
}

#[test]
fn climb_anim_select_splits_at_zero_point_eight() {
    // Working name: no RVA claimed (inline select, C_human.cpp:7820-7826).
    assert_eq!(
        climb_anim_select(0.5),
        ClimbAnimSelect {
            anim_id: ANIM_NA_BEDNU_06M,
            scale: 0.5 / 0.6,
        }
    );
    assert_eq!(
        climb_anim_select(0.79),
        ClimbAnimSelect {
            anim_id: ANIM_NA_BEDNU_06M,
            scale: 0.79 / 0.6,
        }
    );
    assert_eq!(
        climb_anim_select(0.8),
        ClimbAnimSelect {
            anim_id: ANIM_NA_BEDNU_1M,
            scale: 0.8,
        }
    );
    assert_eq!(
        climb_anim_select(1.1),
        ClimbAnimSelect {
            anim_id: ANIM_NA_BEDNU_1M,
            scale: 1.1,
        }
    );
}

#[test]
fn climb_seat_scale_dead_zone_and_ratio() {
    // Working name: no RVA claimed (inline ratio, C_human.cpp:6653-6661).
    assert_eq!(climb_seat_scale(2.0, 0.05), 1.0);
    assert_eq!(climb_seat_scale(2.0, -0.1), 1.0);
    assert_eq!(climb_seat_scale(1.5, 0.5), 3.0);
    assert_eq!(climb_seat_scale(-1.5, 0.5), 3.0);
}

#[test]
fn climb_changed_reset_gates_on_animation_change() {
    // Working name: no RVA claimed (inline clears, C_human.cpp:7827-7843).
    assert_eq!(climb_changed_reset(3, 3), None);
    let words = climb_changed_reset(3, 4).expect("changed anim stages words");
    assert!(!words.throw_swung);
    assert_eq!(words.idle_time, -1);
    assert_eq!(words.breath_time, -1);
    assert_eq!(words.velocity_ramp, 0.0);
    assert_eq!(words.last_velocity, [0.0; 3]);
    assert_eq!(words.velocity, [0.0; 3]);
}

#[test]
fn shoot_press_gun_words_cover_both_aim_arms() {
    // Working name: no RVA claimed (inline writes, C_human.cpp:6979-6986).
    let fresh = shoot_press_gun_words(false, Some([1.0, 2.0, 3.0]));
    assert!(fresh.fire_held);
    assert_eq!(fresh.aim_table, Some(FireActionTable::Aimed));
    assert_eq!(fresh.fire_step, Some(0));
    assert_eq!(fresh.throw_dir, Some([1.0, 2.0, 3.0]));
    let held = shoot_press_gun_words(true, None);
    assert!(held.fire_held);
    assert_eq!(held.aim_table, None);
    assert_eq!(held.fire_step, None);
    assert_eq!(held.throw_dir, None);
}

#[test]
fn shoot_press_thrown_words_latch_first_swing() {
    // Working name: no RVA claimed (inline writes, C_human.cpp:6991-7003).
    assert_eq!(
        shoot_press_thrown_words(false, 1200),
        ShootThrownPress {
            throw_time: Some(1200),
            throw_swung: true,
        }
    );
    assert_eq!(
        shoot_press_thrown_words(true, 1200),
        ShootThrownPress {
            throw_time: None,
            throw_swung: true,
        }
    );
}

#[test]
fn shoot_release_thrown_program_covers_idle_cancel_and_strike() {
    // Working name: no RVA claimed (inline branch, C_human.cpp:7049-7065).
    assert_eq!(
        shoot_release_thrown_program(false, 1000),
        ShootThrownRelease::Idle
    );
    assert_eq!(
        shoot_release_thrown_program(true, 400),
        ShootThrownRelease::CancelSwing
    );
    assert_eq!(
        shoot_release_thrown_program(true, 1000),
        ShootThrownRelease::ThrowStrike {
            clamped_dt_ms: 1000,
        }
    );
    assert_eq!(
        shoot_release_thrown_program(true, 5000),
        ShootThrownRelease::ThrowStrike {
            clamped_dt_ms: 2000,
        }
    );
}

#[test]
fn throw_force_scale_matches_native_factor() {
    // Working name: no RVA claimed (inline scale, C_human.cpp:7054-7058).
    assert_eq!(throw_force_scale(1000, 2.0), 1000.0 * 0.015 * 2.0);
    assert_eq!(throw_force_scale(0, 5.0), 0.0);
    assert_eq!(throw_force_scale(2000, 0.0), 0.0);
}

#[test]
fn holster_model_program_covers_all_branches() {
    // Working name: no RVA claimed (inline branch, C_human.cpp:7565-7576).
    assert_eq!(
        holster_model_program(false, 0, false),
        HolsterModelProgram {
            model: HolsterModelStep::Idle,
            drop_out: false,
        }
    );
    assert_eq!(
        holster_model_program(true, 2, true),
        HolsterModelProgram {
            model: HolsterModelStep::SkipDecrementAndModel,
            drop_out: true,
        }
    );
    assert_eq!(
        holster_model_program(true, 0, false),
        HolsterModelProgram {
            model: HolsterModelStep::ChangeWeapon,
            drop_out: false,
        }
    );
}

#[test]
fn grenade_throw_words_latch_time_and_animation() {
    // Working name: no RVA claimed (inline writes, C_human.cpp:7174-7181).
    assert_eq!(
        grenade_throw_words(4321),
        GrenadeThrowWords {
            throw_swung: false,
            next_anim_id: ANIM_HOD_VRCHEM_HOD,
            last_fire_time: 4321,
        }
    );
}

#[test]
fn weapon_drop_throw_away_needs_item_and_drop() {
    // Working name: no RVA claimed (inline chain, C_human.cpp:7593-7604).
    assert!(weapon_drop_throw_away(true, true));
    assert!(!weapon_drop_throw_away(false, true));
    assert!(!weapon_drop_throw_away(true, false));
    assert!(!weapon_drop_throw_away(false, false));
}

#[test]
fn strike_cheat_refusal_spares_player_and_friend() {
    // Working name: no RVA claimed (inline gates, C_human.cpp:7221-7227
    // and :7244-7250).
    assert!(!strike_cheat_refusal(false, true, true));
    assert!(!strike_cheat_refusal(true, false, false));
    assert!(strike_cheat_refusal(true, true, false));
    assert!(strike_cheat_refusal(true, false, true));
}

#[test]
fn change_weapon_fire_select_swaps_to_on_off() {
    // Working name: no RVA claimed (inline swap, C_human.cpp:6017-6019).
    assert_eq!(change_weapon_fire_select(), (FireActionTable::OnOff, 0));
}

#[test]
fn melee_press_gate_needs_open_seat_and_idle_strike() {
    // Working name: no RVA claimed (inline gate, C_human.cpp:7010).
    assert!(shoot_melee_press_gate(false, -1));
    assert!(!shoot_melee_press_gate(true, -1));
    assert!(!shoot_melee_press_gate(false, 0));
    assert!(!shoot_melee_press_gate(true, 100));
}

#[test]
fn fists_release_selects_direct_or_combo_arm() {
    // Working name: no RVA claimed (inline branch, C_human.cpp:7072).
    assert!(fists_release_continues(0, 0, HUMAN_ACTION_STAND));
    assert!(fists_release_continues(500, 2, HUMAN_ACTION_STAND));
    assert!(!fists_release_continues(501, 0, HUMAN_ACTION_STAND));
    assert!(fists_release_continues(100, 3, HUMAN_ACTION_WALK));
    assert!(!fists_release_continues(100, 3, HUMAN_ACTION_STAND));
}

#[test]
fn fists_stand_anim_adds_index_to_direct_base() {
    // Working name: no RVA claimed (inline add, C_human.cpp:7076).
    assert_eq!(fists_stand_strike_anim(0), ANIM_BOJ_BOX_L_DIRECT);
    assert_eq!(fists_stand_strike_anim(2), ANIM_BOJ_BOX_L_DIRECT + 2);
    assert_eq!(fists_stand_strike_anim(-1), ANIM_BOJ_BOX_L_DIRECT - 1);
}

#[test]
fn knife_release_selects_bod_or_kombo_arm() {
    // Working name: no RVA claimed (inline branch, C_human.cpp:7112).
    assert!(knife_release_continues(0, 0));
    assert!(knife_release_continues(500, 2));
    assert!(!knife_release_continues(501, 0));
    assert!(!knife_release_continues(100, 3));
}

#[test]
fn knife_stand_anim_adds_index_to_bod_base() {
    // Working name: no RVA claimed (inline add, C_human.cpp:7116).
    assert_eq!(knife_stand_strike_anim(0), ANIM_BOJ_NUZ_BOD);
    assert_eq!(knife_stand_strike_anim(1), ANIM_BOJ_NUZ_BOD + 1);
}

#[test]
fn bat_release_selects_left_or_right_arm() {
    // Working name: no RVA claimed (inline branch, C_human.cpp:7138).
    assert!(bat_release_continues(0, 0));
    assert!(bat_release_continues(500, 3 - 1));
    assert!(!bat_release_continues(501, 0));
    assert!(!bat_release_continues(0, 3));
}

#[test]
fn bat_stand_anim_adds_index_to_left_base() {
    // Working name: no RVA claimed (inline add, C_human.cpp:7142).
    assert_eq!(bat_stand_strike_anim(0), ANIM_BOJ_BASB_Z_LH);
    assert_eq!(bat_stand_strike_anim(3), ANIM_BOJ_BASB_Z_LH + 3);
}

#[test]
fn strike_damage_subtracts_tenfold_strength() {
    // Working name: no RVA claimed (inline expr, C_human.cpp:7232/:7255).
    assert_eq!(strike_energy_after(100.0, 2.0), 80.0);
    assert_eq!(strike_energy_after(0.0, 0.0), 0.0);
    assert_eq!(strike_energy_after(50.0, 0.5), 45.0);
}

#[test]
fn strike_target_gate_needs_presence_and_readiness() {
    // Working name: no RVA claimed (inline gates, C_human.cpp:7216-7219).
    assert!(strike_target_gate(true, true));
    assert!(!strike_target_gate(false, true));
    assert!(!strike_target_gate(true, false));
    assert!(!strike_target_gate(false, false));
}

#[test]
fn shock_start_variant_clamp_matches_native_bounds() {
    // Working name: no RVA claimed (inline clamp, C_human.cpp:8112-8115).
    assert_eq!(shock_start_variant_clamp(-5), 0);
    assert_eq!(shock_start_variant_clamp(0), 0);
    assert_eq!(shock_start_variant_clamp(3), 3);
    assert_eq!(shock_start_variant_clamp(9), 3);
}

#[test]
fn shock_down_variant_clamp_matches_native_bounds() {
    // Working name: no RVA claimed (inline clamp, C_human.cpp:8125-8128).
    assert_eq!(shock_down_variant_clamp(-1), 0);
    assert_eq!(shock_down_variant_clamp(2), 2);
    assert_eq!(shock_down_variant_clamp(3), 2);
}

#[test]
fn box_pickup_latch_clears_throw_reload_and_hold() {
    // Working name: no RVA claimed (inline clears, C_human.cpp:8570-8577).
    assert_eq!(
        box_pickup_latch_reset(),
        BoxPickupLatchReset {
            throw_swung: false,
            reload_effects: false,
            fire_held: false,
        }
    );
}

#[test]
fn dead_body_pickup_words_stage_time_anim_and_latches() {
    // Working name: no RVA claimed (inline writes, C_human.cpp:8754-8755
    // and :8821-8828).
    assert_eq!(
        dead_body_pickup_words(),
        DeadBodyPickupWords {
            dead_body_time: -1,
            next_anim_id: ANIM_NOSENI_MRTVOLY_TOM_NAHOZENI,
            throw_swung: false,
            reload_effects: false,
            fire_held: false,
        }
    );
}

#[test]
fn box_put_down_restores_fourteen_base_slots() {
    // Working name: no RVA claimed (inline restores, C_human.cpp:8476-8502).
    let bases = box_put_down_anim_bases();
    assert_eq!(bases.len(), 14);
    assert_eq!(bases[0], "breath01a.i3d");
    assert_eq!(bases[4], "walk1.i3d");
    assert_eq!(bases[13], "backR1.i3d");
}

#[test]
fn net_direct_empty_runs_without_state() {
    // Working name: no RVA claimed (linker-folded empty, C_human.h:509-510
    // into 0x4ab130, whose RVA 0xab130 the frozen ledger already retains).
    HumanState::net_direct_empty();
}

#[test]
fn universal_use_empty_runs_without_state() {
    // Working name: no RVA claimed (empty on the PC, C_human.h:594-595 and
    // C_human.cpp:10078-10081, folded into 0x4aabe0, whose RVA 0xaabe0 the
    // frozen ledger already retains).
    HumanState::universal_use_empty();
}

#[test]
fn box_pickup_anim_pairs_map_bases_to_bedna() {
    // Working names: no RVA claimed (inline pairs, C_human.cpp:8529-8563).
    let pairs = box_pickup_anim_pairs();
    assert_eq!(pairs.len(), 14);
    assert_eq!(pairs[0], ("breath01a.i3d", "BednaStativ.i3d"));
    assert_eq!(pairs[4], ("walk1.i3d", "BednaWalk.i3d"));
    assert_eq!(pairs[13], ("backR1.i3d", "BednaBackR.i3d"));
}

#[test]
fn box_carry_invalid_actions_lists_eight_ids() {
    // Working names: no RVA claimed (tools.h:51-58).
    let actions = box_carry_invalid_actions();
    assert_eq!(actions.len(), 8);
    assert_eq!(actions[0], 0x7d3);
    assert_eq!(actions[4], 0x7da);
    assert_eq!(actions[7], 0x7df);
}

#[test]
fn box_put_down_latch_clears_anim_and_shows_models() {
    // Working names: no RVA claimed (inline words, C_human.cpp:8503-8517).
    let words = box_put_down_latch_reset();
    assert_eq!(
        words,
        BoxPutDownLatchReset {
            anim_id: 0,
            weapon_models_on: true,
        }
    );
}

#[test]
fn box_cancel_destination_pick_splits_on_farther() {
    // Working name: no RVA claimed (inline compare, C_human.cpp:8634-8643).
    assert_eq!(
        box_cancel_destination_pick(true),
        BoxCancelDestination::AdvanceNextDest
    );
    assert_eq!(
        box_cancel_destination_pick(false),
        BoxCancelDestination::RestoreAndRecompile
    );
}

#[test]
fn dead_body_pickup_anim_pairs_map_bases_to_tom() {
    // Working names: no RVA claimed (inline pairs, C_human.cpp:8764-8798).
    let pairs = dead_body_pickup_anim_pairs();
    assert_eq!(pairs.len(), 14);
    assert_eq!(pairs[0], ("breath01a.i3d", "NoseniMrtvolyTomStat.I3D"));
    assert_eq!(pairs[4], ("walk1.i3d", "NoseniMrtvolyTomWalk.I3D"));
    assert_eq!(pairs[13], ("backR1.i3d", "NoseniMrtvolyTomBackR.I3D"));
}

#[test]
fn dead_body_pickup_sound_gate_needs_high_sounds_nearby() {
    use crate::mission_options::OPTION_MEDIUM;
    // Working name: no RVA claimed (inline gate, C_human.cpp:8807).
    assert!(dead_body_pickup_sound_gate(OPTION_HIGH, 399.0));
    assert!(!dead_body_pickup_sound_gate(OPTION_HIGH, 400.0));
    assert!(!dead_body_pickup_sound_gate(OPTION_MEDIUM, 0.0));
}

#[test]
fn jump_changed_words_clear_throw_idle_breath_and_effects() {
    // Working name: no RVA claimed (inline clears, C_human.cpp:7712-7719).
    assert_eq!(
        jump_changed_words(),
        JumpChangedWords {
            throw_swung: false,
            idle_time: -1,
            breath_time: -1,
            reload_effects: false,
        }
    );
}

#[test]
fn jump_run_words_flag_left_and_stage_takeoff() {
    // Working name: no RVA claimed (inline writes, C_human.cpp:7655-7662).
    assert_eq!(
        jump_run_words(100, 300),
        JumpRunWords {
            anim_left: true,
            velocity_y: 6.0,
        }
    );
    assert_eq!(
        jump_run_words(150, 300),
        JumpRunWords {
            anim_left: false,
            velocity_y: 6.0,
        }
    );
}

#[test]
fn climb_wall_height_gate_splits_at_point_three_and_one_one() {
    // Working name: no RVA claimed (inline refuses, C_human.cpp:7787-7790).
    assert!(climb_wall_height_gate(0.3));
    assert!(climb_wall_height_gate(1.1));
    assert!(!climb_wall_height_gate(0.29));
    assert!(!climb_wall_height_gate(1.11));
}

#[test]
fn climb_car_anim_base_ors_seat_parity_with_prelez() {
    // Working names: no RVA claimed (inline OR, C_human.cpp:6644:
    // `seat & 1 | ANIM_AUTO_PRELEZ_L_TO_R`, & binds tighter than |).
    assert_eq!(climb_car_anim_base(0), 0x130);
    assert_eq!(climb_car_anim_base(1), 0x131);
    assert_eq!(climb_car_anim_base(2), 0x130);
    assert_eq!(climb_car_anim_base(3), 0x131);
}

#[test]
fn climb_car_weapon_model_gate_matches_kind_and_seat() {
    // Working names: no RVA claimed (inline gates, C_human.cpp:6667-6669).
    assert!(climb_car_weapon_model_gate(WEAPON_KIND_RIFLE, 3));
    assert!(climb_car_weapon_model_gate(WEAPON_KIND_SMG, 2));
    assert!(climb_car_weapon_model_gate(WEAPON_KIND_PISTOL, 0));
    assert!(!climb_car_weapon_model_gate(WEAPON_KIND_PISTOL, 1));
    assert!(!climb_car_weapon_model_gate(WEAPON_KIND_FISTS, 0));
}

#[test]
fn shoot_is_melee_kind_admits_four_strike_kinds() {
    // Working names: no RVA claimed (inline cases, C_human.cpp:7006-7009).
    assert!(shoot_is_melee_kind(WEAPON_KIND_FISTS));
    assert!(shoot_is_melee_kind(WEAPON_KIND_KNUCKLEDUSTER));
    assert!(shoot_is_melee_kind(WEAPON_KIND_KNIFE));
    assert!(shoot_is_melee_kind(WEAPON_KIND_BAT));
    assert!(!shoot_is_melee_kind(WEAPON_KIND_PISTOL));
    assert!(!shoot_is_melee_kind(WEAPON_KIND_RIFLE));
    assert!(!shoot_is_melee_kind(WEAPON_KIND_SMG));
    assert!(!shoot_is_melee_kind(WEAPON_KIND_THROWN));
}

#[test]
fn shoot_release_clears_fire_except_for_thrown() {
    // Working names: no RVA claimed (inline switch, C_human.cpp:7043-7159).
    assert!(shoot_release_clears_fire(WEAPON_KIND_PISTOL));
    assert!(shoot_release_clears_fire(WEAPON_KIND_RIFLE));
    assert!(shoot_release_clears_fire(WEAPON_KIND_SMG));
    assert!(shoot_release_clears_fire(WEAPON_KIND_FISTS));
    assert!(shoot_release_clears_fire(WEAPON_KIND_KNIFE));
    assert!(shoot_release_clears_fire(WEAPON_KIND_BAT));
    assert!(!shoot_release_clears_fire(WEAPON_KIND_THROWN));
}
