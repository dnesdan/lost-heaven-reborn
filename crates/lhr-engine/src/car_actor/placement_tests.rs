//! Faults on live vehicle resources must leave exactly the reached writes.
use super::*;
use crate::car_actor::CarSeed;
use crate::script_lookup::ActorLifetime;
use crate::using_object::USINGF_FRAME;

fn with_vehicle(run: impl FnOnce(&mut CarActorState, &mut CarActorServices, &mut ModelArena)) {
    let mut arena = ModelArena::default();
    let mut services = CarActorServices::new(1).unwrap();
    let mut car = CarActorState::allocation(
        ActorLifetime::for_existing(1).reference(),
        CarSeed {
            allocator_fill: 0,
            constructor_allocator_tag: 0x79,
            vehicle_allocator_tag: 0xb3,
        },
    )
    .unwrap();
    car.construct(&mut services, || Ok(())).unwrap();
    run(&mut car, &mut services, &mut arena);
    car.destroy_derived(&mut services, &mut arena).unwrap();
    assert_eq!(services.allocations(), 0);
}

#[test]
fn placed_driver_exit_recomputes_chassis_mass_and_offers_the_driver_entry_only_when_both_seats_empty(
) {
    with_vehicle(|car, services, arena| {
        let actor = ActorLifetime::for_existing(1).reference();
        let driver = ActorLifetime::for_existing(2).reference();
        let passenger = ActorLifetime::for_existing(3).reference();
        let mut objects = UsingObjects::default();
        car.set_test_seats(services, &[[-2., 0., 0.], [2., 0., 0.]]);
        car.claim_seat(0, driver).unwrap();
        car.claim_seat(1, passenger).unwrap();
        let entries = car.placement_word(INPOINTS).unwrap();
        car.set_drive_has_driver(true).unwrap();
        car.set_drive_horn(true).unwrap();
        car.set_enter_protect_flag(false).unwrap();
        car.write_vehicle_word(ENTER_PROTECT, 2).unwrap();
        for seat in 0..2 {
            services
                .memory_mut()
                .write_word(car.seat_mass_address(seat).unwrap(), 20.0f32.to_bits())
                .unwrap();
        }
        // A 20 kg seat load at x=2, with a 20 kg chassis centred at x=0.
        // Inertia correction is mass * squared displacement, i.e. 20.
        car.write_vehicle_word(0xcc4, 0).unwrap();
        car.write_drive_floats(0x404, &[0.; 3]).unwrap();
        car.write_drive_floats(0x444, &[1., 0.5, 0.25]).unwrap();
        car.write_vehicle_word(0x5f8, 20.0f32.to_bits()).unwrap();
        car.vehicle_returned_initialized = true;
        assert!(car
            .clear_placed_seat(services, arena, actor, 0, &mut objects)
            .unwrap());
        assert_eq!(
            (car.seat_owner(0), car.seat_owner(1)),
            (None, Some(passenger))
        );
        assert_eq!(car.known_vehicle_vec3(CENTER_OF_MASS), Some([1., 0., 0.]));
        assert_eq!(
            car.known_vehicle_vec3(0x438),
            Some([1. / 21., 1. / 22., 1. / 24.])
        );
        for field in [HAS_DRIVER, HORN] {
            assert_eq!(car.known_vehicle_range(field as usize, 1), Some(&[0][..]));
        }
        assert_eq!(
            services.memory.checked_word(entries + 0x40).unwrap(),
            USING_ACTION_GET_IN_FRONT as u32
        );
        assert!(objects.objects().is_empty());
        assert!(car
            .clear_placed_seat(services, arena, actor, 1, &mut objects)
            .unwrap());
        assert_eq!(car.known_vehicle_vec3(CENTER_OF_MASS), Some([0.; 3]));
        assert_eq!(car.known_vehicle_vec3(0x438), Some([1., 0.5, 0.25]));
        assert_eq!(car.seat_owner(1), None);
        assert_eq!(objects.objects().len(), 1);
        assert_eq!(
            objects.objects()[0].object,
            UsingObjectId::CarSeat {
                actor,
                seat: 1,
                as_driver: true
            }
        );
        car.session_handles_mut().using_objects.clear();
        car.vehicle_returned_initialized = false;
        car.set_test_seats(services, &[]);
    });
}

