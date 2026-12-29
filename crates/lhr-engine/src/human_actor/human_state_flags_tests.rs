use super::*;
use crate::script_scheduler::ActorReferenceId;
fn seed() -> HumanSeed {
    HumanSeed {
        allocator_tag: 0xd7,
        animation_machine: HumanAnimationMachineSeed {
            untouched_word: 0xa5a5_a5a5,
        },
        previous_animation_code: 0,
        requested_animation_code: 0,
        human_type_mask: 0,
        current_properties: HumanProperties::from_record([0; 64]),
        target_e: None,
        target_n: None,
        base_frame: None,
        auxiliary: std::array::from_fn(|_| HumanAuxiliarySeed {
            untouched_word: 0xa5a5_a5a5,
            padding: [0xa5; 3],
            untouched_tail: [0xa5; 16],
        }),
    }
}
fn handoff() -> Option<HumanPersonAnimRequest> {
    Some(HumanPersonAnimRequest {
        blend: 0.0,
        stance: true,
        play_once: false,
    })
}
#[test]
// GAME 0x47b810 (RVA 0x7b810) C_human::IsReady (mafia-re 113b5b6
// game/actors/C_human.h:1147-1151): alive plus STAND/WALK/CAR without a
// blocking animation; dead, other actions and blocking refuse.
fn is_ready_rva_7b810_reads_alive_action_and_blocking() {
    let mut human = HumanState::construct(seed());
    assert!(!human.is_ready(false));
    human.set_alive(true);
    assert!(human.is_ready(false));
    assert!(!human.is_ready(true));
    human.action_state = HUMAN_ACTION_WALK;
    assert!(human.is_ready(false));
    human.action_state = HUMAN_ACTION_CAR;
    assert!(human.is_ready(false));
    human.action_state = HUMAN_ACTION_FALL;
    assert!(!human.is_ready(false));
    human.set_alive(false);
    assert!(!human.is_ready(false));
}
#[test]
// GAME 0x57a630 (RVA 0x17a630) C_human::GetAnimIDForDeath (mafia-re
// 113b5b6 game/actors/C_human.cpp:4723-4748): the crouch/head/range arms
// with the caller draws added verbatim.
fn death_anim_rva_17a630_selects_part_stance_and_range() {
    assert_eq!(
        HumanState::get_anim_id_for_death(HIT_PART_HEAD, false, true, 1, 0),
        0x89 + 2
    );
    assert_eq!(
        HumanState::get_anim_id_for_death(HIT_PART_HEAD, false, true, 0, 0),
        0x89
    );
    assert_eq!(
        HumanState::get_anim_id_for_death(HIT_PART_HEAD, false, false, 1, 0),
        0x8a + 1
    );
    assert_eq!(
        HumanState::get_anim_id_for_death(HIT_PART_HEAD, true, true, 1, 0),
        0x90 + 2
    );
    assert_eq!(
        HumanState::get_anim_id_for_death(HIT_PART_HEAD, true, false, 0, 0),
        0x91
    );
    assert_eq!(
        HumanState::get_anim_id_for_death(0, false, true, 1, 1),
        0x83 + 1
    );
    assert_eq!(
        HumanState::get_anim_id_for_death(0, true, false, 2, 0),
        0x8e + 2
    );
    assert_eq!(
        HumanState::get_anim_id_for_death(0, false, false, 0, 2),
        0x86 + 2
    );
}
#[test]
// GAME 0x58e270 (RVA 0x18e270) C_human::Can_Hit_FilterHumanType (mafia-re
// 113b5b6 game/actors/C_human.cpp:10083-10129): zero masks and
// out-of-table bit numbers admit; the table cells refuse as evidenced;
// the (1, 0) cell follows the caller anger verdict.
fn hit_filter_rva_18e270_applies_table_and_gates() {
    assert!(HumanState::can_hit_filter_human_type(0, 5, false));
    assert!(HumanState::can_hit_filter_human_type(5, 0, false));
    assert!(HumanState::can_hit_filter_human_type(2, 1, true));
    assert!(!HumanState::can_hit_filter_human_type(2, 1, false));
    assert!(HumanState::can_hit_filter_human_type(4, 8, false));
    assert!(!HumanState::can_hit_filter_human_type(8, 8, false));
    assert!(!HumanState::can_hit_filter_human_type(8, 16, false));
    assert!(HumanState::can_hit_filter_human_type(16, 2, false));
    assert!(HumanState::can_hit_filter_human_type(0x800, 1, false));
    assert!(HumanState::can_hit_filter_human_type(1, 0x800, false));
}
#[test]
// GAME 0x58b870 (RVA 0x18b870) C_human::ResetActions (mafia-re 113b5b6
// game/actors/C_human.cpp:9282-9300): crouch/aim/held-shot latches drop
// and the alive path re-arms the breath with the handoff; the dead path
// leaves the anim words alone and a blocked headroom keeps the crouch.
fn reset_actions_rva_18b870_drops_latches_and_rebreathes_alive() {
    let mut human = HumanState::construct(seed());
    human.set_alive(true);
    human.set_crouching(true);
    human.apply_do_aimed(true);
    human.set_fire_held(true);
    human.anim_id = 7;
    human.next_anim_id = 0x42;
    human.apply_reset_actions(true);
    assert!(!human.crouching());
    assert!(!human.aimed());
    assert!(!human.fire_held());
    assert_eq!(human.anim_id(), 0);
    assert_eq!(human.next_anim_id(), ANIM_BREATH01A);
    assert_eq!(human.person_anim_request(), handoff());
    let mut dead = HumanState::construct(seed());
    dead.anim_id = 7;
    dead.next_anim_id = 0x42;
    dead.apply_reset_actions(true);
    assert_eq!(dead.anim_id(), 7);
    assert_eq!(dead.next_anim_id(), 0x42);
    assert_eq!(dead.person_anim_request(), None);
    let mut low = HumanState::construct(seed());
    low.set_alive(true);
    low.set_crouching(true);
    low.apply_reset_actions(false);
    assert!(low.crouching());
}
#[test]
// GAME 0x58a790 (RVA 0x18a790) C_human::Can_Aimed (mafia-re 113b5b6
// game/actors/C_human.cpp:8911-8918): the probe verdict inverts.
fn can_aimed_rva_18a790_inverts_wall_probe() {
    assert!(HumanState::can_aimed(false));
    assert!(!HumanState::can_aimed(true));
}
#[test]
// Working-name seat default of C_human::Can_DropOutFromCar (mafia-re
// 113b5b6 game/actors/C_human.cpp:6328-6329; inlined, no RVA claimed):
// a negative request resolves to the staged seat latch.
fn can_drop_seat_default_working_name_resolves_negative() {
    assert_eq!(HumanState::can_drop_seat_default(-1, 2), 2);
    assert_eq!(HumanState::can_drop_seat_default(0, 2), 0);
    assert_eq!(HumanState::can_drop_seat_default(3, 2), 3);
}
#[test]
// Working-name strength gate of C_human::Can_SpecialStroke (mafia-re
// 113b5b6 game/actors/C_human.cpp:7199; inlined, no RVA claimed):
// energy above ten times strength admits.
fn special_stroke_strength_gate_working_name_scales_tenfold() {
    assert!(HumanState::special_stroke_strength_gate(2.0, 21.0));
    assert!(!HumanState::special_stroke_strength_gate(2.0, 20.0));
    assert!(!HumanState::special_stroke_strength_gate(0.0, 0.0));
}
#[test]
// Working-name range gate of C_human::Can_SpecialStroke (mafia-re 113b5b6
// game/actors/C_human.cpp:7203; inlined, no RVA claimed): squared
// distance below one admits.
fn special_stroke_in_range_working_name_bounds_one_metre() {
    assert!(HumanState::special_stroke_in_range(0.99));
    assert!(!HumanState::special_stroke_in_range(1.0));
    assert!(!HumanState::special_stroke_in_range(4.0));
}
#[test]
// Working-name facing gates of C_human::Can_SpecialStroke (mafia-re
// 113b5b6 game/actors/C_human.cpp:7203-7204; inlined, no RVA claimed):
// ahead within 0.3 rad and turned away beyond 2.85 rad admits.
fn special_stroke_angles_ok_working_name_checks_facing_pair() {
    assert!(HumanState::special_stroke_angles_ok(0.29, 2.86));
    assert!(!HumanState::special_stroke_angles_ok(0.3, 2.86));
    assert!(!HumanState::special_stroke_angles_ok(0.29, 2.85));
}
#[test]
// Working-name seat-side sign of the drop/enter offsets (mafia-re 113b5b6
// game/actors/C_human.cpp:6292-6293, :6336-6337, :6380-6381; inlined, no
// RVA claimed): the flag side keeps the sign, otherwise it flips.
fn drop_side_sign_working_name_mirrors_flag_side() {
    assert_eq!(HumanState::drop_side_sign(true), 1.0);
    assert_eq!(HumanState::drop_side_sign(false), -1.0);
}
#[test]
// Working-name ground-height staging of the drop/enter probes (mafia-re
// 113b5b6 game/actors/C_human.cpp:6303-6307; inlined, no RVA claimed):
// ground stages hit + 0.7, otherwise the position lifts by 1.0.
fn drop_ground_adjust_working_name_lifts_or_settles() {
    assert_eq!(HumanState::drop_ground_adjust(true, 0.0, 10.0), 0.7);
    assert_eq!(HumanState::drop_ground_adjust(false, 0.0, 10.0), 11.0);
}
#[test]
// Working-name line-check arm of C_human::Can_EnterToCar (mafia-re 113b5b6
// game/actors/C_human.cpp:6410-6417; inlined, no RVA claimed): only a
// requested check over a crossing car refuses.
fn enter_test_line_blocks_working_name_gates_crossing() {
    assert!(HumanState::enter_test_line_blocks(true, true));
    assert!(!HumanState::enter_test_line_blocks(true, false));
    assert!(!HumanState::enter_test_line_blocks(false, true));
    assert!(!HumanState::enter_test_line_blocks(false, false));
}
#[test]
// Working-name null-car guard of C_human::Can_DropOutFromCar_Free
// (mafia-re 113b5b6 game/actors/C_human.cpp:6286-6287; inlined, no RVA
// claimed): admission needs a staged car.
fn can_drop_free_null_guard_working_name_needs_car() {
    assert!(HumanState::can_drop_free_null_guard(true));
    assert!(!HumanState::can_drop_free_null_guard(false));
}
#[test]
// Working-name side offset of C_human::Can_DropOutFromCar_Free (mafia-re
// 113b5b6 game/actors/C_human.cpp:6291-6293; inlined 2.5 m vector, no RVA
// claimed): the flag side keeps +2.5 on x, otherwise -2.5.
fn drop_free_side_offset_working_name_scales_flag_side() {
    assert_eq!(HumanState::drop_free_side_offset(true), [2.5, 0.0, 0.0]);
    assert_eq!(HumanState::drop_free_side_offset(false), [-2.5, 0.0, 0.0]);
}
#[test]
// Working-name side offset of C_human::Can_DropOutFromCar (mafia-re 113b5b6
// game/actors/C_human.cpp:6336-6338; inlined 1.2 m vector, no RVA
// claimed): the flag side keeps +1.2 on x, otherwise -1.2.
fn drop_side_offset_working_name_scales_flag_side() {
    assert_eq!(HumanState::drop_side_offset(true), [1.2, 0.0, 0.0]);
    assert_eq!(HumanState::drop_side_offset(false), [-1.2, 0.0, 0.0]);
}
#[test]
// Working-name side offset of C_human::Can_EnterToCar (mafia-re 113b5b6
// game/actors/C_human.cpp:6380-6382; inlined 1.3 m vector, no RVA
// claimed): the flag side keeps +1.3 on x, otherwise -1.3.
fn enter_side_offset_working_name_scales_flag_side() {
    assert_eq!(HumanState::enter_side_offset(true), [1.3, 0.0, 0.0]);
    assert_eq!(HumanState::enter_side_offset(false), [-1.3, 0.0, 0.0]);
}
#[test]
// Working-name GetSeatProperty gate shared by the drop/enter guards
// (mafia-re 113b5b6 game/actors/C_human.cpp:6289, :6334, :6378; inlined,
// no RVA claimed): admission needs a staged seat lookup hit.
fn can_seat_property_admits_working_name_needs_lookup_hit() {
    assert!(HumanState::can_seat_property_admits(true));
    assert!(!HumanState::can_seat_property_admits(false));
}
#[test]
// Working-name room-probe conjunction of the drop guards (mafia-re 113b5b6
// game/actors/C_human.cpp:6308-6316, :6355-6363; two inlined TestSphereB
// sweeps, no RVA claimed): both staged sweeps must miss.
fn can_drop_room_clears_working_name_needs_both_misses() {
    assert!(HumanState::can_drop_room_clears(false, false));
    assert!(!HumanState::can_drop_room_clears(true, false));
    assert!(!HumanState::can_drop_room_clears(false, true));
    assert!(!HumanState::can_drop_room_clears(true, true));
}
#[test]
// Working-name room-probe conjunction of C_human::Can_EnterToCar (mafia-re
// 113b5b6 game/actors/C_human.cpp:6400-6408; inlined TestLineH plus
// TestSphereB, no RVA claimed): both staged probes must miss.
fn enter_room_clears_working_name_needs_both_misses() {
    assert!(HumanState::enter_room_clears(false, false));
    assert!(!HumanState::enter_room_clears(true, false));
    assert!(!HumanState::enter_room_clears(false, true));
    assert!(!HumanState::enter_room_clears(true, true));
}
#[test]
// Working-name test-line vector of C_human::Can_EnterToCar (mafia-re
// 113b5b6 game/actors/C_human.cpp:6412-6414; inlined arithmetic, no RVA
// claimed): a metre above the frame world position minus the exit.
fn enter_test_line_vector_working_name_lifts_frame_over_exit() {
    assert_eq!(
        HumanState::enter_test_line_vector([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]),
        [-3.0, -2.0, -3.0]
    );
    assert_eq!(
        HumanState::enter_test_line_vector([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
        [0.0, 1.0, 0.0]
    );
}
#[test]
// Working-name ground-probe legs shared by the drop/enter guards
// (mafia-re 113b5b6 game/actors/C_human.cpp:6303, :6350, :6395; inlined
// vectors, no RVA claimed): one metre up, two metres down.
fn drop_line_probe_legs_working_name_stages_lift_and_fall() {
    assert_eq!(
        HumanState::drop_line_probe_legs(),
        ([0.0, 1.0, 0.0], [0.0, -2.0, 0.0])
    );
}
#[test]
// Working-name sweep radius of the drop/enter room probes (mafia-re
// 113b5b6 game/actors/C_human.cpp:6308, :6355, :6404; inlined 0.3
// literal, no RVA claimed).
fn drop_sweep_radius_working_name_is_three_tenths() {
    assert_eq!(HumanState::drop_sweep_radius(), 0.3);
}
#[test]
// Working-name exit-point shift of the drop/enter end probes (mafia-re
// 113b5b6 game/actors/C_human.cpp:6312, :6359, :6404; inlined addition,
// no RVA claimed): component-wise sum of the adjusted position and the
// side offset.
fn drop_exit_point_working_name_adds_pos_and_off() {
    assert_eq!(
        HumanState::drop_exit_point([1.0, 2.0, 3.0], [0.5, -1.0, 2.0]),
        [1.5, 1.0, 5.0]
    );
    assert_eq!(
        HumanState::drop_exit_point([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
        [0.0, 0.0, 0.0]
    );
}
#[test]
// Working-name end-probe rise of the drop guards (mafia-re 113b5b6
// game/actors/C_human.cpp:6312, :6359; inlined 0.3 vector, no RVA
// claimed).
fn drop_end_probe_up_working_name_rises_three_tenths() {
    assert_eq!(HumanState::drop_end_probe_up(), [0.0, 0.3, 0.0]);
}
#[test]
// Working-name end-probe rise of C_human::Can_EnterToCar (mafia-re
// 113b5b6 game/actors/C_human.cpp:6404; inlined 0.5 vector, no RVA
// claimed).
fn enter_end_probe_up_working_name_rises_half() {
    assert_eq!(HumanState::enter_end_probe_up(), [0.0, 0.5, 0.0]);
}
#[test]
// Working-name head-height staging of C_human::Can_Aimed (mafia-re
// 113b5b6 game/actors/C_human.cpp:8914; inlined 1.5 lift, no RVA
// claimed).
fn can_aimed_probe_offset_working_name_lifts_head() {
    assert_eq!(HumanState::can_aimed_probe_offset(), [0.0, 1.5, 0.0]);
}
#[test]
// Working-name exit-offset flattening of the drop/enter guards (mafia-re
// 113b5b6 game/actors/C_human.cpp:6296, :6341, :6386; inlined y clear,
// no RVA claimed): the y lane is dropped, x/z pass through.
fn drop_offset_flatten_y_working_name_zeroes_y_lane() {
    assert_eq!(
        HumanState::drop_offset_flatten_y([1.0, 2.0, 3.0]),
        [1.0, 0.0, 3.0]
    );
    assert_eq!(
        HumanState::drop_offset_flatten_y([-2.5, -0.5, 0.25]),
        [-2.5, 0.0, 0.25]
    );
}
#[test]
// Working-name exclusion-list order of the drop/enter probes (mafia-re
// 113b5b6 game/actors/C_human.cpp:6298-6300, :6343-6346, :6389-6392;
// inlined list build, no RVA claimed): own collisions reversed, then
// the car; empty own stages the Free car-only shape.
fn drop_probe_owner_order_working_name_reverses_own_then_car() {
    let car = HumanDynCollId::from_raw(9);
    assert_eq!(HumanState::drop_probe_owner_order(&[], car), [car]);
    let own = [
        HumanDynCollId::from_raw(1),
        HumanDynCollId::from_raw(2),
        HumanDynCollId::from_raw(3),
    ];
    assert_eq!(
        HumanState::drop_probe_owner_order(&own, car),
        [
            HumanDynCollId::from_raw(3),
            HumanDynCollId::from_raw(2),
            HumanDynCollId::from_raw(1),
            car,
        ]
    );
}
#[test]
// Working-name fire-latch staging (mafia-re 113b5b6
// game/actors/C_human.h:739-741 0x1ed note_fire, :748-750 0x1fc
// reloading, :751-753 0x1fd reload_forced, :754-757 0x1fe
// loading_shells, :800-803 0x580 weapon_displaced, :905-908 0x581
// reload_effects; inline words, no RVA claimed): all start clear and
// round-trip through their setters.
fn fire_latches_working_name_start_clear_and_round_trip() {
    let mut human = HumanState::construct(seed());
    assert!(!human.note_fire());
    assert!(!human.reloading());
    assert!(!human.reload_forced());
    assert!(!human.loading_shells());
    assert!(!human.weapon_displaced());
    assert!(!human.reload_effects());
    human.set_note_fire(true);
    human.set_reloading(true);
    human.set_reload_forced(true);
    human.set_loading_shells(true);
    human.set_weapon_displaced(true);
    human.set_reload_effects(true);
    assert!(human.note_fire());
    assert!(human.reloading());
    assert!(human.reload_forced());
    assert!(human.loading_shells());
    assert!(human.weapon_displaced());
    assert!(human.reload_effects());
    human.set_note_fire(false);
    human.set_reloading(false);
    human.set_reload_forced(false);
    human.set_loading_shells(false);
    human.set_weapon_displaced(false);
    human.set_reload_effects(false);
    assert!(!human.note_fire());
    assert!(!human.reloading());
    assert!(!human.reload_forced());
    assert!(!human.loading_shells());
    assert!(!human.weapon_displaced());
    assert!(!human.reload_effects());
}
#[test]
// Working-name stance-latch staging (mafia-re 113b5b6
// game/actors/C_human.h:784-786 0x22d sniper_mode, :787-790 0x22e
// test_ground, :791-793 0x22f drowned, :773-775 0x224 backswing,
// :777-779 0x228 strike_index, :801-803 0x238 tilt; inline words, no
// RVA claimed): flags start clear, words at 0/0.0, and all round-trip.
fn stance_latches_working_name_start_clear_and_round_trip() {
    let mut human = HumanState::construct(seed());
    assert!(!human.sniper_mode());
    assert!(!human.test_ground());
    assert!(!human.drowned());
    assert!(!human.backswing());
    assert_eq!(human.strike_index(), 0);
    assert_eq!(human.tilt(), 0.0);
    human.set_sniper_mode(true);
    human.set_test_ground(true);
    human.set_drowned(true);
    human.set_backswing(true);
    human.set_strike_index(2);
    human.set_tilt(-0.25);
    assert!(human.sniper_mode());
    assert!(human.test_ground());
    assert!(human.drowned());
    assert!(human.backswing());
    assert_eq!(human.strike_index(), 2);
    assert_eq!(human.tilt(), -0.25);
    human.set_sniper_mode(false);
    human.set_test_ground(false);
    human.set_drowned(false);
    human.set_backswing(false);
    human.set_strike_index(-1);
    human.set_tilt(0.5);
    assert!(!human.sniper_mode());
    assert!(!human.test_ground());
    assert!(!human.drowned());
    assert!(!human.backswing());
    assert_eq!(human.strike_index(), -1);
    assert_eq!(human.tilt(), 0.5);
}
#[test]
// Working-name limiter/bonus staging (mafia-re 113b5b6
// game/actors/C_human.h:1077-1078 0xa78 speed_limiter, :1080-1081 0xa79
// score_bonus; inline words, no RVA claimed): both start clear and
// round-trip through their setters.
fn limiter_bonus_working_name_start_clear_and_round_trip() {
    let mut human = HumanState::construct(seed());
    assert!(!human.speed_limiter());
    assert!(!human.score_bonus());
    human.set_speed_limiter(true);
    human.set_score_bonus(true);
    assert!(human.speed_limiter());
    assert!(human.score_bonus());
    human.set_speed_limiter(false);
    human.set_score_bonus(false);
    assert!(!human.speed_limiter());
    assert!(!human.score_bonus());
}
#[test]
// GAME 0x58cfb0 (RVA 0x18cfb0) C_human::IsThisCarStealing (mafia-re
// 113b5b6 game/actors/C_human.cpp:9592-9610): only PLAYER/ENTITY
// claimants holding the car in any latch count; NULL admits nothing.
fn car_claim_rva_18cfb0_matches_player_entity_latches() {
    let car = ActorReferenceId::from_existing(11);
    let other = ActorReferenceId::from_existing(12);
    let holder = CarTheftClaimant {
        actor_type: ACTOR_PLAYER,
        stealing_car: Some(car),
        car: None,
        using_car: None,
    };
    let driver = CarTheftClaimant {
        actor_type: ACTOR_ENTITY,
        stealing_car: None,
        car: None,
        using_car: Some(car),
    };
    let traffic = CarTheftClaimant {
        actor_type: 4,
        stealing_car: None,
        car: Some(car),
        using_car: None,
    };
    let stranger = CarTheftClaimant {
        actor_type: ACTOR_PLAYER,
        stealing_car: Some(other),
        car: None,
        using_car: None,
    };
    assert!(!HumanState::car_has_human_claimant(None, &[holder]));
    assert!(HumanState::car_has_human_claimant(Some(car), &[holder]));
    assert!(HumanState::car_has_human_claimant(
        Some(car),
        &[traffic, stranger, driver]
    ));
    assert!(!HumanState::car_has_human_claimant(
        Some(car),
        &[traffic, stranger]
    ));
    assert!(!HumanState::car_has_human_claimant(Some(car), &[]));
}
#[test]
// GAME 0x58aa60 (RVA 0x18aa60) C_human::Do_CornerFire (mafia-re 113b5b6
// game/actors/C_human.cpp:8963-8993): rifles, fists, loads and standing
// CORNER_2 refuse; the Thompson selects its own standing anims and the
// admission latches aim with the handoff.
fn corner_fire_rva_18aa60_selects_sides_and_thompson() {
    let mut human = HumanState::construct(seed());
    assert!(!human.apply_do_corner_fire(CornerView::Corner0));
    human.set_weapon_kind(1);
    assert!(human.apply_do_corner_fire(CornerView::Corner0));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_FIRE01_L);
    assert!(human.aimed());
    assert_eq!(human.person_anim_request(), handoff());
    human.set_right_hand_fire_anim(GUN_ANIM_THOMPSON);
    assert!(human.apply_do_corner_fire(CornerView::Corner0));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_SAP_STOJ_FIRE01_L);
    assert!(human.apply_do_corner_fire(CornerView::Corner1));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_SAP_STOJ_FIRE01_R);
    human.set_right_hand_fire_anim(0);
    assert!(human.apply_do_corner_fire(CornerView::Corner1));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_FIRE01_R);
    assert!(!human.apply_do_corner_fire(CornerView::Corner2));
    human.set_crouching(true);
    assert!(human.apply_do_corner_fire(CornerView::Corner2));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_DREP_FIRE01_T);
    human.set_weapon_kind(WEAPON_KIND_RIFLE);
    assert!(!human.apply_do_corner_fire(CornerView::Corner0));
    human.set_weapon_kind(1);
    human.set_carrying_box(true);
    assert!(!human.apply_do_corner_fire(CornerView::Corner0));
}
#[test]
// GAME 0x58ab80 (RVA 0x18ab80) C_human::Do_CornerFireAimed (mafia-re
// 113b5b6 game/actors/C_human.cpp:8995-9025): the FIRE02-side mirror of
// Do_CornerFire with the direct PersonAnim handoff.
fn corner_fire_aimed_rva_18ab80_selects_aimed_sides() {
    let mut human = HumanState::construct(seed());
    human.set_weapon_kind(1);
    assert!(human.apply_do_corner_fire_aimed(CornerView::Corner0));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_FIRE02_L);
    human.set_right_hand_fire_anim(GUN_ANIM_THOMPSON);
    assert!(human.apply_do_corner_fire_aimed(CornerView::Corner0));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_SAP_STOJ_FIRE02_L);
    human.set_right_hand_fire_anim(0);
    assert!(human.apply_do_corner_fire_aimed(CornerView::Corner1));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_FIRE02_R);
    assert!(!human.apply_do_corner_fire_aimed(CornerView::Corner2));
    human.set_crouching(true);
    assert!(human.apply_do_corner_fire_aimed(CornerView::Corner2));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_DREP_FIRE02_T);
    assert!(human.aimed());
    assert_eq!(human.person_anim_request(), handoff());
    human.set_weapon_kind(WEAPON_KIND_FISTS);
    assert!(!human.apply_do_corner_fire_aimed(CornerView::Corner0));
}
#[test]
// GAME 0x585f40 (RVA 0x185f40) C_human::GetBoundPoints2D (mafia-re
// 113b5b6 game/actors/C_human.cpp:7630-7638): the four axis points 0.7 m
// around the staged position.
fn bound_points_rva_185f40_offsets_axes_by_seven_tenths() {
    let points = HumanState::bound_points_2d(1.0, 2.0);
    let want = [[1.7, 2.0], [0.3, 2.0], [1.0, 2.7], [1.0, 1.3]];
    for (got, want) in points.iter().flatten().zip(want.iter().flatten()) {
        assert!((got - want).abs() < 1e-6, "got {got}, want {want}");
    }
}
#[test]
// GAME 0x584480 (RVA 0x184480) C_human::Do_Castrate (mafia-re 113b5b6
// game/actors/C_human.cpp:7213-7234): missing/unready/cheated targets
// refuse; admission selects both strike anims with handoffs and bills
// strength * 10 energy to the target.
fn castrate_rva_184480_bills_strike_energy() {
    let mut striker = HumanState::construct(seed());
    assert!(!striker.apply_do_castrate(None, true, false));
    let mut target = HumanState::construct(seed());
    assert!(!striker.apply_do_castrate(Some(&mut target), false, false));
    assert!(!striker.apply_do_castrate(Some(&mut target), true, true));
    striker
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_STRENGTH, 2.0f32.to_bits());
    target
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_ENERGY, 100.0f32.to_bits());
    assert!(striker.apply_do_castrate(Some(&mut target), true, false));
    assert_eq!(striker.next_anim_id(), ANIM_BOJ_BOX_ROZKROK);
    assert_eq!(striker.person_anim_request(), handoff());
    assert_eq!(target.next_anim_id(), ANIM_BOJ_ZASAH_ROZKROK_SM);
    assert_eq!(target.person_anim_request(), handoff());
    assert_eq!(
        target
            .current_properties
            .float_component(HUMAN_PROPERTY_ENERGY),
        80.0
    );
}
#[test]
// GAME 0x584550 (RVA 0x184550) C_human::Do_HardHead (mafia-re 113b5b6
// game/actors/C_human.cpp:7236-7257): the headbutt mirror of Do_Castrate.
fn hard_head_rva_184550_bills_strike_energy() {
    let mut striker = HumanState::construct(seed());
    let mut target = HumanState::construct(seed());
    assert!(!striker.apply_do_castrate(None, true, false));
    assert!(!striker.apply_do_hard_head(Some(&mut target), false, false));
    assert!(!striker.apply_do_hard_head(Some(&mut target), true, true));
    striker
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_STRENGTH, 1.5f32.to_bits());
    target
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_ENERGY, 50.0f32.to_bits());
    assert!(striker.apply_do_hard_head(Some(&mut target), true, false));
    assert_eq!(striker.next_anim_id(), ANIM_BOJ_BOX_HLAVICKA);
    assert_eq!(target.next_anim_id(), ANIM_BOJ_ZASAH_HLAVICKA);
    assert_eq!(striker.person_anim_request(), handoff());
    assert_eq!(target.person_anim_request(), handoff());
    assert_eq!(
        target
            .current_properties
            .float_component(HUMAN_PROPERTY_ENERGY),
        35.0
    );
}
#[test]
// GAME 0x587bc0 (RVA 0x187bc0) C_human::Do_ShockStart (mafia-re 113b5b6
// game/actors/C_human.cpp:8107-8118): loads guard, the variant clamps to
// 0..3, and the draw picks the startle id with the handoff.
fn shock_start_rva_187bc0_clamps_variant_and_picks_draw() {
    let mut human = HumanState::construct(seed());
    human.next_anim_id = 0x42;
    human.set_carrying_box(true);
    human.apply_do_shock_start(2, 1);
    assert_eq!(human.next_anim_id(), 0x42);
    assert_eq!(human.person_anim_request(), None);
    human.set_carrying_box(false);
    human.apply_do_shock_start(-5, 1);
    assert_eq!(human.next_anim_id(), ANIM_PANIKA_LEKNUTI01L);
    assert_eq!(human.person_anim_request(), handoff());
    human.apply_do_shock_start(99, 0);
    assert_eq!(human.next_anim_id(), ANIM_PANIKA_LEKNUTI02L + 3);
    human.apply_do_shock_start(2, 7);
    assert_eq!(human.next_anim_id(), ANIM_PANIKA_LEKNUTI01L + 2);
}
#[test]
// GAME 0x575fc0 (RVA 0x175fc0) C_human::ActivateColls (mafia-re 113b5b6
// game/actors/C_human.cpp:3635): seated returns None with no latch
// write; otherwise the latch sets and the mode arms select the insert
// mask over the staged flag words (unknown modes insert nothing).
fn activate_colls_rva_175fc0_gates_car_and_selects_by_mode() {
    let mut human = HumanState::construct(seed());
    human.set_alive(true);
    assert_eq!(
        human.apply_activate_colls(true, HUMAN_COLLS_ALL, &[DYNCOLLF_LOWER]),
        None
    );
    assert!(!human.colls_active());
    let flags = [DYNCOLLF_UPPER, DYNCOLLF_LOWER, 0];
    assert_eq!(
        human.apply_activate_colls(false, HUMAN_COLLS_ALL, &flags),
        Some(vec![true, true, true])
    );
    assert!(human.colls_active());
    assert_eq!(
        human.apply_activate_colls(false, HUMAN_COLLS_UPPER, &flags),
        Some(vec![true, false, false])
    );
    assert_eq!(
        human.apply_activate_colls(false, HUMAN_COLLS_LOWER, &flags),
        Some(vec![false, true, false])
    );
    assert_eq!(
        human.apply_activate_colls(false, 99, &flags),
        Some(vec![false, false, false])
    );
    human.set_alive(false);
    assert_eq!(
        human.apply_activate_colls(false, HUMAN_COLLS_ALL, &flags),
        Some(vec![true, false, false])
    );
    assert_eq!(
        human.apply_activate_colls(false, HUMAN_COLLS_UPPER, &flags),
        Some(vec![false, false, false])
    );
}
#[test]
// GAME 0x575f60 (RVA 0x175f60) C_human::DeactivateColls (mafia-re 113b5b6
// game/actors/C_human.cpp:3619): the latch clears and every staged flag
// word selects erasure except an upper-flagged one while kept.
fn deactivate_colls_rva_175f60_clears_latch_and_selects_erase() {
    let mut human = HumanState::construct(seed());
    let flags = [DYNCOLLF_UPPER, DYNCOLLF_LOWER];
    assert_eq!(
        human.apply_activate_colls(false, HUMAN_COLLS_ALL, &flags),
        Some(vec![true, false])
    );
    assert!(human.colls_active());
    assert_eq!(
        human.apply_deactivate_colls(false, &flags),
        vec![true, true]
    );
    assert!(!human.colls_active());
    assert_eq!(
        human.apply_deactivate_colls(true, &flags),
        vec![false, true]
    );
}
#[test]
// GAME 0x587c20 (RVA 0x187c20) C_human::Do_ShockDown (mafia-re 113b5b6
// game/actors/C_human.cpp:8121): carrying refuses; otherwise the variant
// clamps to 0..2 and the two panic-down steps plus the end fill with the
// STEPS action and a zeroed step index.
fn shock_down_rva_187c20_clamps_variant_and_fills_steps() {
    let mut human = HumanState::construct(seed());
    human.set_carrying_box(true);
    human.apply_do_shock_down(1);
    assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
    human.set_carrying_box(false);
    human.apply_do_shock_down(-5);
    assert_eq!(human.action_state(), HUMAN_ACTION_STEPS);
    assert_eq!(human.anim_step(), 0);
    assert_eq!(human.anim_steps()[0].anim_id, ANIM_X_PANIKA_DREP_DOLU);
    assert_eq!(human.anim_steps()[0].step_type, HUMAN_STEP_ANIM);
    assert!(!human.anim_steps()[0].stance);
    assert_eq!(human.anim_steps()[1].anim_id, ANIM_X_PANIKA_DREP_STATIV);
    assert_eq!(human.anim_steps()[1].step_type, HUMAN_STEP_ANIM);
    assert_eq!(human.anim_steps()[2].step_type, HUMAN_STEP_END);
    human.apply_do_shock_down(99);
    assert_eq!(
        human.anim_steps()[0].anim_id,
        2 * 3 + ANIM_X_PANIKA_DREP_DOLU
    );
    assert_eq!(
        human.anim_steps()[1].anim_id,
        2 * 3 + ANIM_X_PANIKA_DREP_STATIV
    );
}
#[test]
// GAME 0x573ce0 (RVA 0x173ce0) C_human::ChangeDeadAnim (mafia-re 113b5b6
// game/actors/C_human.cpp:2688): the carrier's masked next id selects
// the dead's animation file plus the simple/unknown pair; set bits
// above the mask select the same rows.
fn dead_body_anim_rva_173ce0_maps_carrier_anim_to_dead_anim() {
    assert_eq!(
        HumanState::dead_body_anim_for_carrier(ANIM_WALK1),
        ("NoseniMrtvolyMrtWalk.I3D", false, false)
    );
    assert_eq!(
        HumanState::dead_body_anim_for_carrier(ANIM_WALKL1),
        ("NoseniMrtvolyMrtWalk.I3D", false, false)
    );
    assert_eq!(
        HumanState::dead_body_anim_for_carrier(ANIM_BACKR1),
        ("NoseniMrtvolyMrtBack.I3D", false, false)
    );
    assert_eq!(
        HumanState::dead_body_anim_for_carrier(ANIM_LEFT1),
        ("NoseniMrtvolyMrtLeft.I3D", false, false)
    );
    assert_eq!(
        HumanState::dead_body_anim_for_carrier(ANIM_RIGHT1),
        ("NoseniMrtvolyMrtRight.I3D", false, false)
    );
    assert_eq!(
        HumanState::dead_body_anim_for_carrier(ANIM_STRAFL1),
        ("NoseniMrtvolyMrtStrafL.I3D", false, false)
    );
    assert_eq!(
        HumanState::dead_body_anim_for_carrier(ANIM_STRAFR1),
        ("NoseniMrtvolyMrtStrafR.I3D", false, false)
    );
    assert_eq!(
        HumanState::dead_body_anim_for_carrier(ANIM_NOSENI_MRTVOLY_TOM_NAHOZENI),
        ("NoseniMrtvolyMrtNahozeni.I3D", true, true)
    );
    assert_eq!(
        HumanState::dead_body_anim_for_carrier(ANIM_NOSENI_MRTVOLY_TOM_SHOZENI),
        ("NoseniMrtvolyMrtShozeni.I3D", true, false)
    );
    assert_eq!(
        HumanState::dead_body_anim_for_carrier(0x42),
        ("NoseniMrtvolyMrtStat.I3D", false, false)
    );
    assert_eq!(
        HumanState::dead_body_anim_for_carrier(0x800 | ANIM_BACK1),
        ("NoseniMrtvolyMrtBack.I3D", false, false)
    );
}
#[test]
// GAME 0x58df60 (RVA 0x18df60) C_human::ResetWeaponEffects (mafia-re
// 113b5b6 game/actors/C_human.cpp:9998): the ready table selects and
// the step and its time clear.
fn reset_weapon_effects_rva_18df60_selects_ready_and_clears_words() {
    let mut human = HumanState::construct(seed());
    human.fire_step = 7;
    human.fire_time = 9;
    human.apply_reset_weapon_effects();
    assert_eq!(human.fire_action(), FireActionTable::Ready);
    assert_eq!(human.fire_step(), 0);
    assert_eq!(human.fire_time(), 0);
}
#[test]
// GAME 0x584010 (RVA 0x184010) C_human::Can_SpecialStroke (mafia-re
// 113b5b6 game/actors/C_human.cpp:7190): the tail-first scan admits a
// close turned-away ready stranger of sufficient energy and refuses
// wrong kinds, idle states, crouch, unreadiness, weak energy, distance
// and facing misses.
fn special_stroke_rva_184010_scans_tail_first_with_gates() {
    let mut searcher = HumanState::construct(seed());
    searcher.set_dir([0.0, 0.0, 1.0]);
    searcher
        .properties
        .set_component_bits(HUMAN_PROPERTY_STRENGTH, 1.0f32.to_bits());
    let candidate = SpecialStrokeCandidate {
        actor_type: ACTOR_ENTITY,
        active_state: true,
        crouching: false,
        alive: true,
        action_state: HUMAN_ACTION_STAND,
        anim_blocking: false,
        energy: 50.0,
        position: [0.0, 0.0, 0.5],
        facing: [0.0, 0.0, -1.0],
    };
    assert_eq!(
        searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[candidate]),
        Some(0)
    );
    assert_eq!(
        searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[candidate, candidate]),
        Some(1)
    );
    let mut bad = candidate;
    bad.actor_type = 7;
    assert_eq!(
        searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[bad]),
        None
    );
    bad = candidate;
    bad.active_state = false;
    assert_eq!(
        searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[bad]),
        None
    );
    bad = candidate;
    bad.crouching = true;
    assert_eq!(
        searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[bad]),
        None
    );
    bad = candidate;
    bad.action_state = HUMAN_ACTION_JUMP;
    assert_eq!(
        searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[bad]),
        None
    );
    bad = candidate;
    bad.anim_blocking = true;
    assert_eq!(
        searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[bad]),
        None
    );
    bad = candidate;
    bad.energy = 5.0;
    assert_eq!(
        searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[bad]),
        None
    );
    bad = candidate;
    bad.position = [0.0, 0.0, 2.0];
    assert_eq!(
        searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[bad]),
        None
    );
    bad = candidate;
    bad.facing = [0.0, 0.0, 1.0];
    assert_eq!(
        searcher.find_special_stroke_target([0.0, 0.0, 0.0], &[bad]),
        None
    );
}
#[test]
// GAME 0x58b470 (RVA 0x18b470) C_human::NewScream (mafia-re 113b5b6
// game/actors/C_human.cpp:9208): the gate admits and stores the
// candidate priority; shut-up, voiceless, area, table, talk-over,
// over-500 and soundless misses refuse without touching the word.
fn scream_gate_rva_18b470_gates_and_stores_priority() {
    let mut human = HumanState::construct(seed());
    assert!(human.apply_new_scream_gate(true, 1, 1, 2, 7, false, 100, true));
    assert_eq!(human.voice_priority(), 100);
    assert!(!human.apply_new_scream_gate(true, 1, 1, 3, 7, true, 50, true));
    assert!(!human.apply_new_scream_gate(true, 1, 1, 3, 7, true, 100, true));
    human.voice_priority = 600;
    assert!(!human.apply_new_scream_gate(true, 1, 1, 3, 7, false, 100, true));
    human.voice_priority = -1;
    assert!(!human.apply_new_scream_gate(true, 1, 1, 1, 7, false, 100, true));
    assert!(!human.apply_new_scream_gate(true, 1, 1, 9, 7, false, 100, true));
    assert!(!human.apply_new_scream_gate(true, 1, 1, 2, 7, false, 100, false));
    assert!(!human.apply_new_scream_gate(true, 0, 1, 2, 7, false, 100, true));
    assert!(!human.apply_new_scream_gate(false, 1, 1, 2, 7, false, 100, true));
    human.set_shut_up(true);
    assert!(!human.apply_new_scream_gate(true, 1, 1, 2, 7, false, 100, true));
    assert_eq!(human.voice_priority(), -1);
}
#[test]
// GAME 0x578e20 (RVA 0x178e20) C_human::SetCutsceneLink (mafia-re 113b5b6
// game/actors/C_human.cpp:4539): unrecorded stages nothing; recorded
// allocates once, then marks new with the kind, placement and name,
// truncating overlong names to the link word.
fn cutscene_link_rva_178e20_gates_recorded_and_fills_link() {
    let mut human = HumanState::construct(seed());
    human.apply_set_cutscene_link(3, Some("Tommy"), [1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(human.cutscene_link(), None);
    human.set_cutscene_recorded(true);
    human.apply_set_cutscene_link(3, Some("Tommy"), [1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 1.0]);
    let link = human.cutscene_link().expect("link staged while recorded");
    assert!(link.is_new);
    assert_eq!(link.kind, 3);
    assert_eq!(link.pos, [1.0, 2.0, 3.0]);
    assert_eq!(link.rot, [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(&link.name[..6], b"Tommy\0");
    human.apply_set_cutscene_link(4, None, [0.0; 3], [0.0; 4]);
    let link = human.cutscene_link().expect("link allocation reused");
    assert_eq!(link.kind, 4);
    assert_eq!(link.name, [0u8; CUTSCENE_LINK_NAME_LEN]);
    let long = "x".repeat(100);
    human.apply_set_cutscene_link(1, Some(long.as_str()), [0.0; 3], [0.0; 4]);
    let link = human.cutscene_link().expect("link allocation reused");
    assert_eq!(link.name[CUTSCENE_LINK_NAME_LEN - 1], 0);
    assert_eq!(link.name[0], b'x');
}
#[test]
// GAME 0x51af20 (RVA 0x11af20) C_human::GetActorSpeed (mafia-re 113b5b6
// game/actors/C_human.h:678, inline): the staged walk velocity
// publishes into the caller's speed word.
fn actor_speed_rva_11af20_publishes_velocity() {
    let mut human = HumanState::construct(seed());
    human.velocity = [1.0, 2.0, 3.0];
    let mut speed = [9.0; 3];
    human.actor_speed_into(&mut speed);
    assert_eq!(speed, [1.0, 2.0, 3.0]);
}
#[test]
// GAME 0x57a5f0 (RVA 0x17a5f0) C_human::PoseValidate (mafia-re 113b5b6
// game/actors/C_human.cpp:4714): explicit unsupported stub, frame-only
// body; invoking it touches no staged words.
fn pose_validate_rva_17a5f0_stub_runs_without_state() {
    HumanState::pose_validate_unsupported(true);
    HumanState::pose_validate_unsupported(false);
}
type SphereProbeArgs = ([f32; 3], [f32; 3], f32, u32, u32);

#[derive(Default)]
struct MockCollisionProbe {
    line_v_hit: Option<CollisionLineHit>,
    line_h_hit: Option<CollisionLineHit>,
    sphere_hits: Vec<bool>,
    sphere_calls: usize,
    recorded_owners: Vec<Vec<HumanDynCollId>>,
    cleared_owners: usize,
    line_v_calls: Vec<([f32; 3], [f32; 3], u32, u32)>,
    line_h_calls: Vec<([f32; 3], [f32; 3], u32, u32)>,
    sphere_args: Vec<SphereProbeArgs>,
}
impl HumanCollisionProbe for MockCollisionProbe {
    fn test_line_v(
        &mut self,
        from: [f32; 3],
        dir: [f32; 3],
        dyn_flags: u32,
        flags2: u32,
    ) -> Option<CollisionLineHit> {
        self.line_v_calls.push((from, dir, dyn_flags, flags2));
        self.line_v_hit
    }
    fn test_line_h(
        &mut self,
        from: [f32; 3],
        dir: [f32; 3],
        dyn_flags: u32,
        flags2: u32,
    ) -> Option<CollisionLineHit> {
        self.line_h_calls.push((from, dir, dyn_flags, flags2));
        self.line_h_hit
    }
    fn test_sphere_b(
        &mut self,
        from: [f32; 3],
        dir: [f32; 3],
        radius: f32,
        dyn_flags: u32,
        flags2: u32,
    ) -> bool {
        self.sphere_args
            .push((from, dir, radius, dyn_flags, flags2));
        let idx = self.sphere_calls;
        self.sphere_calls += 1;
        self.sphere_hits.get(idx).copied().unwrap_or(false)
    }
    fn set_next_coll_owners(&mut self, owners: &[HumanDynCollId]) {
        self.recorded_owners.push(owners.to_vec());
    }
    fn clear_next_coll_owner(&mut self) {
        self.cleared_owners += 1;
    }
}

#[test]
// GAME 0x5802f0 (RVA 0x1802f0) C_human::Can_DropOutFromCar_Free
fn drop_out_free_rva_1802f0_probes_ground_and_spheres_and_clears_owners() {
    let mut human = HumanState::construct(seed());
    let mut coll = MockCollisionProbe::default();
    assert!(!human.can_drop_out_from_car_free(None, &mut coll));

    let invalid = CarDropOutFreeContext {
        seat_valid: false,
        seat_right: true,
        car_matrix: mat4_identity(),
        car_dyn_coll: HumanDynCollId(99),
        seat_local_pos: [0.5, 0.2, 0.0],
    };
    assert!(!human.can_drop_out_from_car_free(Some(&invalid), &mut coll));

    let ctx = CarDropOutFreeContext {
        seat_valid: true,
        seat_right: false,
        car_matrix: mat4_identity(),
        car_dyn_coll: HumanDynCollId(42),
        seat_local_pos: [-0.5, 0.5, 1.0],
    };
    coll.line_v_hit = Some(CollisionLineHit {
        pos: [-3.0, 0.2, 1.0],
        normal: [0.0, 1.0, 0.0],
        material: 0,
    });
    assert!(human.can_drop_out_from_car_free(Some(&ctx), &mut coll));
    assert_eq!(coll.recorded_owners, vec![vec![HumanDynCollId(42)]]);
    assert_eq!(coll.cleared_owners, 1);
    assert_eq!(coll.sphere_args.len(), 2);
    // First sphere starts at seat pos with y = hit.y + 0.7 = 0.9, swept by off = [-2.5, 0, 0]
    assert!((coll.sphere_args[0].0[1] - 0.9).abs() < 1e-5);
    assert_eq!(coll.sphere_args[0].1, [-2.5, 0.0, 0.0]);
    assert_eq!(coll.sphere_args[0].2, 0.3);
    assert_eq!(coll.sphere_args[0].3, DYNCOLLF_HUMAN | DYNCOLLF_UPPER);

    // Blocked on first sphere still clears collision owners
    let mut blocked = MockCollisionProbe {
        sphere_hits: vec![true],
        ..Default::default()
    };
    assert!(!human.can_drop_out_from_car_free(Some(&ctx), &mut blocked));
    assert_eq!(blocked.cleared_owners, 1);
    assert_eq!(blocked.sphere_args.len(), 1);
    // Missed ground probe falls back to pos.y + 1.0 = 1.5
    assert!((blocked.sphere_args[0].0[1] - 1.5).abs() < 1e-5);

    // Blocked on second sphere
    let mut blocked2 = MockCollisionProbe {
        sphere_hits: vec![false, true],
        ..Default::default()
    };
    assert!(!human.can_drop_out_from_car_free(Some(&ctx), &mut blocked2));
    assert_eq!(blocked2.cleared_owners, 1);
    assert_eq!(blocked2.sphere_args.len(), 2);
}
#[test]
// GAME 0x5805c0 (RVA 0x1805c0) C_human::Can_DropOutFromCar
fn drop_out_rva_1805c0_defaults_seat_and_excludes_human_and_car_colls() {
    let mut human = HumanState::construct(seed());
    let seats = [Some(false), Some(true)];
    let human_colls = [HumanDynCollId(10), HumanDynCollId(11)];
    let ctx = CarDropOutContext {
        seat_right_for_seat: &seats,
        frame_matrix: mat4_identity(),
        frame_world_pos: [2.0, 1.0, 3.0],
        human_colls: &human_colls,
        car_dyn_coll: HumanDynCollId(77),
    };
    let mut coll = MockCollisionProbe::default();
    // Not in a car -> false
    assert!(!human.can_drop_out_from_car(-1, &ctx, &mut coll));

    human.car = Some(ActorReferenceId::from_existing(5));
    human.seat = 1;
    assert!(human.can_drop_out_from_car(-1, &ctx, &mut coll));
    // Human colls pushed in reverse order followed by car coll
    assert_eq!(
        coll.recorded_owners,
        vec![vec![
            HumanDynCollId(11),
            HumanDynCollId(10),
            HumanDynCollId(77)
        ]]
    );
    assert_eq!(coll.cleared_owners, 1);
    assert_eq!(coll.sphere_args[0].1, [1.2, 0.0, 0.0]);

    // Explicit seat override to seat 0 (left side -> -1.2)
    let mut coll_left = MockCollisionProbe {
        sphere_hits: vec![false, true],
        ..Default::default()
    };
    assert!(!human.can_drop_out_from_car(0, &ctx, &mut coll_left));
    assert_eq!(coll_left.sphere_args[0].1, [-1.2, 0.0, 0.0]);
    assert_eq!(coll_left.cleared_owners, 1);

    // Out of range seat -> false
    assert!(!human.can_drop_out_from_car(5, &ctx, &mut coll_left));
}
fn test_sound_key(id: u32) -> SoundKey {
    SoundKey::for_test(FrameKey(id), FrameReferenceId::from_existing(id))
}

#[test]
// GAME 0x5706a0 (RVA 0x1706a0) C_human::SoundsChange
fn sounds_change_rva_1706a0_turns_off_all_present_sounds_and_player_horn() {
    struct SoundRec(Vec<(SoundKey, bool, bool)>);
    impl HumanSoundControlBackend for SoundRec {
        fn set_sound_on(&mut self, key: SoundKey, on: bool, immediately: bool) {
            self.0.push((key, on, immediately));
        }
    }
    let mut human = HumanState::construct(seed());
    human.runtime.step_sound = Some(test_sound_key(1));
    human.runtime.weapon_sound = Some(test_sound_key(2));
    human.runtime.reload_sound = None;
    human.runtime.pump_sound = Some(test_sound_key(4));
    human.runtime.voice = Some(test_sound_key(5));

    let mut rec = SoundRec(Vec::new());
    assert_eq!(
        human.apply_sounds_change(0, false, Some(test_sound_key(9)), &mut rec),
        4
    );
    assert_eq!(
        rec.0,
        vec![
            (test_sound_key(1), false, true),
            (test_sound_key(2), false, true),
            (test_sound_key(4), false, true),
            (test_sound_key(5), false, true),
        ]
    );

    let mut rec_player = SoundRec(Vec::new());
    assert_eq!(
        human.apply_sounds_change(1, true, Some(test_sound_key(9)), &mut rec_player),
        5
    );
    assert_eq!(rec_player.0.last(), Some(&(test_sound_key(9), false, true)));
}
#[test]
// GAME 0x5877a0 (RVA 0x1877a0) C_human::InitFFEffects & 0x587880 DoneFFEffects
fn init_and_done_ff_effects_rva_1877a0_187880_configure_and_delete_four_effects() {
    #[derive(Default)]
    struct FfRec {
        next: i32,
        created: Vec<(u32, f32, u32, f32, u16, bool)>,
        constants: Vec<(i32, f32)>,
        periodics: Vec<(i32, f32, f32, u32, u32)>,
        ramps: Vec<(i32, f32, f32)>,
        deleted: Vec<i32>,
    }
    impl HumanForceFeedbackBackend for FfRec {
        fn create_effect(
            &mut self,
            effect_type: u32,
            direction: f32,
            duration: u32,
            gain: f32,
            priority: u16,
            human: bool,
        ) -> i32 {
            self.next += 1;
            self.created
                .push((effect_type, direction, duration, gain, priority, human));
            self.next
        }
        fn set_constant_force(&mut self, handle: i32, magnitude: f32) {
            self.constants.push((handle, magnitude));
        }
        fn set_periodic_force(
            &mut self,
            handle: i32,
            magnitude: f32,
            offset: f32,
            phase: u32,
            period: u32,
        ) {
            self.periodics
                .push((handle, magnitude, offset, phase, period));
        }
        fn set_ramp_force(&mut self, handle: i32, start: f32, end: f32) {
            self.ramps.push((handle, start, end));
        }
        fn delete_effect(&mut self, handle: i32) {
            self.deleted.push(handle);
        }
    }
    let mut ff = FfRec::default();
    let handles = HumanState::init_ff_effects(&mut ff);
    assert_eq!(
        handles,
        HumanForceFeedbackHandles {
            shot: 1,
            jump: 2,
            hit: 3,
            fall: 4,
        }
    );
    assert_eq!(ff.created.len(), 4);
    assert_eq!(
        ff.created[0],
        (FF_CONSTANT_FORCE, 0.0, 120_000, 1.0, 30, true)
    );
    assert_eq!(ff.created[1].0, FF_SINE);
    assert_eq!(ff.created[1].2, 500_000);
    assert_eq!(
        ff.created[2],
        (FF_CONSTANT_FORCE, 0.0, 200_000, 1.0, 50, true)
    );
    assert_eq!(ff.created[3], (FF_RAMP_FORCE, 0.0, 400_000, 1.0, 40, true));
    assert_eq!(ff.constants, vec![(1, 1.0), (3, 1.0)]);
    assert_eq!(ff.periodics, vec![(2, 1.0, 0.0, 0, 500_000)]);
    assert_eq!(ff.ramps, vec![(4, 1.0, -1.0)]);

    HumanState::done_ff_effects(handles, &mut ff);
    assert_eq!(ff.deleted, vec![1, 2, 3, 4]);
}
#[test]
// GAME 0x578ee0 (RVA 0x178ee0) C_human::PoseInterpolate
fn pose_interpolate_rva_178ee0_eases_towards_target_and_detaches_when_dead_settled() {
    struct PoseRec {
        rots: [Option<[f32; 4]>; 3],
        set_dirs: Vec<(usize, [f32; 3], f32)>,
        detached: Vec<String>,
    }
    impl HumanPoseInterpolateBackend for PoseRec {
        fn pose_rot1(&self, slot: usize) -> Option<[f32; 4]> {
            self.rots[slot]
        }
        fn set_pose_dir(&mut self, slot: usize, dir: [f32; 3], roll: f32) {
            self.set_dirs.push((slot, dir, roll));
        }
        fn detach_pose(&mut self, bone_name: &str) {
            self.detached.push(bone_name.to_string());
        }
    }
    let mut human = HumanState::construct(seed());
    human.runtime.poses = [Some(PoseId(1)), Some(PoseId(2)), Some(PoseId(3))];
    human.runtime.pose_back1_dir = [1.0, 0.0, 0.0];
    human.runtime.pose_back2_dir = [0.0, 0.0, 1.0];
    human.runtime.pose_neck_dir = [0.0, 0.0, 1.0];
    human.runtime.dead = true;

    // Identity quat has z-dir = [0, 0, 1]; angle to [1, 0, 0] is PI/2 (> max for 100ms)
    let mut rec = PoseRec {
        rots: [
            Some([1.0, 0.0, 0.0, 0.0]),
            Some([1.0, 0.0, 0.0, 0.0]),
            Some([1.0, 0.0, 0.0, 0.0]),
        ],
        set_dirs: Vec::new(),
        detached: Vec::new(),
    };
    human.pose_interpolate(100, &mut rec);
    assert!(human.runtime.pose_moving);
    assert!(rec.detached.is_empty());
    assert_eq!(rec.set_dirs.len(), 3);
    assert!(rec.set_dirs[0].1[0] > 0.0 && rec.set_dirs[0].1[2] > 0.0);

    // Large step (1000ms -> PI rad) snaps all poses and detaches dead human's poses
    rec.set_dirs.clear();
    human.pose_interpolate(1000, &mut rec);
    assert!(!human.runtime.pose_moving);
    assert_eq!(rec.set_dirs[0].1, [1.0, 0.0, 0.0]);
    assert_eq!(rec.detached, vec!["back1", "back2", "neck"]);
}
#[test]
// GAME 0x570570 (RVA 0x170570) C_human::Death
fn death_rva_170570_clears_motion_unlocks_cars_and_latches_dead() {
    #[derive(Default)]
    struct DeathMock {
        is_player: bool,
        shadow_del: usize,
        deact_keep_upper: Vec<bool>,
        ext_blends: Vec<f32>,
        police_del: usize,
        cam_modes: Vec<(i32, bool)>,
        lightness_del: usize,
        unlocked_cars: Vec<ActorReferenceId>,
        unlocked_vehicles: Vec<ActorReferenceId>,
    }
    impl HumanDeathBackend for DeathMock {
        fn del_human_shadow(&mut self) {
            self.shadow_del += 1;
        }
        fn deactivate_colls(&mut self, keep_upper: bool) {
            self.deact_keep_upper.push(keep_upper);
        }
        fn del_extended_anim(&mut self, blend: f32) {
            self.ext_blends.push(blend);
        }
        fn shvestky_del_person(&mut self) {
            self.police_del += 1;
        }
        fn is_player(&self) -> bool {
            self.is_player
        }
        fn camera_set_mode(&mut self, mode: i32, immediate: bool) {
            self.cam_modes.push((mode, immediate));
        }
        fn lightness_del(&mut self) {
            self.lightness_del += 1;
        }
        fn unlock_car(&mut self, car: ActorReferenceId) {
            self.unlocked_cars.push(car);
        }
        fn unlock_vehicle(&mut self, car: ActorReferenceId) {
            self.unlocked_vehicles.push(car);
        }
    }
    let mut human = HumanState::construct(seed());
    human.velocity = [1.0, 2.0, 3.0];
    human.runtime.last_velocity = [4.0, 5.0, 6.0];
    human.runtime.velocity_ramp = 0.8;
    human.base_frame = Some(FrameReferenceId::from_existing(9));
    human.runtime.locked_car = Some(ActorReferenceId::from_existing(11));
    human.runtime.locked_vehicle = Some(ActorReferenceId::from_existing(12));
    let mut mock = DeathMock {
        is_player: true,
        ..Default::default()
    };
    human.death(&mut mock);
    assert_eq!(human.velocity, [0.0; 3]);
    assert_eq!(human.runtime.last_velocity, [0.0; 3]);
    assert_eq!(human.runtime.velocity_ramp, 0.0);
    assert!(human.runtime.dead);
    assert!(!human.colls_active);
    assert!(human.runtime.locked_car.is_none());
    assert!(human.runtime.locked_vehicle.is_none());
    assert_eq!(mock.shadow_del, 1);
    assert_eq!(mock.deact_keep_upper, vec![true]);
    assert_eq!(mock.ext_blends, vec![4.0]);
    assert_eq!(mock.police_del, 1);
    assert_eq!(mock.cam_modes, vec![(CAMERA_DEATH, true)]);
    assert_eq!(mock.lightness_del, 1);
    assert_eq!(
        mock.unlocked_cars,
        vec![ActorReferenceId::from_existing(11)]
    );
    assert_eq!(
        mock.unlocked_vehicles,
        vec![ActorReferenceId::from_existing(12)]
    );
}

#[test]
// GAME 0x570660 (RVA 0x170660) C_human::Extern_AI_Update
fn extern_ai_update_rva_170660_ticks_machine_when_active_then_frame_and_colls() {
    struct ExtMock {
        active: bool,
        events: Vec<(&'static str, u32)>,
    }
    impl HumanExternAiUpdateBackend for ExtMock {
        fn anim_machine_is_active(&self) -> bool {
            self.active
        }
        fn anim_machine_tick(&mut self, time_ms: u32) {
            self.events.push(("anim", time_ms));
        }
        fn frame_tick(&mut self, time_ms: u32) {
            self.events.push(("frame", time_ms));
        }
        fn update_dyn_coll(&mut self) {
            self.events.push(("coll", 0));
        }
    }
    let mut human = HumanState::construct(seed());
    let mut m1 = ExtMock {
        active: true,
        events: Vec::new(),
    };
    human.extern_ai_update(33, &mut m1);
    assert_eq!(m1.events, vec![("anim", 33), ("frame", 33), ("coll", 0)]);

    let mut m2 = ExtMock {
        active: false,
        events: Vec::new(),
    };
    human.extern_ai_update(16, &mut m2);
    assert_eq!(m2.events, vec![("frame", 16), ("coll", 0)]);
}

#[test]
// GAME 0x5716d0 (RVA 0x1716d0) C_human::Intern_UseCar(bool)
fn intern_use_car_flag_rva_1716d0_seats_and_exits_faithfully() {
    #[derive(Default)]
    struct CarFlagMock {
        is_player: bool,
        formula: bool,
        speed_limits: Vec<i32>,
        engine_starts: usize,
        legs_hidden: Vec<bool>,
        dropped_count: usize,
        player_enter: usize,
        player_exit: usize,
        weapon_on: Vec<bool>,
    }
    impl HumanInternUseCarFlagBackend for CarFlagMock {
        fn is_player(&self) -> bool {
            self.is_player
        }
        fn game_initialized(&self) -> bool {
            true
        }
        fn car_is_formula(&self, _: ActorReferenceId) -> bool {
            self.formula
        }
        fn car_seat_pos(&self, _: ActorReferenceId, _: i32) -> [f32; 3] {
            [1.0, 2.0, 3.0]
        }
        fn person_anim(&mut self, _: f32, _: bool, _: bool) {}
        fn car_enable_sounds(&mut self, _: ActorReferenceId, _: bool) {}
        fn car_set_engine_on(&mut self, _: ActorReferenceId, on: bool, _: bool) {
            if on {
                self.engine_starts += 1;
            }
        }
        fn car_set_speed_limit(&mut self, _: ActorReferenceId, limit: i32) {
            self.speed_limits.push(limit);
        }
        fn car_lock_vehicle(&mut self, _: ActorReferenceId, _: bool) {}
        fn car_set_enter_protect1(&mut self, _: ActorReferenceId, _: i32, _: bool) {}
        fn frame_set_pos_dir_update_and_link(
            &mut self,
            _: [f32; 3],
            _: [f32; 3],
            _: ActorReferenceId,
        ) {
        }
        fn player_enter_car_setup(&mut self, _: ActorReferenceId, _: i32, _: bool) {
            self.player_enter += 1;
        }
        fn police_move_person(&mut self, _: Option<ActorReferenceId>) {}
        fn hide_legs(&mut self, hide: bool) {
            self.legs_hidden.push(hide);
        }
        fn add_human_shadow(&mut self) -> Option<FrameKey> {
            Some(FrameKey(77))
        }
        fn player_exit_car_cleanup(&mut self) {
            self.player_exit += 1;
        }
        fn inventory_set_in_car_false_dropped(
            &mut self,
            _: &mut HumanInventory,
        ) -> Vec<HumanInventoryItem> {
            vec![HumanInventoryItem::from_weapon_parts(
                GAMEITEM_THOMPSON,
                10,
                20,
            )]
        }
        fn drop_out_items(&mut self, items: &[HumanInventoryItem]) {
            self.dropped_count += items.len();
        }
        fn change_weapon_model(&mut self) {}
        fn set_weapon_model_on(&mut self, _: ModelKey, on: bool) {
            self.weapon_on.push(on);
        }
    }
    let mut human = HumanState::construct(seed());
    human.using_car = Some(ActorReferenceId::from_existing(5));
    human.seat = 0;
    human.speed_limiter = true;
    human.runtime.next_car_action = HUMAN_CAR_ACTION_CLIMB_OVER;
    human.runtime.weapon_model = Some(ModelKey(FrameKey(3)));
    let mut mock = CarFlagMock {
        is_player: true,
        formula: true,
        ..Default::default()
    };
    human.intern_use_car_flag(true, &mut mock);
    assert_eq!(human.car, Some(ActorReferenceId::from_existing(5)));
    assert_eq!(human.using_car, None);
    assert_eq!(human.action_state, HUMAN_ACTION_CAR);
    assert_eq!(human.next_anim_id, ANIM_FORMULE_STATIV);
    assert_eq!(
        human.runtime.next_car_action,
        HUMAN_CAR_ACTION_CLIMB_OVER + HUMAN_CAR_ACTION_DUE
    );
    assert_eq!(mock.speed_limits, vec![16]);
    assert_eq!(mock.legs_hidden, vec![true]);
    assert_eq!(mock.player_enter, 1);

    human.using_car = Some(ActorReferenceId::from_existing(5));
    human.intern_use_car_flag(false, &mut mock);
    assert_eq!(human.car, None);
    assert_eq!(human.runtime.fall, 0.1);
    assert_eq!(human.runtime.shadow_frame, Some(FrameKey(77)));
    assert_eq!(mock.dropped_count, 1);
    assert_eq!(mock.player_exit, 1);
    assert_eq!(mock.weapon_on, vec![true]);
}

#[test]
// GAME 0x571b90 (RVA 0x171b90) C_human::Intern_UseRailway
fn intern_use_railway_rva_171b90_transforms_into_and_out_of_wagon() {
    #[derive(Default)]
    struct RailMock {
        in_slots: Vec<usize>,
        out_slots: Vec<usize>,
        rain_states: Vec<bool>,
        recompiled: usize,
        unlocked: usize,
        swaps: Vec<bool>,
    }
    impl HumanInternUseRailwayBackend for RailMock {
        fn is_player(&self) -> bool {
            true
        }
        fn game_initialized(&self) -> bool {
            true
        }
        fn wagon_matrix(&self, _: ActorReferenceId, _: i32) -> [[f32; 4]; 4] {
            let mut m = mat4_identity();
            m[3][0] = 10.0;
            m
        }
        fn frame_local_pos_dir(&self) -> ([f32; 3], [f32; 3]) {
            ([2.0, 0.0, 0.0], [0.0, 0.0, 1.0])
        }
        fn frame_link_to_wagon(&mut self, _: ActorReferenceId, _: i32) {}
        fn frame_link_to_primary_sector(&mut self) {}
        fn frame_set_pos_dir_update(&mut self, _: [f32; 3], _: [f32; 3]) {}
        fn base_frame_world_pos(&self) -> Option<[f32; 3]> {
            Some([12.0, 0.0, 0.0])
        }
        fn scene_set_frame_sector_pos(&mut self, _: [f32; 3]) {}
        fn dyn_get_in_railway(&mut self, slot: usize, _: ActorReferenceId, _: i32) {
            self.in_slots.push(slot);
        }
        fn dyn_get_out_railway(&mut self, slot: usize, _: ActorReferenceId, _: i32) {
            self.out_slots.push(slot);
        }
        fn anim_machine_recompile_matrix(&mut self, _: &[[f32; 4]; 4]) {
            self.recompiled += 1;
        }
        fn camera_link_wagon(&mut self, _: ActorReferenceId, _: i32) {}
        fn camera_unlink(&mut self) {}
        fn camera_is_inside_view(&self) -> bool {
            false
        }
        fn frame_set_on(&mut self, _: bool) {}
        fn rail_swap_entries(&mut self, _: ActorReferenceId, entering: bool) {
            self.swaps.push(entering);
        }
        fn rail_unlock(&mut self, _: ActorReferenceId) {
            self.unlocked += 1;
        }
        fn police_move_person(&mut self, _: Option<ActorReferenceId>) {}
        fn rail_set_rain_dummy(&mut self, _: ActorReferenceId, _: i32, on: bool) {
            self.rain_states.push(on);
        }
        fn add_human_shadow(&mut self) -> Option<FrameKey> {
            Some(FrameKey(88))
        }
    }
    let mut human = HumanState::construct(seed());
    human.using_car = Some(ActorReferenceId::from_existing(20));
    human.wagon = 1;
    human.runtime.pos = [12.0, 0.0, 0.0];
    human.dir = [0.0, 0.0, 1.0];
    let mut mock = RailMock::default();
    human.intern_use_railway(true, &mut mock);
    assert_eq!(human.car, Some(ActorReferenceId::from_existing(20)));
    assert!((human.runtime.pos[0] - 2.0).abs() < 1e-4);
    assert_eq!(mock.rain_states, vec![true]);
    assert_eq!(mock.swaps, vec![true]);

    human.intern_use_railway(false, &mut mock);
    assert_eq!(human.car, None);
    assert!((human.runtime.pos[0] - 12.0).abs() < 1e-4);
    assert_eq!(human.runtime.shadow_frame, Some(FrameKey(88)));
    assert_eq!(mock.rain_states, vec![true, false]);
    assert_eq!(mock.recompiled, 2);
    assert_eq!(mock.unlocked, 2);
}

#[test]
// GAME 0x5721b0 (RVA 0x1721b0) C_human::_intern_UseCarTruck
fn intern_use_car_truck_rva_1721b0_mounts_and_dismounts_truck_bed() {
    #[derive(Default)]
    struct TruckMock {
        can_use: bool,
        added: usize,
        removed: usize,
        cam_modes: Vec<i32>,
        shadow_del: usize,
    }
    impl HumanCollisionProbe for TruckMock {
        fn test_line_v(
            &mut self,
            _: [f32; 3],
            _: [f32; 3],
            _: u32,
            _: u32,
        ) -> Option<CollisionLineHit> {
            Some(CollisionLineHit {
                pos: [0.0, 0.0, 0.0],
                normal: [0.0, 1.0, 0.0],
                material: 0,
            })
        }
    }
    impl HumanInternUseCarTruckBackend for TruckMock {
        fn is_player(&self) -> bool {
            true
        }
        fn game_initialized(&self) -> bool {
            true
        }
        fn can_use_truck(&self, _: ActorReferenceId) -> bool {
            self.can_use
        }
        fn truck_pos_dir(&self, _: ActorReferenceId) -> ([f32; 3], [f32; 3]) {
            ([0.0, 1.2, -2.0], [0.0, 0.0, 1.0])
        }
        fn truck_matrix(&self, _: ActorReferenceId) -> [[f32; 4]; 4] {
            let mut m = mat4_identity();
            m[3][2] = 5.0;
            m
        }
        fn truck_world_dir(&self, _: ActorReferenceId) -> [f32; 3] {
            [0.0, 0.0, 1.0]
        }
        fn truck_nav_exit_pos(&self, _: ActorReferenceId, _: f32) -> [f32; 3] {
            [2.0, 0.0, 0.0]
        }
        fn frame_link_to_truck(&mut self, _: ActorReferenceId) {}
        fn frame_link_to_primary_sector(&mut self) {}
        fn frame_set_pos_dir_update(&mut self, _: [f32; 3], _: [f32; 3]) {}
        fn truck_dc_add_person(&mut self, _: ActorReferenceId) {
            self.added += 1;
        }
        fn truck_dc_del_person(&mut self, _: ActorReferenceId) {
            self.removed += 1;
        }
        fn dyn_get_in_truck(&mut self, _: usize, _: ActorReferenceId) {}
        fn dyn_get_out_truck(&mut self, _: usize, _: ActorReferenceId) {}
        fn del_human_shadow(&mut self) {
            self.shadow_del += 1;
        }
        fn add_human_shadow(&mut self) -> Option<FrameKey> {
            Some(FrameKey(9))
        }
        fn anim_machine_reset(&mut self) {}
        fn camera_link_truck(&mut self, _: ActorReferenceId) {}
        fn camera_set_mode(&mut self, mode: i32, _: bool) {
            self.cam_modes.push(mode);
        }
        fn camera_unlink(&mut self) {}
        fn police_move_person(&mut self, _: Option<ActorReferenceId>) {}
    }
    let mut human = HumanState::construct(seed());
    let mut mock = TruckMock {
        can_use: true,
        ..Default::default()
    };
    human.intern_use_car_truck(Some(ActorReferenceId::from_existing(33)), true, &mut mock);
    assert_eq!(human.car, Some(ActorReferenceId::from_existing(33)));
    assert_eq!(human.seat, HUMAN_SEAT_NONE);
    assert_eq!(human.action_state, HUMAN_ACTION_STAND);
    assert_eq!(mock.added, 1);
    assert_eq!(mock.cam_modes, vec![CAMERA_P_BEHIND_TRUCK]);

    human.intern_use_car_truck(Some(ActorReferenceId::from_existing(33)), false, &mut mock);
    assert_eq!(human.car, None);
    assert_eq!(human.runtime.pos, [2.0, 0.0, 5.0]);
    assert_eq!(mock.removed, 1);
}

#[test]
// GAME 0x572530 (RVA 0x172530) C_human::ThrowFromCarTruck
fn throw_from_car_truck_rva_172530_applies_damage_death_and_hit_fall() {
    #[derive(Default)]
    struct ThrowMock {
        death_talks: usize,
        drops: usize,
        free_hands: usize,
        screams: Vec<u32>,
        movements: usize,
    }
    impl HumanThrowFromCarTruckBackend for ThrowMock {
        fn is_player(&self) -> bool {
            false
        }
        fn game_initialized(&self) -> bool {
            true
        }
        fn actor_is_car(&self, _: ActorReferenceId) -> bool {
            true
        }
        fn frame_link_to_primary_sector_upd(&mut self) {}
        fn frame_local_pos_dir(&self) -> ([f32; 3], [f32; 3]) {
            ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0])
        }
        fn frame_set_dir_update(&mut self, _: [f32; 3]) {}
        fn truck_dc_del_person(&mut self, _: ActorReferenceId) {}
        fn dyn_get_out_truck(&mut self, _: usize, _: ActorReferenceId) {}
        fn add_human_shadow(&mut self) -> Option<FrameKey> {
            Some(FrameKey(4))
        }
        fn camera_unlink(&mut self) {}
        fn police_move_person(&mut self, _: Option<ActorReferenceId>) {}
        fn death_human_talk(&mut self) {
            self.death_talks += 1;
        }
        fn do_weapon_drop(&mut self) {
            self.drops += 1;
        }
        fn free_hand(&mut self) {
            self.free_hands += 1;
        }
        fn rnd(&mut self, _: u32) -> u32 {
            1
        }
        fn movement_1(&mut self) {
            self.movements += 1;
        }
        fn new_scream(&mut self, voice_id: u32) {
            self.screams.push(voice_id);
        }
    }
    let mut human = HumanState::construct(seed());
    human.alive = true;
    human.car = Some(ActorReferenceId::from_existing(40));
    human.seat = HUMAN_SEAT_NONE;
    human
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_ENERGY, 15.0f32.to_bits());
    let mut mock = ThrowMock::default();
    human.throw_from_car_truck([0.0, 0.0, 1.0], 20.0, &mut mock);
    assert_eq!(human.car, None);
    assert!(!human.alive);
    assert_eq!(
        human
            .current_properties
            .float_component(HUMAN_PROPERTY_ENERGY),
        0.0
    );
    assert_eq!(human.action_state, HUMAN_ACTION_STEPS);
    assert_eq!(human.anim_steps[0].anim_id, ANIM_SMRT_PAD_DOPREDU_A);
    assert_eq!(mock.death_talks, 1);
    assert_eq!(mock.drops, 1);
    assert_eq!(mock.free_hands, 1);
    assert_eq!(mock.movements, 1);
    assert_eq!(mock.screams, vec![VOICE_DEATH + 1]);
}

#[test]
// GAME 0x5757c0 (RVA 0x1757c0) C_human::GameDone
fn human_game_done_rva_1757c0_releases_resources_and_restores_traffic() {
    #[derive(Default)]
    struct DoneMock {
        orig_restored: Vec<String>,
        poses_detached: Vec<String>,
        sounds_stopped: usize,
        models_released: usize,
        traffic_restored: Vec<u32>,
        scene_added: usize,
    }
    impl HumanGameDoneBackend for DoneMock {
        fn car_is_truck(&self, _: ActorReferenceId) -> bool {
            false
        }
        fn dyn_get_out_truck(&mut self, _: usize, _: ActorReferenceId) {}
        fn intern_change_model(&mut self, orig_model: &str, _: bool) {
            self.orig_restored.push(orig_model.to_string());
        }
        fn hide_legs(&mut self, _: bool) {}
        fn unlink_and_release_frame(&mut self, _: FrameKey) {}
        fn del_using_object(&mut self, _: usize) {}
        fn actor_game_done(&mut self) {}
        fn lightness_del(&mut self) {}
        fn del_human_shadow(&mut self) {}
        fn anim_machine_stop_anims(&mut self) {}
        fn has_frame(&self) -> bool {
            true
        }
        fn frame_set_on(&mut self, _: bool) {}
        fn scene_add_frame(&mut self) {
            self.scene_added += 1;
        }
        fn release_main_frame(&mut self) {}
        fn detach_and_release_pose(&mut self, bone: &str, _: PoseId) {
            self.poses_detached.push(bone.to_string());
        }
        fn erase_dyn_colls(&mut self) {}
        fn stop_and_release_sound(&mut self, _: SoundKey) {
            self.sounds_stopped += 1;
        }
        fn clear_notify_callback(&mut self) {}
        fn unlink_and_release_model(&mut self, _: ModelKey) {
            self.models_released += 1;
        }
        fn relink_target_to_frame(&mut self, _: FrameReferenceId) {}
        fn is_game_done(&self) -> bool {
            false
        }
        fn restore_traffic_element(&mut self, element: u32, _: [f32; 3], _: [f32; 3]) {
            self.traffic_restored.push(element);
        }
    }
    let mut human = HumanState::construct(seed());
    human.runtime.orig_model = Some("tommy.4ds".to_string());
    human.runtime.poses = [Some(PoseId(1)), None, Some(PoseId(3))];
    human.runtime.step_sound = Some(SoundKey::for_test(
        FrameKey(1),
        FrameReferenceId::from_existing(1),
    ));
    human.runtime.voice = Some(SoundKey::for_test(
        FrameKey(2),
        FrameReferenceId::from_existing(2),
    ));
    human.runtime.weapon_model = Some(ModelKey(FrameKey(4)));
    human.runtime.traffic_element = Some(99);
    human.runtime.move_anims.push(MoveAnimSlot {
        id: 6,
        name: "w.i3d".into(),
    });
    let mut mock = DoneMock::default();
    human.human_game_done(&mut mock);
    assert_eq!(mock.orig_restored, vec!["tommy.4ds"]);
    assert_eq!(mock.poses_detached, vec!["back1", "neck"]);
    assert_eq!(mock.sounds_stopped, 2);
    assert_eq!(mock.models_released, 1);
    assert_eq!(mock.traffic_restored, vec![99]);
    assert_eq!(mock.scene_added, 1);
    assert!(human.runtime.move_anims.is_empty());
    assert!(human.runtime.orig_model.is_none());
}

#[test]
// GAME 0x584620 (RVA 0x184620) C_human::Shooting
fn shooting_rva_184620_fires_spread_consumes_ammo_and_triggers_colt_effect() {
    #[derive(Default)]
    struct ShootMock {
        shoots: Vec<(i32, f32)>,
        lights: usize,
        effects: Vec<i32>,
        fire_anims: Vec<String>,
        reloads: usize,
    }
    impl HumanShootingBackend for ShootMock {
        fn is_player(&self) -> bool {
            true
        }
        fn fire_step_is_end(&self, _: FireActionTable, _: i32) -> bool {
            true
        }
        fn change_weapon_model(&mut self) {}
        fn do_reload(&mut self) {
            self.reloads += 1;
        }
        fn actor_is_car(&self, _: ActorReferenceId) -> bool {
            false
        }
        fn actor_is_railway(&self, _: ActorReferenceId) -> bool {
            false
        }
        fn car_is_seat_left(&self, _: ActorReferenceId, _: i32) -> bool {
            true
        }
        fn repair_weapon_position(&mut self) {}
        fn rnd(&mut self, _: u32) -> u32 {
            100
        }
        fn rnd_float(&mut self) -> f32 {
            0.0
        }
        fn game_cheats(&self) -> u32 {
            0
        }
        fn game_time(&self) -> u32 {
            5555
        }
        fn game_effects_option(&self) -> u32 {
            OPTION_HIGH as u32
        }
        fn weapon_def(&self) -> ShootingWeaponDef {
            ShootingWeaponDef {
                accuracy: 1.0,
                range: 80.0,
                power: 25.0,
                flags: 0,
                fire_anim: 1,
                fire_table: FireActionTable::Custom,
            }
        }
        fn shot_frame_world_pos(&self) -> [f32; 3] {
            [0.0, 1.5, 0.0]
        }
        fn frame_world_dir(&self) -> [f32; 3] {
            [0.0, 0.0, 1.0]
        }
        fn fire_target_world_pos(&self, _: FrameReferenceId) -> [f32; 3] {
            [0.0, 1.5, 10.0]
        }
        fn active_camera_world_pos(&self) -> [f32; 3] {
            [0.0, 1.7, 0.0]
        }
        fn spawn_grenade_shot(&mut self, _: [f32; 3], _: [f32; 3]) {}
        fn shvestky_active(&self) -> bool {
            false
        }
        fn shvestky_firing(&mut self) {}
        fn player_recoil(&self) -> f32 {
            0.0
        }
        fn player_shoot_de_aimed(&mut self) {}
        fn railway_hit_wagon(
            &mut self,
            _: ActorReferenceId,
            _: i32,
            _: [f32; 3],
            _: [f32; 3],
            _: f32,
        ) -> bool {
            false
        }
        fn new_shoot(&mut self, _: [f32; 3], _: [f32; 3], power: f32, _: i32, count: i32) {
            self.shoots.push((count, power));
        }
        fn add_shoot_light(&mut self, _: [f32; 3], _: f32, _: u32, _: u32) {
            self.lights += 1;
        }
        fn inventory_vystrel(&mut self, inv: &mut HumanInventory) {
            let l = inv.right_hand().ammo_loaded().saturating_sub(1);
            let s = inv.right_hand().ammo_spare();
            inv.right_hand_mut().set_ammo(l, s);
        }
        fn inventory_muze_nabit_jeden(&self, _: &HumanInventory) -> bool {
            false
        }
        fn start_weapon_effect(&mut self, effect: i32) {
            self.effects.push(effect);
        }
        fn ff_shot(&mut self) {}
        fn weapon_sound_fire(&mut self, _: SoundKey, _: [f32; 3], _: bool) {}
        fn play_fire_extended_anim(&mut self, name: &str) {
            self.fire_anims.push(name.to_string());
        }
    }
    let mut human = HumanState::construct(seed());
    human.runtime.actor_type = ACTOR_PLAYER;
    human.runtime.shot_frame = Some(FrameKey(1));
    human.runtime.throw_dir = [0.0, 1.5, 20.0];
    human
        .inventory
        .set_right_hand(HumanInventoryItem::from_weapon_parts(
            GAMEITEM_COLT_1911 as u16,
            1,
            7,
        ));
    let mut mock = ShootMock::default();
    human.shooting(&mut mock);
    assert_eq!(mock.shoots, vec![(1, 25.0)]);
    assert_eq!(mock.lights, 1);
    assert_eq!(mock.effects, vec![WEAPON_EFFECT_LAST_SHOT]);
    assert!(human.reload_effects);
    assert_eq!(mock.fire_anims, vec!["gun01 stoj Fire.i3d"]);
    // Empty clip with spare triggers player auto-reload.
    human.shooting(&mut mock);
    assert_eq!(mock.reloads, 1);
}

#[test]
// GAME 0x58b8d0 (RVA 0x18b8d0) C_human::RecompileDeathPos
fn recompile_death_pos_rva_18b8d0_settles_body_and_sets_death_length() {
    struct RecompileMock {
        stopped: bool,
        rot_updates: usize,
        pos_updates: usize,
    }
    impl HumanCollisionProbe for RecompileMock {
        fn test_line_v(
            &mut self,
            from: [f32; 3],
            _: [f32; 3],
            _: u32,
            _: u32,
        ) -> Option<CollisionLineHit> {
            Some(CollisionLineHit {
                pos: [from[0], 0.0, from[2]],
                normal: [0.0, 1.0, 0.0],
                material: 0,
            })
        }
    }
    impl HumanRecompileDeathPosBackend for RecompileMock {
        fn lookup_anim_name(&self, _: i32) -> Option<String> {
            Some("death?.i3d".into())
        }
        fn load_and_pose_last_frame(&mut self, name: &str) -> Option<u32> {
            assert_eq!(name, "deathL.i3d");
            Some(901)
        }
        fn stop_last_frame_channel(&mut self) {
            self.stopped = true;
        }
        fn child_world_pos(&self, name: &str) -> Option<[f32; 3]> {
            Some(match name {
                "neck" => [0.0, 0.2, 0.8],
                "r_foot" => [0.2, 0.1, -0.8],
                "l_foot" => [-0.2, 0.1, -0.8],
                "base" => [0.0, 0.15, 0.0],
                _ => return None,
            })
        }
        fn frame_pos(&self) -> [f32; 3] {
            [0.0, 0.5, 0.0]
        }
        fn frame_rot(&self) -> [f32; 4] {
            [1.0, 0.0, 0.0, 0.0]
        }
        fn frame_dir(&self) -> [f32; 3] {
            [0.0, 0.0, 1.0]
        }
        fn frame_world_matrix(&self) -> [[f32; 4]; 4] {
            let mut m = mat4_identity();
            m[3][1] = 0.5;
            m
        }
        fn frame_parent_matrix(&self) -> [[f32; 4]; 4] {
            mat4_identity()
        }
        fn frame_set_rot_update(&mut self, _: [f32; 4]) {
            self.rot_updates += 1;
        }
        fn frame_set_pos_update(&mut self, _: [f32; 3]) {
            self.pos_updates += 1;
        }
    }
    let mut human = HumanState::construct(seed());
    human.runtime.anim_left = true;
    let mut mock = RecompileMock {
        stopped: false,
        rot_updates: 0,
        pos_updates: 0,
    };
    human.recompile_death_pos(&mut mock);
    assert!(human.runtime.death_pos_set);
    assert_eq!(human.runtime.death_length, 300);
    assert!(mock.stopped);
    assert_eq!(mock.rot_updates, 1);
}

#[test]
// GAME 0x56b8d0 (RVA 0x16b8d0) C_human::PlayStep
fn play_step_rva_16b8d0_blends_position_channels_and_ticks_model() {
    #[derive(Default)]
    struct StepMock {
        scaled_time: i32,
        stopped: Vec<u32>,
        blends: Vec<(u32, f32)>,
        ticks: Vec<i32>,
        placed_pos: Option<[f32; 3]>,
        sector_pos: Option<[f32; 3]>,
    }
    impl HumanPlayStepBackend for StepMock {
        fn cutscene_scaled_time(&self) -> i32 {
            self.scaled_time
        }
        fn call_person_anim(&mut self, _: &mut HumanState, _: f32, _: bool, _: bool) {}
        fn cutscene_track(&self, _: usize) -> Option<HumanPlaybackTrack<'_>> {
            None
        }
        fn model_stop_animation(&mut self, channel: u32) {
            self.stopped.push(channel);
        }
        fn model_set_anim_blend(&mut self, channel: u32, blend: f32) {
            self.blends.push((channel, blend));
        }
        fn model_tick(&mut self, _: &mut HumanState, dt_ms: i32) {
            self.ticks.push(dt_ms);
        }
        fn model_update(&mut self) {}
        fn frame_set_pos_rot_update(&mut self, pos: [f32; 3], _: [f32; 4]) {
            self.placed_pos = Some(pos);
        }
        fn frame_world_pos(&mut self) -> [f32; 3] {
            self.placed_pos.unwrap_or([0.0; 3])
        }
        fn base_frame_world_pos(&mut self) -> Option<[f32; 3]> {
            None
        }
        fn scene_set_frame_sector_pos(&mut self, pos: [f32; 3]) {
            self.sector_pos = Some(pos);
        }
    }
    let mut human = HumanState::construct(seed());
    human.runtime.cutscene_records.push_checked(HumanRecord {
        time: 0,
        rec_type: HUMAN_REC_TYPE_PLAIN,
        pos: [0.0, 0.0, 0.0],
        rot: [1.0, 0.0, 0.0, 0.0],
        anim: 6,
        anim_pos: 0,
        pose_pos: [0.0; 3],
    });
    human.runtime.cutscene_records.push_checked(HumanRecord {
        time: 100,
        rec_type: HUMAN_REC_TYPE_PLAIN,
        pos: [10.0, 0.0, 0.0],
        rot: [1.0, 0.0, 0.0, 0.0],
        anim: 6,
        anim_pos: 0,
        pose_pos: [0.0; 3],
    });
    human.runtime.cutscene_records.cur = Some(0);
    human.runtime.cutscene_step = 300;
    human.runtime.cutscene_blending = true;
    human.runtime.cutscene_channel_0 = true;
    human.runtime.cutscene_blend = 0.0;
    let mut mock = StepMock {
        scaled_time: 50,
        ..Default::default()
    };
    human.play_step(16, &mut mock);
    assert_eq!(human.runtime.cutscene_step, -1);
    assert!(!human.runtime.cutscene_blending);
    assert_eq!(mock.stopped, vec![1]);
    assert_eq!(mock.ticks, vec![300]);
    assert_eq!(mock.placed_pos, Some([5.0, 0.0, 0.0]));
    assert_eq!(mock.sector_pos, Some([5.0, 0.5, 0.0]));
}

#[test]
// GAME 0x56c6e0 (RVA 0x16c6e0) C_human::DumpRecords
fn dump_records_rva_16c6e0_formats_exact_native_dump() {
    let mut human = HumanState::construct(seed());
    human.runtime.cutscene_records.push_checked(HumanRecord {
        time: 100,
        rec_type: HUMAN_REC_TYPE_PLAIN,
        pos: [0.0; 3],
        rot: [1.0, 0.0, 0.0, 0.0],
        anim: 0x0006 | HUMAN_REC_ANIM_LOOP,
        anim_pos: 0,
        pose_pos: [0.0; 3],
    });
    human.runtime.cutscene_records.push_checked(HumanRecord {
        time: 250,
        rec_type: HUMAN_REC_TYPE_PLAIN,
        pos: [1.0, 0.0, 0.0],
        rot: [1.0, 0.0, 0.0, 0.0],
        anim: 0x0401 | HUMAN_REC_ANIM_TCK,
        anim_pos: 0,
        pose_pos: [0.0; 3],
    });
    let dump = human.dump_records("tommy");
    assert_eq!(dump.filename, "tommy.dump");
    assert_eq!(
        dump.content,
        "lastKeyTime = 250\n\
         key[0](100):   animid = 6      animflags = 8192\n\
         key[1](250):   animid = 1025      animflags = 4096\n"
    );
}
#[test]
// GAME 0x5747d0 (RVA 0x1747d0) C_human::ShiftAnimation
fn rva_1747d0_shift_animation_substitutes_side_and_ticks_matching_notes() {
    struct ShiftRec {
        resolved_names: Vec<String>,
        ticks: Vec<i32>,
    }
    impl HumanShiftAnimationBackend for ShiftRec {
        fn lookup_anim_name(&self, anim_id: i32) -> Option<String> {
            if anim_id == 42 {
                Some("AutoSmNas F?.i3d".to_string())
            } else {
                None
            }
        }
        fn note_keys_for_anim(
            &mut self,
            resolved_name: &str,
            link_name: &str,
        ) -> Option<Vec<(i32, i16)>> {
            assert_eq!(link_name, "notify");
            self.resolved_names.push(resolved_name.to_string());
            Some(vec![(120, 0x56), (300, 0x10), (450, 0x56)])
        }
        fn tick_anim_machine_and_frame(&mut self, time: i32) {
            self.ticks.push(time);
        }
    }
    let mut human = HumanState::construct(seed());
    let mut rec = ShiftRec {
        resolved_names: Vec::new(),
        ticks: Vec::new(),
    };
    // Unknown anim_id -> 0 ticks
    assert_eq!(human.shift_animation(NOTE_SKIP_DOOR, &mut rec), 0);

    human.anim_id = 42;
    human.runtime.anim_left = true;
    assert_eq!(human.shift_animation(NOTE_SKIP_DOOR, &mut rec), 2);
    assert_eq!(rec.resolved_names, vec!["AutoSmNas FL.i3d"]);
    assert_eq!(rec.ticks, vec![120, 450]);

    human.runtime.anim_left = false;
    rec.ticks.clear();
    assert_eq!(human.shift_animation(0x10, &mut rec), 1);
    assert_eq!(rec.resolved_names[1], "AutoSmNas FR.i3d");
    assert_eq!(rec.ticks, vec![300]);
}
#[test]
// GAME 0x5748f0 (RVA 0x1748f0) C_human::ChangeState
fn rva_1748f0_change_state_handles_active_dead_none_fallthrough_and_inactive() {
    #[derive(Default)]
    struct StateRec {
        is_entity: bool,
        has_use_ab: bool,
        activated: Vec<i32>,
        deactivated: Vec<bool>,
        added_entity_uo: usize,
        deleted_entity_uo: usize,
        added_shadows: usize,
        deleted_shadows: usize,
        frame_ticks: Vec<u32>,
        dead_uos: Vec<HumanDeadBodyUsingObject>,
        pose_validates: Vec<bool>,
    }
    impl HumanChangeStateBackend for StateRec {
        fn is_entity(&self) -> bool {
            self.is_entity
        }
        fn has_event_use_ab(&self) -> bool {
            self.has_use_ab
        }
        fn activate_colls(&mut self, mode: i32) {
            self.activated.push(mode);
        }
        fn deactivate_colls(&mut self, keep_upper: bool) {
            self.deactivated.push(keep_upper);
        }
        fn add_entity_using_object(&mut self) {
            self.added_entity_uo += 1;
        }
        fn del_entity_using_object(&mut self) {
            self.deleted_entity_uo += 1;
        }
        fn add_human_shadow(&mut self) -> Option<FrameKey> {
            self.added_shadows += 1;
            Some(FrameKey(700))
        }
        fn del_human_shadow(&mut self) {
            self.deleted_shadows += 1;
        }
        fn channel_anim_state(&self, channel: usize) -> Option<(u32, u32, f32)> {
            match channel {
                0 => Some((1000, 400, 0.8)),
                1 => Some((500, 200, 0.3)), // blend <= 0.5 skipped
                _ => None,
            }
        }
        fn tick_frame(&mut self, delta_ms: u32) {
            self.frame_ticks.push(delta_ms);
        }
        fn find_back1_world_pos(&self) -> Option<[f32; 3]> {
            Some([1.0, 2.0, 3.0])
        }
        fn add_dead_body_using_object(&mut self, obj: HumanDeadBodyUsingObject) {
            self.dead_uos.push(obj);
        }
        fn pose_validate(&mut self, valid: bool) {
            self.pose_validates.push(valid);
        }
    }
    let mut human = HumanState::construct(seed());
    human.runtime.act_state = ACTSTATE_ACTIVE;
    human.runtime.ab_created = true;
    let mut rec = StateRec {
        is_entity: true,
        has_use_ab: true,
        ..Default::default()
    };
    human.change_state(&mut rec);
    assert!(human.colls_active);
    assert_eq!(rec.activated, vec![HUMAN_COLLS_ALL]);
    assert_eq!(rec.added_entity_uo, 1);
    assert_eq!(human.runtime.shadow_frame, Some(FrameKey(700)));

    // ACTSTATE_NONE while dead finishes channel 0, stages both dead-body using objects,
    // calls PoseValidate(false), and falls through into ACTSTATE_INACTIVE cleanup.
    human.runtime.dead = true;
    human.runtime.act_state = ACTSTATE_NONE;
    human.change_state(&mut rec);
    assert_eq!(rec.frame_ticks, vec![600]);
    assert_eq!(rec.dead_uos.len(), 1);
    assert_eq!(rec.dead_uos[0].pos, [1.0, 2.5, 3.0]);
    assert_eq!(rec.dead_uos[0].ammo_loaded, USING_ACTION_SEARCH_DEAD_BODY);
    assert_eq!(
        human.runtime.using_objects[1].unwrap().ammo_loaded,
        USING_ACTION_MOVE_DEAD_BODY
    );
    assert_eq!(rec.pose_validates, vec![false]);
    assert!(!human.colls_active);
    assert_eq!(rec.deactivated, vec![true]);
    assert_eq!(rec.deleted_entity_uo, 1);
    assert_eq!(rec.deleted_shadows, 1);
    assert_eq!(human.runtime.shadow_frame, None);
}
#[test]
// GAME 0x575ca0 (RVA 0x175ca0) C_human::CreateDynColls (mafia-re 113b5b6
// game/actors/C_human.cpp:3561): explicit unsupported stub, frame/
// collision owners; invoking it files no owner.
fn rva_175ca0_create_dyn_colls_stub_runs_without_state() {
    HumanState::create_dyn_colls_unsupported();
}
#[test]
// GAME 0x575ed0 (RVA 0x175ed0) C_human::EraseDynColls (mafia-re 113b5b6
// game/actors/C_human.cpp:3598): explicit unsupported stub, collision
// owner; invoking it touches no staged words.
fn rva_175ed0_erase_dyn_colls_stub_runs_without_state() {
    HumanState::erase_dyn_colls_unsupported();
}
#[test]
// GAME 0x576040 (RVA 0x176040) C_human::UpdateDynColl
fn rva_176040_update_dyn_coll_handles_on_foot_rail_and_dead_upper() {
    let mut human = HumanState::construct(seed());
    human.colls_active = true;
    let mut slots = [
        Some(DynCollUpdateSlot {
            flags: DYNCOLLF_LOWER,
            frame_world_pos: [1.0, 2.0, 3.0],
            sphere_pos: [0.0; 3],
        }),
        Some(DynCollUpdateSlot {
            flags: DYNCOLLF_UPPER,
            frame_world_pos: [4.0, 5.0, 6.0],
            sphere_pos: [0.0; 3],
        }),
    ];
    // On foot with lower_coll_off -> only upper updated
    human.runtime.lower_coll_off = true;
    let mut updates = Vec::new();
    human.update_dyn_coll(&mut slots, None, None, &mut |i, p| updates.push((i, p)));
    assert_eq!(updates, vec![(1, [4.0, 4.7, 6.0])]);
    assert_eq!(slots[0].unwrap().sphere_pos, [0.0; 3]);

    // On train: transforms into inverse parent matrix without calling DynUpdate
    human.car = Some(ActorReferenceId::from_existing(9));
    let mut parent = mat4_identity();
    parent[3] = [10.0, 0.0, 0.0, 1.0];
    updates.clear();
    human.update_dyn_coll(
        &mut slots,
        Some(ACTOR_RAILWAY),
        Some(parent),
        &mut |i, p| updates.push((i, p)),
    );
    assert!(updates.is_empty());
    assert!((slots[0].unwrap().sphere_pos[0] - (-9.0)).abs() < 1e-5);
    assert!((slots[0].unwrap().sphere_pos[1] - 2.8).abs() < 1e-5);
    assert!((slots[1].unwrap().sphere_pos[0] - (-6.0)).abs() < 1e-5);

    // Inactive & dead on foot -> updates only upper sphere
    human.car = None;
    human.colls_active = false;
    human.runtime.dead = true;
    human.update_dyn_coll(&mut slots, None, None, &mut |i, p| updates.push((i, p)));
    assert_eq!(updates, vec![(1, [4.0, 4.7, 6.0])]);
}
#[test]
// GAME 0x579630 (RVA 0x179630) C_human::PoseSetPoseNormal
fn rva_179630_pose_set_pose_normal_blends_back_and_head_within_half_pi() {
    let mut human = HumanState::construct(seed());
    human.dir = [0.0, 0.0, 1.0];
    human.base_frame = Some(FrameReferenceId::from_existing(1));
    human.runtime.pose_flags = HUMAN_POSEF_AIMED | HUMAN_POSEF_NULL_ROTATE;
    let ctx = HumanPoseTargetContext {
        car_is_car: false,
        neck_world_pos: Some([0.0, 1.5, 0.0]),
        frame_world_dir: [0.0, 0.0, 1.0],
        frame_matrix: mat4_identity(),
    };
    // Behind human (> PI/2) -> rejected
    assert!(!human.pose_set_pose_normal([0.0, 1.5, -5.0], &ctx));
    // Ahead and to the right (45 deg <= PI/2) -> accepted
    assert!(human.pose_set_pose_normal([1.0, 1.5, 1.0], &ctx));
    assert_eq!(human.runtime.pose_back1_dir, human.runtime.pose_back2_dir);
    assert!(human.runtime.pose_neck_dir[0] > human.runtime.pose_back1_dir[0]);
    assert_eq!(human.runtime.pose_flags & HUMAN_POSEF_AIMED, 0);
    assert_eq!(human.runtime.pose_flags & HUMAN_POSEF_NULL_ROTATE, 0);
    assert_eq!(human.runtime.pose_flags & HUMAN_POSEF_NEW, HUMAN_POSEF_NEW);
    assert!(human.runtime.pose_moving);
    assert_eq!(human.runtime.pose_pos, [1.0, 1.5, 1.0]);
}
#[test]
// GAME 0x579ea0 (RVA 0x179ea0) C_human::PoseSetPoseAimed
fn rva_179ea0_pose_set_pose_aimed_enforces_pi_over_3_and_keeps_neck_straight() {
    let mut human = HumanState::construct(seed());
    human.dir = [0.0, 0.0, 1.0];
    human.base_frame = Some(FrameReferenceId::from_existing(1));
    let ctx = HumanPoseTargetContext {
        car_is_car: false,
        neck_world_pos: Some([0.0, 1.5, 0.0]),
        frame_world_dir: [0.0, 0.0, 1.0],
        frame_matrix: mat4_identity(),
    };
    // 75 deg (> PI/3) -> rejected
    assert!(!human.pose_set_pose_aimed([3.732, 1.5, 1.0], &ctx));
    // 30 deg (<= PI/3) -> accepted
    assert!(human.pose_set_pose_aimed([0.5, 1.5, 1.0], &ctx));
    assert_eq!(human.runtime.pose_neck_dir, [0.0, 0.0, 1.0]);
    assert_eq!(
        human.runtime.pose_flags & (HUMAN_POSEF_NEW | HUMAN_POSEF_AIMED),
        HUMAN_POSEF_NEW | HUMAN_POSEF_AIMED
    );
    assert_eq!(human.runtime.pose_flags & HUMAN_POSEF_NULL_ROTATE, 0);
}
#[test]
// GAME 0x57ec20 (RVA 0x17ec20) C_human::ChangeWeaponModel (mafia-re
// 113b5b6 game/actors/C_human.cpp:5773): explicit unsupported stub,
// model/animation owners; invoking it touches no staged words.
fn rva_17ec20_change_weapon_model_stub_runs_without_state() {
    HumanState::change_weapon_model_unsupported();
}
#[test]
// GAME 0x57faa0 (RVA 0x17faa0) C_human::DropOutItems
fn rva_17faa0_drop_out_items_spawns_truncated_weapons_with_hit_sounds() {
    #[derive(Default)]
    struct DropRec {
        cleared_ind: u32,
        spawns: Vec<DroppedWeaponSpawn>,
    }
    impl HumanDropOutItemsBackend for DropRec {
        fn rnd(&mut self, _max: u32) -> u32 {
            1234
        }
        fn is_player(&self) -> bool {
            true
        }
        fn clear_indicator_flags(&mut self, mask: u32) {
            self.cleared_ind |= mask;
        }
        fn right_hand_world_pos(&self) -> [f32; 3] {
            [1.0, 1.4, 2.0]
        }
        fn frame_world_pos(&self) -> [f32; 3] {
            [1.0, 0.0, 2.0]
        }
        fn item_model_name(&self, item_id: u16) -> Option<String> {
            match item_id {
                9 => Some("colt1911.i3d".to_string()),
                11 => Some("shotgun.i3d".to_string()),
                _ => None,
            }
        }
        fn item_ammo_limits(&self, item_id: u16) -> Option<(u32, u32)> {
            match item_id {
                9 => Some((7, 28)),
                11 => Some((8, 24)),
                _ => None,
            }
        }
        fn num_game_items(&self) -> u32 {
            40
        }
        fn spawn_dropped_weapon(&mut self, spawn: DroppedWeaponSpawn) -> bool {
            self.spawns.push(spawn);
            true
        }
    }
    let mut human = HumanState::construct(seed());
    human.dir = [0.0, 0.0, 1.0];
    let mut rec = DropRec::default();
    let mut colt = HumanInventoryItem::from_weapon_parts(9, 0, 99);
    colt.set_clip_out(1);
    let shotgun = HumanInventoryItem::from_weapon_parts(11, 20, 50);
    // Missing hands -> false
    assert!(!human.drop_out_items(&[colt, shotgun], &mut rec));

    human.runtime.right_hand = Some(FrameKey(1));
    human.runtime.left_hand = Some(FrameKey(2));
    human.crouching = true;
    human.aimed = true;
    human.fire_held = true;
    assert!(human.drop_out_items(&[colt, shotgun], &mut rec));
    assert_eq!(human.runtime.idle_time, 6234);
    assert_eq!(human.runtime.breath_time, -1);
    assert!(!human.aimed);
    assert!(!human.fire_held);
    assert_eq!(rec.cleared_ind, INDF_THIEF);
    assert_eq!(rec.spawns.len(), 2);
    // Reverse iteration: shotgun first, then colt
    assert_eq!(rec.spawns[0].hit_sound, HITSOUND_LONG_GUN);
    assert_eq!(rec.spawns[0].item.ammo_loaded(), 8);
    assert_eq!(rec.spawns[0].item.ammo_spare(), 24);
    assert_eq!(rec.spawns[0].pos, [1.0, 0.6, 2.0]);
    assert_eq!(rec.spawns[1].hit_sound, HITSOUND_PISTOL);
    assert_eq!(rec.spawns[1].item.ammo_spare(), 28);
    assert!(rec.spawns[1].fake_weapon_effect);
    assert!(rec.spawns[1].bez_zasobniku_effect);
    assert_eq!(rec.spawns[1].velocity, [1.0, 0.2, 0.0]);
}

#[derive(Default)]
struct EmergencyExitRec {
    engine_off: usize,
    shvestky_cleared: usize,
    police_exits: usize,
    set_pos: Option<[f32; 3]>,
    linked: usize,
    owner_cleared: Vec<i32>,
    colls_activated: usize,
    cleared_ind: u32,
    camera_pushed: usize,
    camera_car_cleared: usize,
    weapon_changed: usize,
    stage_blending: usize,
    anim_len: u32,
}
impl HumanCarEmergencyExitBackend for EmergencyExitRec {
    fn set_car_engine_on(&mut self, _on: bool, _immediate: bool) {
        self.engine_off += 1;
    }
    fn shvestky_drive_car_none(&mut self) {
        self.shvestky_cleared += 1;
    }
    fn police_human_car_exit(&mut self, _car: Option<ActorReferenceId>) {
        self.police_exits += 1;
    }
    fn set_frame_pos_dir_update(&mut self, pos: [f32; 3], _dir: [f32; 3]) {
        self.set_pos = Some(pos);
    }
    fn link_frame_to_primary_sector(&mut self, _flags: u32) {
        self.linked += 1;
    }
    fn set_frame_sector_pos_from_base(&mut self) {}
    fn set_car_owner_none(&mut self, seat: i32, _mass: f32) {
        self.owner_cleared.push(seat);
    }
    fn activate_colls(&mut self, _mode: i32) {
        self.colls_activated += 1;
    }
    fn add_human_shadow(&mut self) -> Option<FrameKey> {
        Some(FrameKey(88))
    }
    fn indicator_set_aimed(&mut self) {}
    fn clear_indicator_flags(&mut self, mask: u32) {
        self.cleared_ind |= mask;
    }
    fn camera_push_mode_and_look_to_frame(&mut self) {
        self.camera_pushed += 1;
    }
    fn camera_set_car_none(&mut self) {
        self.camera_car_cleared += 1;
    }
    fn inventory_set_in_car_false_dropped(&mut self) -> Vec<HumanInventoryItem> {
        Vec::new()
    }
    fn drop_out_items(&mut self, _items: &[HumanInventoryItem]) {}
    fn change_weapon_model(&mut self) {
        self.weapon_changed += 1;
    }
    fn set_weapon_model_on(&mut self, _key: ModelKey, _on: bool) {}
    fn set_stage_blending_dir(&mut self) {
        self.stage_blending += 1;
    }
    fn active_anim_length(&self) -> u32 {
        self.anim_len
    }
}

#[test]
// GAME 0x580ca0 (RVA 0x180ca0) C_human::ZasrateLezeniZAuta_ve2rano
fn rva_180ca0_zasrate_lezeni_crawls_out_of_upside_down_car() {
    let mut human = HumanState::construct(seed());
    human.car = Some(ActorReferenceId::from_existing(3));
    human.seat = 0;

    // Upright car -> returns false (normal exit path applies)
    let upright_ctx = CarEmergencyExitContext {
        is_car: true,
        car_matrix: mat4_identity(),
        car_world_pos: [0.0, 0.0, 0.0],
        car_world_dir: [0.0, 0.0, 1.0],
        ai_front: [0.0, 0.0, 3.0],
        ai_back: [0.0, 0.0, -3.0],
        seat_local_pos: [-0.5, 0.5, 0.0],
        seat_left: true,
        shvestky_active: true,
        game_initialized: true,
        is_player: true,
    };
    let mut coll = MockCollisionProbe::default();
    let mut rec = EmergencyExitRec {
        anim_len: 1000,
        ..Default::default()
    };
    assert!(!human.zasrate_lezeni_ve2rano(&upright_ctx, &mut coll, &mut rec));
    assert!(human.car.is_some());

    // Upside-down car (180 deg around Z -> row 1 is [0, -1, 0]) -> crawls out!
    let mut upside_down = mat4_identity();
    upside_down[0][0] = -1.0;
    upside_down[1][1] = -1.0;
    let inverted_ctx = CarEmergencyExitContext {
        car_matrix: upside_down,
        ..upright_ctx
    };
    assert!(human.zasrate_lezeni_ve2rano(&inverted_ctx, &mut coll, &mut rec));
    assert_eq!(human.car, None);
    assert_eq!(human.next_anim_id, ANIM_AUTO_LEZENI_Z_VRAKU);
    assert_eq!(human.action_state, HUMAN_ACTION_WAIT);
    assert_eq!(human.runtime.action_time, 750);
    assert_eq!(rec.engine_off, 1);
    assert_eq!(rec.shvestky_cleared, 1);
    assert_eq!(rec.camera_pushed, 1);
    assert_eq!(rec.weapon_changed, 1);
}
#[test]
// GAME 0x581220 (RVA 0x181220) C_human::ZasrateVybliknutiZAuta_ve3rano
fn rva_181220_zasrate_vybliknuti_falls_back_from_front_to_back_to_roof() {
    let mut human = HumanState::construct(seed());
    human.car = Some(ActorReferenceId::from_existing(4));
    human.seat = 0;
    let ctx = CarEmergencyExitContext {
        is_car: true,
        car_matrix: mat4_identity(),
        car_world_pos: [0.0, 0.0, 0.0],
        car_world_dir: [0.0, 0.0, 1.0],
        ai_front: [0.0, 0.0, 2.0],
        ai_back: [0.0, 0.0, -2.0],
        seat_local_pos: [-0.5, 0.5, 0.0],
        seat_left: true,
        shvestky_active: false,
        game_initialized: true,
        is_player: true,
    };
    // Both front and back sphere checks blocked -> falls back to roof (seat_y + 1.5 = 2.0)
    let mut coll = MockCollisionProbe {
        sphere_hits: vec![true, false, true, false],
        ..Default::default()
    };
    let mut rec = EmergencyExitRec::default();
    human.zasrate_vybliknuti_ve3rano(&ctx, &mut coll, &mut rec);
    assert_eq!(human.car, None);
    assert_eq!(human.action_state, HUMAN_ACTION_STAND);
    assert_eq!(rec.camera_car_cleared, 1);
    assert!((rec.set_pos.unwrap()[1] - 2.0).abs() < 1e-5);
    assert_eq!(rec.owner_cleared, vec![0]);
}
#[test]
// GAME 0x56b1a0 (RVA 0x16b1a0) C_human::RecordKey
fn rva_16b1a0_record_key_records_plain_posed_links_and_throttles() {
    struct RecMock {
        pos: [f32; 3],
        rot: [f32; 4],
        names: Vec<String>,
    }
    impl HumanRecordKeyBackend for RecMock {
        fn frame_pos(&self) -> [f32; 3] {
            self.pos
        }
        fn frame_rot(&self) -> [f32; 4] {
            self.rot
        }
        fn cutscene_add_anim_name(&mut self, name: &str) -> i32 {
            self.names.push(name.to_string());
            7
        }
    }
    let mut human = HumanState::construct(seed());
    human.anim_id = 6;
    let mut mock = RecMock {
        pos: [1.0, 2.0, 3.0],
        rot: [1.0, 0.0, 0.0, 0.0],
        names: Vec::new(),
    };
    assert_eq!(human.record_key(100, &mut mock), HUMAN_REC_TYPE_PLAIN);
    // Too soon (<100ms) without pose/link => -1
    assert_eq!(human.record_key(150, &mut mock), -1);
    // Pose NEW allows recording after 40ms as POSED and clears NEW bit
    human.runtime.pose_flags = HUMAN_POSEF_NEW;
    human.runtime.pose_pos = [4.0, 5.0, 6.0];
    assert_eq!(human.record_key(145, &mut mock), HUMAN_REC_TYPE_POSED);
    assert_eq!(human.runtime.pose_flags, 0);
    assert_eq!(
        human.runtime.cutscene_records.records[1].pose_pos,
        [4.0, 5.0, 6.0]
    );
    // New cutscene link forces immediate record and packs id=7, kind=2
    let mut name_buf = [0u8; CUTSCENE_LINK_NAME_LEN];
    name_buf[..4].copy_from_slice(b"car1");
    human.cutscene_link = Some(HumanCutsceneLink {
        is_new: true,
        kind: 2,
        name: name_buf,
        pos: [0.0; 3],
        rot: [1.0, 0.0, 0.0, 0.0],
    });
    assert_eq!(human.record_key(150, &mut mock), HUMAN_REC_TYPE_PLAIN);
    assert_eq!(mock.names, vec!["car1"]);
    let packed = human.runtime.cutscene_records.records[2].anim;
    assert_eq!(
        (packed >> HUMAN_REC_LINK_KIND_SHIFT) & HUMAN_REC_LINK_KIND_MASK,
        2
    );
    assert_eq!(
        (packed >> HUMAN_REC_LINK_ID_SHIFT) & HUMAN_REC_LINK_ID_MASK,
        7
    );
}

#[test]
// GAME 0x56b670 (RVA 0x16b670) C_human::PlayRecord
fn rva_16b670_play_record_switches_channels_and_sets_anim_time() {
    #[derive(Default)]
    struct PlayRecMock {
        resets: usize,
        person_anims: usize,
        set_anims: Vec<(u32, u32, bool)>,
        set_times: Vec<(u32, u32)>,
        cleared_base: Vec<u32>,
    }
    impl HumanPlayRecordBackend for PlayRecMock {
        fn anim_machine_reset(&mut self) {
            self.resets += 1;
        }
        fn call_person_anim(&mut self, _: &mut HumanState, _: f32, _: bool, _: bool) {
            self.person_anims += 1;
        }
        fn cutscene_binding(&self, _: usize) -> Option<(u32, bool)> {
            Some((42, true))
        }
        fn model_set_animation(&mut self, id: u32, ch: u32, _: f32, looping: bool) {
            self.set_anims.push((id, ch, looping));
        }
        fn model_set_anim_time(&mut self, ch: u32, t: u32) {
            self.set_times.push((ch, t));
        }
        fn model_clear_base_interpolators(&mut self, other_ch: u32) {
            self.cleared_base.push(other_ch);
        }
    }
    let mut human = HumanState::construct(seed());
    human.runtime.cutscene_channel_0 = true;
    // Human animation with RESET flag
    human.runtime.cutscene_records.push_checked(HumanRecord {
        time: 0,
        rec_type: HUMAN_REC_TYPE_PLAIN,
        pos: [0.0; 3],
        rot: [1.0, 0.0, 0.0, 0.0],
        anim: 6 | HUMAN_REC_ANIM_RESET,
        anim_pos: 0,
        pose_pos: [0.0; 3],
    });
    let mut mock = PlayRecMock::default();
    human.play_record(50, &mut mock);
    assert_eq!(mock.resets, 1);
    assert_eq!(mock.person_anims, 1);

    // Cutscene timed animation with TCK + LOOP + BASE
    human.runtime.cutscene_records.push_checked(HumanRecord {
        time: 100,
        rec_type: HUMAN_REC_TYPE_TIMED,
        pos: [0.0; 3],
        rot: [1.0, 0.0, 0.0, 0.0],
        anim: (HUMAN_REC_ANIM_CUTSCENE as u32 + 1)
            | HUMAN_REC_ANIM_TCK
            | HUMAN_REC_ANIM_LOOP
            | HUMAN_REC_ANIM_BASE,
        anim_pos: 5,
        pose_pos: [0.0; 3],
    });
    human.play_record(140, &mut mock);
    assert!(!human.runtime.cutscene_channel_0);
    assert!(human.runtime.tck_on);
    assert!(human.runtime.cutscene_blending);
    assert_eq!(human.runtime.cutscene_step, 40);
    assert_eq!(mock.set_anims, vec![(42, 1, true)]);
    assert_eq!(mock.set_times, vec![(1, 200)]);
    assert_eq!(mock.cleared_base, vec![0]);
}

#[test]
// GAME 0x56bec0 (RVA 0x16bec0) C_human::PlaceAtTime
fn rva_16bec0_place_at_time_seeks_interpolates_links_and_poses() {
    #[derive(Default)]
    struct PlaceMock {
        placed_pos: Option<[f32; 3]>,
        links: Vec<(Option<ActorReferenceId>, i32)>,
        aimed_poses: Vec<[f32; 3]>,
    }
    impl HumanPlaceAtTimeBackend for PlaceMock {
        fn cutscene_get_anim_by_index(&self, _: usize) -> Option<HumanCutsceneAnim> {
            None
        }
        fn model_stop_animation(&mut self, _: u32) {}
        fn model_set_animation(&mut self, _: u32, _: u32, _: f32, _: u32) {}
        fn model_set_anim_time(&mut self, _: u32, _: i32) {}
        fn model_tick(&mut self, _: i32) {}
        fn model_update(&mut self) {}
        fn frame_set_pos_rot_update(&mut self, pos: [f32; 3], _: [f32; 4]) {
            self.placed_pos = Some(pos);
        }
        fn frame_world_pos(&self) -> [f32; 3] {
            self.placed_pos.unwrap_or([0.0; 3])
        }
        fn base_frame_world_pos(&self) -> Option<[f32; 3]> {
            None
        }
        fn scene_set_frame_sector_pos(&mut self, _: [f32; 3]) {}
        fn resolve_cutscene_link_actor(&mut self, anim_id: i32) -> Option<ActorReferenceId> {
            assert_eq!(anim_id, 0x105);
            Some(ActorReferenceId::from_existing(55))
        }
        fn set_cutscene_link(&mut self, actor: Option<ActorReferenceId>, kind: i32) {
            self.links.push((actor, kind));
        }
        fn pose_set_pose_normal(&mut self, _: [f32; 3]) {}
        fn pose_set_pose_aimed(&mut self, pos: [f32; 3]) {
            self.aimed_poses.push(pos);
        }
    }
    let mut human = HumanState::construct(seed());
    let anim_word = 6
        | (1u32 << HUMAN_REC_LINK_KIND_SHIFT)
        | (5u32 << HUMAN_REC_LINK_ID_SHIFT)
        | ((HUMAN_POSEF_AIMED | HUMAN_POSEF_NEW) << HUMAN_REC_POSE_SHIFT);
    human.runtime.cutscene_records.push_checked(HumanRecord {
        time: 0,
        rec_type: HUMAN_REC_TYPE_POSED,
        pos: [0.0, 0.0, 0.0],
        rot: [1.0, 0.0, 0.0, 0.0],
        anim: anim_word,
        anim_pos: 0,
        pose_pos: [7.0, 8.0, 9.0],
    });
    human.runtime.cutscene_records.push_checked(HumanRecord {
        time: 100,
        rec_type: HUMAN_REC_TYPE_PLAIN,
        pos: [20.0, 0.0, 0.0],
        rot: [1.0, 0.0, 0.0, 0.0],
        anim: 6,
        anim_pos: 0,
        pose_pos: [0.0; 3],
    });
    let mut mock = PlaceMock::default();
    assert!(human.place_at_time(25, &mut mock));
    assert_eq!(mock.placed_pos, Some([5.0, 0.0, 0.0]));
    assert_eq!(
        mock.links,
        vec![(Some(ActorReferenceId::from_existing(55)), 1)]
    );
    assert_eq!(mock.aimed_poses, vec![[7.0, 8.0, 9.0]]);
}

#[test]
// GAME 0x56c7c0 (RVA 0x16c7c0) C_human::GetRecordPos
fn rva_16c7c0_get_record_pos_interpolates_and_applies_tck_offset() {
    let mut human = HumanState::construct(seed());
    assert_eq!(human.get_record_pos(100, &|_| None), [0.0; 3]);
    human.runtime.cutscene_records.push_checked(HumanRecord {
        time: 0,
        rec_type: HUMAN_REC_TYPE_PLAIN,
        pos: [0.0, 0.0, 0.0],
        rot: [1.0, 0.0, 0.0, 0.0],
        anim: (HUMAN_REC_ANIM_CUTSCENE as u32) | HUMAN_REC_ANIM_TCK,
        anim_pos: 0,
        pose_pos: [0.0; 3],
    });
    human.runtime.cutscene_records.push_checked(HumanRecord {
        time: 200,
        rec_type: HUMAN_REC_TYPE_PLAIN,
        pos: [10.0, 0.0, 0.0],
        rot: [1.0, 0.0, 0.0, 0.0],
        anim: (HUMAN_REC_ANIM_CUTSCENE as u32) | HUMAN_REC_ANIM_TCK,
        anim_pos: 0,
        pose_pos: [0.0; 3],
    });
    let pos = human.get_record_pos(100, &|_| {
        Some(HumanCutsceneAnim {
            anim_set_id: 1,
            end_time: 200,
            tck: Some(HumanCutsceneTck {
                length: 200,
                key_time: 100,
                positions: vec![[0.0, 0.0, 0.0], [0.0, 0.0, 4.0], [0.0, 0.0, 8.0]],
                directions: Vec::new(),
                has_directions: false,
            }),
        })
    });
    // Blended resets to prev.pos ([0,0,0]) then adds tck offset ([0,0,4]).
    assert!((pos[2] - 4.0).abs() < 1e-4);
}

#[test]
// GAME 0x56cc70 (RVA 0x16cc70) C_human::GetRecordRot
fn rva_16cc70_get_record_rot_slerps_and_applies_tck_direction() {
    let mut human = HumanState::construct(seed());
    assert_eq!(human.get_record_rot(100, &|_| None), [0.0; 4]);
    let q0 = [1.0, 0.0, 0.0, 0.0];
    let q1 = quat_make_axis_angle([0.0, 1.0, 0.0], std::f32::consts::FRAC_PI_2);
    human.runtime.cutscene_records.push_checked(HumanRecord {
        time: 0,
        rec_type: HUMAN_REC_TYPE_PLAIN,
        pos: [0.0; 3],
        rot: q0,
        anim: 6,
        anim_pos: 0,
        pose_pos: [0.0; 3],
    });
    human.runtime.cutscene_records.push_checked(HumanRecord {
        time: 100,
        rec_type: HUMAN_REC_TYPE_PLAIN,
        pos: [0.0; 3],
        rot: q1,
        anim: 6,
        anim_pos: 0,
        pose_pos: [0.0; 3],
    });
    let mid = human.get_record_rot(50, &|_| None);
    let expected = quat_make_axis_angle([0.0, 1.0, 0.0], std::f32::consts::FRAC_PI_4);
    for i in 0..4 {
        assert!((mid[i] - expected[i]).abs() < 1e-4);
    }
}

#[test]
// GAME 0x56e3b0 (RVA 0x16e3b0) ai_loc::Update
fn rva_16e3b0_ai_loc_update_finds_connection_records_specials_and_prunes_stale() {
    struct LocMock {
        pos: [f32; 3],
        time: u32,
        in_conn: bool,
    }
    impl HumanAiLocUpdateBackend for LocMock {
        fn web_path_num_nodes(&self) -> usize {
            4
        }
        fn frame_world_pos(&self) -> [f32; 3] {
            self.pos
        }
        fn game_time(&self) -> u32 {
            self.time
        }
        fn wayfind_get_position(&mut self, _: [f32; 3], _: u32) -> (u32, u32) {
            (2, 1)
        }
        fn node_num_conns(&self, _: u32) -> usize {
            1
        }
        fn node_conn_other(&self, _: u32, _: usize) -> u32 {
            3
        }
        fn is_in_connection(&self, _: u32, _: usize, _: [f32; 3]) -> bool {
            self.in_conn
        }
        fn num_segments(&self) -> usize {
            1
        }
        fn segment_num_indexes(&self, _: usize) -> usize {
            2
        }
        fn segment_exist_index(&self, _: usize, node: u32) -> bool {
            node == 3
        }
        fn segment_num_specials(&self, _: usize) -> usize {
            1
        }
        fn segment_get_special(&self, _: usize, _: usize) -> (u32, u32) {
            (9, 777)
        }
        fn segment_is_in_special(&self, _: usize, _: [f32; 3]) -> bool {
            true
        }
    }
    let mut human = HumanState::construct(seed());
    human.runtime.loc = Some(ai_loc_init(1, [0.0, 0.0, 0.0]));
    human.runtime.loc_segs.push(AiSegStat {
        seg_type: 1,
        time: 100,
        count: 1,
        special: 55,
    });
    let mut mock = LocMock {
        pos: [5.0, 0.0, 0.0],
        time: 6000,
        in_conn: true,
    };
    human.ai_loc_update(&mut mock);
    let loc = human.runtime.loc.unwrap();
    assert_eq!(loc.node, 2);
    assert_eq!(loc.other_node, 3);
    assert_eq!(loc.flags, AILOC_CONN | AILOC_UPDATED);
    // Old special (55 @ 100ms) pruned (>4000ms old); new special (777 @ 6000ms) kept.
    assert_eq!(human.runtime.loc_segs.len(), 1);
    assert_eq!(human.runtime.loc_segs[0].special, 777);
}

#[test]
// GAME 0x56efd0 (RVA 0x16efd0) C_human::C_human
fn rva_16efd0_ctor_sets_human_type_voice_and_16_default_properties() {
    let mut human = HumanState::construct(seed());
    human.voice_index = 0;
    human.ctor();
    assert_eq!(human.runtime.actor_type, ACTOR_HUMAN);
    assert_eq!(human.runtime.actor_subtype, ACTORSUB_HUMAN);
    assert_eq!(human.voice_index, HUMAN_VOICE_DEFAULT);
    assert_eq!(
        human.properties.float_component(HUMAN_PROPERTY_ENERGY),
        100.0
    );
    assert_eq!(human.properties.float_component(HUMAN_PROPERTY_SPEED), 1.0);
    assert_eq!(human.properties.float_component(HUMAN_PROPERTY_MASS), 80.0);
    assert_eq!(human.properties.float_component(15), 0.5);
}

#[test]
// GAME 0x56f350 (RVA 0x16f350) C_human::Init
fn rva_16f350_init_rejects_non_model_and_disables_targets() {
    #[derive(Default)]
    struct InitMock {
        actor_ok: bool,
        disabled: Vec<FrameReferenceId>,
    }
    impl HumanInitBackend for InitMock {
        fn actor_init(&mut self) -> bool {
            self.actor_ok
        }
        fn find_child_target(&self, name: &str) -> Option<FrameReferenceId> {
            match name {
                "targetE" => Some(FrameReferenceId::from_existing(10)),
                "targetN" => Some(FrameReferenceId::from_existing(11)),
                _ => None,
            }
        }
        fn find_child_frame(&self, name: &str) -> Option<FrameReferenceId> {
            (name == "base").then_some(FrameReferenceId::from_existing(12))
        }
        fn set_frame_on(&mut self, frame: FrameReferenceId, on: bool) {
            if !on {
                self.disabled.push(frame);
            }
        }
    }
    let mut human = HumanState::construct(seed());
    human.human_type_mask = 99;
    let mut mock = InitMock {
        actor_ok: true,
        ..Default::default()
    };
    assert!(!human.init(true, false, &mut mock));
    assert!(human.init(true, true, &mut mock));
    assert_eq!(human.human_type_mask, 0);
    assert_eq!(human.target_e, Some(FrameReferenceId::from_existing(10)));
    assert_eq!(human.target_n, Some(FrameReferenceId::from_existing(11)));
    assert_eq!(human.base_frame, Some(FrameReferenceId::from_existing(12)));
    assert_eq!(
        mock.disabled,
        vec![
            FrameReferenceId::from_existing(10),
            FrameReferenceId::from_existing(11)
        ]
    );
}

#[test]
// GAME 0x56f4e0 (RVA 0x16f4e0) C_human::LoadData
fn rva_16f4e0_load_data_parses_v1_through_v6_and_rejects_truncated() {
    let mut human = HumanState::construct(seed());
    assert!(!human.load_data(&[]));
    // Truncated v6 rejected atomically
    assert!(!human.load_data(&[HUMAN_DATA_VERSION, 1, 0, 0, 0]));
    // Full v6 payload
    let mut v6 = Vec::new();
    v6.push(HUMAN_DATA_VERSION);
    v6.extend_from_slice(&HUMAN_TYPE_POLICE.to_le_bytes());
    v6.extend_from_slice(&10u32.to_le_bytes());
    for i in 0..16 {
        v6.extend_from_slice(&(i as f32 + 1.0).to_le_bytes());
    }
    assert!(human.load_data(&v6));
    assert_eq!(human.human_type_mask, HUMAN_TYPE_POLICE);
    assert_eq!(human.voice_index, 10);
    assert_eq!(human.properties.float_component(1), 2.0);
    // Version 4 (15 floats -> 16th fixed to 0.5)
    let mut v4 = Vec::new();
    v4.push(4);
    v4.extend_from_slice(&HUMAN_TYPE_FRIEND.to_le_bytes());
    for i in 0..15 {
        v4.extend_from_slice(&(i as f32 * 2.0).to_le_bytes());
    }
    assert!(human.load_data(&v4));
    assert_eq!(human.human_type_mask, HUMAN_TYPE_FRIEND);
    assert_eq!(human.properties.float_component(15), 0.5);
    // Unknown version returns true leaving data untouched
    assert!(human.load_data(&[99]));
    assert_eq!(human.human_type_mask, HUMAN_TYPE_FRIEND);
}

#[test]
// GAME 0x56fa20 (RVA 0x16fa20) C_human::SaveGameSave & 0x56fd30 (RVA 0x16fd30) C_human::SaveGameLoad
fn rva_16fa20_and_16fd30_savegame_round_trips_and_rejects_bad_version_or_truncation() {
    #[derive(Default)]
    struct SaveMock;
    impl HumanSaveGameSaveBackend for SaveMock {
        fn actor_save_game_save(&mut self, out: &mut Vec<u8>) -> bool {
            out.extend_from_slice(&0x1234_5678u32.to_le_bytes());
            true
        }
        fn save_actor_ref(&mut self, out: &mut Vec<u8>, actor: Option<ActorReferenceId>) {
            out.extend_from_slice(&actor.map_or(0u32, ActorReferenceId::identity).to_le_bytes());
        }
        fn save_inventory(&mut self, out: &mut Vec<u8>, _: &HumanInventory) {
            out.push(0xaa);
        }
    }
    #[derive(Default)]
    struct LoadMock {
        wingman_lives: Vec<(i32, i32)>,
        stolen: Vec<ActorReferenceId>,
        forced_deaths: usize,
        use_cars: Vec<(ActorReferenceId, i32)>,
    }
    impl HumanSaveGameLoadBackend for LoadMock {
        fn actor_save_game_load(&mut self, data: &[u8], cursor: &mut usize) -> bool {
            if *cursor + 4 > data.len() {
                return false;
            }
            *cursor += 4;
            true
        }
        fn is_player(&self) -> bool {
            true
        }
        fn actor_type(&self, _: ActorReferenceId) -> u32 {
            ACTOR_CAR
        }
        fn do_aimed(&mut self, _: bool) {}
        fn set_car_free_look(&mut self, _: bool) {}
        fn camera_enable_free_look(&mut self, _: bool, _: bool) {}
        fn camera_leze_do_toyoty(&mut self, _: bool) {}
        fn camera_set_car_none(&mut self) {}
        fn camera_link(&mut self, _: Option<FrameKey>) {}
        fn frame_link_to_primary_sector(&mut self, _: u32) {}
        fn load_actor_ref(&mut self, data: &[u8], cursor: &mut usize) -> Option<ActorReferenceId> {
            let end = cursor.checked_add(4)?;
            let b = data.get(*cursor..end)?;
            *cursor = end;
            let id = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            (id != 0).then_some(ActorReferenceId::from_existing(id))
        }
        fn frame_set_pos_dir_update(&mut self, _: [f32; 3], _: [f32; 3]) {}
        fn frame_set_pos_update(&mut self, _: [f32; 3]) {}
        fn person_anim(&mut self, _: f32, _: bool, _: bool) {}
        fn intern_use_car(&mut self, car: ActorReferenceId, seat: i32) {
            self.use_cars.push((car, seat));
        }
        fn car_speed_limit(&self, _: ActorReferenceId) -> f32 {
            16.0
        }
        fn set_indicator_flag(&mut self, _: u32, _: bool) {}
        fn intern_use_railway(&mut self, _: bool) {}
        fn car_lock_vehicle(&mut self, _: ActorReferenceId, _: bool) {}
        fn car_open_door(&mut self, _: ActorReferenceId, _: i32, _: f32, _: bool) {}
        fn car_rot_matrix(&self, _: ActorReferenceId) -> [[f32; 4]; 4] {
            mat4_identity()
        }
        fn car_is_seat_left(&self, _: ActorReferenceId, _: i32) -> bool {
            true
        }
        fn load_inventory(&mut self, data: &[u8], cursor: &mut usize, _: &mut HumanInventory) {
            if *cursor < data.len() {
                *cursor += 1;
            }
        }
        fn change_weapon_model(&mut self) {}
        fn player_set_wingman_name(&mut self, _: i32, _: u32) {}
        fn player_set_wingman_lives(&mut self, w: i32, l: i32) {
            self.wingman_lives.push((w, l));
        }
        fn intern_force_death(&mut self) {
            self.forced_deaths += 1;
        }
        fn activate_colls(&mut self, _: i32) {}
        fn deactivate_colls(&mut self, _: bool) {}
        fn car_is_stolen(&mut self, car: ActorReferenceId) {
            self.stolen.push(car);
        }
    }

    let mut src = HumanState::construct(seed());
    src.runtime.pos = [1.5, 2.5, 3.5];
    src.dir = [0.0, 0.0, 1.0];
    src.anim_id = 0x12;
    src.seat = 2;
    src.crouching = true;
    src.wingman = 1;
    src.wingman_name = 4;
    src.track_texture = 6;
    src.car = Some(ActorReferenceId::from_existing(77));
    src.current_properties
        .set_component_bits(HUMAN_PROPERTY_ENERGY, 50.0f32.to_bits());
    let mut buf = Vec::new();
    assert!(src.save_game_save(&mut buf, &mut SaveMock));
    assert_eq!(buf.len(), 4 + HUMAN_SAVEGAME_STRUCT_SIZE + 8 + 1);

    let mut dst = HumanState::construct(seed());
    dst.alive = true;
    let mut cursor = 0usize;
    let mut load_mock = LoadMock::default();
    assert!(dst.save_game_load(&buf, &mut cursor, &mut load_mock));
    assert_eq!(cursor, buf.len());
    assert_eq!(dst.runtime.pos, [1.5, 2.5, 3.5]);
    assert_eq!(dst.next_anim_id, 0x12);
    assert_eq!(dst.anim_id, 0);
    assert_eq!(dst.seat, 2);
    assert!(dst.crouching);
    assert_eq!(dst.track_texture, 6);
    assert_eq!(
        load_mock.use_cars,
        vec![(ActorReferenceId::from_existing(77), 2)]
    );
    assert_eq!(load_mock.stolen, vec![ActorReferenceId::from_existing(77)]);
    assert_eq!(load_mock.wingman_lives, vec![(1, 50)]);

    // Truncated buffer rejected
    let mut bad_cur = 0;
    assert!(!dst.save_game_load(&buf[..20], &mut bad_cur, &mut load_mock));
    // Wrong version rejected
    let mut bad_ver = buf.clone();
    bad_ver[4] = 99;
    let mut bad_cur2 = 0;
    assert!(!dst.save_game_load(&bad_ver, &mut bad_cur2, &mut load_mock));
}

#[test]
// GAME 0x570740 (RVA 0x170740) C_human::AI
fn rva_170740_ai_advances_fire_steps_reloads_and_resolves_backstab_strike() {
    #[derive(Default)]
    struct AiMock {
        reloaded: usize,
        hits_dealt: Vec<f32>,
        sounds: Vec<i32>,
        debris: usize,
    }
    impl HumanAiBackend for AiMock {
        fn is_player(&self) -> bool {
            true
        }
        fn actor_is_car(&self, _: ActorReferenceId) -> bool {
            false
        }
        fn do_climb_in_car_lr(&mut self) {}
        fn use_actor_out(&mut self, _: ActorReferenceId) {}
        fn anim_machine_ext_id(&self) -> i32 {
            0
        }
        fn anim_machine_del_extended_anim(&mut self, _: f32) {}
        fn fire_step_info(&self, _: FireActionTable, step: i32) -> FireActionStep {
            match step {
                0 => FireActionStep {
                    action: FIRE_ACTION_NONE,
                    time_ms: 10,
                },
                1 => FireActionStep {
                    action: FIRE_ACTION_RELOAD,
                    time_ms: 10,
                },
                _ => FireActionStep {
                    action: FIRE_ACTION_END,
                    time_ms: 0,
                },
            }
        }
        fn clear_indicator_flags(&mut self, _: u32) {}
        fn set_weapon_model_on(&mut self, _: ModelKey, _: bool) {}
        fn stop_3d_sound(&mut self, _: i32, _: bool, _: f32) {}
        fn shvestky_car_steal(&mut self, _: bool, _: bool) {}
        fn camera_enable_free_look(&mut self, _: bool, _: bool) {}
        fn rnd(&mut self, _: u32) -> u32 {
            0
        }
        fn sound_set_on(&mut self, _: SoundKey, _: bool) {}
        fn right_hand_gun_anim(&self) -> i32 {
            1
        }
        fn right_hand_is_close_range(&self) -> bool {
            false
        }
        fn play_reload_extended_anim(&mut self, _: &str, _: bool) {}
        fn new_cartridge(&mut self, _: FrameKey, _: [f32; 3], _: bool, _: bool) {}
        fn game_cheats(&self) -> u32 {
            0
        }
        fn inventory_nabij_jeden(&mut self, _: &mut HumanInventory) {}
        fn inventory_nabij(&mut self, inv: &mut HumanInventory) {
            self.reloaded += 1;
            inv.right_hand_mut().set_ammo(7, 7);
        }
        fn inventory_muze_nabit_jeden(&self, _: &HumanInventory) -> bool {
            false
        }
        fn player_set_ammo(&mut self, _: u32, _: i32) {}
        fn do_reload(&mut self) {}
        fn strike_frame_world_pos(&self, _: usize) -> [f32; 3] {
            [0.0, 1.0, 1.0]
        }
        fn world_pos(&self) -> [f32; 3] {
            [0.0, 0.0, 0.0]
        }
        fn world_dir(&self) -> [f32; 3] {
            [0.0, 0.0, 1.0]
        }
        fn set_next_coll_owners(&mut self) {}
        fn clear_next_coll_owner(&mut self) {}
        fn test_line_v_inner_dyn(&mut self, _: [f32; 3], _: [f32; 3]) -> Option<StrikeRayHit> {
            Some(StrikeRayHit {
                is_dynamic: true,
                hit_pos: [0.0, 1.0, 1.0],
                normal: [0.0, 0.0, -1.0],
                material: 0,
                owner: Some(ActorReferenceId::from_existing(88)),
                owner_type: ACTOR_ENTITY,
                owner_material: -1,
                owner_human_type: HUMAN_TYPE_POLICE,
                owner_angry_focus: false,
                owner_world_pos: [0.0, 0.0, 1.5],
                owner_world_dir: [0.0, 0.0, 1.0],
                owner_energy: 100.0,
                frame: None,
            })
        }
        fn test_shot_collision(&mut self, _: ActorReferenceId, _: [f32; 3], _: [f32; 3]) -> bool {
            true
        }
        fn player_set_car_damage(&mut self, _: ActorReferenceId) {}
        fn material_shot_sound(&self, _: i32) -> i32 {
            -1
        }
        fn material_strike_sound(&self, _: u8, _: usize) -> i32 {
            -1
        }
        fn particles_option(&self) -> u32 {
            OPTION_HIGH as u32
        }
        fn create_particle(&mut self, _: u32, _: [f32; 3], _: [f32; 3]) {}
        fn hit_actor(
            &mut self,
            _: ActorReferenceId,
            _: i32,
            _: [f32; 3],
            _: [f32; 3],
            _: [f32; 3],
            damage: f32,
            _: u32,
            _: Option<FrameKey>,
        ) {
            self.hits_dealt.push(damage);
        }
        fn shvestky_active(&self) -> bool {
            false
        }
        fn shvestky_human_boxing(&mut self) {}
        fn create_crash_model(&mut self, _: Option<FrameKey>, _: [f32; 3], _: [f32; 3], _: f32) {}
        fn break_glass(&mut self, _: Option<FrameKey>, _: [f32; 3], _: &str, _: bool) {}
        fn generate_debris(&mut self, _: [f32; 3], _: i32, _: f32, _: f32, _: f32) {
            self.debris += 1;
        }
        fn play_shoot_sound(&mut self, sound_id: i32, _: [f32; 3]) {
            self.sounds.push(sound_id);
        }
    }
    let mut human = HumanState::construct(seed());
    human
        .inventory
        .set_right_hand(HumanInventoryItem::from_weapon_parts(
            GAMEITEM_BASEBALL_BAT,
            0,
            14,
        ));
    human.fire_action = FireActionTable::Custom;
    human.fire_step = 0;
    human.fire_time = 0;
    human.runtime.striking = true;
    human.runtime.num_strike_frames = 1;
    human.strike_index = -1;
    human.runtime.ratio_time = 100;
    human.runtime.shots = 4.0;
    human.runtime.hits = 2.0;
    let mut mock = AiMock::default();
    human.ai(25, &mut mock);
    assert_eq!(mock.reloaded, 1);
    assert!(!human.reloading);
    assert!(!human.runtime.striking);
    assert_eq!(human.runtime.hit_ratio, 0.5);
    // Backstab with baseball bat deals target_energy + 1.0 and plays SOUND_STRIKE_BACK
    assert_eq!(mock.hits_dealt, vec![101.0]);
    assert_eq!(mock.sounds, vec![SOUND_STRIKE_BACK]);
}

#[test]
// GAME 0x572b80 (RVA 0x172b80) C_human::Update
fn rva_172b80_update_ramps_velocity_turns_dir_and_triggers_death_settle() {
    #[derive(Default)]
    struct UpdMock {
        movements: usize,
        recompiles: usize,
        dyn_colls: usize,
        guard_anims: Vec<String>,
    }
    impl HumanUpdateBackend for UpdMock {
        fn is_player(&self) -> bool {
            false
        }
        fn call_ai(&mut self, _: u32) {}
        fn call_shooting(&mut self) {}
        fn call_movement(&mut self, _: u32) {
            self.movements += 1;
        }
        fn call_tick_weapon_effect(&mut self, _: u32) {}
        fn call_person_anim(&mut self, _: f32, _: bool, _: bool) {}
        fn call_intern_use_car(&mut self, _: bool) {}
        fn call_intern_use_railway(&mut self, _: bool) {}
        fn call_pose_set_pose_normal(&mut self, _: [f32; 3]) {}
        fn call_pose_interpolate(&mut self, _: u32) {}
        fn call_update_dyn_coll(&mut self) {
            self.dyn_colls += 1;
        }
        fn call_process_death_pos(&mut self, _: u32) {}
        fn call_recompile_death_pos(&mut self) {
            self.recompiles += 1;
        }
        fn dead_body_extern_ai_update(&mut self, _: u32, _: u32) {}
        fn game_time(&self) -> u32 {
            1000
        }
        fn ai_loc_update(&mut self) {}
        fn actor_is_car(&self, _: ActorReferenceId) -> bool {
            false
        }
        fn car_is_formula(&self, _: ActorReferenceId) -> bool {
            false
        }
        fn car_is_seat_left(&self, _: ActorReferenceId, _: i32) -> bool {
            true
        }
        fn car_seat_pos(&self, _: ActorReferenceId, _: i32) -> [f32; 3] {
            [0.0; 3]
        }
        fn car_seat_change_apply(&mut self, _: ActorReferenceId, _: i32, _: bool) {}
        fn play_extended_anim(&mut self, name: &str, _: f32, _: f32, _: bool) -> bool {
            self.guard_anims.push(name.to_string());
            true
        }
        fn anim_machine_is_active(&self) -> bool {
            false
        }
        fn anim_machine_is_blocking(&self) -> bool {
            false
        }
        fn anim_machine_is_ext_on(&self) -> bool {
            false
        }
        fn anim_machine_tick(&mut self, _: u32) -> u32 {
            0
        }
        fn anim_machine_active_anim_time(&self) -> (u32, u32) {
            (0, 0)
        }
        fn anim_machine_anim_index(&self) -> i32 {
            0
        }
        fn anim_machine_tracks(&self) -> (i32, i32, bool) {
            (-1, -1, false)
        }
        fn anim_machine_add_track_offset(&mut self, _: [f32; 3]) {}
        fn shvestky_active(&self) -> bool {
            false
        }
        fn shvestky_car_steal(&mut self, _: bool, _: bool) {}
        fn frame_tick(&mut self, _: u32) {}
        fn frame_world_pos(&self) -> [f32; 3] {
            [0.0; 3]
        }
        fn frame_world_dir(&self) -> [f32; 3] {
            [0.0, 0.0, 1.0]
        }
        fn base_frame_world_pos(&self) -> Option<[f32; 3]> {
            None
        }
        fn scene_set_frame_sector_pos(&mut self, _: [f32; 3]) {}
        fn frame_set_pos_dir_update(&mut self, _: [f32; 3], _: [f32; 3]) {}
        fn frame_set_pos_update(&mut self, _: [f32; 3]) {}
        fn set_weapon_model_on(&mut self, _: ModelKey, _: bool) {}
        fn rnd(&mut self, _: u32) -> u32 {
            0
        }
        fn game_effects_option(&self) -> u32 {
            OPTION_HIGH as u32
        }
        fn add_blood(&mut self, _: [f32; 3], _: [f32; 3], _: f32, _: i32, _: bool) {}
        fn look_frame_world_pos(&self, _: FrameReferenceId) -> [f32; 3] {
            [0.0; 3]
        }
        fn test_move_coll(&mut self, from: [f32; 3], _: [f32; 3], _: bool) -> (bool, [f32; 3]) {
            (false, from)
        }
    }
    let mut human = HumanState::construct(seed());
    human.velocity = [0.0, 0.0, 2.0];
    human.dir = [0.0, 0.0, 1.0];
    human.turn_speed = std::f32::consts::FRAC_PI_2;
    human.weapon_kind = WEAPON_KIND_KNIFE;
    human.aimed = true;
    human.runtime.dead = true;
    let mut mock = UpdMock::default();
    human.update(100, &mut mock);
    assert!((human.runtime.velocity_ramp - 0.4).abs() < 1e-4);
    assert!(human.guarding);
    assert_eq!(mock.guard_anims, vec!["boj HPT nuz kryt.i3d"]);
    assert_eq!(mock.movements, 1);
    assert_eq!(mock.dyn_colls, 1);
    assert_eq!(mock.recompiles, 1);
}

#[test]
// GAME 0x573e50 (RVA 0x173e50) C_human::PersonAnim
fn rva_173e50_person_anim_applies_stance_anim_set_walk_half_and_track() {
    #[derive(Default)]
    struct AnimMock {
        played: Vec<(String, f32, Option<[f32; 3]>)>,
        land_heights: Vec<f32>,
    }
    impl HumanCollisionProbe for AnimMock {
        fn test_line_v(
            &mut self,
            from: [f32; 3],
            _: [f32; 3],
            _: u32,
            _: u32,
        ) -> Option<CollisionLineHit> {
            Some(CollisionLineHit {
                pos: [from[0], -0.5, from[2]],
                normal: [0.0, 1.0, 0.0],
                material: 0,
            })
        }
    }
    impl HumanPersonAnimBackend for AnimMock {
        fn is_player(&self) -> bool {
            false
        }
        fn rnd(&mut self, _: u32) -> u32 {
            10
        }
        fn repair_weapon_position(&mut self) {}
        fn camera_pop_mode_and_clear_car(&mut self) {}
        fn activate_colls(&mut self, _: i32) {}
        fn change_dead_anim(&mut self) {}
        fn lookup_anim_name(&self, anim_id: i32) -> Option<String> {
            match anim_id {
                id if id == (ANIM_SET_SMG | ANIM_ENM_KLID_WALK) => {
                    Some("enm klid sap walk?.i3d".into())
                }
                ANIM_JUMP1 => Some("jump1.i3d".into()),
                _ => None,
            }
        }
        fn anim_machine_set_anim(
            &mut self,
            name: &str,
            _: bool,
            start: f32,
            scale: Option<[f32; 3]>,
            _: u32,
        ) -> i32 {
            self.played.push((name.to_string(), start, scale));
            if name == "jump1.i3d" {
                1
            } else {
                -1
            }
        }
        fn anim_machine_del_extended_anim(&mut self, _: f32) {}
        fn anim_machine_set_land_height(&mut self, h: f32) {
            self.land_heights.push(h);
        }
        fn anim_machine_active_anim_time(&self) -> (u32, u32) {
            (0, 600)
        }
        fn get_placement_from_tck(&self, _: &str) -> Option<([f32; 3], [f32; 3])> {
            Some(([0.0, 0.0, -2.0], [0.0, 0.0, 1.0]))
        }
        fn frame_world_matrix(&self) -> [[f32; 4]; 4] {
            mat4_identity()
        }
    }
    let mut human = HumanState::construct(seed());
    human.weapon_kind = WEAPON_KIND_SMG;
    human.aimed = false;
    human.runtime.anim_set = HUMAN_ANIMSET_CALM;
    human.runtime.anim_left = true;
    human.runtime.human_flags = HUMANF_WALK_HALF;
    human.next_anim_id = ANIM_WALK1;
    let mut mock = AnimMock::default();
    human.person_anim(0.0, true, false, &mut mock);
    assert_eq!(human.anim_id, ANIM_SET_SMG | ANIM_ENM_KLID_WALK);
    assert_eq!(mock.played[0].0, "enm klid sap walkL.i3d");
    assert_eq!(mock.played[0].1, 0.5);

    // Tracked jump arms track_test and computes land_height from .tck
    human.runtime.anim_set = 0;
    human.next_anim_id = ANIM_JUMP1;
    human.person_anim(0.0, false, true, &mut mock);
    assert_eq!(human.action_state, HUMAN_ACTION_TRACK);
    assert_eq!(human.runtime.track_test, 1);
    assert_eq!(mock.land_heights, vec![-0.5]);
}

#[test]
// GAME 0x5762a0 (RVA 0x1762a0) C_human::Hit
fn rva_1762a0_hit_applies_headshot_multiplier_kills_and_respects_invulnerability() {
    #[derive(Default)]
    struct HitMock {
        cheats: u32,
        is_player: bool,
        score_deltas: Vec<i32>,
        drops: usize,
        screams: Vec<u32>,
        hpt_anims: Vec<i32>,
        tick: u32,
        render: u32,
    }
    impl HumanHitInCarBackend for HitMock {
        fn actor_is_entity(&self, _: ActorReferenceId) -> bool {
            false
        }
        fn actor_cb_hit_info(&mut self, _: ActorReferenceId, _: i32, _: f32) {}
        fn car_set_driver_killed(&mut self, _: ActorReferenceId, _: bool) {}
        fn car_is_seat_left(&self, _: ActorReferenceId, _: i32) -> bool {
            true
        }
        fn person_anim(&mut self, _: f32, _: bool, _: bool) {}
        fn anim_machine_active_anim_time(&self) -> (u32, u32) {
            (0, 500)
        }
        fn is_score_on(&self) -> bool {
            true
        }
        fn is_hit_by_player(&self, _: ActorReferenceId) -> bool {
            true
        }
        fn add_score(&mut self, delta: i32) {
            self.score_deltas.push(delta);
        }
        fn inventory_truncate(&mut self) {}
        fn rnd(&mut self, _: u32) -> u32 {
            1
        }
        fn new_scream(&mut self, voice_id: u32) {
            self.screams.push(voice_id);
        }
        fn player_set_wingman_lives(&mut self, _: i32, _: i32) {}
    }
    impl HumanHitBackend for HitMock {
        fn is_self(&self, _: ActorReferenceId) -> bool {
            false
        }
        fn is_player(&self) -> bool {
            self.is_player
        }
        fn is_entity(&self) -> bool {
            !self.is_player
        }
        fn racing_damage_enabled(&self) -> bool {
            true
        }
        fn game_cheats(&self) -> u32 {
            self.cheats
        }
        fn actor_is_player(&self, _: ActorReferenceId) -> bool {
            true
        }
        fn actor_is_car(&self, _: ActorReferenceId) -> bool {
            false
        }
        fn actor_is_railway(&self, _: ActorReferenceId) -> bool {
            false
        }
        fn entity_set_event_hit_from_player(&mut self) {}
        fn call_death(&mut self) {}
        fn clear_indicator_flags(&mut self, _: u32) {}
        fn do_fucking_box_drop(&mut self) {}
        fn do_dead_body_drop(&mut self) {}
        fn anim_machine_del_extended_anim(&mut self, _: f32) {}
        fn reset_weapon_effects(&mut self) {}
        fn change_weapon_model(&mut self) {}
        fn set_weapon_model_on(&mut self, _: ModelKey, _: bool) {}
        fn stop_3d_sound(&mut self, _: i32, _: bool, _: f32) {}
        fn shvestky_car_steal(&mut self, _: bool, _: bool) {}
        fn camera_enable_free_look(&mut self, _: bool, _: bool) {}
        fn anim_machine_track(&self) -> i32 {
            -1
        }
        fn anim_machine_tick(&mut self, _: u32) {}
        fn frame_set_pos_dir_update(&mut self, _: [f32; 3], _: [f32; 3]) {}
        fn frame_set_dir_update(&mut self, _: [f32; 3]) {}
        fn call_intern_use_car(&mut self, _: bool) {}
        fn call_intern_use_railway(&mut self, _: bool) {}
        fn particles_option(&self) -> u32 {
            OPTION_HIGH as u32
        }
        fn game_effects_option(&self) -> u32 {
            OPTION_HIGH as u32
        }
        fn create_particle(&mut self, _: u32, _: [f32; 3], _: [f32; 3], _: bool) {}
        fn attacker_weapon_close_range(&self, _: ActorReferenceId) -> bool {
            false
        }
        fn frame_world_pos(&self) -> [f32; 3] {
            [0.0; 3]
        }
        fn frame_world_dir(&self) -> [f32; 3] {
            [0.0, 0.0, 1.0]
        }
        fn actor_world_pos(&self, _: ActorReferenceId) -> [f32; 3] {
            [0.0, 0.0, 10.0]
        }
        fn add_blood_splash(&mut self, _: i32, _: i32, _: i32) {}
        fn rnd_float(&mut self) -> f32 {
            0.5
        }
        fn add_blood(&mut self, _: [f32; 3], _: [f32; 3], _: f32, _: i32, _: bool) {}
        fn actor_inc_hits(&mut self, _: ActorReferenceId) {}
        fn death_human_talk(&mut self) {}
        fn do_weapon_drop(&mut self) {
            self.drops += 1;
        }
        fn free_hand(&mut self) {}
        fn ff_hit(&mut self, _: f32, _: f32) {}
        fn tick_count(&self) -> u32 {
            self.tick
        }
        fn render_number(&self) -> u32 {
            self.render
        }
        fn call_recompile_death_pos(&mut self) {}
        fn call_movement(&mut self, _: u32) {}
        fn play_hpt_extended_anim(&mut self, anim_id: i32) {
            self.hpt_anims.push(anim_id);
        }
        fn model_set_active_anim_time(&mut self, _: u32) {}
    }
    let mut human = HumanState::construct(seed());
    human.alive = true;
    human.dir = [0.0, 0.0, 1.0];
    human.score_bonus = true;
    human
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_ENERGY, 100.0f32.to_bits());
    let mut invuln = HitMock {
        cheats: GAMEF_INVULNERABLE,
        is_player: true,
        tick: 500,
        render: 1,
        ..Default::default()
    };
    assert!(!human.hit(
        HIT_SHOT,
        [0.0, 0.0, -1.0],
        [0.0; 3],
        [0.0; 3],
        80.0,
        Some(ActorReferenceId::from_existing(1)),
        HIT_PART_HEAD,
        &mut invuln
    ));

    let mut mock = HitMock {
        tick: 500,
        render: 1,
        ..Default::default()
    };
    assert!(human.hit(
        HIT_SHOT,
        [0.0, 0.0, -1.0],
        [0.0; 3],
        [0.0; 3],
        70.0,
        Some(ActorReferenceId::from_existing(1)),
        HIT_PART_HEAD,
        &mut mock
    ));
    // 70 * 1.5 = 105 > 100 => killed by shot + 500 bonus
    assert!(!human.alive);
    assert!(human.killed_by_shot);
    assert_eq!(mock.score_deltas, vec![500]);
    assert_eq!(mock.drops, 1);
    assert_eq!(mock.screams, vec![VOICE_DEATH + 1]);
}

