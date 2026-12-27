//! Borrow the car's embedded vehicle and its own deform-zone allocation.
//! Offsets below are relative to C_Vehicle, which follows C_actor in C_car.
#![forbid(unsafe_code)]

use super::{CarActorServices, CarActorState};
use crate::vehicle_frame_backend::{VehicleFrameMemory, VehicleMemoryError};
use crate::vehicle_init::VehicleInitBackend;
use crate::vehicle_small_accessors::{CarEnergySource, DEFZONE_BODY};

#[path = "energy_hit.rs"]
mod hit;
pub(crate) use hit::CarriedEnergy;

// mafia-re 2a0d9f5 game/vehicles/C_Vehicle.h:1664-1665,1679-1686 and
// game/vehicles/C_car.h:749-755,834. PC reads checked at GAME 0x42945e-0x429497.
const GEARBOX: (u32, u32) = (0x1ec, 0x1f0);
const MOTOR: (u32, u32) = (0x1b4, 0x1b8);
const BODY: (u32, u32) = (0x2054, 0x204c);
// mafia-re 2a0d9f5 game/vehicles/C_car.h:689-692,708-713,772,834.
const SHOW_DAMAGE: u32 = 0x2081;
const SELECTOR: u32 = 0x2108;
const ORIGINAL_ZONES: u32 = 0x208;
const LIVE_ZONES: u32 = 0x218;
// mafia-re 2a0d9f5 game/vehicles/C_Vehicle.h:754-773,784.
const ZONE_BYTES: u32 = 0x34;
const KIND: u32 = 0x0c;
const MAXIMUM: u32 = 0x18;
const REMAINING: u32 = 0x20;

struct LiveEnergy<'a> {
    car: &'a CarActorState,
    memory: &'a mut VehicleFrameMemory,
}

fn zone_error(error: VehicleMemoryError) -> String {
    format!("vehicle deform zone energy: {error:?}")
}

impl CarActorState {
    // mafia-re 2a0d9f5 game/vehicles/C_car.cpp:2009-2023. The store
    // follows the last seat callback (Game.exe RVA 0x22a9d).
    pub(crate) fn clear_exploded_motor_energy(&mut self) -> Result<(), String> {
        self.write_vehicle_word(MOTOR.0, 0.0f32.to_bits())
    }

    fn energy_word(&self, field: u32) -> Result<u32, String> {
        self.known_vehicle_word(field as usize)
            .ok_or_else(|| format!("car energy field {field:#x} unavailable"))
    }

    fn energy_pair(&self, (value, full): (u32, u32)) -> Result<(f32, f32), String> {
        Ok((
            f32::from_bits(self.energy_word(value)?),
            f32::from_bits(self.energy_word(full)?),
        ))
    }

    fn deform_zones(&self, first: u32) -> Result<(u32, u32), String> {
        let start = self.energy_word(first)?;
        if start == 0 {
            return Ok((0, 0));
        }
        let bytes = self
            .energy_word(first + 4)?
            .checked_sub(start)
            .filter(|length| length % ZONE_BYTES == 0 && *length <= i32::MAX as u32)
            .ok_or("invalid vehicle deform zone range")?;
        Ok((start, bytes / ZONE_BYTES))
    }

    /// Vehicle energy portion of GameInit, after SetActualLevel. Only live zones
    /// with a matching original record are reset. Changing the level later
    /// must not repair the car. mafia-re 2a0d9f5 game/vehicles/C_car.cpp:1037-1053,
    /// and game/vehicles/C_Vehicle_effects.cpp:260-266,307-309,316-320.
    /// InitDamage and InitDeform call order in game/vehicles/C_Vehicle.cpp:2027-2029
    /// checked at GAME 0x4c54c6-0x4c54cf.
    pub(crate) fn init_vehicle_energy(
        &mut self,
        services: &mut CarActorServices,
    ) -> Result<(), String> {
        self.init_hit_flags()?;
        // GAME 0x4d54e7-0x4d54ff reads both maxima before the first store.
        let gearbox = self.energy_word(GEARBOX.1)?;
        let motor = self.energy_word(MOTOR.1)?;
        self.write_vehicle_word(GEARBOX.0, gearbox)?;
        self.write_vehicle_word(MOTOR.0, motor)?;
        let (start, count) = self.deform_zones(LIVE_ZONES)?;
        if count != 0 {
            let (_, originals) = self.deform_zones(ORIGINAL_ZONES)?;
            let memory = services.memory_mut();
            for index in (0..count.min(originals)).rev() {
                let zone = start + index * ZONE_BYTES;
                // GAME 0x4d54b5-0x4d54b8 takes the maximum from the live zone.
                let full = memory.read_word(zone + MAXIMUM).map_err(zone_error)?;
                memory
                    .write_word(zone + REMAINING, full)
                    .map_err(zone_error)?;
            }
        }
        Ok(())
    }

