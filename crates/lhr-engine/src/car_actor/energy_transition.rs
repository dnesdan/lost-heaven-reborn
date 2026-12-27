//! Value-only part of the car that survives ResetCar across a scene change.
//! The receiving model already owns its tuning, geometry and zone allocations.
#![forbid(unsafe_code)]

use super::*;
use crate::car_actor::script_control::DESTROY_MOTOR_BRAKING;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CarriedEnergy {
    motor: f32,
    motor_power: f32,
    gearbox: f32,
    body: f32,
    stalled: bool,
    driver_killed: bool,
    break_motor: bool,
    destroy_motor_braking: bool,
    damage_flags: u32,
    body_taken: bool,
    zones: Vec<ZoneEnergy>,
}

#[derive(Clone, Debug, PartialEq)]
struct ZoneEnergy {
    kind: u16,
    flags: u16,
    remaining: f32,
}

impl CarriedEnergy {
    pub(crate) fn has_pending_hit(&self) -> bool {
        let transient = VEHDAMAGEF_PARTS | VEHDAMAGEF_MOTOR | VEHDAMAGEF_GEARBOX;
        self.body_taken || self.damage_flags & transient != 0
    }
}

impl Zone {
    // S_DEFORM_ZONE's two adjacent unsigned shorts, followed by the
    // independent energy field. No mesh, frame or material travels with it.
    // mafia-re 2a0d9f5 game/vehicles/C_Vehicle.h:754-773.
    fn carried_energy(self, memory: &VehicleFrameMemory) -> Result<ZoneEnergy, String> {
        let pair = memory.checked_word(self.0 + KIND).map_err(zone_error)?;
        let energy = memory
            .checked_word(self.0 + REMAINING)
            .map_err(zone_error)?;
        Ok(ZoneEnergy {
            kind: pair as u16,
            flags: (pair >> 16) as u16,
            remaining: f32::from_bits(energy),
        })
    }

    fn restore_flags(self, memory: &mut VehicleFrameMemory, flags: u16) -> Result<(), String> {
        let [lo, hi] = flags.to_le_bytes();
        self.set_flags(memory, lo)?;
        memory
            .write_byte(self.0 + ZONE_FLAGS + 1, hi)
            .map_err(zone_error)
    }
}

impl CarActorState {
    pub(crate) fn carried_energy(
        &self,
        services: &CarActorServices,
    ) -> Result<CarriedEnergy, String> {
        let flag = |offset: u32| {
            self.known_vehicle_range(offset as usize, 1)
                .map(|bytes| bytes[0] != 0)
                .ok_or("car damage latch unavailable")
        };
        let mut zones = Vec::new();
        for zone in self.live_zones()? {
            zones.push(zone.carried_energy(&services.memory)?);
        }
        Ok(CarriedEnergy {
            motor: self.energy_value(MOTOR.0)?,
            motor_power: self.energy_value(MOTOR_POWER)?,
            gearbox: self.energy_value(GEARBOX.0)?,
            body: self.energy_value(BODY.0)?,
            stalled: flag(STALLED)?,
            driver_killed: self.driver_killed()?,
            break_motor: self.break_motor(),
            destroy_motor_braking: flag(DESTROY_MOTOR_BRAKING)?,
            damage_flags: self.energy_word(DAMAGE_FLAGS)?,
            body_taken: flag(BODY_TAKEN)?,
            zones,
        })
    }

    /// ResetCar keeps the damage. Validate the rebuilt model's entire live
    /// zone order before changing it, including repeated parts of one kind.
    /// Keep the maxima installed by SetActualLevel, never infer component
    /// energy from the host's health gauge or from the current HUD selector.
    pub(crate) fn restore_carried_energy(
        &mut self,
        services: &mut CarActorServices,
        energy: &CarriedEnergy,
    ) -> Result<(), String> {
        let zones = self.live_zones()?;
        if zones.len() != energy.zones.len() {
            return Err("incoming car has a different deform zone count".into());
        }
        for (zone, saved) in zones.zip(&energy.zones) {
            if zone.carried_energy(&services.memory)?.kind != saved.kind {
                return Err("incoming car has a different deform zone layout".into());
            }
        }
        let memory = services.memory_mut();
        for (zone, saved) in self.live_zones()?.zip(&energy.zones) {
            zone.set_energy(memory, saved.remaining)?;
            zone.restore_flags(memory, saved.flags)?;
        }
        self.write_vehicle_word(MOTOR.0, energy.motor.to_bits())?;
        self.write_vehicle_word(MOTOR_POWER, energy.motor_power.to_bits())?;
        self.write_vehicle_word(GEARBOX.0, energy.gearbox.to_bits())?;
        self.write_vehicle_word(BODY.0, energy.body.to_bits())?;
        self.write_vehicle_byte(STALLED, u8::from(energy.stalled))?;
        self.set_driver_killed(energy.driver_killed)?;
        self.set_break_motor(energy.break_motor);
        self.write_vehicle_byte(
            DESTROY_MOTOR_BRAKING,
            u8::from(energy.destroy_motor_braking),
        )?;
        self.write_vehicle_word(DAMAGE_FLAGS, energy.damage_flags)?;
        self.write_vehicle_byte(BODY_TAKEN, u8::from(energy.body_taken))
    }

