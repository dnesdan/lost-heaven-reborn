//! ISCARUSABLE reads the actual C_car, including its ordered wheel records.
//! Only this adapter knows the vehicle-relative offsets and heap addresses.
#![forbid(unsafe_code)]

use super::{CarActorServices, CarActorState, ModelArena, VehicleFrameMemory};
use crate::vehicle_engine_state::vehicle_set_fuel;
use crate::vehicle_init::VehicleInitBackend;
use crate::vehicle_small_accessors::{WHEELF_COLLISION, WHEELF_DROPPED_OUT};

#[path = "placement_wheels.rs"]
mod placement_wheels;

// mafia-re 2a0d9f5 game/vehicles/C_Vehicle.h:90-99,143-150,1664,1679,
// 1804,1974-1976, and game/vehicles/C_car.h:810-813 (embedded vehicle at +0x70).
const MOTOR: usize = 0x1b4;
const GEARBOX: usize = 0x1ec;
const WHEEL_COUNT: usize = 0x4c4;
const TANK_FUEL: usize = 0xc30;
const WHEEL_ORDER: usize = 0xc38;
const TANK_CAPACITY: usize = 0x1fa0;
const DRIVER_KILLED: u32 = 0x20c1;
const WHEEL_FRAME: u32 = 4;
const WHEEL_PARENT: u32 = 8;
const RADIUS: u32 = 0x10c;
const FLAGS: u32 = 0x120;

struct Wheel(u32);

impl Wheel {
    fn word(&self, memory: &VehicleFrameMemory, field: u32) -> Result<u32, String> {
        memory
            .checked_word(self.0.wrapping_add(field))
            .map_err(|e| format!("vehicle wheel field: {e:?}"))
    }

    fn set_flags(&self, memory: &mut VehicleFrameMemory, flags: u32) -> Result<(), String> {
        memory
            .write_word(self.0.wrapping_add(FLAGS), flags)
            .map_err(|e| format!("vehicle wheel flags: {e:?}"))
    }
}

impl CarActorState {
    #[cfg(test)]
    pub(crate) fn set_test_motor_energy(&mut self, energy: f32) {
        self.write_vehicle_word(MOTOR as u32, energy.to_bits())
            .unwrap();
    }

    #[cfg(test)]
    pub(crate) fn set_test_roadworthy_powertrain(&mut self) {
        // The next driven tick projects the gauge through the tank capacity.
        for field in [MOTOR, GEARBOX, TANK_CAPACITY, TANK_FUEL] {
            self.write_vehicle_word(field as u32, 1.0_f32.to_bits())
                .unwrap();
        }
        self.reset_driver_killed().unwrap();
    }

    fn wheel_count(&self) -> Result<u32, String> {
        self.known_vehicle_word(WHEEL_COUNT)
            .filter(|&n| n <= i32::MAX as u32)
            .ok_or_else(|| "invalid wheel count".into())
    }

    fn wheel(&self, memory: &VehicleFrameMemory, index: u32) -> Result<Wheel, String> {
        let order = self
            .known_vehicle_word(WHEEL_ORDER)
            .ok_or("missing wheel order")?;
        let entry = order.wrapping_add(index.wrapping_mul(4));
        memory
            .checked_word(entry)
            .map(Wheel)
            .map_err(|e| format!("vehicle wheel {index}: {e:?}"))
    }

    fn usability_value(&self, field: usize) -> Result<f32, String> {
        self.known_vehicle_word(field)
            .map(f32::from_bits)
            .ok_or_else(|| format!("vehicle condition field {field:#x} unavailable"))
    }