#[test]
fn failed_seat_release_checks_the_entry_before_mass_and_keeps_the_owner_on_a_late_error() {
    with_vehicle(|car, services, arena| {
        let actor = ActorLifetime::for_existing(1).reference();
        let human = ActorLifetime::for_existing(2).reference();
        let mut objects = UsingObjects::default();
        car.set_test_seats(services, &[[0.; 3], [1.; 3]]);
        car.claim_seat(0, human).unwrap();
        let entry = car.placement_word(INPOINTS).unwrap();
        let mass = car.seat_mass_address(0).unwrap();
        services.memory_mut().write_byte(entry + 0xc, 0).unwrap();
        for seat in [-1, 0, 2] {
            assert!(!car
                .clear_placed_seat(services, arena, actor, seat, &mut objects)
                .unwrap());
        }
        assert_eq!(car.seat_owner(0), Some(human));
        assert!(services.memory.checked_word(mass).is_err());
        services.memory_mut().write_byte(entry + 0xc, 1).unwrap();
        let error = car
            .clear_placed_seat(services, arena, actor, 0, &mut objects)
            .unwrap_err();
        assert!(error.contains("seat mass: Uninitialized"), "{error}");
        assert_eq!(services.memory.checked_word(mass).unwrap(), 0);
        assert_eq!(
            services.memory.checked_word(entry + 0x40).unwrap(),
            USING_ACTION_GET_IN_FRONT as u32
        );
        assert_eq!(car.seat_owner(0), Some(human));
        assert!(objects.objects().is_empty());
        car.release_seat(human);
        car.set_test_seats(services, &[]);
    });
}

#[test]
fn placed_driver_shutdown_keeps_unfinished_sound_cycles_and_never_zeros_live_speed() {
    with_vehicle(|car, _, arena| {
        car.start_drive_engine().unwrap();
        car.set_drive_motion(8., [0., 0., 1.]).unwrap();
        car.write_vehicle_word(FORWARD, 0.5f32.to_bits()).unwrap();
        car.write_vehicle_word(REVERSE, 0.25f32.to_bits()).unwrap();
        car.write_vehicle_byte(ENGINE_STARTING, 0).unwrap();
        car.stop_placed_driver_engine(arena).unwrap();
        assert!(car.drive_engine_on().unwrap());
        assert_eq!(
            car.placement_word(FORWARD as usize).unwrap(),
            0.5f32.to_bits()
        );
        car.write_vehicle_byte(ENGINE_STARTING, 1).unwrap();
        car.stop_placed_driver_engine(arena).unwrap();
        assert!(!car.drive_engine_on().unwrap());
        assert_eq!(car.placement_word(FORWARD as usize).unwrap(), 0);
        assert_eq!(car.placement_word(REVERSE as usize).unwrap(), 0);
        assert_eq!(car.script_speed_mps(), 8.);
        assert_eq!(car.placement_velocity(), [0., 0., 8.]);
    });
}

#[test]
fn reset1_uses_the_retained_vehicle_model_and_stops_before_update_if_it_is_stale() {
    with_vehicle(|car, services, arena| {
        let [attached, model] = [(); 2].map(|_| arena.create_model().unwrap().root());
        arena.set_frame_position(attached, [12., 1., 2.]).unwrap();
        arena.set_frame_position(model, [3., 4., 5.]).unwrap();
        let address = services
            .init_backend(arena, None)
            .frame_address(model)
            .unwrap();
        car.write_vehicle_word(MODEL_FRAME as u32, address).unwrap();
        car.write_drive_floats(CENTER_OF_MASS as u32, &[1., -1., 0.])
            .unwrap();
        car.vehicle_returned_initialized = true;
        assert_eq!(
            car.reset_placement_frame(services, arena, attached)
                .unwrap(),
            (model, [4., 3., 5.])
        );
        car.write_vehicle_word(MODEL_FRAME as u32, 0).unwrap();
        car.write_vehicle_byte(RESET_AT_REST, 0).unwrap();
        let error = car
            .reset_placement_frame(services, arena, attached)
            .unwrap_err();
        assert!(error.contains("Reset1 model frame"), "{error}");
        assert_eq!(
            car.known_vehicle_range(RESET_AT_REST as usize, 1),
            Some(&[1][..])
        );
        assert_eq!(
            car.known_vehicle_vec3(MODEL_POS as usize),
            Some([3., 4., 5.])
        );
        car.vehicle_returned_initialized = false;
    });
}

#[test]
fn placement_uses_the_mutating_vector_transform_with_its_axis_specific_pc24_order() {
    with_vehicle(|car, services, _| {
        let mut matrix = SMatrix::identity();
        for row in [0, 4, 8] {
            matrix.elements[row..row + 3].fill(1.);
        }
        car.write_drive_floats(INV_MODEL_ROT_MATRIX, &matrix.elements)
            .unwrap();
        car.write_drive_floats(ANGULAR_VELOCITY, &[0.; 3]).unwrap();
        car.write_drive_floats(VELOCITY, &[1., -16_777_216., 16_777_216.])
            .unwrap();
        car.rotate_placement_motion(services, INV_MODEL_ROT_MATRIX)
            .unwrap();
        // X cancels Z and Y first. Y and Z round Z + X to even first.
        assert_eq!(car.placement_velocity(), [1., 0., 0.]);
    });
}