    /// C_car resets its own fields only after frame sector placement.
    /// mafia-re 2a0d9f5 game/vehicles/C_car.cpp:1119-1127,1140.
    pub(crate) fn init_car_energy(&mut self) -> Result<(), String> {
        self.write_vehicle_word(BODY.0, self.energy_word(BODY.1)?)?;
        self.set_must_steal(false)?;
        self.set_show_damage(false)?;
        self.set_show_energy(3)
    }

    pub(crate) fn set_show_damage(&mut self, show: bool) -> Result<(), String> {
        self.write_vehicle_byte(SHOW_DAMAGE, u8::from(show))
    }

    pub(crate) fn is_show_damage(&self) -> Result<bool, String> {
        self.known_vehicle_range(SHOW_DAMAGE as usize, 1)
            .map(|bytes| bytes[0] != 0)
            .ok_or_else(|| "car damage display flag unavailable".into())
    }

    /// The script discards SetShowEnergy's old selector. Store the complete
    /// signed operand, including unsupported modes handled by ShowCarEnergy.
    pub(crate) fn set_show_energy(&mut self, selector: i32) -> Result<(), String> {
        self.write_vehicle_word(SELECTOR, selector as u32)
    }

    pub(crate) fn show_energy_selector(&self) -> Result<i32, String> {
        self.energy_word(SELECTOR).map(|word| word as i32)
    }

    pub(crate) fn show_car_energy(
        &self,
        services: &mut CarActorServices,
        dead: bool,
    ) -> Result<f32, String> {
        services.with_precision(|services| {
            LiveEnergy {
                car: self,
                memory: services.memory_mut(),
            }
            .show(dead)
        })
    }

    #[cfg(test)]
    pub(crate) fn set_test_body_energy(&mut self, current: f32, maximum: f32) {
        self.write_vehicle_word(BODY.0, current.to_bits()).unwrap();
        self.write_vehicle_word(BODY.1, maximum.to_bits()).unwrap();
        self.write_vehicle_word(SELECTOR, 2).unwrap();
    }
}

