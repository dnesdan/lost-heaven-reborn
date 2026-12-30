//! ISCARUSABLE reads the actual C_car, including its ordered wheel records.
//! All vehicle and wheel byte offsets come from [`crate::vehicle_layout`].
#![forbid(unsafe_code)]

use super::{CarActorServices, CarActorState, ModelArena, VehicleFrameMemory};
use crate::vehicle_engine_state::vehicle_set_fuel;
use crate::vehicle_init::VehicleInitBackend;
use crate::vehicle_layout::{WheelRecordMut, WheelRecordRef};
use crate::vehicle_small_accessors::{WHEELF_COLLISION, WHEELF_DROPPED_OUT};

// Retained for child module `placement_wheels.rs` (`use super::*;`).
use crate::vehicle_layout::placement_compat::{FLAGS, RADIUS, WHEEL_FRAME};
#[cfg(test)]
use crate::vehicle_layout::placement_compat::{WHEEL_COUNT, WHEEL_ORDER};

#[path = "placement_wheels.rs"]
mod placement_wheels;

struct Wheel(u32);

impl Wheel {
    fn word(&self, memory: &VehicleFrameMemory, field: u32) -> Result<u32, String> {
        memory
            .checked_word(self.0.wrapping_add(field))
            .map_err(|e| format!("vehicle wheel field: {e:?}"))
    }

    fn set_flags(&self, memory: &mut VehicleFrameMemory, flags: u32) -> Result<(), String> {
        WheelRecordMut::new(self.0, memory)
            .set_flags(flags)
            .map_err(|e| format!("vehicle wheel flags: {e:?}"))
    }
}

impl CarActorState {
    #[cfg(test)]
    pub(crate) fn set_test_motor_energy(&mut self, energy: f32) {
        self.vehicle_mut().set_motor_damage(energy).unwrap();
    }

    #[cfg(test)]
    pub(crate) fn set_test_roadworthy_powertrain(&mut self) {
        // The next driven tick projects the gauge through the tank capacity.
        {
            let mut vehicle = self.vehicle_mut();
            vehicle.set_motor_damage(1.0).unwrap();
            vehicle.set_gearbox_damage(1.0).unwrap();
            vehicle.set_tank_capacity(1.0).unwrap();
            vehicle.set_tank_fuel(1.0).unwrap();
        }
        self.reset_driver_killed().unwrap();
    }

    fn wheel_count(&self) -> Result<u32, String> {
        self.vehicle_view()
            .wheel_count()
            .filter(|&n| n <= i32::MAX as u32)
            .ok_or_else(|| "invalid wheel count".into())
    }

    fn wheel(&self, memory: &VehicleFrameMemory, index: u32) -> Result<Wheel, String> {
        self.vehicle_view().wheel_addr(memory, index).map(Wheel)
    }

