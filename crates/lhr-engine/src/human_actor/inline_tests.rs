use super::*;
fn seed() -> HumanSeed {
    HumanSeed {
        allocator_tag: 0xd7,
        animation_machine: HumanAnimationMachineSeed {
            untouched_word: 0xa5a5_a5a5,
        },
        previous_animation_code: 0x1122_3344,
        requested_animation_code: 0x5566_7788,
        human_type_mask: 0xa5a5_a5a5,
        current_properties: HumanProperties::from_record([0xa5; 64]),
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
#[test]
// GAME 0x47b7a0/0x47b7c0/0x47b7e0/0x47b7f0/0x47b800/0x47b850 (RVA
// 0x7b7a0/0x7b7c0/0x7b7e0/0x7b7f0/0x7b800/0x7b850): the small
// C_human setters store their words and start at the cleared/
// none defaults.
fn small_human_setters_round_trip_and_start_cleared() {
    let mut human = HumanState::construct(seed());
    assert_eq!(human.look_frame(), None);
    assert_eq!((human.wingman(), human.wingman_name()), (-1, 0));
    assert_eq!(human.fire_target(), None);
    assert!(!human.no_anim_hit());
    assert!(!human.idle_anims());
    assert!(!human.shut_up());
    human.set_look_frame(Some(FrameReferenceId::from_existing(7)));
    assert_eq!(human.look_frame(), Some(FrameReferenceId::from_existing(7)));
    human.set_look_frame(None);
    assert_eq!(human.look_frame(), None);
    human.set_wingman(2, 5);
    assert_eq!((human.wingman(), human.wingman_name()), (2, 5));
    human.set_fire_target(Some(FrameReferenceId::from_existing(9)));
    assert_eq!(
        human.fire_target(),
        Some(FrameReferenceId::from_existing(9))
    );
    human.set_fire_target(None);
    assert_eq!(human.fire_target(), None);
    human.set_no_anim_hit(true);
    assert!(human.no_anim_hit());
    human.set_idle_anims(true);
    assert!(human.idle_anims());
    human.set_shut_up(true);
    assert!(human.shut_up());
    human.set_no_anim_hit(false);
    human.set_idle_anims(false);
    human.set_shut_up(false);
    assert!(!human.no_anim_hit());
    assert!(!human.idle_anims());
    assert!(!human.shut_up());
}
#[test]
// Working-name 0x234 strike-animation time: starts at -1 (GameInit
// clear) and round-trips through the setter.
fn strike_anim_time_working_name_defaults_and_round_trips() {
    let mut human = HumanState::construct(seed());
    assert_eq!(human.strike_anim_time(), -1);
    human.set_strike_anim_time(120);
    assert_eq!(human.strike_anim_time(), 120);
    human.set_strike_anim_time(-1);
    assert_eq!(human.strike_anim_time(), -1);
}
#[test]
// Working-name 0x234 strike-animation time: the setter stores the exact
// staged word without touching neighbours.
fn set_strike_anim_time_working_name_stores_word() {
    let mut human = HumanState::construct(seed());
    human.set_strike_anim_time(0);
    assert_eq!(human.strike_anim_time(), 0);
    assert_eq!(human.agony_anim(), -1);
}
#[test]
// Working-name 0x458 agony-animation selector: starts at -1 (GameInit
// clear) and round-trips through the setter.
fn agony_anim_working_name_defaults_and_round_trips() {
    let mut human = HumanState::construct(seed());
    assert_eq!(human.agony_anim(), -1);
    human.set_agony_anim(8);
    assert_eq!(human.agony_anim(), 8);
    human.set_agony_anim(-1);
    assert_eq!(human.agony_anim(), -1);
}
#[test]
// Working-name 0x458 agony-animation selector: the setter stores the
// exact staged word (a HitAgony 12/8/4/0 pick) without touching
// neighbours.
fn set_agony_anim_working_name_stores_word() {
    let mut human = HumanState::construct(seed());
    human.set_agony_anim(12);
    assert_eq!(human.agony_anim(), 12);
    assert_eq!(human.agony_count(), 0);
}
#[test]
// Working-name 0x45c agony counter: starts at 0 and round-trips through
// the setter.
fn agony_count_working_name_defaults_and_round_trips() {
    let mut human = HumanState::construct(seed());
    assert_eq!(human.agony_count(), 0);
    human.set_agony_count(9);
    assert_eq!(human.agony_count(), 9);
    human.set_agony_count(0);
    assert_eq!(human.agony_count(), 0);
}
#[test]
// Working-name 0x45c agony counter: the setter stores the exact staged
// word (a HitAgony 5..12 pick) without touching neighbours.
fn set_agony_count_working_name_stores_word() {
    let mut human = HumanState::construct(seed());
    human.set_agony_count(5);
    assert_eq!(human.agony_count(), 5);
    assert_eq!(human.agony_anim(), -1);
}
#[test]
// Working-name 0x41c jump-fall latch: starts clear and round-trips
// through the setter.
fn jump_fall_working_name_defaults_and_round_trips() {
    let mut human = HumanState::construct(seed());
    assert!(!human.jump_fall());
    human.set_jump_fall(true);
    assert!(human.jump_fall());
    human.set_jump_fall(false);
    assert!(!human.jump_fall());
}
#[test]
// Working-name 0x41c jump-fall latch: the setter stores the exact staged
// latch without touching neighbours.
fn set_jump_fall_working_name_stores_word() {
    let mut human = HumanState::construct(seed());
    human.set_jump_fall(true);
    assert!(human.jump_fall());
    assert_eq!(human.vehicle_action(), 0);
}
#[test]
// Working-name 0x410 vehicle-use selector: starts at 0 (GameInit clear)
// and round-trips through the setter.
fn vehicle_action_working_name_defaults_and_round_trips() {
    let mut human = HumanState::construct(seed());
    assert_eq!(human.vehicle_action(), 0);
    human.set_vehicle_action(3);
    assert_eq!(human.vehicle_action(), 3);
    human.set_vehicle_action(0);
    assert_eq!(human.vehicle_action(), 0);
}
#[test]
// Working-name 0x410 vehicle-use selector: the setter stores the exact
// staged word without touching neighbours.
fn set_vehicle_action_working_name_stores_word() {
    let mut human = HumanState::construct(seed());
    human.set_vehicle_action(1);
    assert_eq!(human.vehicle_action(), 1);
    assert!(!human.jump_fall());
}
#[test]
// Working-name 0x454 shot-death latch: starts clear (GameInit clear) and
// round-trips through the setter.
fn killed_by_shot_working_name_defaults_and_round_trips() {
    let mut human = HumanState::construct(seed());
    assert!(!human.killed_by_shot());
    human.set_killed_by_shot(true);
    assert!(human.killed_by_shot());
    human.set_killed_by_shot(false);
    assert!(!human.killed_by_shot());
}
#[test]
// Working-name 0x454 shot-death latch: the setter stores the exact staged
// latch without touching neighbours.
fn set_killed_by_shot_working_name_stores_word() {
    let mut human = HumanState::construct(seed());
    human.set_killed_by_shot(true);
    assert!(human.killed_by_shot());
    assert_eq!(human.wagon(), 0);
}
#[test]
// Working-name 0x584 rail-wagon selector: starts at 0 (the vehicle
// itself) and round-trips through the setter.
fn wagon_working_name_defaults_and_round_trips() {
    let mut human = HumanState::construct(seed());
    assert_eq!(human.wagon(), 0);
    human.set_wagon(2);
    assert_eq!(human.wagon(), 2);
    human.set_wagon(0);
    assert_eq!(human.wagon(), 0);
}
#[test]
// Working-name 0x584 rail-wagon selector: the setter stores the exact
// staged word without touching neighbours.
fn set_wagon_working_name_stores_word() {
    let mut human = HumanState::construct(seed());
    human.set_wagon(1);
    assert_eq!(human.wagon(), 1);
    assert!(!human.killed_by_shot());
}
#[test]
// Predates the GameInit prefix (construct now also sets the car latches
// to None and action_state to STAND); asserts the untouched remainder.
// Overlap with the prefix defaults is covered by the prefix test below.
fn human_constructor_defaults_do_not_overwrite_unwritten_seed_or_run_game_init() {
    let human = HumanState::construct(seed());
    assert_eq!(human.human_type_mask(), 0xa5a5_a5a5);
    assert_eq!(human.voice_index(), 12);
    assert_eq!(human.previous_animation_code(), 0x1122_3344);
    assert_eq!(human.requested_animation_code(), 0x5566_7788);
    assert_eq!(human.current_properties().record(), &[0xa5; 64]);
    assert_eq!(
        human.properties().component_bits(),
        [
            0x3f333333, 0x42c80000, 0x41a00000, 0x41a00000, 0x41a00000, 0x41a00000, 0x3f333333,
            0x3f800000, 0x3f19999a, 0x3f4ccccd, 0x3f333333, 0x3f800000, 0x3f800000, 0x3f4ccccd,
            0x42a00000, 0x3f000000
        ]
    );
    assert_eq!(human.animation_machine().owner(), None);
    assert_eq!(human.animation_machine().model(), None);
    assert_eq!(human.custom_animation_allocator_tag(), 0xd7);
    assert!(human.collection_is_empty(HumanResourceSlot::CustomAnimations));
    for collection in [
        &human.first_auxiliary,
        &human.second_auxiliary,
        &human.last_auxiliary,
    ] {
        assert_eq!(collection.allocator_tag, 0xd7);
        assert!(collection.is_empty());
    }
    assert_eq!(human.inventory().allocator_tag(), 0xd7);
    for record in human.auxiliary_records() {
        assert_eq!(record.constructor_words(), &[0; 8]);
        assert_eq!(record.constructor_byte(), 0);
        assert_eq!(record.untouched_seed().untouched_word, 0xa5a5_a5a5);
        assert_eq!(record.untouched_seed().padding, [0xa5; 3]);
        assert_eq!(record.untouched_seed().untouched_tail, [0xa5; 16]);
    }
}
#[test]
fn all_142_v5_v6_short_bounds_preserve_skipped_fields_and_return_success() {
    for version in [5u8, 6] {
        let mut payload = vec![version];
        payload.extend(0x1234_5678u32.to_le_bytes());
        if version == 6 {
            payload.extend(0x89ab_cdefu32.to_le_bytes());
        }
        payload.extend([0xff; 64]);
        for length in 1..=payload.len() {
            let mut human = HumanState::construct(seed());
            let original_properties = human.properties.clone();
            let mut reader = ActorDataReader::new(&payload[..length]);
            human.load_source_data(&mut reader).unwrap();
            assert_eq!(
                human.human_type_mask(),
                if length >= 5 {
                    0x1234_5678
                } else {
                    0xa5a5_a5a5
                },
                "version{version} length{length}"
            );
            assert_eq!(
                human.voice_index(),
                if version == 6 && length >= 9 {
                    0x89ab_cdef
                } else {
                    12
                }
            );
            assert_eq!(
                human.properties().record(),
                if length == payload.len() {
                    &[0xff; 64]
                } else {
                    original_properties.record()
                }
            );
            let expected = if length == payload.len() {
                length
            } else if version == 6 && length >= 9 {
                9
            } else if length >= 5 {
                5
            } else {
                1
            };
            assert_eq!(reader.position(), expected);
            assert_eq!(human.current_properties().record(), &[0xa5; 64]);
        }
    }
}
#[test]
fn missing_version_and_reached_old_conversions_are_not_fabricated_defaults() {
    let mut human = HumanState::construct(seed());
    let mut empty = ActorDataReader::new(&[]);
    assert_eq!(
        human.load_source_data(&mut empty),
        Err(HumanDataError::MissingVersion)
    );
    assert_eq!(empty.position(), 0);
    for version in 1..=4 {
        let bytes = [version, 9, 8, 7, 6];
        let mut reader = ActorDataReader::new(&bytes);
        assert_eq!(
            human.load_source_data(&mut reader),
            Err(HumanDataError::UnsupportedConversion(version))
        );
        assert_eq!(reader.position(), 1);
    }
    for version in [0, 7, 255] {
        let bytes = [version, 9, 8, 7, 6];
        let mut reader = ActorDataReader::new(&bytes);
        human.load_source_data(&mut reader).unwrap();
        assert_eq!(reader.position(), 1);
    }
    assert_eq!(human.human_type_mask(), 0xa5a5_a5a5);
}
#[test]
fn machine_constructor_preserves_untouched_word_and_does_not_initialize_from_an_actor() {
    let mut machine = HumanAnimationMachine::construct(HumanAnimationMachineSeed {
        untouched_word: 0xa5f1_8732,
    });
    assert_eq!(machine.owner(), None);
    assert_eq!(machine.model(), None);
    machine.destruct();
    assert_eq!(machine.untouched_constructor_word(), 0xa5f1_8732);
}
#[test]
fn inventory_constructor_owns_empty_storage_and_resets_all_item_records() {
    let inventory = HumanInventory::construct(HumanInventorySeed {
        allocator_tag: 0xa7,
    });
    assert_eq!(inventory.allocator_tag(), 0xa7);
    assert!(inventory.items().is_empty());
    assert_eq!(inventory.cycle_state(), 1);
    assert_eq!(inventory.cycle_words(), [0; 2]);
    assert_eq!(inventory.cycle_mask(), 0x00ff_ffff);
    let (pockets, items) = inventory.slots();
    for item in pockets.iter().chain(items) {
        assert_eq!(item.representation_bits(), [0; 4]);
    }
    assert_eq!(inventory.parameter_records(), [[0; 4]; 3]);
}
#[test]
fn duplicate_from_copies_max_bank_and_type_and_preserves_live_state() {
    use crate::script_scheduler::FrameReferenceId;
    let mut target = HumanState::construct(seed());
    target.human_type_mask = 0x1111_1111;
    target.voice_index = 7;
    target.properties = HumanProperties::from_record([0x11; 64]);
    target.current_properties = HumanProperties::from_record([0x22; 64]);
    target.target_e = Some(FrameReferenceId::from_existing(3));
    target.target_n = Some(FrameReferenceId::from_existing(4));
    target.base_frame = Some(FrameReferenceId::from_existing(5));
    let mut source = HumanState::construct(seed());
    source.human_type_mask = 0x1234_5678;
    source.voice_index = 9;
    source.properties = HumanProperties::from_record([0x33; 64]);
    source.current_properties = HumanProperties::from_record([0x44; 64]);
    target.duplicate_from(&source);
    assert_eq!(target.human_type_mask(), 0x1234_5678);
    assert_eq!(target.properties().record(), &[0x33; 64]);
    assert_eq!(target.current_properties().record(), &[0x22; 64]);
    assert_eq!(target.voice_index(), 7);
    assert_eq!(target.target_e(), Some(FrameReferenceId::from_existing(3)));
    assert_eq!(target.target_n(), Some(FrameReferenceId::from_existing(4)));
    assert_eq!(
        target.base_frame(),
        Some(FrameReferenceId::from_existing(5))
    );
}
#[test]
fn save_data_encodes_version_type_voice_and_max_bank_byte_exact() {
    let mut human = HumanState::construct(seed());
    human.human_type_mask = 0x1234_5678;
    human.voice_index = 12;
    let record: [u8; 64] = std::array::from_fn(|index| index as u8);
    human.properties = HumanProperties::from_record(record);
    // Hand-derived from C_human::SaveData field order: version byte,
    // human_type word, voice word, 64 maximum-property bytes.
    let mut expected = vec![6u8];
    expected.extend_from_slice(&0x1234_5678u32.to_le_bytes());
    expected.extend_from_slice(&12u32.to_le_bytes());
    expected.extend_from_slice(&record);
    let bytes = human.encode_source_data();
    assert_eq!(bytes.len(), 73);
    assert_eq!(bytes, expected);
}
#[test]
fn save_then_load_round_trips_version_six_fields() {
    let mut source = HumanState::construct(seed());
    source.human_type_mask = 0xdead_beef;
    source.voice_index = 0x1d;
    source.properties = HumanProperties::from_record([0x5a; 64]);
    let bytes = source.encode_source_data();
    let mut target = HumanState::construct(seed());
    let mut reader = ActorDataReader::new(&bytes);
    target.load_source_data(&mut reader).unwrap();
    assert_eq!(reader.position(), bytes.len());
    assert_eq!(target.human_type_mask(), 0xdead_beef);
    assert_eq!(target.voice_index(), 0x1d);
    assert_eq!(target.properties().record(), &[0x5a; 64]);
    assert_eq!(target.current_properties().record(), &[0xa5; 64]);
}
#[test]
fn car_latch_starts_empty_and_stores_owner() {
    use crate::script_scheduler::ActorReferenceId;
    let mut human = HumanState::construct(seed());
    assert_eq!(human.car(), None);
    let car = ActorReferenceId::from_existing(11);
    human.set_car(Some(car));
    assert_eq!(human.car(), Some(car));
    human.set_car(None);
    assert_eq!(human.car(), None);
}
#[test]
fn game_init_prefix_defaults_to_null_cars_stand_and_max_bank_copy() {
    let mut human = HumanState::construct(seed());
    // Hand-derived from C_human::GameInit (mafia-re 113b5b6
    // game/actors/C_human.cpp:3174-3176,3180): NULL cars, STAND
    // (1, C_human.h:137), max bank copied over the current bank.
    assert_eq!(human.car(), None);
    assert_eq!(human.using_car(), None);
    assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
    assert_eq!(human.action_state(), 1);
    assert_ne!(
        human.current_properties().record(),
        human.properties().record()
    );
    human.apply_game_init_prefix();
    assert_eq!(human.car(), None);
    assert_eq!(human.using_car(), None);
    assert_eq!(human.action_state(), 1);
    assert_eq!(
        human.current_properties().record(),
        human.properties().record()
    );
    assert_eq!(
        human.current_properties().component_bits(),
        [
            0x3f333333, 0x42c80000, 0x41a00000, 0x41a00000, 0x41a00000, 0x41a00000, 0x3f333333,
            0x3f800000, 0x3f19999a, 0x3f4ccccd, 0x3f333333, 0x3f800000, 0x3f800000, 0x3f4ccccd,
            0x42a00000, 0x3f000000
        ]
    );
}
#[test]
fn game_init_prefix_clears_latched_cars_restores_bank_and_stand() {
    use crate::script_scheduler::ActorReferenceId;
    let mut human = HumanState::construct(seed());
    human.set_car(Some(ActorReferenceId::from_existing(11)));
    human.set_using_car(Some(ActorReferenceId::from_existing(12)));
    // Direct word write: no other owner produces action values yet
    // (Movement/car AI DEFERRED); 9 is HUMAN_ACTION_CAR (C_human.h:145).
    human.action_state = 9;
    human.current_properties = HumanProperties::from_record([0x77; 64]);
    human.apply_game_init_prefix();
    assert_eq!(human.car(), None);
    assert_eq!(human.using_car(), None);
    assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
    assert_eq!(
        human.current_properties().record(),
        human.properties().record()
    );
    // Repeating the prefix over init state stays a pure no-op.
    let bank = human.current_properties().clone();
    human.apply_game_init_prefix();
    assert_eq!(human.car(), None);
    assert_eq!(human.using_car(), None);
    assert_eq!(human.action_state(), 1);
    assert_eq!(human.current_properties(), &bank);
}
#[test]
fn intern_use_car_seat_core_admits_range_and_leaves_refusals_untouched() {
    use crate::script_scheduler::ActorReferenceId;
    let mut human = HumanState::construct(seed());
    // Hand-derived from C_human::Intern_UseCar (mafia-re 113b5b6
    // game/actors/C_human.cpp:5570 guard, :5589 car, :5601 seat,
    // :5610 HUMAN_ACTION_CAR 9, C_human.h:145): a 2-seat car admits
    // seats 0 and 1, starting from the no-seat sentinel.
    assert_eq!(human.seat(), HUMAN_SEAT_NONE);
    assert_eq!(human.seat(), -1);
    let car = ActorReferenceId::from_existing(21);
    assert!(human.apply_intern_use_car(car, 0, 2));
    assert_eq!(human.car(), Some(car));
    assert_eq!(human.seat(), 0);
    assert_eq!(human.action_state(), HUMAN_ACTION_CAR);
    // The :5570 range arm refuses seat == num_seats with the latched
    // state untouched.
    let other = ActorReferenceId::from_existing(22);
    assert!(!human.apply_intern_use_car(other, 2, 2));
    assert_eq!(human.car(), Some(car));
    assert_eq!(human.seat(), 0);
    assert_eq!(human.action_state(), HUMAN_ACTION_CAR);
    // Negative seats refuse: the body indexes v_seats[s] with the raw
    // int, so admission would read out of bounds.
    assert!(!human.apply_intern_use_car(other, -1, 2));
    assert_eq!(human.car(), Some(car));
    assert_eq!(human.seat(), 0);
    // A latched using_car survives refusal (no path here writes it).
    human.set_using_car(Some(ActorReferenceId::from_existing(23)));
    assert!(!human.apply_intern_use_car(other, 2, 2));
    assert_eq!(human.car(), Some(car));
    assert_eq!(human.seat(), 0);
    assert_eq!(human.using_car(), Some(ActorReferenceId::from_existing(23)));
    // The passenger seat admits over a previous latch.
    assert!(human.apply_intern_use_car(other, 1, 2));
    assert_eq!(human.car(), Some(other));
    assert_eq!(human.seat(), 1);
    assert_eq!(human.action_state(), HUMAN_ACTION_CAR);
    // The using_car latch is untouched on this path (the body writes no
    // such word here), across both refusals and admissions; last_car
    // has no owner yet and stays unwritten.
    assert_eq!(human.using_car(), Some(ActorReferenceId::from_existing(23)));
}
#[test]
fn intern_from_car_placement_clears_cars_keeps_seat_and_refuses_empty() {
    use crate::script_scheduler::ActorReferenceId;
    let mut human = HumanState::construct(seed());
    // Hand-derived from the C_human::Intern_FromCar guard (mafia-re
    // 113b5b6 game/actors/C_human.cpp:5658): no car, no destination, a
    // non-car carrier, or the no-seat sentinel each refuse with the
    // state untouched.
    assert!(!human.apply_intern_from_car(true, true));
    assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
    let car = ActorReferenceId::from_existing(21);
    assert!(human.apply_intern_use_car(car, 1, 2));
    human.set_using_car(Some(ActorReferenceId::from_existing(23)));
    assert!(!human.apply_intern_from_car(false, true));
    assert!(!human.apply_intern_from_car(true, false));
    assert_eq!(human.car(), Some(car));
    assert_eq!(human.action_state(), HUMAN_ACTION_CAR);
    // Refusals leave using_car and seat untouched.
    assert_eq!(human.using_car(), Some(ActorReferenceId::from_existing(23)));
    assert_eq!(human.seat(), 1);
    assert!(human.apply_intern_from_car(true, true));
    assert_eq!(human.car(), None);
    assert_eq!(human.using_car(), None);
    assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
    // The :5656-5717 body carries no seat write: the index is retained
    // while the car latches drop.
    assert_eq!(human.seat(), 1);
}
#[test]
fn can_enter_to_car_owned_guard_tracks_car_latch_only() {
    use crate::script_scheduler::ActorReferenceId;
    // Marker for GAME 0x5808c0 (mafia-re 113b5b6
    // game/actors/C_human.cpp:6373): only the `if (car) return false;`
    // arm is owned; seat-property and collision probes stay DEFERRED.
    let mut human = HumanState::construct(seed());
    assert!(human.can_enter_to_car_guard());
    human.set_car(Some(ActorReferenceId::from_existing(21)));
    assert!(!human.can_enter_to_car_guard());
    human.set_car(None);
    assert!(human.can_enter_to_car_guard());
}
#[test]
fn entity_stop_animation_clears_the_id_even_when_breath_is_ineligible() {
    let mut human = HumanState::construct(seed());
    human.anim_id = 7;
    human.next_anim_id = 9;
    human.action_state = HUMAN_ACTION_WALK;
    human.velocity = [2.0, 0.0, 1.0];
    human.stop_entity_animation();
    assert_eq!(human.anim_id(), 0);
    assert_eq!(human.action_state(), HUMAN_ACTION_WALK);
    assert_eq!(human.velocity(), [2.0, 0.0, 1.0]);
    assert_eq!(human.next_anim_id(), 9);
    assert_eq!(human.person_anim_request(), None);
    human.set_alive(true);
    human.action_state = HUMAN_ACTION_CAR;
    human.anim_id = 12;
    human.stop_entity_animation();
    assert_eq!(human.anim_id(), 0);
    assert_eq!(human.action_state(), HUMAN_ACTION_CAR);
    assert_eq!(human.next_anim_id(), 9);
}
#[test]
fn stop_anim_core_starts_cleared_and_dead_with_no_request() {
    // Construction defaults for the Do_StopAnim words (GAME 0x57d2e0,
    // mafia-re 113b5b6 game/actors/C_human.cpp:5362): pre-GameInit not
    // alive, anim words cleared, no pending PersonAnim handoff.
    let human = HumanState::construct(seed());
    assert!(!human.alive());
    assert_eq!(human.anim_id(), 0);
    assert_eq!(human.next_anim_id(), 0);
    assert_eq!(human.person_anim_request(), None);
}
#[test]
fn do_stop_anim_dead_path_writes_only_stand() {
    // Hand-derived from C_human::Do_StopAnim (mafia-re 113b5b6
    // game/actors/C_human.cpp:5362): the dead path writes only
    // action_state = HUMAN_ACTION_STAND (1, C_human.h:137); the anim
    // words and any pending PersonAnim request stay untouched.
    let mut human = HumanState::construct(seed());
    // Direct word writes: no other owner produces these values yet
    // (Movement/Update DEFERRED); 2 is HUMAN_ACTION_WALK (C_human.h:138).
    human.action_state = 2;
    human.anim_id = 7;
    human.next_anim_id = 0x42;
    assert!(!human.alive());
    human.apply_do_stop_anim();
    assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
    assert_eq!(human.action_state(), 1);
    assert_eq!(human.anim_id(), 7);
    assert_eq!(human.next_anim_id(), 0x42);
    assert_eq!(human.person_anim_request(), None);
    // A stale pending request also survives the dead path (the original
    // issues no PersonAnim call there).
    human.person_anim_request = Some(HumanPersonAnimRequest {
        blend: 1.5,
        stance: false,
        play_once: true,
    });
    human.action_state = 2;
    human.apply_do_stop_anim();
    assert_eq!(human.action_state(), 1);
    assert_eq!(human.anim_id(), 7);
    assert_eq!(human.next_anim_id(), 0x42);
    assert_eq!(
        human.person_anim_request(),
        Some(HumanPersonAnimRequest {
            blend: 1.5,
            stance: false,
            play_once: true,
        })
    );
}
#[test]
fn do_stop_anim_alive_path_clears_anim_selects_breath_and_hands_off() {
    // Hand-derived from C_human::Do_StopAnim (mafia-re 113b5b6
    // game/actors/C_human.cpp:5362): the alive path sets STAND,
    // anim_id = 0, next_anim_id = ANIM_BREATH01A (1, C_actor.h:548) and
    // invokes PersonAnim(0.0, true, false), recorded here as the handoff.
    let mut human = HumanState::construct(seed());
    human.set_alive(true);
    human.action_state = 2;
    human.anim_id = 7;
    human.next_anim_id = 0x42;
    human.apply_do_stop_anim();
    assert_eq!(human.action_state(), 1);
    assert_eq!(human.anim_id(), 0);
    assert_eq!(human.next_anim_id(), ANIM_BREATH01A);
    assert_eq!(human.next_anim_id(), 1);
    assert_eq!(
        human.person_anim_request(),
        Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        })
    );
    // Repeating over the stopped state is a pure no-op (same words, same
    // handoff overwritten with an equal value).
    human.apply_do_stop_anim();
    assert_eq!(human.action_state(), 1);
    assert_eq!(human.anim_id(), 0);
    assert_eq!(human.next_anim_id(), 1);
    assert_eq!(
        human.person_anim_request(),
        Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        })
    );
    // The future PersonAnim owner takes the handoff exactly once.
    assert_eq!(
        human.take_person_anim_request(),
        Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        })
    );
    assert_eq!(human.person_anim_request(), None);
}
#[test]
fn ghost_colls_push_empty_and_merge_follow_original_order() {
    // Marker-only contract for C_human::ghost_colls @0x698 and
    // C_human::next_coll_owners @0x6a8 (mafia-re 113b5b6
    // game/actors/C_human.h:970-976) with the GAME 0x57cfe0 merge
    // (game/actors/C_human.cpp:5308-5322): construction stages empty
    // vectors; GAME 0x52f920 pushes append; GAME 0x507b50 empties;
    // the merge reverses colls then ghosts, and the ghost-free path
    // leaves the staging empty (pass colls straight through).
    let mut human = HumanState::construct(seed());
    assert!(human.ghost_colls().is_empty());
    assert!(human.next_coll_owners().is_empty());
    human.push_ghost_coll(HumanDynCollId::from_raw(7));
    human.push_ghost_coll(HumanDynCollId::from_raw(9));
    assert_eq!(
        human.ghost_colls(),
        &[HumanDynCollId::from_raw(7), HumanDynCollId::from_raw(9)]
    );
    let colls = [
        HumanDynCollId::from_raw(1),
        HumanDynCollId::from_raw(2),
        HumanDynCollId::from_raw(3),
    ];
    human.rebuild_next_coll_owners(&colls);
    assert_eq!(
        human.next_coll_owners(),
        &[
            HumanDynCollId::from_raw(3),
            HumanDynCollId::from_raw(2),
            HumanDynCollId::from_raw(1),
            HumanDynCollId::from_raw(9),
            HumanDynCollId::from_raw(7),
        ]
    );
    human.empty_ghost_colls();
    assert!(human.ghost_colls().is_empty());
    human.rebuild_next_coll_owners(&colls);
    assert!(human.next_coll_owners().is_empty());
}
#[test]
fn cb_coll_tester_restarts_bloody_tracks_only_on_high_effects() {
    use crate::mission_options::{OPTION_HIGH, OPTION_LOW};
    // Hand-derived from C_human::cbCollTester (mafia-re 113b5b6
    // game/actors/C_human.cpp:8167-8181) with TRACK_TEXTURE_BFOOTPRINT 6
    // (game/mission/game.h:92-94): below HIGH nothing happens even with
    // no steps; on HIGH empty steps restart to 10 of texture 6 with max
    // 10; nonzero steps publish the live count and keep the texture.
    let mut human = HumanState::construct(seed());
    assert_eq!(human.track_steps(), 0);
    human.cb_coll_tester(OPTION_LOW);
    assert_eq!(
        (
            human.track_steps(),
            human.track_steps_max(),
            human.track_texture()
        ),
        (0, 0, 0)
    );
    human.cb_coll_tester(OPTION_HIGH);
    assert_eq!(
        (
            human.track_steps(),
            human.track_steps_max(),
            human.track_texture()
        ),
        (10, 10, TRACK_TEXTURE_BFOOTPRINT)
    );
    human.track_steps = 7;
    human.track_steps_max = 3;
    human.track_texture = 9;
    human.cb_coll_tester(OPTION_HIGH);
    assert_eq!(
        (
            human.track_steps(),
            human.track_steps_max(),
            human.track_texture()
        ),
        (7, 7, 9)
    );
    human.cb_coll_tester(OPTION_LOW);
    assert_eq!(
        (
            human.track_steps(),
            human.track_steps_max(),
            human.track_texture()
        ),
        (7, 7, 9)
    );
}
fn speed_unit_seed() -> HumanSeed {
    // Hand-derived helper: a 1.0 Speed multiplier (mafia-re 113b5b6
    // game/actors/C_human.h:92 HUMAN_PROPERTY_SPEED 7) so the Go_*
    // expectations read as plain base speeds.
    let mut seed_record = [0u8; 64];
    seed_record[7 * 4..7 * 4 + 4].copy_from_slice(&1.0f32.to_le_bytes());
    HumanSeed {
        allocator_tag: 0xd7,
        animation_machine: HumanAnimationMachineSeed {
            untouched_word: 0xa5a5_a5a5,
        },
        previous_animation_code: 0,
        requested_animation_code: 0,
        human_type_mask: 0,
        current_properties: HumanProperties::from_record(seed_record),
        target_e: None,
        target_n: None,
        base_frame: None,
        auxiliary: std::array::from_fn(|_| HumanAuxiliarySeed {
            untouched_word: 0,
            padding: [0; 3],
            untouched_tail: [0; 16],
        }),
    }
}
#[test]
// GAME 0x57d670 (RVA 0x17d670) C_human::Go_FrontLeft (mafia-re 113b5b6
// game/actors/C_human.cpp:5442): the seat guard refuses, crouching forces
// the walk blend, and the run blend normalizes (side + dir) before the
// 5.0 scaling.
fn go_front_left_rva_17d670_walk_run_and_seat_guard() {
    use crate::script_scheduler::ActorReferenceId;
    let mut human = HumanState::construct(speed_unit_seed());
    human.set_dir([0.0, 0.0, 1.0]);
    human.set_car(Some(ActorReferenceId::from_existing(3)));
    human.seat = 0;
    assert!(!human.apply_go_front_left(true, true));
    assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
    human.set_car(None);
    // dir (0,0,1): side (-1,0,0), blend (-1,0,1), |blend| = sqrt(2).
    assert!(human.apply_go_front_left(true, false));
    assert_eq!(human.action_state(), HUMAN_ACTION_WALK);
    assert_eq!(human.turn_speed(), 0.0);
    assert_eq!(human.next_anim_id(), ANIM_RUNL1);
    let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
    for (got, want) in human
        .velocity()
        .iter()
        .zip([-5.0 * inv_sqrt2, 0.0, 5.0 * inv_sqrt2])
    {
        assert!((got - want).abs() < 1e-5, "got {got}, want {want}");
    }
    // Crouching forces the 1.7 walk blend and the WALKL1 select.
    human.set_crouching(true);
    assert!(human.apply_go_front_left(true, false));
    assert_eq!(human.next_anim_id(), ANIM_WALKL1);
    for (got, want) in human
        .velocity()
        .iter()
        .zip([-1.7 * inv_sqrt2, 0.0, 1.7 * inv_sqrt2])
    {
        assert!((got - want).abs() < 1e-5, "got {got}, want {want}");
    }
}
#[test]
// GAME 0x57d860 (RVA 0x17d860) C_human::Go_FrontRight (mafia-re 113b5b6
// game/actors/C_human.cpp:5458): the mirror blend (side + dir) with
// side = (dir.z, dir.y, -dir.x) and the RUNR1/WALKR1 select.
fn go_front_right_rva_17d860_mirrors_left_blend() {
    let mut human = HumanState::construct(speed_unit_seed());
    human.set_dir([0.0, 0.0, 1.0]);
    // dir (0,0,1): side (1,0,0), blend (1,0,1), |blend| = sqrt(2).
    assert!(human.apply_go_front_right(false, false));
    assert_eq!(human.action_state(), HUMAN_ACTION_WALK);
    assert_eq!(human.turn_speed(), 0.0);
    assert_eq!(human.next_anim_id(), ANIM_WALKR1);
    let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
    for (got, want) in human
        .velocity()
        .iter()
        .zip([1.7 * inv_sqrt2, 0.0, 1.7 * inv_sqrt2])
    {
        assert!((got - want).abs() < 1e-5, "got {got}, want {want}");
    }
    assert!(human.apply_go_front_right(true, false));
    assert_eq!(human.next_anim_id(), ANIM_RUNR1);
}
#[test]
// GAME 0x57da50 (RVA 0x17da50) C_human::Go_BackLeft (mafia-re 113b5b6
// game/actors/C_human.cpp:5474): no crouch arm, the normalized
// (side + -dir) blend scaled by SPEED * 1.5 and the BACKL1 select; the
// zero-dir degenerate arm of Normalize yields (0, 1, 0).
fn go_back_left_rva_17da50_normalizes_reverse_blend() {
    let mut human = HumanState::construct(speed_unit_seed());
    human.set_dir([1.0, 0.0, 0.0]);
    // dir (1,0,0): side (0,0,1), blend (-1,0,1), |blend| = sqrt(2).
    assert!(human.apply_go_back_left(false));
    assert_eq!(human.action_state(), HUMAN_ACTION_WALK);
    assert_eq!(human.turn_speed(), 0.0);
    assert_eq!(human.next_anim_id(), ANIM_BACKL1);
    let unit = 1.5 * std::f32::consts::FRAC_1_SQRT_2;
    for (got, want) in human.velocity().iter().zip([-unit, 0.0, unit]) {
        assert!((got - want).abs() < 1e-5, "got {got}, want {want}");
    }
    // Crouching does not force anything here: the original has no such
    // arm on this path, so the blend is unchanged.
    human.set_crouching(true);
    assert!(human.apply_go_back_left(false));
    assert_eq!(human.next_anim_id(), ANIM_BACKL1);
    // Degenerate zero direction: side and blend are zero, Normalize maps
    // them to (0, 1, 0) (first-nonzero-axis arm with 0.0 as positive).
    human.set_dir([0.0, 0.0, 0.0]);
    assert!(human.apply_go_back_left(false));
    for (got, want) in human.velocity().iter().zip([0.0, 1.5, 0.0]) {
        assert!((got - want).abs() < 1e-5, "got {got}, want {want}");
    }
}
#[test]
// GAME 0x57dc10 (RVA 0x17dc10) C_human::Go_BackRight (mafia-re 113b5b6
// game/actors/C_human.cpp:5488): same guard/entry/scaling as Go_BackLeft
// with the mirrored blend and the BACKR1 select, but no normalization:
// the raw blend scales directly (the IsMrgZeroLess probe result is
// discarded in the original and has no observable effect).
fn go_back_right_rva_17dc10_scales_raw_blend() {
    let mut human = HumanState::construct(speed_unit_seed());
    human.set_dir([1.0, 0.0, 0.0]);
    // dir (1,0,0): side (0,0,-1), raw blend (-1,0,-1) scaled by 1.5.
    assert!(human.apply_go_back_right(false));
    assert_eq!(human.action_state(), HUMAN_ACTION_WALK);
    assert_eq!(human.turn_speed(), 0.0);
    assert_eq!(human.next_anim_id(), ANIM_BACKR1);
    for (got, want) in human.velocity().iter().zip([-1.5, 0.0, -1.5]) {
        assert!((got - want).abs() < 1e-5, "got {got}, want {want}");
    }
}
#[test]
// GAME 0x57f8a0 (RVA 0x17f8a0) C_human::Do_Crouched (mafia-re 113b5b6
// game/actors/C_human.cpp:6098): carried box/dead body clears the latch;
// standing up while crouched needs the headroom verdict; otherwise the
// latch takes the request.
fn do_crouched_rva_17f8a0_carry_hold_and_release() {
    let mut human = HumanState::construct(seed());
    assert!(!human.crouching());
    human.apply_do_crouched(true, true);
    assert!(human.crouching());
    // Standing up with headroom: the latch releases.
    human.apply_do_crouched(false, true);
    assert!(!human.crouching());
    // Standing up without headroom: the latch holds (probe hit).
    human.apply_do_crouched(true, true);
    human.apply_do_crouched(false, false);
    assert!(human.crouching());
    // A carried box clears the latch and returns, ignoring the request.
    human.set_carrying_box(true);
    human.apply_do_crouched(true, true);
    assert!(!human.crouching());
    human.set_carrying_box(false);
    // A carried dead body behaves like the box.
    human.set_carrying_dead_body(true);
    human.apply_do_crouched(true, true);
    assert!(!human.crouching());
    human.set_carrying_dead_body(false);
    assert!(!human.crouching());
}
#[test]
// GAME 0x58ac50 (RVA 0x18ac50) C_human::Force_CanWorking (mafia-re
// 113b5b6 game/actors/C_human.cpp:9028): unconditionally restores
// HUMAN_ACTION_STAND.
fn force_can_working_rva_18ac50_restores_stand() {
    let mut human = HumanState::construct(seed());
    human.action_state = HUMAN_ACTION_WALK;
    human.apply_force_can_working();
    assert_eq!(human.action_state(), HUMAN_ACTION_STAND);
    human.action_state = HUMAN_ACTION_JUMP;
    human.apply_force_can_working();
    assert_eq!(human.action_state(), 1);
}
#[test]
// GAME 0x58ac60 (RVA 0x18ac60) C_human::Turn_Turn (mafia-re 113b5b6
// game/actors/C_human.cpp:9034): selects ANIM_TURN1 and stages the
// PersonAnim(0.0, true, false) handoff; velocity_ramp/last_velocity stay
// with their future owners.
fn turn_turn_rva_18ac60_selects_turn_and_hands_off() {
    let mut human = HumanState::construct(seed());
    assert_eq!(human.person_anim_request(), None);
    human.apply_turn_turn();
    assert_eq!(human.next_anim_id(), ANIM_TURN1);
    assert_eq!(human.next_anim_id(), 0xa);
    assert_eq!(
        human.person_anim_request(),
        Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        })
    );
}
#[test]
// GAME 0x58a960 (RVA 0x18a960) C_human::Do_CornerBreath (mafia-re 113b5b6
// game/actors/C_human.cpp:8922): the corner arms select the stat anims
// and admit; CORNER_2 and carried loads refuse with the state untouched.
fn corner_breath_rva_18a960_selects_stat_anims() {
    let mut human = HumanState::construct(seed());
    assert!(human.apply_do_corner_breath(CornerView::Corner0));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_STOJ_STAT_L);
    assert!(human.apply_do_corner_breath(CornerView::Corner1));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_STOJ_STAT_R);
    assert!(!human.apply_do_corner_breath(CornerView::Corner2));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_STOJ_STAT_R);
    // No PersonAnim call on this path: only next_anim_id is armed.
    assert_eq!(human.person_anim_request(), None);
    human.set_carrying_box(true);
    assert!(!human.apply_do_corner_breath(CornerView::Corner0));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_STOJ_STAT_R);
    human.set_carrying_box(false);
    human.set_carrying_dead_body(true);
    assert!(!human.apply_do_corner_breath(CornerView::Corner1));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_STOJ_STAT_R);
}
#[test]
// GAME 0x58a9a0 (RVA 0x18a9a0) C_human::Do_CornerView (mafia-re 113b5b6
// game/actors/C_human.cpp:8939): the stand peeks admit with the
// SetWaitAnim handoff; CORNER_2 needs the crouch and otherwise refuses;
// carried loads refuse.
fn corner_view_rva_18a9a0_gates_crouch_peek() {
    let mut human = HumanState::construct(seed());
    assert!(human.apply_do_corner_view(CornerView::Corner0));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_STOJ_NAHL_L);
    assert_eq!(
        human.person_anim_request(),
        Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        })
    );
    assert!(human.apply_do_corner_view(CornerView::Corner1));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_STOJ_NAHL_R);
    // Standing CORNER_2 refuses with the state untouched.
    assert!(!human.apply_do_corner_view(CornerView::Corner2));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_STOJ_NAHL_R);
    human.set_crouching(true);
    assert!(human.apply_do_corner_view(CornerView::Corner2));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_DREP_NAHL_T);
    human.set_carrying_dead_body(true);
    assert!(!human.apply_do_corner_view(CornerView::Corner0));
    assert_eq!(human.next_anim_id(), ANIM_ENM_ROH_DREP_NAHL_T);
}
#[test]
// GAME 0x587cb0 (RVA 0x187cb0) C_human::Do_ShockUp (mafia-re 113b5b6
// game/actors/C_human.cpp:8143): only the three panic stativs advance by
// one with the PersonAnim handoff; other anims and carried loads leave
// the state untouched.
fn shock_up_rva_187cb0_advances_only_stativs() {
    let mut human = HumanState::construct(seed());
    for (stativ, advanced) in [
        (ANIM_X_PANIKA_DREP_STATIV, 0x3f),
        (ANIM_X_PANIKA_NA4_STATIV, 0x42),
        (ANIM_X_PANIKA_LEH_STATIV, 0x45),
    ] {
        human.anim_id = stativ;
        human.next_anim_id = 0;
        human.apply_do_shock_up();
        assert_eq!(human.next_anim_id(), advanced);
        assert_eq!(
            human.person_anim_request(),
            Some(HumanPersonAnimRequest {
                blend: 0.0,
                stance: true,
                play_once: false,
            })
        );
        human.take_person_anim_request();
    }
    // A non-stativ anim leaves the words and the handoff untouched.
    human.anim_id = ANIM_BREATH01A;
    human.next_anim_id = 0x42;
    human.apply_do_shock_up();
    assert_eq!(human.next_anim_id(), 0x42);
    assert_eq!(human.person_anim_request(), None);
    // Carried loads guard the whole body.
    human.anim_id = ANIM_X_PANIKA_DREP_STATIV;
    human.set_carrying_box(true);
    human.apply_do_shock_up();
    assert_eq!(human.next_anim_id(), 0x42);
    assert_eq!(human.person_anim_request(), None);
}
#[test]
// GAME 0x587cf0 (RVA 0x187cf0) C_human::Do_ShockStumble (mafia-re 113b5b6
// game/actors/C_human.cpp:8156): only the three panic runs advance by one
// (verbatim anim_id + 1) with the PersonAnim handoff.
fn shock_stumble_rva_187cf0_advances_only_panic_runs() {
    let mut human = HumanState::construct(seed());
    for (run, advanced) in [
        (ANIM_PANIKA_RUN01A, 0x47),
        (ANIM_PANIKA_RUN03A, 0x49),
        (ANIM_PANIKA_RUN02A, 0x4b),
    ] {
        human.anim_id = run;
        human.next_anim_id = 0;
        human.apply_do_shock_stumble();
        assert_eq!(human.next_anim_id(), advanced);
        assert_eq!(
            human.person_anim_request(),
            Some(HumanPersonAnimRequest {
                blend: 0.0,
                stance: true,
                play_once: false,
            })
        );
        human.take_person_anim_request();
    }
    human.anim_id = ANIM_WALK1;
    human.next_anim_id = 0x42;
    human.apply_do_shock_stumble();
    assert_eq!(human.next_anim_id(), 0x42);
    assert_eq!(human.person_anim_request(), None);
    human.anim_id = ANIM_PANIKA_RUN01A;
    human.set_carrying_dead_body(true);
    human.apply_do_shock_stumble();
    assert_eq!(human.next_anim_id(), 0x42);
    assert_eq!(human.person_anim_request(), None);
}
#[test]
// GAME 0x58b7e0 (RVA 0x18b7e0) C_human::Do_DeadBodyDrop (mafia-re 113b5b6
// game/actors/C_human.cpp:9271): without a carried body this is a no-op;
// otherwise anim_id clears, the shozeni anim selects and the
// PersonAnim/SetWaitAnim handoff stages (the body release and the wait
// timer stay with their owners).
fn dead_body_drop_rva_18b7e0_guards_and_hands_off() {
    let mut human = HumanState::construct(seed());
    human.anim_id = 7;
    human.next_anim_id = 0x42;
    human.apply_do_dead_body_drop();
    assert_eq!(human.anim_id(), 7);
    assert_eq!(human.next_anim_id(), 0x42);
    assert_eq!(human.person_anim_request(), None);
    human.set_carrying_dead_body(true);
    human.apply_do_dead_body_drop();
    assert_eq!(human.anim_id(), 0);
    assert_eq!(human.next_anim_id(), ANIM_NOSENI_MRTVOLY_TOM_SHOZENI);
    assert_eq!(human.next_anim_id(), 0xa8);
    assert_eq!(
        human.person_anim_request(),
        Some(HumanPersonAnimRequest {
            blend: 0.0,
            stance: true,
            play_once: false,
        })
    );
    // The body release itself stays with the body owner: the latch is
    // not cleared by this slice.
    assert!(human.carrying_dead_body());
}
