//! Small fixture allocations on the same compatibility backend as GameInit.
use super::super::tests::{finish, vehicle};
use super::*;

impl CarActorState {
    pub(crate) fn set_test_hit_zones(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
        zones: &[(FrameKey, u16)],
    ) {
        for header in [ORIGINAL_ZONES, LIVE_ZONES] {
            let (old, _) = self.deform_zones(header).unwrap();
            if old != 0 {
                services.memory_mut().free(old).unwrap();
            }
            let bytes = zones.len() as u32 * ZONE_BYTES;
            let begin = if bytes == 0 {
                0
            } else {
                services.memory_mut().allocate(bytes).unwrap()
            };
            for (i, &(frame, kind)) in zones.iter().enumerate() {
                let frame = services
                    .init_backend(arena, None)
                    .frame_address(frame)
                    .unwrap();
                let row = begin + i as u32 * ZONE_BYTES;
                for (offset, value) in [
                    (0, frame),
                    (KIND, u32::from(kind)),
                    (FULL_FORCE, 5600.0_f32.to_bits()),
                    (0x14, 100_000.0_f32.to_bits()),
                    (MAXIMUM, 32.0_f32.to_bits()),
                    (REMAINING, 0),
                    (ABSORB, 0),
                ] {
                    services
                        .memory_mut()
                        .write_word(row + offset, value)
                        .unwrap();
                }
            }
            for (offset, word) in [(0, begin), (4, begin + bytes), (8, begin + bytes)] {
                self.write_vehicle_word(header + offset, word).unwrap();
            }
        }
        if zones.is_empty() {
            return;
        }
        for (offset, amount) in [
            (MOTOR.1, 16.0_f32),
            (MOTOR_ABSORB, 0.0),
            (MOTOR_FLOOR, 0.25),
            (GEARBOX.1, 32.0),
            (GEARBOX_ABSORB, 50.0),
            (BODY.1, 100.0),
            (BODY_FULL_FORCE, 8000.0),
            (BODY_MIN_FORCE, 2000.0),
            (BODY_ABSORB, 0.0),
            (MASS, 1000.0),
        ] {
            self.write_vehicle_word(offset, amount.to_bits()).unwrap();
        }
    }

    pub(crate) fn corrupt_test_zone_range(&mut self, corrupt: bool) {
        let capacity = self.energy_word(LIVE_ZONES + 8).unwrap();
        self.write_vehicle_word(LIVE_ZONES + 4, capacity - u32::from(corrupt))
            .unwrap();
    }
}

fn with_zones(
    kinds: &[u16],
    run: impl FnOnce(&mut CarActorState, &mut CarActorServices, &mut ModelArena, &[FrameKey]),
) {
    let (mut car, mut services) = vehicle();
    let mut arena = ModelArena::default();
    let frames: Vec<_> = kinds
        .iter()
        .map(|_| arena.create_dummy_frame().unwrap())
        .collect();
    let zones: Vec<_> = frames.iter().copied().zip(kinds.iter().copied()).collect();
    car.set_test_hit_zones(&mut services, &mut arena, &zones);
    car.init_vehicle_energy(&mut services).unwrap();
    car.init_car_energy().unwrap();
    services.with_precision(|services| run(&mut car, services, &mut arena, &frames));
    car.set_test_hit_zones(&mut services, &mut arena, &[]);
    for frame in frames {
        arena.release(frame).unwrap();
    }
    finish(car, services);
}

#[test]
fn shot_matches_last_visible_frame_and_leaves_global_body_and_hidden_flags_intact() {
    with_zones(
        &[DEFZONE_BODY, DEFZONE_BODY, DEFZONE_GLASS],
        |car, services, arena, frames| {
            let [glass, last, first]: [Zone; 3] = car
                .live_zones()
                .unwrap()
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            let mem = services.memory_mut();
            let token = last.frame(mem).unwrap();
            mem.write_word(first.0, token).unwrap();
            mem.write_word(glass.0, token).unwrap();
            glass.set_flags(mem, 0x81).unwrap();
            last.set_flags(mem, 0x80).unwrap();
            mem.write_word(last.0 + ABSORB, 25.0_f32.to_bits()).unwrap();
            for expected in [0.8125, 0.625] {
                assert_eq!(car.hit_by_shot(services, arena, frames[1], 8.0), Ok(true));
                assert_eq!(car.show_car_energy(services, false), Ok(expected));
            }
            let mem = services.memory_mut();
            assert_eq!(last.flags(mem), Ok(0x82));
            assert_eq!(first.number(mem, REMAINING), Ok(32.0));
            assert_eq!(glass.number(mem, REMAINING), Ok(32.0));
            assert_eq!(glass.flags(mem), Ok(0x81));
            assert_eq!(car.energy_value(BODY.0), Ok(100.0));
            assert_eq!(car.energy_word(DAMAGE_FLAGS), Ok(VEHDAMAGEF_PARTS));
            car.finish_hit_step(services).unwrap();
            assert_eq!(last.flags(services.memory_mut()), Ok(0x80));
            car.hit_by_shot(services, arena, frames[1], 1000.0).unwrap();
            assert_eq!(car.show_car_energy(services, false), Ok(0.0));
            car.set_detail_flags(0).unwrap();
            car.corrupt_test_zone_range(true);
            assert_eq!(car.hit_by_shot(services, arena, frames[1], 8.0), Ok(false));
            car.set_detail_flags(VEHDETAIL_DAMAGE).unwrap();
            assert!(car
                .hit_by_shot(services, arena, frames[1], 8.0)
                .unwrap_err()
                .contains("range"));
            car.corrupt_test_zone_range(false);
        },
    );
}