#[test]
// GAME 0x578290 (RVA 0x178290) C_human::HitInCar
fn rva_178290_hit_in_car_kills_driver_selects_anim_and_updates_wingman() {
    #[derive(Default)]
    struct InCarMock {
        driver_killed: bool,
        truncated: usize,
        wingman: Vec<(i32, i32)>,
    }
    impl HumanHitInCarBackend for InCarMock {
        fn actor_is_entity(&self, _: ActorReferenceId) -> bool {
            false
        }
        fn actor_cb_hit_info(&mut self, _: ActorReferenceId, _: i32, _: f32) {}
        fn car_set_driver_killed(&mut self, _: ActorReferenceId, killed: bool) {
            self.driver_killed = killed;
        }
        fn car_is_seat_left(&self, _: ActorReferenceId, _: i32) -> bool {
            true
        }
        fn person_anim(&mut self, _: f32, _: bool, _: bool) {}
        fn anim_machine_active_anim_time(&self) -> (u32, u32) {
            (0, 900)
        }
        fn is_score_on(&self) -> bool {
            false
        }
        fn is_hit_by_player(&self, _: ActorReferenceId) -> bool {
            false
        }
        fn add_score(&mut self, _: i32) {}
        fn inventory_truncate(&mut self) {
            self.truncated += 1;
        }
        fn rnd(&mut self, _: u32) -> u32 {
            0
        }
        fn new_scream(&mut self, _: u32) {}
        fn player_set_wingman_lives(&mut self, w: i32, l: i32) {
            self.wingman.push((w, l));
        }
    }
    let mut human = HumanState::construct(seed());
    human.alive = true;
    human.car = Some(ActorReferenceId::from_existing(3));
    human.seat = 0;
    human.wingman = 0;
    human
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_ENERGY, 10.0f32.to_bits());
    let mut mock = InCarMock::default();
    assert!(human.hit_in_car(
        HIT_SHOT,
        [0.0; 3],
        [0.0; 3],
        [0.0; 3],
        15.0,
        None,
        HIT_PART_BODY,
        &mut mock
    ));
    assert!(!human.alive);
    assert!(mock.driver_killed);
    assert_eq!(human.next_anim_id, ANIM_SMRT_AUTO_RIDIC01);
    assert_eq!(human.action_state, HUMAN_ACTION_DEAD);
    assert_eq!(human.runtime.dead_time, 900);
    assert_eq!(mock.truncated, 1);
    assert_eq!(mock.wingman, vec![(0, 0)]);
}