impl CarEnergySource for LiveEnergy<'_> {
    type Error = String;

    fn selector(&self) -> Result<i32, String> {
        self.car.show_energy_selector()
    }

    fn gearbox(&self) -> Result<(f32, f32), String> {
        self.car.energy_pair(GEARBOX)
    }

    fn motor(&self) -> Result<(f32, f32), String> {
        self.car.energy_pair(MOTOR)
    }

    fn car_body(&self) -> Result<(f32, f32), String> {
        self.car.energy_pair(BODY)
    }

    fn last_body_zone(&mut self) -> Result<Option<(f32, f32)>, String> {
        for zone in self.car.live_zones()? {
            if zone.kind(self.memory)? == DEFZONE_BODY {
                let current = zone.number(self.memory, REMAINING)?;
                let full = zone.number(self.memory, MAXIMUM)?;
                return Ok(Some((current, full)));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_actor::CarSeed;
    use crate::model_loading::ModelArena;
    use crate::script_lookup::ActorLifetime;

    pub(super) fn vehicle() -> (CarActorState, CarActorServices) {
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
        (car, services)
    }

    pub(super) fn finish(mut car: CarActorState, mut services: CarActorServices) {
        car.destroy_derived(&mut services, &mut ModelArena::default())
            .unwrap();
        assert_eq!(services.allocations(), 0);
    }

    #[test]
    fn live_car_energy_selects_only_reached_words_and_preserves_pc_division() {
        let (mut car, mut services) = vehicle();
        car.set_must_steal(true).unwrap();
        car.set_show_damage(true).unwrap();
        car.set_show_energy(i32::MIN).unwrap();
        assert_eq!(car.is_show_damage(), Ok(true));
        assert_eq!(car.show_energy_selector(), Ok(i32::MIN));
        for (_, full) in [GEARBOX, MOTOR, BODY] {
            car.write_vehicle_word(full, 8.0f32.to_bits()).unwrap();
        }
        car.init_vehicle_energy(&mut services).unwrap();
        assert_eq!(car.must_steal(), Some(true));
        car.init_car_energy().unwrap();
        assert_eq!(car.must_steal(), Some(false));
        assert_eq!(car.is_show_damage(), Ok(false));
        assert_eq!(car.energy_word(SELECTOR).unwrap(), 3);
        assert_eq!(car.show_car_energy(&mut services, false), Ok(1.0));
        // A bad live vector is never consulted for an unrelated selector.
        car.write_vehicle_word(LIVE_ZONES, 100).unwrap();
        car.write_vehicle_word(LIVE_ZONES + 4, 101).unwrap();
        assert_eq!(car.show_car_energy(&mut services, true), Ok(0.0));
        assert!(car.show_car_energy(&mut services, false).is_err());
        for (index, pair) in [GEARBOX, MOTOR, BODY].into_iter().enumerate() {
            car.write_vehicle_word(SELECTOR, index as u32).unwrap();
            assert_eq!(car.energy_pair(pair), Ok((8.0, 8.0)));
            let current = [2.0_f32, -4.0, 12.0][index];
            car.write_vehicle_word(pair.0, current.to_bits()).unwrap();
            assert_eq!(car.show_car_energy(&mut services, false), Ok(current / 8.0));
        }
        car.set_test_body_energy(3.0, 0.0);
        assert_eq!(car.show_car_energy(&mut services, false), Ok(f32::INFINITY));
        car.set_test_body_energy(0.0, 0.0);
        assert!(car.show_car_energy(&mut services, false).unwrap().is_nan());
        car.write_vehicle_word(SELECTOR, u32::MAX).unwrap();
        assert_eq!(car.show_car_energy(&mut services, false), Ok(1.0));
        car.write_vehicle_word(LIVE_ZONES, 0).unwrap();
        car.write_vehicle_word(LIVE_ZONES + 4, 0).unwrap();
        finish(car, services);
    }

    #[test]
    fn live_car_energy_scans_deform_zones_backwards_and_resets_only_paired_records() {
        let (mut car, mut services) = vehicle();
        let original = services.memory_mut().allocate(ZONE_BYTES).unwrap();
        let start = services.memory_mut().allocate(3 * ZONE_BYTES).unwrap();
        for (vector, address, count) in [(ORIGINAL_ZONES, original, 1), (LIVE_ZONES, start, 3)] {
            car.write_vehicle_word(vector, address).unwrap();
            car.write_vehicle_word(vector + 4, address + ZONE_BYTES * count)
                .unwrap();
            car.write_vehicle_word(vector + 8, address + ZONE_BYTES * count)
                .unwrap();
        }
        let memory = services.memory_mut();
        for (zone, amount) in [(start, 1.0_f32), (start + ZONE_BYTES, 3.0)] {
            memory
                .write_word(zone + KIND, 0xffff_0000 | u32::from(DEFZONE_BODY))
                .unwrap();
            memory.write_word(zone + MAXIMUM, 4.0f32.to_bits()).unwrap();
            memory
                .write_word(zone + REMAINING, amount.to_bits())
                .unwrap();
        }
        // No energy words in this non-body zone, and no corresponding original.
        memory.write_word(start + 2 * ZONE_BYTES + KIND, 3).unwrap();
        car.init_vehicle_energy(&mut services).unwrap();
        car.init_car_energy().unwrap();
        assert_eq!(car.show_car_energy(&mut services, false), Ok(0.75));
        services
            .memory_mut()
            .write_word(start + ZONE_BYTES + KIND, 3)
            .unwrap();
        assert_eq!(car.show_car_energy(&mut services, false), Ok(1.0));
        services
            .memory_mut()
            .write_word(start + REMAINING, 2.0f32.to_bits())
            .unwrap();
        assert_eq!(car.show_car_energy(&mut services, false), Ok(0.5));
        services.memory_mut().write_word(start + KIND, 3).unwrap();
        assert_eq!(car.show_car_energy(&mut services, false), Ok(1.0));
        services.memory_mut().free(start).unwrap();
        assert!(car.show_car_energy(&mut services, false).is_err());
        assert_eq!(car.show_car_energy(&mut services, true), Ok(0.0));
        services.memory_mut().free(original).unwrap();
        for vector in [LIVE_ZONES, ORIGINAL_ZONES] {
            for offset in [0, 4, 8] {
                car.write_vehicle_word(vector + offset, 0).unwrap();
            }
        }
        finish(car, services);
    }
}