    /// Reset(speed, true) repairs the newly selected level. It does not
    /// refill the tank, change the display switches or pick another level.
    /// mafia-re 2a0d9f5 game/vehicles/C_car.cpp:2055-2129,
    /// game/vehicles/C_Vehicle_effects.cpp:260-325. PC GAME 0x4c3e74-0x4c3ea5
    /// confirms InitDamage followed by InitDeform(false) only on repair.
    pub(crate) fn repair_incoming_car(
        &mut self,
        services: &mut CarActorServices,
    ) -> Result<(), String> {
        self.repair_hit_energy(services)?;
        self.init_wheel_damage(services)?;
        let (_, originals) = self.deform_zones(ORIGINAL_ZONES)?;
        let mut zones = self.live_zones()?;
        while let Some(zone) = zones.next() {
            if zones.len() < originals as usize {
                zone.restore_flags(services.memory_mut(), 0)?;
            }
        }
        self.reset_driver_killed()?;
        self.write_vehicle_byte(DESTROY_MOTOR_BRAKING, 0)?;
        self.set_break_motor(false);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::{finish, vehicle};
    use super::*;

    #[test]
    fn carried_zones_keep_both_flag_bytes_and_reject_a_partial_layout_before_writing() {
        let (mut car, mut services) = vehicle();
        let mut arena = ModelArena::default();
        let first = arena.create_dummy_frame().unwrap();
        let last = arena.create_dummy_frame().unwrap();
        car.set_test_hit_zones(
            &mut services,
            &mut arena,
            &[(first, DEFZONE_BODY), (last, DEFZONE_BODY)],
        );
        car.init_vehicle_energy(&mut services).unwrap();
        car.init_car_energy().unwrap();
        let zone = car.live_zones().unwrap().next().unwrap();
        zone.restore_flags(services.memory_mut(), 0x8101).unwrap();
        zone.set_energy(services.memory_mut(), 7.5).unwrap();
        car.set_driver_killed(true).unwrap();
        let carried = car.carried_energy(&services).unwrap();
        assert_eq!(carried.zones[0].remaining, 7.5);
        assert_eq!(carried.zones[1].remaining, 32.);
        assert_eq!(carried.zones[0].flags, 0x8101);
        car.repair_incoming_car(&mut services).unwrap();
        let full = car.carried_energy(&services).unwrap();
        assert!(!full.driver_killed);
        assert!(full
            .zones
            .iter()
            .all(|z| z.flags == 0 && z.remaining == 32.));

        let mut incompatible = carried.clone();
        incompatible.zones[1].kind = DEFZONE_GLASS;
        assert!(car
            .restore_carried_energy(&mut services, &incompatible)
            .unwrap_err()
            .contains("layout"));
        assert_eq!(car.carried_energy(&services).unwrap(), full);
        incompatible.zones.pop();
        assert!(car
            .restore_carried_energy(&mut services, &incompatible)
            .unwrap_err()
            .contains("count"));
        assert_eq!(car.carried_energy(&services).unwrap(), full);

        car.restore_carried_energy(&mut services, &carried).unwrap();
        assert_eq!(car.carried_energy(&services).unwrap(), carried);
        services.with_precision(|services| {
            car.hit_by_shot(services, &mut arena, last, 2.).unwrap();
        });
        assert_eq!(
            car.carried_energy(&services).unwrap().zones[0].remaining,
            7.5
        );
        car.set_test_hit_zones(&mut services, &mut arena, &[]);
        arena.release(first).unwrap();
        arena.release(last).unwrap();
        finish(car, services);
    }
}