#[test]
// GAME 0x5784a0 (RVA 0x1784a0) C_human::Collision
fn rva_1784a0_collision_dispatches_fast_car_hit_side_jump_and_wagon_lethal() {
    #[derive(Default)]
    struct CollMock {
        hits: Vec<(i32, f32)>,
        side_jumps: usize,
        run_over_sounds: usize,
        police_kills: usize,
    }
    impl HumanCollisionProbe for CollMock {
        fn test_line_v(
            &mut self,
            _: [f32; 3],
            _: [f32; 3],
            _: u32,
            _: u32,
        ) -> Option<CollisionLineHit> {
            None
        }
    }
    impl HumanCollisionBackend for CollMock {
        fn anim_machine_track(&self) -> i32 {
            -1
        }
        fn frame_world_pos(&self) -> [f32; 3] {
            [0.0; 3]
        }
        fn actor_world_pos(&self, _: ActorReferenceId) -> [f32; 3] {
            [2.0, 0.0, 0.0]
        }
        fn test_col_hierarchy(
            &mut self,
            _: [f32; 3],
            _: [f32; 3],
            _: ActorReferenceId,
        ) -> Option<f32> {
            None
        }
        fn frame_set_pos_update(&mut self, _: [f32; 3]) {}
        fn call_hit(
            &mut self,
            hit_type: i32,
            _: [f32; 3],
            _: [f32; 3],
            _: [f32; 3],
            damage: f32,
            _: ActorReferenceId,
        ) {
            self.hits.push((hit_type, damage));
        }
        fn do_side_jump(&mut self, _: [f32; 3], _: [f32; 3]) {
            self.side_jumps += 1;
        }
        fn game_sounds_option(&self) -> u32 {
            OPTION_HIGH as u32
        }
        fn play_3d_sound(&mut self, sound_id: u32, _: [f32; 3]) {
            if sound_id == SOUND_RUN_OVER {
                self.run_over_sounds += 1;
            }
        }
        fn shvestky_active(&self) -> bool {
            true
        }
        fn car_driver(&self, _: ActorReferenceId) -> Option<ActorReferenceId> {
            Some(ActorReferenceId::from_existing(1))
        }
        fn shvestky_next_na_sracky(&mut self, _: Option<ActorReferenceId>) {
            self.police_kills += 1;
        }
    }
    let mut human = HumanState::construct(seed());
    human.alive = false;
    human
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_ENERGY, 80.0f32.to_bits());
    let mut mock = CollMock::default();
    // Slow car => side jump
    assert!(!human.collision(
        Some(ActorReferenceId::from_existing(5)),
        ACTOR_CAR,
        [0.0; 3],
        [2.0, 0.0, 0.0],
        [0.0; 3],
        0.0,
        &mut mock
    ));
    assert_eq!(mock.side_jumps, 1);
    assert_eq!(mock.police_kills, 1);
    // Fast car (speed 8.0 -> 5.5 -> >5.0 plays SOUND_RUN_OVER, damage 5.5*4.2=23.1)
    assert!(!human.collision(
        Some(ActorReferenceId::from_existing(5)),
        ACTOR_CAR,
        [0.0; 3],
        [8.0, 0.0, 0.0],
        [0.0; 3],
        0.0,
        &mut mock
    ));
    assert_eq!(mock.hits[0].0, HIT_CAR);
    assert!((mock.hits[0].1 - 23.1).abs() < 1e-3);
    assert_eq!(mock.run_over_sounds, 1);
    // Fast wagon => instant lethal (energy + 1.0) * 4.2
    assert!(!human.collision(
        Some(ActorReferenceId::from_existing(6)),
        ACTOR_WAGON,
        [0.0; 3],
        [4.0, 0.0, 0.0],
        [0.0; 3],
        0.0,
        &mut mock
    ));
    assert_eq!(mock.hits[1].0, HIT_EXPLOSION);
    assert!((mock.hits[1].1 - 81.0 * 4.2).abs() < 1e-2);
}
#[test]
// GAME 0x5878d0 (RVA 0x1878d0) C_human::_intern_ForceDeath
fn rva_1878d0_intern_force_death_kills_plays_last_frame_and_spawns_blood() {
    #[derive(Default)]
    struct DeathRec {
        played: Vec<String>,
        disabled: Vec<bool>,
        death_calls: usize,
        act_states: Vec<i32>,
        pose_valid: Vec<bool>,
        truncated: usize,
        dropped: usize,
        blood: Vec<([f32; 3], [f32; 3])>,
    }
    impl HumanForceDeathBackend for DeathRec {
        fn rnd(&mut self, max: u32) -> u32 {
            if max == 9 {
                4
            } else {
                2
            }
        }
        fn rnd_float(&mut self) -> f32 {
            0.5
        }
        fn lookup_anim_name(&self, anim_id: i32) -> Option<String> {
            Some(format!("death_{anim_id}.i3d"))
        }
        fn play_anim_to_last_frame(&mut self, anim_name: &str) {
            self.played.push(anim_name.to_string());
        }
        fn set_anim_machine_disabled(&mut self, disabled: bool) {
            self.disabled.push(disabled);
        }
        fn call_death(&mut self) {
            self.death_calls += 1;
        }
        fn set_act_state(&mut self, state: i32) {
            self.act_states.push(state);
        }
        fn pose_validate(&mut self, valid: bool) {
            self.pose_valid.push(valid);
        }
        fn inventory_truncate(&mut self) {
            self.truncated += 1;
        }
        fn do_weapon_drop(&mut self) {
            self.dropped += 1;
        }
        fn frame_world_pos(&self) -> [f32; 3] {
            [5.0, 1.0, 2.0]
        }
        fn game_effects_level(&self) -> u32 {
            OPTION_MEDIUM
        }
        fn add_blood(&mut self, pos: [f32; 3], dir: [f32; 3], _size: f32, _kind: i32, _flag: bool) {
            self.blood.push((pos, dir));
        }
    }
    let mut human = HumanState::construct(seed());
    human.alive = true;
    human
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_ENERGY, 100.0f32.to_bits());
    let mut rec = DeathRec::default();
    human.intern_force_death(&mut rec);
    assert_eq!(human.anim_id, ANIM_SMRT_STOJ_ZADA_A + 4);
    assert_eq!(human.next_anim_id, ANIM_SMRT_STOJ_ZADA_A + 4);
    assert!(!human.alive);
    assert!(human.runtime.dead);
    assert_eq!(
        human
            .current_properties
            .float_component(HUMAN_PROPERTY_ENERGY),
        0.0
    );
    assert_eq!(
        rec.played,
        vec![format!("death_{}.i3d", ANIM_SMRT_STOJ_ZADA_A + 4)]
    );
    assert_eq!(rec.disabled, vec![true]);
    assert_eq!(rec.death_calls, 1);
    assert_eq!(rec.act_states, vec![ACTSTATE_NONE]);
    assert_eq!(rec.pose_valid, vec![false]);
    assert_eq!(rec.truncated, 1);
    assert_eq!(rec.dropped, 1);
    assert_eq!(rec.blood.len(), 3);
    assert_eq!(rec.blood[0].0, [5.0, 2.0, 2.0]);
}
#[test]
// GAME 0x588b40 (RVA 0x188b40) C_human::_intern_ThrowMeFromCar
fn rva_188b40_intern_throw_me_from_car_selects_anim_and_land_height() {
    #[derive(Default)]
    struct ThrowRec {
        power_zeroed: bool,
        brake_zeroed: bool,
        door_lock_ms: u32,
        land_heights: Vec<f32>,
        cleared_ind: u32,
        free_look_off: bool,
        dead_ticks: usize,
    }
    impl HumanThrowFromCarBackend for ThrowRec {
        fn set_car_power(&mut self, power: f32, _flag: bool) {
            self.power_zeroed = power == 0.0;
        }
        fn set_car_brake(&mut self, brake: f32) {
            self.brake_zeroed = brake == 0.0;
        }
        fn shvestky_drive_car_none(&mut self) {}
        fn set_car_owner_none(&mut self, _seat: i32, _mass: f32) {}
        fn set_car_door_lock_time(&mut self, time_ms: u32) {
            self.door_lock_ms = time_ms;
        }
        fn set_frame_pos_dir_update(&mut self, _pos: [f32; 3], _dir: [f32; 3]) {}
        fn link_frame_to_primary_sector(&mut self, _flags: u32) {}
        fn set_frame_sector_pos_from_base(&mut self) {}
        fn activate_colls(&mut self, _mode: i32) {}
        fn add_dead_human_for_tick(&mut self) {
            self.dead_ticks += 1;
        }
        fn lookup_anim_name(&self, _anim_id: i32) -> Option<String> {
            Some("VyhozFrontL.i3d".to_string())
        }
        fn get_tck_end_point(&self, tck_name: &str, _start_pos: [f32; 3]) -> [f32; 3] {
            assert_eq!(tck_name, "VyhozFrontL.tck");
            [0.0, 2.0, 0.0]
        }
        fn set_land_height(&mut self, height: f32) {
            self.land_heights.push(height);
        }
        fn clear_indicator_flags(&mut self, mask: u32) {
            self.cleared_ind |= mask;
        }
        fn camera_set_car_none(&mut self) {}
        fn set_car_free_look(&mut self, on: bool) {
            self.free_look_off = !on;
        }
        fn camera_enable_free_look(&mut self, _enable: bool, _flag: bool) {}
        fn police_human_car_exit(&mut self, _car: Option<ActorReferenceId>) {}
        fn inventory_set_in_car_false_dropped(&mut self) -> Vec<HumanInventoryItem> {
            Vec::new()
        }
        fn drop_out_items(&mut self, _items: &[HumanInventoryItem]) {}
        fn change_weapon_model(&mut self) {}
    }
    let mut human = HumanState::construct(seed());
    human.car = Some(ActorReferenceId::from_existing(7));
    human.seat = 0;
    human.alive = true;
    human.aimed = true;
    let ctx = ThrowFromCarContext {
        is_car: true,
        seat_valid: true,
        seat_right: false,
        seat_front: true,
        car_matrix: mat4_identity(),
        frame_local_pos: [1.0, 0.5, 2.0],
        frame_local_dir: [0.0, 0.0, 1.0],
        frame_world_matrix_after: mat4_identity(),
        shvestky_active: false,
        game_initialized: true,
        is_player: true,
    };
    let mut coll = MockCollisionProbe {
        line_v_hit: Some(CollisionLineHit {
            pos: [0.0, 0.5, 0.0],
            normal: [0.0, 1.0, 0.0],
            material: 0,
        }),
        ..Default::default()
    };
    let mut rec = ThrowRec::default();
    human.intern_throw_me_from_car(&ctx, &mut coll, &mut rec);
    assert_eq!(human.car, None);
    assert_eq!(human.using_car, Some(ActorReferenceId::from_existing(7)));
    assert_eq!(human.next_anim_id, ANIM_VYHOZ_FRONT_L);
    assert_eq!(human.vehicle_action, HUMAN_VEHICLE_CAR_THROWN_OUT);
    assert!(rec.power_zeroed && rec.brake_zeroed);
    assert_eq!(rec.door_lock_ms, 2500);
    assert!(rec.free_look_off);
    assert!(!human.aimed);
    assert_eq!(rec.land_heights, vec![-1.5]);

    // Dead passenger back-right -> ANIM_VYHOZ_MRT_BACK_R and dead tick queued
    human.car = Some(ActorReferenceId::from_existing(8));
    human.seat = 3;
    human.alive = false;
    let ctx_dead = ThrowFromCarContext {
        seat_right: true,
        seat_front: false,
        is_player: false,
        ..ctx
    };
    human.intern_throw_me_from_car(&ctx_dead, &mut coll, &mut rec);
    assert_eq!(human.next_anim_id, ANIM_VYHOZ_MRT_BACK_R);
    assert_eq!(rec.dead_ticks, 1);
}
#[test]
// GAME 0x58ac90 (RVA 0x18ac90) C_human::Activate
fn rva_18ac90_activate_resets_state_and_snaps_to_ground() {
    #[derive(Default)]
    struct ActRec {
        frame_on: Vec<bool>,
        init_anim: usize,
        pose_valid: Vec<bool>,
        lightness_added: usize,
    }
    impl HumanActivateBackend for ActRec {
        fn actor_id(&self) -> u32 {
            77
        }
        fn set_frame_on(&mut self, on: bool) {
            self.frame_on.push(on);
        }
        fn frame_pos(&self) -> [f32; 3] {
            [10.0, 5.0, 20.0]
        }
        fn frame_dir(&self) -> [f32; 3] {
            [0.0, 0.0, 1.0]
        }
        fn init_anim_machine(&mut self) {
            self.init_anim += 1;
        }
        fn create_dyn_colls(&mut self) -> Vec<HumanDynCollId> {
            vec![HumanDynCollId(1), HumanDynCollId(2)]
        }
        fn add_human_shadow(&mut self) -> Option<FrameKey> {
            Some(FrameKey(55))
        }
        fn change_weapon_model(&mut self) {}
        fn pose_validate(&mut self, valid: bool) {
            self.pose_valid.push(valid);
        }
        fn lightness_add(&mut self, _dir: [f32; 3]) {
            self.lightness_added += 1;
        }
    }
    let mut human = HumanState::construct(seed());
    human.base_frame = Some(FrameReferenceId::from_existing(2));
    human.runtime.dead = true;
    human.alive = false;
    human.crouching = true;
    human.drowned = true;
    human.runtime.move_anims.push(MoveAnimSlot {
        id: 1,
        name: "x".to_string(),
    });
    let mut coll = MockCollisionProbe {
        line_v_hit: Some(CollisionLineHit {
            pos: [10.0, 3.25, 20.0],
            normal: [0.0, 1.0, 0.0],
            material: 7,
        }),
        ..Default::default()
    };
    let mut rec = ActRec::default();
    human.activate(&mut coll, &mut rec);
    assert!(human.alive);
    assert!(!human.runtime.dead);
    assert_eq!(human.runtime.act_state, ACTSTATE_ACTIVE);
    assert_eq!(human.action_state, HUMAN_ACTION_STAND);
    assert_eq!(human.next_anim_id, ANIM_BREATH01A);
    assert_eq!(human.runtime.dead_time, 1500);
    assert_eq!(human.tilt, 0.5);
    assert_eq!(human.runtime.pos, [10.0, 3.25, 20.0]);
    assert_eq!(human.runtime.ground_material, 7);
    assert!(human.runtime.move_anims.is_empty());
    assert_eq!(human.current_properties, human.properties);
    assert_eq!(human.runtime.loc.unwrap().actor, 77);
    assert_eq!(human.runtime.blob_log.last, -1);
    assert_eq!(rec.frame_on, vec![true]);
    assert_eq!(rec.pose_valid, vec![true]);
    assert_eq!(rec.lightness_added, 1);
}
#[test]
// GAME 0x58b330 (RVA 0x18b330) C_human::Deactivate
fn rva_18b330_deactivate_tears_down_model_shadow_poses_and_weapons() {
    #[derive(Default)]
    struct DeactRec {
        frame_on: Vec<bool>,
        del_uo: Vec<usize>,
        restored: Vec<String>,
        lightness_del: usize,
        shadow_del: usize,
        stop_anims: usize,
        erase_colls: usize,
        reset_weapons: usize,
        released_clips: Vec<FrameKey>,
    }
    impl HumanDeactivateBackend for DeactRec {
        fn set_frame_on(&mut self, on: bool) {
            self.frame_on.push(on);
        }
        fn del_using_object(&mut self, slot: usize) {
            self.del_uo.push(slot);
        }
        fn restore_orig_model(&mut self, orig_model: &str) {
            self.restored.push(orig_model.to_string());
        }
        fn lightness_del(&mut self) {
            self.lightness_del += 1;
        }
        fn del_human_shadow(&mut self) {
            self.shadow_del += 1;
        }
        fn stop_anims(&mut self) {
            self.stop_anims += 1;
        }
        fn erase_dyn_colls(&mut self) {
            self.erase_colls += 1;
        }
        fn reset_weapon_effects(&mut self) {
            self.reset_weapons += 1;
        }
        fn unlink_and_release_hand_clip(&mut self, clip: FrameKey) {
            self.released_clips.push(clip);
        }
    }
    let mut human = HumanState::construct(seed());
    human.base_frame = Some(FrameReferenceId::from_existing(1));
    human.runtime.orig_model = Some("tommy.i3d".to_string());
    human.runtime.hand_clip = Some(FrameKey(33));
    human.car = Some(ActorReferenceId::from_existing(5));
    human.reload_effects = true;
    let mut rec = DeactRec::default();
    human.deactivate(&mut rec);
    assert_eq!(rec.frame_on, vec![false]);
    assert_eq!(rec.del_uo, vec![0, 1]);
    assert_eq!(rec.restored, vec!["tommy.i3d"]);
    assert_eq!(human.runtime.orig_model, None);
    assert_eq!(rec.lightness_del, 1);
    assert_eq!(rec.shadow_del, 1);
    assert_eq!(rec.stop_anims, 1);
    assert_eq!(rec.erase_colls, 1);
    assert_eq!(rec.reset_weapons, 1);
    assert_eq!(rec.released_clips, vec![FrameKey(33)]);
    assert!(!human.reload_effects);
    assert_eq!(human.car, None);
    assert_eq!(human.using_car, None);
    assert_eq!(
        human.runtime.pose_flags & (HUMAN_POSEF_NULL_ROTATE | HUMAN_POSEF_NEW),
        HUMAN_POSEF_NULL_ROTATE | HUMAN_POSEF_NEW
    );
}
#[test]
// GAME 0x58d020 (RVA 0x18d020) C_human::FreeHand
fn rva_18d020_free_hand_drops_hand_models_and_hides_failed_physics() {
    #[derive(Default)]
    struct FreeRec {
        holstered: Vec<bool>,
        placed: Vec<FrameKey>,
        hidden: Vec<FrameKey>,
    }
    impl HumanFreeHandBackend for FreeRec {
        fn do_holster(&mut self, requires_carry_drop: bool) {
            self.holstered.push(requires_carry_drop);
        }
        fn hand_child_models(&self, child_name: &str) -> Vec<FrameKey> {
            match child_name {
                "r_hand" => vec![FrameKey(1), FrameKey(2)],
                "l_hand" => vec![FrameKey(3)],
                _ => Vec::new(),
            }
        }
        fn add_frame_placement(&mut self, frame: FrameKey) {
            self.placed.push(frame);
        }
        fn link_to_primary_sector(&mut self, _frame: FrameKey, _flags: u32) {}
        fn set_frame_sector(&mut self, _frame: FrameKey) {}
        fn init_public_physics(
            &mut self,
            frame: FrameKey,
            weight: f32,
            friction: f32,
            velocity: [f32; 3],
            coll_flags: u32,
        ) -> bool {
            assert_eq!(weight, 5.0);
            assert_eq!(friction, 0.45);
            assert_eq!(velocity, [0.0, -0.1, 0.0]);
            assert_eq!(coll_flags, DYNCOLLF_DROPPED);
            frame != FrameKey(2)
        }
        fn set_frame_on(&mut self, frame: FrameKey, on: bool) {
            if !on {
                self.hidden.push(frame);
            }
        }
    }
    let mut human = HumanState::construct(seed());
    human.set_carrying_box(true);
    let mut rec = FreeRec::default();
    assert_eq!(human.free_hand(&mut rec), 3);
    assert_eq!(rec.holstered, vec![true]);
    // r_hand rev = [2, 1], l_hand rev = [3], then loop rev -> [3, 1, 2]
    assert_eq!(rec.placed, vec![FrameKey(3), FrameKey(1), FrameKey(2)]);
    assert_eq!(rec.hidden, vec![FrameKey(2)]);
}
#[test]
// GAME 0x58d2c0 (RVA 0x18d2c0) C_human::StartWeaponEffect & 0x58da70 TickWeaponEffect
fn rva_18d2c0_18da70_weapon_effects_start_and_tick_all_weapons() {
    #[derive(Default)]
    struct WepRec {
        dropped_clips: Vec<WeaponClipDropSpec>,
        released_clips: Vec<FrameKey>,
        sounds_on: Vec<SoundKey>,
        cartridges: usize,
        new_clip_poses: Vec<NewHandClipPose>,
        rots: Vec<(FrameKey, [f32; 4])>,
        poss: Vec<(FrameKey, [f32; 3])>,
    }
    impl HumanStartWeaponEffectBackend for WepRec {
        fn find_weapon_child(&self, name: &str) -> Option<(FrameKey, bool)> {
            match name {
                "cylinder" => Some((FrameKey(10), false)),
                "clip" => Some((FrameKey(11), true)),
                "zaver1" => Some((FrameKey(12), false)),
                "foregrip" => Some((FrameKey(13), false)),
                "hlavne" => Some((FrameKey(14), false)),
                _ => None,
            }
        }
        fn set_frame_on(&mut self, _frame: FrameKey, _on: bool) {}
        fn spawn_dropped_clip(&mut self, spec: WeaponClipDropSpec) -> bool {
            self.dropped_clips.push(spec);
            true
        }
        fn unlink_and_release_hand_clip(&mut self, clip: FrameKey) {
            self.released_clips.push(clip);
        }
        fn set_sound_on(&mut self, sound: SoundKey, on: bool) {
            if on {
                self.sounds_on.push(sound);
            }
        }
        fn frame_matrix_row1(&self, _frame: FrameKey) -> [f32; 3] {
            [0.0, 1.0, 0.0]
        }
        fn new_cartridge(&mut self, _frame: FrameKey, dir: [f32; 3], f1: bool, f2: bool) {
            assert!((dir[1] - 0.1).abs() < 1e-6);
            assert!(!f1 && f2);
            self.cartridges += 1;
        }
        fn create_left_hand_clip(
            &mut self,
            _source_clip: FrameKey,
            _left_hand: Option<FrameKey>,
            pose: NewHandClipPose,
        ) -> Option<FrameKey> {
            self.new_clip_poses.push(pose);
            Some(FrameKey(99))
        }
    }
    impl HumanTickWeaponEffectBackend for WepRec {
        fn set_frame_rot_and_update(&mut self, frame: FrameKey, rot: [f32; 4]) {
            self.rots.push((frame, rot));
        }
        fn set_frame_pos_and_update(&mut self, frame: FrameKey, pos: [f32; 3]) {
            self.poss.push((frame, pos));
        }
    }
    let mut human = HumanState::construct(seed());
    let mut rec = WepRec::default();

    // Colt 1911: clip drop sets clip_out=1, second OPEN is ignored, NEW_CLIP attaches hand_clip,
    // SHOT cycles 0..1..2 and resets step to 0.
    human
        .inventory
        .set_right_hand(HumanInventoryItem::from_weapon_parts(9, 7, 14));
    human.start_weapon_effect(WEAPON_EFFECT_OPEN, &mut rec);
    assert_eq!(rec.dropped_clips.len(), 1);
    assert_eq!(human.inventory.right_hand().clip_out(), 1);
    human.start_weapon_effect(WEAPON_EFFECT_OPEN, &mut rec);
    assert_eq!(rec.dropped_clips.len(), 1);

    human.start_weapon_effect(WEAPON_EFFECT_NEW_CLIP, &mut rec);
    assert_eq!(human.runtime.hand_clip, Some(FrameKey(99)));
    human.start_weapon_effect(WEAPON_EFFECT_CLOSE, &mut rec);
    assert_eq!(rec.released_clips, vec![FrameKey(99)]);
    assert_eq!(human.runtime.effect_step, WEAPON_EFFECT_CLOSE);
    human.tick_weapon_effect(100, &mut rec);
    assert_eq!(human.runtime.effect_step, 0);
    assert_eq!(rec.poss.last().unwrap().1, [0.0, 0.0, 0.0]);

    human.start_weapon_effect(WEAPON_EFFECT_SHOT, &mut rec);
    human.tick_weapon_effect(50, &mut rec); // step clamped to 1.0 -> z = -0.04
    assert!((rec.poss.last().unwrap().1[2] - (-0.04)).abs() < 1e-6);
    human.tick_weapon_effect(50, &mut rec); // reaches 2.0 -> z = 0.0, step = 0
    assert_eq!(human.runtime.effect_step, 0);
    assert!((rec.poss.last().unwrap().1[2]).abs() < 1e-6);

    // Revolver shells & cylinder open
    human
        .inventory
        .set_right_hand(HumanInventoryItem::from_weapon_parts(
            GAMEITEM_SW_MAGNUM,
            6,
            12,
        ));
    human.start_weapon_effect(WEAPON_EFFECT_SHELLS, &mut rec);
    assert_eq!(rec.cartridges, 6);
    human.start_weapon_effect(WEAPON_EFFECT_OPEN, &mut rec);
    human.tick_weapon_effect(100, &mut rec);
    assert_eq!(human.runtime.effect_step, 0);
    assert_eq!(rec.rots.len(), 1);

    // Shotgun pump: both foregrip move and pump sound
    human.runtime.pump_sound = Some(test_sound_key(50));
    human
        .inventory
        .set_right_hand(HumanInventoryItem::from_weapon_parts(11, 5, 10));
    human.start_weapon_effect(WEAPON_EFFECT_PUMP, &mut rec);
    assert_eq!(rec.sounds_on, vec![test_sound_key(50)]);
    human.tick_weapon_effect(100, &mut rec); // effect_pos=1.0 -> z = -0.1
    assert!((rec.poss.last().unwrap().1[2] - (-0.1)).abs() < 1e-6);
    human.tick_weapon_effect(100, &mut rec); // effect_pos=2.0 -> z = 0.0, step=0
    assert_eq!(human.runtime.effect_step, 0);
}
#[test]
// GAME 0x58a5a0 (RVA 0x18a5a0) C_human::EineMeineKleineAutoInLuft
fn rva_18a5a0_eine_meine_burns_and_kills_seated_human() {
    #[derive(Default)]
    struct ExpRec {
        linked_wreck: Option<ActorReferenceId>,
        talk: usize,
        models: Vec<(String, bool)>,
        death: usize,
        wingman_lives: Vec<(i32, i32)>,
        player_lives: Vec<i32>,
        played: Vec<String>,
    }
    impl HumanCarExplosionBackend for ExpRec {
        fn link_frame_to_wreck(&mut self, wreck: ActorReferenceId) {
            self.linked_wreck = Some(wreck);
        }
        fn death_human_talk(&mut self) {
            self.talk += 1;
        }
        fn intern_change_model(&mut self, model_name: &str, restore: bool) {
            self.models.push((model_name.to_string(), restore));
        }
        fn set_anim_machine_disabled(&mut self, _disabled: bool) {}
        fn call_death(&mut self) {
            self.death += 1;
        }
        fn set_act_state(&mut self, _state: i32) {}
        fn player_set_wingman_lives(&mut self, wingman: i32, lives: i32) {
            self.wingman_lives.push((wingman, lives));
        }
        fn lookup_anim_name(&self, anim_id: i32) -> Option<String> {
            Some(format!("car_death_{anim_id}.i3d"))
        }
        fn play_anim_to_last_frame(&mut self, anim_name: &str) {
            self.played.push(anim_name.to_string());
        }
        fn player_set_lives(&mut self, lives: i32) {
            self.player_lives.push(lives);
        }
    }
    let mut human = HumanState::construct(seed());
    human.car = Some(ActorReferenceId::from_existing(10));
    human.seat = 0;
    human.alive = true;
    human.wingman = 2;
    let ctx = CarExplosionContext {
        in_car_is_car: true,
        wreck_actor: ActorReferenceId::from_existing(99),
        wreck_has_frame: true,
        seat_left: true,
        is_player: true,
    };
    let mut rec = ExpRec::default();
    human.eine_meine_kleine_auto_in_luft(&ctx, &mut rec);
    assert_eq!(human.car, Some(ActorReferenceId::from_existing(99)));
    assert_eq!(rec.linked_wreck, Some(ActorReferenceId::from_existing(99)));
    assert_eq!(rec.models, vec![("ohorelec01.i3d".to_string(), false)]);
    assert!(!human.alive);
    assert_eq!(human.action_state, HUMAN_ACTION_DEAD);
    assert_eq!(human.next_anim_id, ANIM_SMRT_AUTO_RIDIC01);
    assert_eq!(rec.wingman_lives, vec![(2, 0)]);
    assert_eq!(rec.player_lives, vec![0]);
}
#[test]
// GAME 0x587190 (RVA 0x187190) C_human::_intern_ChangeModel
fn rva_187190_intern_change_model_preserves_orig_and_rebuilds_handles() {
    #[derive(Default)]
    struct ModelRec {
        open_ok: bool,
        invalidated_actor: usize,
        restored_player: usize,
        detached_poses: Vec<String>,
        created_poses: Vec<String>,
        created_colls: usize,
        changed_weapon: usize,
    }
    impl HumanChangeModelBackend for ModelRec {
        fn has_frame(&self) -> bool {
            true
        }
        fn frame_is_model(&self) -> bool {
            true
        }
        fn current_model_filename(&self) -> String {
            "models\\Tommy.i3d".to_string()
        }
        fn is_player(&self) -> bool {
            true
        }
        fn is_entity(&self) -> bool {
            false
        }
        fn invalidate_actor(&mut self, _flag: bool) {
            self.invalidated_actor += 1;
        }
        fn restore_player_pointer(&mut self) {
            self.restored_player += 1;
        }
        fn del_human_shadow(&mut self) {}
        fn stop_anims(&mut self) {}
        fn erase_dyn_colls(&mut self) {}
        fn detach_and_release_pose(&mut self, bone_name: &str, _pose: PoseId) {
            self.detached_poses.push(bone_name.to_string());
        }
        fn find_child_frame(&self, name: &str) -> Option<FrameKey> {
            match name {
                "base" => Some(FrameKey(10)),
                "notify" => Some(FrameKey(11)),
                "gun1" => Some(FrameKey(12)),
                "l_hand" => Some(FrameKey(13)),
                _ => None,
            }
        }
        fn clear_notify_callback(&mut self, _notify: FrameKey) {}
        fn install_notify_callback(&mut self, _notify: FrameKey) {}
        fn release_frame(&mut self, _frame: FrameKey) {}
        fn disable_and_link_target(&mut self, _target: FrameReferenceId) {}
        fn stop_model_animation_0(&mut self) {}
        fn lightness_del(&mut self) {}
        fn invalidate_frame(&mut self) {}
        fn open_model(&mut self, _name: &str) -> bool {
            self.open_ok
        }
        fn player_intern_change_model(&mut self) {}
        fn entity_invalidate_self(&mut self) {}
        fn find_target_frame(&self, _name: &str) -> Option<FrameReferenceId> {
            None
        }
        fn set_target_frame_on(&mut self, _target: FrameReferenceId, _on: bool) {}
        fn clear_projector_flags_on_visual_children(&mut self) {}
        fn init_anim_machine(&mut self) {}
        fn create_and_set_pose(&mut self, bone_name: &str) -> Option<PoseId> {
            self.created_poses.push(bone_name.to_string());
            Some(PoseId(1))
        }
        fn create_dyn_colls(&mut self) {
            self.created_colls += 1;
        }
        fn add_human_shadow(&mut self) -> Option<FrameKey> {
            Some(FrameKey(77))
        }
        fn create_hand_target(&mut self, hand: FrameKey) -> Option<FrameKey> {
            Some(FrameKey(hand.0 + 100))
        }
        fn lightness_add(&mut self, _dir: [f32; 3]) {}
        fn change_weapon_model(&mut self) {
            self.changed_weapon += 1;
        }
    }
    let mut human = HumanState::construct(seed());
    human.alive = true;
    human.runtime.poses = [Some(PoseId(1)), Some(PoseId(2)), Some(PoseId(3))];
    let mut rec = ModelRec {
        open_ok: true,
        ..Default::default()
    };
    assert!(human.intern_change_model("ohorelec01.i3d", false, &mut rec));
    assert_eq!(human.runtime.orig_model.as_deref(), Some("Tommy.i3d"));
    assert_eq!(rec.invalidated_actor, 1);
    assert_eq!(rec.restored_player, 1);
    assert_eq!(rec.detached_poses, vec!["back1", "back2", "neck"]);
    assert_eq!(rec.created_poses, vec!["back1", "back2", "neck"]);
    assert_eq!(rec.created_colls, 1);
    assert_eq!(rec.changed_weapon, 1);
    assert_eq!(human.runtime.right_hand, Some(FrameKey(12)));
    assert_eq!(human.runtime.right_hand_target, Some(FrameKey(112)));
    // gun2 missing -> fell back to l_hand
    assert_eq!(human.runtime.left_hand, Some(FrameKey(13)));
    assert_eq!(human.runtime.left_hand_target, None);
    assert!(human.runtime.cutscene_channel_0);
    assert_eq!(human.runtime.cutscene_blend, 1.0);
}
#[test]
// GAME 0x582180 (RVA 0x182180) C_human::Use_Actor
fn rva_182180_use_actor_dispatches_door_turnout_car_and_railway() {
    #[derive(Default)]
    struct UseRec {
        door_states: Vec<i32>,
        turnout_starts: usize,
        sniper_off: usize,
        skip_door_notes: Vec<i32>,
        climbs: usize,
        vyblik: usize,
        can_drop_seats: Vec<i32>,
        locked_rails: Vec<ActorReferenceId>,
    }
    impl HumanUseActorBackend for UseRec {
        fn is_player(&self) -> bool {
            true
        }
        fn is_entity(&self) -> bool {
            false
        }
        fn game_initialized(&self) -> bool {
            true
        }
        fn shvestky_active(&self) -> bool {
            false
        }
        fn player_is_manual_gearing(&self) -> bool {
            false
        }
        fn set_door_state(&mut self, state: i32, _f1: bool, _f2: bool) {
            self.door_states.push(state);
        }
        fn turnout_start(&mut self) {
            self.turnout_starts += 1;
        }
        fn player_set_sniper_mode(&mut self, on: bool) {
            if !on {
                self.sniper_off += 1;
            }
        }
        fn clear_indicator_flags(&mut self, _mask: u32) {}
        fn can_enter_to_car(&mut self, _car: ActorReferenceId, _seat: i32) -> bool {
            true
        }
        fn get_seat_property(
            &self,
            _car: ActorReferenceId,
            _seat: i32,
        ) -> Option<CarSeatProperties> {
            Some(CarSeatProperties {
                right: false,
                front: true,
                big: false,
                door_open: true,
            })
        }
        fn claim_traffic_car(&mut self, car: ActorReferenceId) -> Option<ActorReferenceId> {
            Some(car)
        }
        fn open_car_door(&mut self, _car: ActorReferenceId, _seat: i32, _r: f32, _f: bool) {}
        fn shvestky_dezo_car(&mut self, _car: ActorReferenceId) {}
        fn shvestky_rename_police_car(&mut self, _car: ActorReferenceId) {}
        fn car_is_formula(&self, _car: ActorReferenceId) -> bool {
            false
        }
        fn get_placement_from_tck(
            &self,
            _car: ActorReferenceId,
            _seat: i32,
            _anim_id: i32,
        ) -> Option<([f32; 3], [f32; 3])> {
            Some(([1.0, 0.0, 2.0], [0.0, 0.0, 1.0]))
        }
        fn player_in_taxi(&mut self, _car: Option<ActorReferenceId>) {}
        fn console_add_car_name(&mut self, _car: ActorReferenceId, _color: u32) {}
        fn traffic_vyfun(&mut self, _car: ActorReferenceId) {}
        fn pose_interpolate_1000(&mut self) {}
        fn deactivate_colls(&mut self, _keep_upper: bool) {}
        fn set_frame_pos_dir_update(&mut self, _pos: [f32; 3], _dir: [f32; 3]) {}
        fn shift_animation_skip_door(&mut self, note: i32) {
            self.skip_door_notes.push(note);
        }
        fn set_land_height(&mut self, _height: f32, _snap: bool) {}
        fn set_car_owner(&mut self, _car: ActorReferenceId, _s: i32, _occ: bool, _m: f32) {}
        fn lock_vehicle(&mut self, _car: ActorReferenceId, _locked: bool) {}
        fn set_enter_protect1(&mut self, _car: ActorReferenceId, _s: i32, _p: bool) {}
        fn del_human_shadow(&mut self) {}
        fn player_enter_car_hooks(&mut self, _car: ActorReferenceId) {}
        fn inventory_set_in_car(&mut self, _in_car: bool) {}
        fn car_is_seat_left(&self, _car: ActorReferenceId, _seat: i32) -> bool {
            true
        }
        fn change_weapon_model(&mut self) {}
        fn set_weapon_model_on(&mut self, _key: ModelKey, _on: bool) {}
        fn set_auto_gearing(&mut self, _car: ActorReferenceId, _auto: bool) {}
        fn shvestky_drive_car(&mut self, _car: Option<ActorReferenceId>) {}
        fn on_high_bridge(&self) -> bool {
            false
        }
        fn set_car_free_look(&mut self, _on: bool) {}
        fn camera_enable_free_look(&mut self, _enable: bool, _flag: bool) {}
        fn try_zasrate_lezeni(&mut self) -> bool {
            false
        }
        fn can_drop_out_from_car(&mut self, seat_override: i32) -> bool {
            self.can_drop_seats.contains(&seat_override)
        }
        fn set_car_engine_on(&mut self, _car: ActorReferenceId, _on: bool, _imm: bool) {}
        fn set_car_door_lock_time(&mut self, _car: ActorReferenceId, _time_ms: u32) {}
        fn police_human_car_exit(&mut self, _car: ActorReferenceId) {}
        fn car_matrix(&self, _car: ActorReferenceId) -> [[f32; 4]; 4] {
            mat4_identity()
        }
        fn frame_local_pos_dir(&self) -> ([f32; 3], [f32; 3]) {
            ([0.0; 3], [0.0, 0.0, 1.0])
        }
        fn frame_world_matrix(&self) -> [[f32; 4]; 4] {
            mat4_identity()
        }
        fn link_frame_to_primary_sector(&mut self, _flags: u32) {}
        fn set_frame_sector_pos_from_base(&mut self) {}
        fn activate_colls(&mut self, _mode: i32) {}
        fn lookup_anim_name(&self, _anim_id: i32) -> Option<String> {
            None
        }
        fn get_tck_end_point(&self, _tck_name: &str, start_pos: [f32; 3]) -> [f32; 3] {
            start_pos
        }
        fn camera_leze_do_toyoty(&mut self, _on: bool) {}
        fn car_num_seats(&self, _car: ActorReferenceId) -> i32 {
            2
        }
        fn car_seat_occupied(&self, _car: ActorReferenceId, _seat: i32) -> bool {
            false
        }
        fn do_climb_in_car_lr(&mut self) {
            self.climbs += 1;
        }
        fn call_zasrate_vybliknuti(&mut self) {
            self.vyblik += 1;
        }
        fn railway_get_entry(&self, _rail: ActorReferenceId) -> Option<([f32; 3], [f32; 3], i32)> {
            Some(([3.0, 0.0, 4.0], [0.0, 5.0, 1.0], 2))
        }
        fn railway_lock(&mut self, rail: ActorReferenceId) {
            self.locked_rails.push(rail);
        }
    }
    let mut human = HumanState::construct(seed());
    let mut coll = MockCollisionProbe::default();
    let mut rec = UseRec::default();

    // Door closed -> OPENING
    human.use_actor(
        UseActorTarget::Door {
            state: DOOR_STATE_CLOSED,
        },
        0,
        0,
        0,
        &mut coll,
        &mut rec,
    );
    assert_eq!(rec.door_states, vec![DOOR_STATE_OPENING]);

    // Turnout
    human.use_actor(UseActorTarget::Turnout, 0, 0, 0, &mut coll, &mut rec);
    assert_eq!(rec.turnout_starts, 1);

    // Car IN with open door skips door note
    let car_id = ActorReferenceId::from_existing(15);
    human.use_actor(
        UseActorTarget::Car {
            actor: Some(car_id),
            current_car_is_car: false,
        },
        HUMAN_USE_IN,
        0,
        1,
        &mut coll,
        &mut rec,
    );
    assert_eq!(human.using_car, Some(car_id));
    assert_eq!(human.vehicle_action, HUMAN_VEHICLE_CAR_IN);
    assert_eq!(human.runtime.next_car_action, 1);
    assert_eq!(rec.skip_door_notes, vec![NOTE_SKIP_DOOR]);

    // Car OUT blocked on seat 0, free on seat 1 -> climb over + GET_OUT
    human.car = Some(car_id);
    human.seat = 0;
    rec.can_drop_seats = vec![1];
    human.use_actor(
        UseActorTarget::Car {
            actor: Some(car_id),
            current_car_is_car: true,
        },
        HUMAN_USE_OUT,
        0,
        0,
        &mut coll,
        &mut rec,
    );
    assert_eq!(rec.climbs, 1);
    assert_eq!(human.runtime.next_car_action, HUMAN_CAR_ACTION_GET_OUT);

    // Railway metro IN sets WAIT 800ms and WALK1
    let rail_id = ActorReferenceId::from_existing(22);
    human.use_actor(
        UseActorTarget::Railway {
            actor: rail_id,
            is_metro: true,
        },
        HUMAN_USE_IN,
        0,
        0,
        &mut coll,
        &mut rec,
    );
    assert_eq!(human.wagon, 2);
    assert_eq!(human.next_anim_id, ANIM_WALK1);
    assert_eq!(human.action_state, HUMAN_ACTION_WAIT);
    assert_eq!(human.runtime.action_time, 800);
    assert_eq!(human.vehicle_action, HUMAN_VEHICLE_RAILWAY_IN);
    assert_eq!(rec.locked_rails, vec![rail_id]);
}
#[test]
// GAME 0x58bf30 (RVA 0x18bf30) SettleOnGround
fn rva_18bf30_settle_on_ground_averages_height_and_aligns_normal() {
    assert_eq!(SETTLE_ON_GROUND_ENTRY, 0x58bf30);
    let mut frame = DeathFrameState {
        pos: [0.0, 2.0, 0.0],
        world_pos: [0.0, 2.0, 0.0],
        dir: [0.0, 0.0, 1.0],
        frm_flags: FRMFLAGS_WMAT_VALID | FRMFLAGS_ROT_VALID,
        ..Default::default()
    };
    let mut coll = MockCollisionProbe {
        line_v_hit: Some(CollisionLineHit {
            pos: [0.0, 0.5, 0.0],
            normal: [0.0, 1.0, 0.0],
            material: 0,
        }),
        ..Default::default()
    };
    let pts = [[0.0, 0.2, 0.0], [0.0, 0.4, 1.0]];
    settle_on_ground(&mut frame, &pts, &mut coll);
    assert!(frame.updated);
    // Each point: hit.y (0.5) - world_y (pts[i].y) + pts[i].y = 0.5 -> mean height = 0.5
    assert!((frame.pos[1] - 2.5).abs() < 1e-5);
    assert_eq!(frame.frm_flags & FRMFLAGS_UPDATE, FRMFLAGS_UPDATE);
    assert_eq!(frame.frm_flags & FRMFLAGS_MAT_VALID, FRMFLAGS_MAT_VALID);
    assert_eq!(frame.frm_flags & FRMFLAGS_WMAT_VALID, 0);
}
#[test]
// GAME 0x58c980 (RVA 0x18c980) SlideOffEdge
fn rva_18c980_slide_off_edge_handles_supported_floating_and_overhang() {
    assert_eq!(SLIDE_OFF_EDGE_ENTRY, 0x58c980);
    // Supported on all three -> returns false
    let mut frame = DeathFrameState::default();
    let mut all_ground = MockCollisionProbe {
        line_v_hit: Some(CollisionLineHit {
            pos: [0.0, -0.1, 0.0],
            normal: [0.0, 1.0, 0.0],
            material: 0,
        }),
        ..Default::default()
    };
    assert!(!slide_off_edge(
        &mut frame,
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 0.0],
        [0.0, 0.0, -1.0],
        &mut all_ground,
    ));

    // Floating above ground at y = -4.0 -> lowers by 4.0
    struct FloatProbe;
    impl HumanCollisionProbe for FloatProbe {
        fn test_line_v(
            &mut self,
            from: [f32; 3],
            dir: [f32; 3],
            _dyn_flags: u32,
            _flags2: u32,
        ) -> Option<CollisionLineHit> {
            if dir[1] < -1.0 {
                Some(CollisionLineHit {
                    pos: [from[0], -4.0, from[2]],
                    normal: [0.0, 1.0, 0.0],
                    material: 0,
                })
            } else {
                None
            }
        }
    }
    let mut float_frame = DeathFrameState {
        pos: [0.0, 10.0, 0.0],
        ..Default::default()
    };
    assert!(slide_off_edge(
        &mut float_frame,
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 0.0],
        [0.0, 0.0, -1.0],
        &mut FloatProbe,
    ));
    assert!((float_frame.pos[1] - 6.0).abs() < 1e-5);
    assert!(float_frame.updated);

    // Overhang: only neck supported -> shifts along neck - feet = [0, 0, 2]
    struct OverhangProbe;
    impl HumanCollisionProbe for OverhangProbe {
        fn test_line_v(
            &mut self,
            from: [f32; 3],
            _dir: [f32; 3],
            _dyn_flags: u32,
            _flags2: u32,
        ) -> Option<CollisionLineHit> {
            if from[2] > 0.5 {
                Some(CollisionLineHit {
                    pos: from,
                    normal: [0.0, 1.0, 0.0],
                    material: 0,
                })
            } else {
                None
            }
        }
    }
    let mut over_frame = DeathFrameState::default();
    assert!(slide_off_edge(
        &mut over_frame,
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 0.0],
        [0.0, 0.0, -1.0],
        &mut OverhangProbe,
    ));
    assert_eq!(over_frame.pos, [0.0, 0.0, 2.0]);
}
#[test]
// GAME 0x56d130 (RVA 0x16d130) human_notify_callback
fn rva_16d130_human_notify_callback_dispatches_steps_doors_weapons_and_screams() {
    #[derive(Default)]
    struct NotifyMock {
        game_time: u32,
        offences: i32,
        emitted: usize,
        tracks: usize,
        doors: Vec<f32>,
        effects: Vec<i32>,
        screams: Vec<u32>,
        grenades: Vec<i32>,
    }
    impl HumanNotifyBackend for NotifyMock {
        fn has_frame(&self) -> bool {
            true
        }
        fn actor_type(&self) -> u32 {
            ACTOR_PLAYER
        }
        fn game_time(&self) -> u32 {
            self.game_time
        }
        fn game_sounds_option(&self) -> u32 {
            OPTION_HIGH as u32
        }
        fn particles_option(&self) -> u32 {
            OPTION_HIGH as u32
        }
        fn camera_world_pos(&self) -> [f32; 3] {
            [0.0, 0.0, 0.0]
        }
        fn frame_world_pos(&self) -> [f32; 3] {
            [0.0, 0.0, 5.0]
        }
        fn frame_world_dir(&self) -> [f32; 3] {
            [0.0, 0.0, 1.0]
        }
        fn notify_frame_world_pos(&self) -> [f32; 3] {
            [0.0, 0.0, 5.0]
        }
        fn material_step_sound(&self, _: u8) -> u32 {
            12
        }
        fn sound_is_playing(&self, _: SoundKey) -> bool {
            false
        }
        fn sound_set_on(&mut self, _: SoundKey, _: bool, _: bool) {}
        fn sound_construct(&mut self, _: SoundKey, _: u32) -> bool {
            true
        }
        fn sound_set_volume(&mut self, _: SoundKey, _: f32) {}
        fn sound_set_pos_and_update(&mut self, _: SoundKey, _: [f32; 3]) {}
        fn sound_arena_emit(&mut self, _: [f32; 3], _: f32, _: f32, _: i32) {
            self.emitted += 1;
        }
        fn child_world_pos(&self, _: &str) -> Option<[f32; 3]> {
            Some([0.0, 0.0, 5.0])
        }
        fn create_track_effect(
            &mut self,
            _: [f32; 3],
            _: [f32; 3],
            _: [f32; 3],
            _: [f32; 3],
            _: u8,
            _: f32,
        ) {
            self.tracks += 1;
        }
        fn play_3d_sound(&mut self, _: u32, _: [f32; 3], _: f32) {}
        fn do_snd_car_door(&self) -> bool {
            true
        }
        fn actor_is_car(&self, _: ActorReferenceId) -> bool {
            true
        }
        fn car_is_formula(&self, _: ActorReferenceId) -> bool {
            false
        }
        fn open_car_door(&mut self, _: ActorReferenceId, _: i32, ratio: f32, _: bool) {
            self.doors.push(ratio);
        }
        fn target_add_weapon(&mut self, _: FrameKey, _: Option<ModelKey>) {}
        fn target_delete_weapon(&mut self, _: FrameKey, _: Option<ModelKey>) {}
        fn link_weapon_to_left_hand(&mut self, _: ModelKey, _: Option<FrameKey>, _: u32) {}
        fn reset_and_link_weapon_to_right_hand(&mut self, _: ModelKey, _: Option<FrameKey>) {}
        fn change_weapon_model(&mut self) {}
        fn strike_frame_world_pos(&self, _: usize) -> [f32; 3] {
            [1.0, 2.0, 3.0]
        }
        fn right_hand_weapon_sound_id(&self) -> u32 {
            7
        }
        fn weapon_model_world_pos(&self, _: ModelKey) -> [f32; 3] {
            [0.0, 1.0, 0.0]
        }
        fn spawn_thrown_grenade(&mut self, kind: i32, _: [f32; 3], _: [f32; 3]) {
            self.grenades.push(kind);
        }
        fn remove_right_hand_item(&mut self) {}
        fn anim_machine_stage_blending(&self) -> (bool, f32) {
            (true, 1.0)
        }
        fn anim_machine_set_blend(&mut self, _: f32) {}
        fn start_weapon_effect(&mut self, effect: i32) {
            self.effects.push(effect);
        }
        fn create_particle(&mut self, _: u32, _: [f32; 3], _: [f32; 3]) {}
        fn police_offence_count(&self) -> i32 {
            self.offences
        }
        fn new_scream(&mut self, voice_id: u32) {
            self.screams.push(voice_id);
        }
    }
    let mut human = HumanState::construct(seed());
    human.runtime.step_sound = Some(SoundKey::for_test(
        FrameKey(1),
        FrameReferenceId::from_existing(1),
    ));
    human.track_steps = 2;
    human.track_steps_max = 10;
    human.using_car = Some(ActorReferenceId::from_existing(5));
    human.runtime.weapon_model = Some(ModelKey(FrameKey(2)));
    human.runtime.throw_dir = [0.0, 0.0, 10.0];
    human
        .inventory
        .set_right_hand(HumanInventoryItem::from_weapon_parts(
            GAMEITEM_GRENADE as u16,
            1,
            0,
        ));
    let mut mock = NotifyMock {
        game_time: 1000,
        offences: 3,
        ..Default::default()
    };
    assert_eq!(
        human_notify_callback(Some(&mut human), 0, NOTE_STEP_R, 0, &mut mock),
        0
    );
    // Cooldown <= 300 ms suppresses second step
    mock.game_time = 1200;
    assert_eq!(
        human_notify_callback(Some(&mut human), 0, NOTE_STEP_L, 0, &mut mock),
        0
    );
    assert_eq!(mock.emitted, 1);
    assert_eq!(mock.tracks, 1);
    assert_eq!(human.track_steps, 1);

    human_notify_callback(Some(&mut human), 0, NOTE_DOOR_OPEN, 0, &mut mock);
    human_notify_callback(Some(&mut human), 0, NOTE_DOOR_CLOSE, 0, &mut mock);
    assert_eq!(mock.doors, vec![1.0, 0.0]);

    human_notify_callback(Some(&mut human), 0, NOTE_FIRE_HOLD, 0, &mut mock);
    assert!(human.fire_held && human.note_fire);
    human_notify_callback(Some(&mut human), 0, NOTE_FIRE_RELEASE, 0, &mut mock);
    assert!(!human.fire_held && !human.note_fire);

    human_notify_callback(Some(&mut human), 0, WEAPON_EFFECT_PUMP as u32, 0, &mut mock);
    assert_eq!(mock.effects, vec![WEAPON_EFFECT_PUMP]);

    human_notify_callback(Some(&mut human), 0, NOTE_THROW, 0, &mut mock);
    assert_eq!(mock.grenades, vec![NEWGRENADE_GRENADE]);

    human_notify_callback(Some(&mut human), 0, NOTE_POLICE_SCREAM_1, 0, &mut mock);
    human_notify_callback(Some(&mut human), 0, NOTE_POLICE_SCREAM_2, 0, &mut mock);
    human_notify_callback(Some(&mut human), 0, NOTE_SCREAM_88, 0, &mut mock);
    assert_eq!(
        mock.screams,
        vec![
            VOICE_POLICE_SCREAM1_OFFENCES3,
            VOICE_POLICE_SCREAM2_OFFENCES2,
            VOICE_UNKNOWN_88
        ]
    );
}
#[test]
// GAME 0x58d270 (RVA 0x18d270) C_human::BezZasobnikuWeaponEffect (mafia-re
// 113b5b6 game/actors/C_human.cpp:9660): only ids 9-10 hide a present
// visual clip; missing or non-visual clips stay untouched.
fn clip_gate_rva_18d270_hides_only_ranged_visual_clip() {
    assert!(clip_hidden_without_mag(9, true, true));
    assert!(clip_hidden_without_mag(10, true, true));
    assert!(!clip_hidden_without_mag(8, true, true));
    assert!(!clip_hidden_without_mag(11, true, true));
    assert!(!clip_hidden_without_mag(9, false, true));
    assert!(!clip_hidden_without_mag(9, true, false));
    assert!(!clip_hidden_without_mag(0, false, false));
}
#[test]
// GAME 0x58e210 (RVA 0x18e210) C_human::FakeWeaponEffect (mafia-re 113b5b6
// game/actors/C_human.cpp:10061-10070): only the Colt 1911 (id 9) with a
// present slide repositions it to (0, 0, -0.04); other ids, a missing
// slide and the trailing bool leave the frame alone.
fn colt_slide_rva_18e210_shifts_only_present_colt_slide() {
    assert_eq!(
        colt_slide_recoil_shift(GAMEITEM_COLT_1911, true),
        Some([0.0, 0.0, -0.04])
    );
    assert_eq!(colt_slide_recoil_shift(GAMEITEM_COLT_1911, false), None);
    assert_eq!(colt_slide_recoil_shift(10, true), None);
    assert_eq!(colt_slide_recoil_shift(0, false), None);
}
#[test]
// GAME 0x587d70 (RVA 0x187d70) C_human::Do_ThrowCocotFromCar (mafia-re
// 113b5b6 game/actors/C_human.cpp:8199-8228): the side vector from the car
// direction (negated on the seat-side flag, normalized) plus the door
// offset table over (door flag, seat).
fn cocot_door_rva_187d70_selects_side_and_offset() {
    let front = throw_cocot_door_placement([0.0, 0.0, 1.0], false, true, 1);
    assert_eq!(front.side, [1.0, 0.0, 0.0]);
    assert_eq!(front.offset, [1.581, 0.0, 0.251]);
    let flipped = throw_cocot_door_placement([0.0, 0.0, 1.0], true, true, 3);
    assert_eq!(flipped.side, [-1.0, 0.0, 0.0]);
    assert_eq!(flipped.offset, [1.581, 0.0, 0.251]);
    let rear = throw_cocot_door_placement([1.0, 0.0, 0.0], false, true, 2);
    assert_eq!(rear.side, [0.0, 0.0, -1.0]);
    assert_eq!(rear.offset, [-1.2517, 0.0, -0.6723]);
    let plain = throw_cocot_door_placement([0.0, 0.0, 1.0], false, false, 1);
    assert_eq!(plain.offset, [1.343, 0.0, 1.148]);
    let other = throw_cocot_door_placement([0.0, 0.0, 1.0], true, false, 0);
    assert_eq!(other.side, [-1.0, 0.0, 0.0]);
    assert_eq!(other.offset, [-1.364, 0.0, 0.231]);
}
#[test]
// GAME 0x5801f0 (RVA 0x1801f0) high-bridge scan (mafia-re 113b5b6
// game/actors/C_human.cpp:6261-6276): outside the car nothing matches; in
// the car the reverse-scan first bridge within 100 units of kind 3-5 wins.
fn high_bridge_rva_1801f0_matches_reverse_in_range_kind() {
    let near = BridgeCandidate {
        position: [3.0, 0.0, 4.0],
        kind: 4,
    };
    let far = BridgeCandidate {
        position: [1000.0, 0.0, 0.0],
        kind: 4,
    };
    let wrong_kind = BridgeCandidate {
        position: [3.0, 0.0, 4.0],
        kind: 6,
    };
    assert_eq!(
        find_nearby_high_bridge([0.0, 0.0, 0.0], false, &[near]),
        None
    );
    assert_eq!(
        find_nearby_high_bridge([0.0, 0.0, 0.0], true, &[far, wrong_kind]),
        None
    );
    assert_eq!(
        find_nearby_high_bridge([0.0, 0.0, 0.0], true, &[near, far]),
        Some(0)
    );
    // Reverse scan: the later slice entry wins over the earlier one.
    assert_eq!(
        find_nearby_high_bridge([0.0, 0.0, 0.0], true, &[near, near]),
        Some(1)
    );
    // Squared distance is strict: exactly 100 units out is no match.
    let edge = BridgeCandidate {
        position: [100.0, 0.0, 0.0],
        kind: 3,
    };
    assert_eq!(
        find_nearby_high_bridge([0.0, 0.0, 0.0], true, &[edge]),
        None
    );
}
#[test]
// GAME 0x57dd00 (RVA 0x17dd00) C_human::ChangeAnim (mafia-re 113b5b6
// game/actors/C_human.cpp:5509-5537): case-insensitive table lookup,
// swap-remove of the matching slot, optional replacement staging, and the
// animation id zeroed in every arm.
fn change_anim_rva_17dd00_replaces_case_insensitive_slot() {
    let table = [(5, "walk1.i3d"), (6, "run1.i3d")];
    let mut slots = vec![
        MoveAnimSlot {
            id: 5,
            name: "old".to_string(),
        },
        MoveAnimSlot {
            id: 7,
            name: "keep".to_string(),
        },
    ];
    let mut anim_id = 42;
    replace_move_anim(
        &table,
        &mut slots,
        "WALK1.I3D",
        Some("walk2.i3d"),
        &mut anim_id,
    );
    assert_eq!(anim_id, 0);
    assert_eq!(
        slots,
        vec![
            MoveAnimSlot {
                id: 7,
                name: "keep".to_string(),
            },
            MoveAnimSlot {
                id: 5,
                name: "walk2.i3d".to_string(),
            },
        ]
    );
    // Unknown name: no slot touched, id still zeroed.
    replace_move_anim(&table, &mut slots, "nope.i3d", Some("x.i3d"), &mut anim_id);
    assert_eq!(slots.len(), 2);
    // No replacement: the slot is removed without a push.
    let mut anim_id = 9;
    replace_move_anim(&table, &mut slots, "run1.i3d", None, &mut anim_id);
    assert_eq!(anim_id, 0);
    assert_eq!(
        slots,
        vec![
            MoveAnimSlot {
                id: 7,
                name: "keep".to_string(),
            },
            MoveAnimSlot {
                id: 5,
                name: "walk2.i3d".to_string(),
            },
        ]
    );
}
#[test]
// GAME 0x57e980 (RVA 0x17e980) C_human::RepairWeaponPosition (mafia-re
// 113b5b6 game/actors/C_human.cpp:5719-5731): the guard chain order is
// shells, then the fire-table gate, then the displaced latch.
fn repair_gate_rva_17e980_orders_shells_fire_and_latch() {
    assert_eq!(
        repair_weapon_position_gate(true, true, true),
        RepairWeaponGate::LoadingShells
    );
    assert_eq!(
        repair_weapon_position_gate(false, false, true),
        RepairWeaponGate::FireBusy
    );
    assert_eq!(
        repair_weapon_position_gate(false, true, false),
        RepairWeaponGate::Settled
    );
    assert_eq!(
        repair_weapon_position_gate(false, true, true),
        RepairWeaponGate::Proceed
    );
}
#[test]
// GAME 0x585c60 (RVA 0x185c60) C_human::Do_Holster (mafia-re 113b5b6
// game/actors/C_human.cpp:7557-7561): a carried box or dead body diverts
// to the box drop first; free hands run the inventory program.
fn holster_rva_185c60_diverts_only_while_carrying() {
    let mut human = HumanState::construct(seed());
    assert!(!human.holster_requires_carry_drop());
    human.set_carrying_box(true);
    assert!(human.holster_requires_carry_drop());
    human.set_carrying_box(false);
    human.set_carrying_dead_body(true);
    assert!(human.holster_requires_carry_drop());
}
#[test]
// GAME 0x585d90 (RVA 0x185d90) C_human::Do_WeaponDrop (mafia-re 113b5b6
// game/actors/C_human.cpp:7583-7592): the box arm wins over the dead-body
// arm; free hands run the inventory program.
fn weapon_drop_rva_185d90_selects_carry_arm_in_order() {
    let mut human = HumanState::construct(seed());
    assert_eq!(human.weapon_drop_carry_action(), WeaponDropCarry::Inventory);
    human.set_carrying_dead_body(true);
    assert_eq!(
        human.weapon_drop_carry_action(),
        WeaponDropCarry::CarryDeadBodyDrop
    );
    human.set_carrying_box(true);
    assert_eq!(
        human.weapon_drop_carry_action(),
        WeaponDropCarry::CarryBoxDrop
    );
}
#[test]
// GAME 0x56b180 (RVA 0x16b180) C_human::AddToCutscene (mafia-re 113b5b6
// game/actors/C_human.cpp:42-48): three record kinds of 0x28, 0x2c and
// 0x38 bytes, verdict true.
fn add_to_cutscene_rva_16b180_stages_three_kind_sizes() {
    let human = HumanState::construct(seed());
    assert_eq!(human.add_to_cutscene(), ([0x28, 0x2c, 0x38], true));
}
#[test]
// Static C_human::HideLegs (mafia-re 113b5b6
// game/actors/C_human.h:672-673; working name, no RVA claimed: empty on
// the PC): hiding or showing touches no state.
fn hide_legs_working_name_is_empty_noop() {
    HumanState::hide_legs_empty(true);
    HumanState::hide_legs_empty(false);
}
#[test]
// GAME 0x58b690 (RVA 0x18b690) C_human::Do_FuckingBoxDrop (mafia-re 113b5b6
// game/actors/C_human.cpp:9245-9250): without a box the leaf ends at
// once; otherwise the staged box-cancel verdict selects the arm.
fn box_drop_rva_18b690_gates_box_then_cancel() {
    let mut human = HumanState::construct(seed());
    assert_eq!(human.box_drop_after_cancel(false), BoxDropNext::NoBox);
    assert_eq!(human.box_drop_after_cancel(true), BoxDropNext::NoBox);
    human.set_carrying_box(true);
    assert_eq!(human.box_drop_after_cancel(true), BoxDropNext::Cancelled);
    assert_eq!(
        human.box_drop_after_cancel(false),
        BoxDropNext::StageSceneDrop
    );
}