#[test]
fn stroke_uses_reverse_bumper_absorption_and_pays_each_latch_once_per_step() {
    with_zones(
        &[DEFZONE_BODY, DEFZONE_BUMPER, DEFZONE_GLASS],
        |car, services, arena, frames| {
            let mut rows = car.live_zones().unwrap();
            let glass = rows.next().unwrap();
            let bumper = rows.next().unwrap();
            glass.set_flags(services.memory_mut(), HIDDEN).unwrap();
            services
                .memory_mut()
                .write_word(bumper.0 + ABSORB, 50.0_f32.to_bits())
                .unwrap();
            for _ in 0..2 {
                let mut visits = Vec::new();
                car.hit_by_stroke(services, arena, 4.0, |_, frame| {
                    visits.push(frame);
                    Ok(true)
                })
                .unwrap();
                assert_eq!(visits, [frames[1], frames[0]]);
                assert_eq!(car.show_car_energy(services, false), Ok(0.875));
                assert_eq!(car.energy_value(BODY.0), Ok(50.0));
                assert_eq!(bumper.number(services.memory_mut(), REMAINING), Ok(28.0));
            }
            car.finish_hit_step(services).unwrap();
            // Missing the bumper must leave the full stroke force for the body.
            car.hit_by_stroke(services, arena, 4.0, |_, frame| Ok(frame == frames[0]))
                .unwrap();
            assert_eq!(car.show_car_energy(services, false), Ok(0.625));
            assert_eq!(car.energy_value(BODY.0), Ok(0.0));
            // A bad frame reached after the first row keeps that row's mutation.
            car.repair_hit_energy(services).unwrap();
            let body = car.live_zones().unwrap().last().unwrap();
            services.memory_mut().write_word(body.0, 0).unwrap();
            assert!(car
                .hit_by_stroke(services, arena, 4.0, |_, _| Ok(true))
                .unwrap_err()
                .contains("stroke zone frame"));
            assert_eq!(bumper.number(services.memory_mut(), REMAINING), Ok(28.0));
            assert_eq!(car.energy_value(BODY.0), Ok(100.0));
            assert_eq!(car.show_car_energy(services, false), Ok(1.0));
        },
    );
}

#[test]
fn only_visible_stroke_rows_require_a_paired_source_and_a_live_mesh() {
    with_zones(
        &[DEFZONE_BODY, DEFZONE_GLASS],
        |car, services, arena, frames| {
            let begin = car.energy_word(ORIGINAL_ZONES).unwrap();
            car.write_vehicle_word(ORIGINAL_ZONES + 4, begin + ZONE_BYTES)
                .unwrap();
            let glass = car.live_zones().unwrap().next().unwrap();
            car.hit_by_shot(services, arena, frames[1], 4.0).unwrap();
            assert_eq!(glass.number(services.memory_mut(), REMAINING), Ok(28.0));
            assert!(car
                .hit_by_stroke(services, arena, 4.0, |_, _| panic!("unpaired"))
                .unwrap_err()
                .contains("unpaired"));
            assert_eq!(car.energy_value(BODY.0), Ok(100.0));
            glass.set_flags(services.memory_mut(), HIDDEN).unwrap();
            car.hit_by_stroke(services, arena, 4.0, |_, mesh| {
                assert_eq!(mesh, frames[0]);
                Ok(false)
            })
            .unwrap();
            assert_eq!(car.energy_value(BODY.0), Ok(50.0));
            assert_eq!(car.show_car_energy(services, false), Ok(1.0));
        },
    );
}

#[test]
fn fire_blast_and_collision_change_only_the_components_reached_by_their_gates() {
    with_zones(&[DEFZONE_BODY, DEFZONE_GLASS], |car, services, _, _| {
        let glass = car.live_zones().unwrap().next().unwrap();
        car.hit_by_collision(2.0).unwrap();
        assert_eq!(car.energy_value(BODY.0), Ok(100.0));
        car.hit_by_collision(4.0).unwrap();
        assert_eq!(car.energy_value(BODY.0), Ok(50.0));
        car.set_detail_flags(0).unwrap();
        assert_eq!(car.hit_by_fire(90.0), Ok(false));
        car.hit_by_blast(services, [0.0; 3], 10.0).unwrap();
        assert_eq!(glass.number(services.memory_mut(), REMAINING), Ok(22.0));
        assert_eq!(car.energy_value(BODY.0), Ok(27.5));
        assert_eq!(car.energy_value(MOTOR.0), Ok(16.0));
        assert_eq!(car.energy_value(GEARBOX.0), Ok(32.0));
        car.set_detail_flags(VEHDETAIL_DAMAGE).unwrap();
        car.hit_by_blast(services, [3.0, 0.0, 4.0], 8.0).unwrap();
        assert_eq!(car.energy_value(MOTOR.0), Ok(8.0));
        assert_eq!(car.energy_value(MOTOR_POWER), Ok(0.625));
        assert_eq!(car.energy_value(GEARBOX.0), Ok(28.0));
        car.hit_by_blast(services, [0.0, 1.0, 0.0], 16.0).unwrap();
        assert_eq!(car.known_vehicle_range(STALLED as usize, 1).unwrap()[0], 1);
        assert_eq!(car.energy_value(MOTOR_POWER), Ok(0.25));
        assert_eq!(car.energy_value(BODY.0), Ok(0.0));
        assert_eq!(car.show_car_energy(services, false), Ok(1.0));
        car.set_test_body_energy(0.1, 100.0);
        car.hit_by_fire(0.0).unwrap();
        assert_eq!(car.energy_value(BODY.0), Ok(0.1));
        car.hit_by_fire(0.01).unwrap();
        assert_eq!(car.energy_value(BODY.0), Ok(0.0));
    });
}