    fn wheel_ref<'m>(
        &self,
        memory: &'m VehicleFrameMemory,
        index: u32,
    ) -> Result<WheelRecordRef<'m>, String> {
        self.vehicle_view().wheel(memory, index)
    }

    /// CAR_CALM requests only CARUSABLE_ORDER. The vehicle need not have
    /// reached the road yet. mafia-re 2a0d9f5 game/mission/C_program.cpp:7564-7572
    /// and game/vehicles/C_car.cpp:4133-4153 (GAME 0x429850).
    pub(crate) fn script_car_order_usable(
        &self,
        services: &CarActorServices,
        actor_dead: impl FnOnce() -> bool,
    ) -> Result<bool, String> {
        let view = self.vehicle_view();
        let motor = view
            .motor_damage()
            .ok_or_else(|| "vehicle motor condition unavailable".to_owned())?;
        if motor <= 0.0 {
            return Ok(false);
        }
        let gearbox = view
            .gearbox_damage()
            .ok_or_else(|| "vehicle gearbox condition unavailable".to_owned())?;
        if gearbox <= 0.0 {
            return Ok(false);
        }
        let fuel = view
            .tank_fuel()
            .ok_or_else(|| "vehicle fuel level unavailable".to_owned())?;
        if fuel <= 0.0 || actor_dead() || self.driver_killed()? {
            return Ok(false);
        }
        let memory = &services.memory;
        for index in (0..self.wheel_count()?).rev() {
            let flags = self
                .wheel_ref(memory, index)?
                .flags()
                .map_err(|e| format!("vehicle wheel field: {e:?}"))?;
            if flags & WHEELF_DROPPED_OUT != 0 {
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
        let flags = |index| {
            self.wheel_ref(memory, index)?
                .flags()
                .map_err(|e| format!("vehicle wheel field: {e:?}"))
        };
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
        self.vehicle_mut().set_driver_killed(killed)
    }

    pub(crate) fn driver_killed(&self) -> Result<bool, String> {
        self.vehicle_view()
            .driver_killed()
            .ok_or_else(|| "missing driver status".into())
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
        let capacity = self
            .vehicle_view()
            .tank_capacity()
            .ok_or_else(|| "vehicle tank capacity unavailable".to_owned())?;
        self.vehicle_mut().set_tank_fuel(fraction * capacity)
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
            let wheel_addr = self.vehicle_view().wheel_addr(backend.host(), index)?;
            let frame_ptr = WheelRecordRef::new(wheel_addr, backend.host())
                .frame_ptr()
                .map_err(|e| format!("vehicle wheel field: {e:?}"))?;
            let key = backend
                .frame_key(frame_ptr)
                .map_err(|e| format!("wheel frame: {e:?}"))?;
            let parent_ptr = WheelRecordRef::new(wheel_addr, backend.host())
                .parent_ptr()
                .map_err(|e| format!("vehicle wheel field: {e:?}"))?;
            let parent = backend
                .frame_key(parent_ptr)
                .map_err(|e| format!("wheel pivot: {e:?}"))?;
            let attached = backend
                .arena()
                .links(key)
                .map_err(|e| format!("wheel links: {e:?}"))?
                .parent
                == Some(parent);
            let old = WheelRecordRef::new(wheel_addr, backend.host())
                .flags()
                .map_err(|e| format!("vehicle wheel field: {e:?}"))?;
            let mut flags = old & !(WHEELF_COLLISION | WHEELF_DROPPED_OUT);
            if attached {
                let mut bottom = backend
                    .arena_mut()
                    .frame_world_position(key)
                    .map_err(|e| format!("wheel position: {e:?}"))?;
                bottom[1] -= WheelRecordRef::new(wheel_addr, backend.host())
                    .radius()
                    .map_err(|e| format!("vehicle wheel field: {e:?}"))?;
                if touches_road(bottom) {
                    flags |= WHEELF_COLLISION;
                }
            } else {
                flags |= WHEELF_DROPPED_OUT;
            }
            if old != flags {
                WheelRecordMut::new(wheel_addr, backend.host_mut())
                    .set_flags(flags)
                    .map_err(|e| format!("vehicle wheel flags: {e:?}"))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle_layout::WHEEL_RECORD_BYTES;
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
        {
            let mut vehicle = car.vehicle_mut();
            vehicle.set_motor_damage(60.0).unwrap();
            vehicle.set_gearbox_damage(60.0).unwrap();
            vehicle.set_tank_capacity(60.0).unwrap();
        }
        car.fill_tank_at_game_init(&mut services).unwrap();
        car.reset_driver_killed().unwrap();
        {
            let mut vehicle = car.vehicle_mut();
            vehicle.set_wheel_count(4).unwrap();
            vehicle.set_wheel_order_ptr(0).unwrap();
        }
        check(&mut car, &mut services);
        {
            let mut vehicle = car.vehicle_mut();
            vehicle.set_wheel_count(0).unwrap();
            vehicle.set_wheel_order_ptr(0).unwrap();
        }
        car.destroy_derived(&mut services, &mut ModelArena::default())
            .unwrap();
        assert_eq!(services.allocations(), 0);
    }

    #[test]
    fn car_usability_checks_power_fuel_and_driver_before_the_wheel_array() {
        with_car(|car, services| {
            assert_eq!(car.vehicle_view().tank_fuel(), Some(60.0));
            car.publish_host_fuel(0.25).unwrap();
            assert_eq!(car.vehicle_view().tank_fuel(), Some(15.0));
            // A missing array fails only when the scan actually reaches it.
            assert!(car.script_car_usable(services, || false).is_err());
            assert_eq!(car.script_car_usable(services, || true), Ok(false));
            car.set_driver_killed(true).unwrap();
            assert_eq!(car.script_car_usable(services, || false), Ok(false));
            car.reset_driver_killed().unwrap();
            car.vehicle_mut().set_motor_damage(-1.0).unwrap();
            assert_eq!(
                car.script_car_usable(services, || unreachable!()),
                Ok(false)
            );
            car.vehicle_mut().set_motor_damage(1.0).unwrap();
            car.vehicle_mut().set_gearbox_damage(-1.0).unwrap();
            assert_eq!(
                car.script_car_usable(services, || unreachable!()),
                Ok(false)
            );
            car.vehicle_mut().set_gearbox_damage(1.0).unwrap();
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
            car.vehicle_mut().set_wheel_order_ptr(order).unwrap();
            let wheels = [0, 1, 2, 3].map(|i| {
                let memory = services.memory_mut();
                let addr = memory.allocate(WHEEL_RECORD_BYTES).unwrap();
                memory.write_word(order + i * 4, addr).unwrap();
                WheelRecordMut::new(addr, memory)
                    .set_flags(WHEELF_COLLISION)
                    .unwrap();
                addr
            });
            let usable = |car: &CarActorState, services: &CarActorServices| {
                car.script_car_usable(services, || false)
            };
            assert_eq!(usable(car, services), Ok(true));
            WheelRecordMut::new(wheels[3], services.memory_mut())
                .set_flags(0)
                .unwrap();
            assert_eq!(usable(car, services), Ok(true));
            WheelRecordMut::new(wheels[2], services.memory_mut())
                .set_flags(0)
                .unwrap();
            car.set_script_speed_mps(0.999);
            assert_eq!(usable(car, services), Ok(false));
            assert_eq!(car.script_car_order_usable(services, || false), Ok(true));
            for speed in [1.0, -1.0] {
                car.set_script_speed_mps(speed);
                assert_eq!(usable(car, services), Ok(true));
            }
            // Reordering live wheel pointers puts both contacts on the same side.
            let memory = services.memory_mut();
            memory.write_word(order + 4, wheels[2]).unwrap();
            memory.write_word(order + 8, wheels[1]).unwrap();
            assert_eq!(usable(car, services), Ok(false));
            WheelRecordMut::new(wheels[3], services.memory_mut())
                .set_flags(WHEELF_COLLISION)
                .unwrap();
            assert_eq!(usable(car, services), Ok(true));
            WheelRecordMut::new(wheels[3], services.memory_mut())
                .set_flags(WHEELF_DROPPED_OUT)
                .unwrap();
            // The reverse traversal must stop before an unreadable earlier wheel.
            services.memory_mut().free(wheels[0]).unwrap();
            assert_eq!(usable(car, services), Ok(false));
            assert_eq!(car.script_car_order_usable(services, || false), Ok(false));
            WheelRecordMut::new(wheels[3], services.memory_mut())
                .set_flags(WHEELF_COLLISION)
                .unwrap();
            assert!(usable(car, services).is_err());
            for &wheel in &wheels[1..] {
                services.memory_mut().free(wheel).unwrap();
            }
            services.memory_mut().free(order).unwrap();
        });
    }
}