#[test]
fn placement_preserves_angular_and_lateral_motion_and_stops_at_the_first_bad_light() {
    with_vehicle(|car, services, arena| {
        let [parent, projector, special] = [(); 3].map(|_| arena.create_model().unwrap().root());
        for child in [projector, special] {
            arena.link_frame(child, Some(parent), 0).unwrap();
        }
        let mut inverse = SMatrix::identity();
        inverse.elements[..3].copy_from_slice(&[0., 0., 1.]);
        inverse.elements[8..11].copy_from_slice(&[-1., 0., 0.]);
        car.write_drive_floats(INV_MODEL_ROT_MATRIX, &inverse.elements)
            .unwrap();
        car.write_drive_floats(ANGULAR_VELOCITY, &[2., -1., 0.])
            .unwrap();
        car.set_drive_motion(8., [0., 0., 1.]).unwrap();
        let records = services.memory_mut().allocate(0x60).unwrap();
        car.write_vehicle_word(LAMPS as u32, records).unwrap();
        car.write_vehicle_word(LAMPS as u32 + 4, records + 0x60)
            .unwrap();
        {
            let mut backend = services.init_backend(arena, None);
            // The lowest record is deliberately unreadable. The special
            // projector lacks an optional light that must never be fetched.
            let first = backend.frame_address(projector).unwrap();
            let skip = backend.frame_address(special).unwrap();
            for (offset, value) in [
                (0x48, skip),
                (0x54, 0x8000_0000),
                (0x28, first),
                (0x34, 0),
                (0x2c, 1),
            ] {
                backend
                    .host_mut()
                    .write_word(records + offset, value)
                    .unwrap();
            }
        }
        let error = car.detach_placement_motion(services, arena).unwrap_err();
        assert!(error.contains("projector frame"), "{error}");
        assert_eq!(arena.links(special).unwrap().parent, Some(parent));
        assert_eq!(arena.links(projector).unwrap().parent, None);
        assert_eq!(
            car.known_vehicle_vec3(ANGULAR_VELOCITY as usize),
            Some([0., -1., 2.])
        );
        assert_eq!(car.placement_velocity(), [-8., 0., 0.]);
        assert_eq!(car.script_speed_mps(), 8.);
        for offset in [0, 4] {
            car.write_vehicle_word(LAMPS as u32 + offset, 0).unwrap();
        }
        services.memory_mut().free(records).unwrap();
    });
}

#[test]
fn reset_car_reads_live_mass_and_finishes_a_seat_only_after_the_extra_driver_entry() {
    for interrupted in [false, true] {
        with_vehicle(|car, services, _| {
            let actor = ActorLifetime::for_existing(1).reference();
            car.set_test_seats(services, &[[1.; 3], [2.; 3], [3.; 3]]);
            let seats = car.placement_word(SEATS).unwrap();
            let entries = car.placement_word(INPOINTS).unwrap();
            let mut objects = UsingObjects::default();
            let error = car
                .offer_placed_seats(services, actor, &mut objects)
                .unwrap_err();
            assert!(
                error.contains("ResetCar seat mass: Uninitialized"),
                "{error}"
            );
            assert!(objects.objects().is_empty());
            assert!(car.session_handles().using_objects.is_empty());
            car.init_seat_masses(services).unwrap();
            for index in 0..3 {
                assert_eq!(
                    services
                        .memory
                        .checked_word(seats + index * 0x24 + 0x18)
                        .unwrap(),
                    0
                );
            }
            services
                .memory_mut()
                .write_word(seats + 0x18, 70.0f32.to_bits())
                .unwrap();
            car.write_vehicle_word(0x2150, 0).unwrap();
            let driver = UsingObjectId::CarSeat {
                actor,
                seat: 1,
                as_driver: true,
            };
            objects.add_object(UsingObjectEntry {
                object: driver,
                flags: if interrupted { USINGF_FRAME } else { 0 },
                frame: None,
            });
            car.session_handles_mut().using_objects.push(driver);
            let result = car.offer_placed_seats(services, actor, &mut objects);
            assert_eq!(result.is_err(), interrupted);
            let action = |index: u32| services.memory.checked_word(entries + index * 0xa0 + 0x40);
            assert_eq!(action(2).unwrap(), USING_ACTION_GET_IN_BACK as u32);
            assert_eq!(action(1).unwrap(), USING_ACTION_GET_IN_FRONT as u32);
            if interrupted {
                assert!(action(0).is_err());
                assert_eq!(car.placement_word(0x2150).unwrap(), 0b100);
            } else {
                assert_eq!(action(0).unwrap(), USING_ACTION_HIJACK_CAR as u32);
                assert_eq!(car.placement_word(0x2150).unwrap(), 0b111);
            }
            assert_eq!(objects.objects().len(), 3);
            assert_eq!(
                objects.objects().iter().any(|e| e.object == driver),
                interrupted
            );
            assert_eq!(
                car.session_handles().using_objects.contains(&driver),
                interrupted
            );
            car.session_handles_mut().using_objects.clear();
            car.set_test_seats(services, &[]);
        });
    }
}