    /// CAR_CALM requests only CARUSABLE_ORDER. The vehicle need not have
    /// reached the road yet. mafia-re 2a0d9f5 game/mission/C_program.cpp:7564-7572
    /// and game/vehicles/C_car.cpp:4133-4153 (GAME 0x429850).
    pub(crate) fn script_car_order_usable(
        &self,
        services: &CarActorServices,
        actor_dead: impl FnOnce() -> bool,
    ) -> Result<bool, String> {
        if self.usability_value(MOTOR)? <= 0.0
            || self.usability_value(GEARBOX)? <= 0.0
            || self.usability_value(TANK_FUEL)? <= 0.0
            || actor_dead()
            || self.driver_killed()?
        {
            return Ok(false);
        }
        let memory = &services.memory;
        let flags = |index| self.wheel(memory, index)?.word(memory, FLAGS);
        for index in (0..self.wheel_count()?).rev() {
            if flags(index)? & WHEELF_DROPPED_OUT != 0 {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// ISCARUSABLE requests all three passes, re-reading the ordered wheels.
    /// mafia-re 2a0d9f5 game/mission/C_program.cpp:5374-5380 and
    /// game/vehicles/C_car.cpp:4133-4181 (GAME 0x429850).
    pub(crate) fn script_car_usable(
        &self,
        services: &CarActorServices,
        actor_dead: impl FnOnce() -> bool,
    ) -> Result<bool, String> {
        if !self.script_car_order_usable(services, actor_dead)? {
            return Ok(false);
        }
        let memory = &services.memory;
        let flags = |index| self.wheel(memory, index)?.word(memory, FLAGS);
        // Host longitudinal speed is signed. GetSpeed is a magnitude in m/s.
        if self.script_speed_mps().abs() < 1.0 {
            let mut touching = 0;
            for index in (0..self.wheel_count()?).rev() {
                touching += u32::from(flags(index)? & WHEELF_COLLISION != 0);
            }
            if touching < 3 {
                return Ok(false);
            }
        }
        let mut supported = [false; 2];
        for index in (0..self.wheel_count()?).rev() {
            if flags(index)? & (WHEELF_COLLISION | WHEELF_DROPPED_OUT) == WHEELF_COLLISION {
                supported[(index & 1) as usize] = true;
            }
        }
        Ok(supported == [true, true])
    }

    /// mafia-re 2a0d9f5 game/vehicles/C_car.cpp:999.
    pub(crate) fn reset_driver_killed(&mut self) -> Result<(), String> {
        self.set_driver_killed(false)
    }

    /// mafia-re 2a0d9f5 game/vehicles/C_car.h:936-943,
    /// game/actors/C_human.cpp:4397-4401. Read by CARUSABLE_ORDER.
    pub(crate) fn set_driver_killed(&mut self, killed: bool) -> Result<(), String> {
        self.write_vehicle_byte(DRIVER_KILLED, u8::from(killed))
    }

    pub(crate) fn driver_killed(&self) -> Result<bool, String> {
        Ok(self
            .known_vehicle_range(DRIVER_KILLED as usize, 1)
            .ok_or("missing driver status")?[0]
            != 0)
    }

    /// mafia-re 2a0d9f5 game/vehicles/C_car.cpp:1054. Use SetFuel so each
    /// model retains its installed tank capacity.
    pub(crate) fn fill_tank_at_game_init(
        &mut self,
        services: &mut CarActorServices,
    ) -> Result<(), String> {
        let mut scratch = self.storage().scratch;
        let memory = self
            .vehicle_state_mut()
            .and_then(|v| v.car_live_memory(&mut scratch))
            .ok_or("missing fuel tank storage")?;
        let vehicle = memory.vehicle_address();
        let mut projection = crate::vehicle_bodycol::VehicleBodycolProjection::projected(
            services.memory_mut(),
            memory,
        );
        vehicle_set_fuel(&mut projection, vehicle, 1000.0)
            .map(|_| ())
            .map_err(|e| format!("SetFuel: {e:?}"))
    }

    /// The existing host gauge owns consumption and persistence. Project its
    /// normalized binary32 value into the vehicle before the script pass.
    pub(crate) fn publish_host_fuel(&mut self, fraction: f32) -> Result<(), String> {
        // mafia-re 2a0d9f5 game/vehicles/C_Vehicle.h:1974,2014.
        let capacity = self.usability_value(TANK_CAPACITY)?;
        self.write_vehicle_word(TANK_FUEL as u32, (fraction * capacity).to_bits())
    }

    /// Host simulation supplies contacts from each wheel's current world
    /// position and the static level. This does not port DoWheelsCollision.
    /// Use the wheel parent retained at Init to distinguish detached debris
    /// from a flat tyre, and preserve the other wheel flags.
    pub(crate) fn sample_host_wheels(
        &self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
        mut touches_road: impl FnMut([f32; 3]) -> bool,
    ) -> Result<(), String> {
        // Construction alone does not provide an initialized wheel array.
        if !self.vehicle_returned_initialized {
            return Ok(());
        }
        let mut backend = services.init_backend(arena, None);
        for index in 0..self.wheel_count()? {
            let wheel = self.wheel(backend.host(), index)?;
            let key = backend
                .frame_key(wheel.word(backend.host(), WHEEL_FRAME)?)
                .map_err(|e| format!("wheel frame: {e:?}"))?;
            let parent = backend
                .frame_key(wheel.word(backend.host(), WHEEL_PARENT)?)
                .map_err(|e| format!("wheel pivot: {e:?}"))?;
            let attached = backend
                .arena()
                .links(key)
                .map_err(|e| format!("wheel links: {e:?}"))?
                .parent
                == Some(parent);
            let old = wheel.word(backend.host(), FLAGS)?;
            let mut flags = old & !(WHEELF_COLLISION | WHEELF_DROPPED_OUT);
            if attached {
                let mut bottom = backend
                    .arena_mut()
                    .frame_world_position(key)
                    .map_err(|e| format!("wheel position: {e:?}"))?;
                bottom[1] -= f32::from_bits(wheel.word(backend.host(), RADIUS)?);
                if touches_road(bottom) {
                    flags |= WHEELF_COLLISION;
                }
            } else {
                flags |= WHEELF_DROPPED_OUT;
            }
            if old != flags {
                wheel.set_flags(backend.host_mut(), flags)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{car_actor::CarSeed, script_lookup::ActorLifetime};

    fn with_car(check: impl FnOnce(&mut CarActorState, &mut CarActorServices)) {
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
        for field in [MOTOR, GEARBOX, TANK_CAPACITY] {
            car.write_vehicle_word(field as u32, 60.0_f32.to_bits())
                .unwrap();
        }
        car.fill_tank_at_game_init(&mut services).unwrap();
        car.reset_driver_killed().unwrap();
        car.write_vehicle_word(WHEEL_COUNT as u32, 4).unwrap();
        car.write_vehicle_word(WHEEL_ORDER as u32, 0).unwrap();
        check(&mut car, &mut services);
        car.write_vehicle_word(WHEEL_COUNT as u32, 0).unwrap();
        car.write_vehicle_word(WHEEL_ORDER as u32, 0).unwrap();
        car.destroy_derived(&mut services, &mut ModelArena::default())
            .unwrap();
        assert_eq!(services.allocations(), 0);
    }

    #[test]
    fn car_usability_checks_power_fuel_and_driver_before_the_wheel_array() {
        with_car(|car, services| {
            assert_eq!(car.usability_value(TANK_FUEL), Ok(60.0));
            car.publish_host_fuel(0.25).unwrap();
            assert_eq!(car.usability_value(TANK_FUEL), Ok(15.0));
            // A missing array fails only when the scan actually reaches it.
            assert!(car.script_car_usable(services, || false).is_err());
            assert_eq!(car.script_car_usable(services, || true), Ok(false));
            car.write_vehicle_byte(DRIVER_KILLED, 1).unwrap();
            assert_eq!(car.script_car_usable(services, || false), Ok(false));
            car.reset_driver_killed().unwrap();
            for field in [MOTOR, GEARBOX] {
                car.write_vehicle_word(field as u32, (-1.0_f32).to_bits())
                    .unwrap();
                assert_eq!(
                    car.script_car_usable(services, || unreachable!()),
                    Ok(false)
                );
                car.write_vehicle_word(field as u32, 1.0_f32.to_bits())
                    .unwrap();
            }
            car.publish_host_fuel(0.0).unwrap();
            assert_eq!(
                car.script_car_usable(services, || unreachable!()),
                Ok(false)
            );
        });
    }

    #[test]
    fn car_usability_reads_live_contacts_on_both_sides_and_rejects_lost_wheels() {
        with_car(|car, services| {
            let order = services.memory_mut().allocate(16).unwrap();
            car.write_vehicle_word(WHEEL_ORDER as u32, order).unwrap();
            let wheels = [0, 1, 2, 3].map(|i| {
                let memory = services.memory_mut();
                let wheel = Wheel(memory.allocate(FLAGS + 4).unwrap());
                memory.write_word(order + i * 4, wheel.0).unwrap();
                wheel.set_flags(memory, WHEELF_COLLISION).unwrap();
                wheel
            });
            let usable = |car: &CarActorState, services: &CarActorServices| {
                car.script_car_usable(services, || false)
            };
            assert_eq!(usable(car, services), Ok(true));
            wheels[3].set_flags(services.memory_mut(), 0).unwrap();
            assert_eq!(usable(car, services), Ok(true));
            wheels[2].set_flags(services.memory_mut(), 0).unwrap();
            car.set_script_speed_mps(0.999);
            assert_eq!(usable(car, services), Ok(false));
            assert_eq!(car.script_car_order_usable(services, || false), Ok(true));
            for speed in [1.0, -1.0] {
                car.set_script_speed_mps(speed);
                assert_eq!(usable(car, services), Ok(true));
            }
            // Reordering live wheel pointers puts both contacts on the same side.
            let memory = services.memory_mut();
            memory.write_word(order + 4, wheels[2].0).unwrap();
            memory.write_word(order + 8, wheels[1].0).unwrap();
            assert_eq!(usable(car, services), Ok(false));
            wheels[3]
                .set_flags(services.memory_mut(), WHEELF_COLLISION)
                .unwrap();
            assert_eq!(usable(car, services), Ok(true));
            wheels[3]
                .set_flags(services.memory_mut(), WHEELF_DROPPED_OUT)
                .unwrap();
            // The reverse traversal must stop before an unreadable earlier wheel.
            services.memory_mut().free(wheels[0].0).unwrap();
            assert_eq!(usable(car, services), Ok(false));
            assert_eq!(car.script_car_order_usable(services, || false), Ok(false));
            wheels[3]
                .set_flags(services.memory_mut(), WHEELF_COLLISION)
                .unwrap();
            assert!(usable(car, services).is_err());
            for wheel in &wheels[1..] {
                services.memory_mut().free(wheel.0).unwrap();
            }
            services.memory_mut().free(order).unwrap();
        });
    }
}
