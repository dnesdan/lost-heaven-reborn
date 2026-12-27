//! Hit energy on the live car. Scene contacts and part effects belong to the
//! session. The embedded vehicle and its zone allocation remain the only
//! sources of the four script energy readings.
#![forbid(unsafe_code)]

use super::*;
use crate::frame_transform::FrameKey;
use crate::model_loading::ModelArena;
use crate::native_precision::{add, div, mul, sub};
use crate::native_transform::{vector_length, vector_set_normalized};
use crate::vehicle_effects_sounds::{
    DEFZONEF_DAMAGED, DEFZONEF_HIDDEN, DEFZONE_BUMPER, DEFZONE_GLASS, VEHDAMAGEF_DEFORMED,
    VEHDAMAGEF_GEARBOX, VEHDAMAGEF_MOTOR, VEHDAMAGEF_PARTS, VEHDETAIL_DAMAGE,
};

#[cfg(test)]
#[path = "energy_hit_tests.rs"]
mod tests;
#[path = "energy_transition.rs"]
mod transition;
pub(crate) use transition::CarriedEnergy;

// mafia-re 2a0d9f5 game/vehicles/C_Vehicle.h:753-792,1629,1662-1686,1858-1862,
// game/vehicles/C_car.h:749-755. All car fields relative to its vehicle.
const DAMAGE_FLAGS: u32 = 0xf8;
const MOTOR_FLOOR: u32 = 0x1ac;
const MOTOR_POWER: u32 = 0x1b0;
const MOTOR_ABSORB: u32 = 0x1bc;
const GEARBOX_ABSORB: u32 = 0x1f4;
const STALLED: u32 = 0x5f0;
const MASS: u32 = 0x5f4;
const BODY_FULL_FORCE: u32 = 0x2044;
const BODY_MIN_FORCE: u32 = 0x2048;
const BODY_ABSORB: u32 = 0x2050;
const BODY_TAKEN: u32 = 0x2058;
const ZONE_FLAGS: u32 = 0xe;
const FULL_FORCE: u32 = 0x10;
const ABSORB: u32 = 0x24;
const DAMAGED: u8 = DEFZONEF_DAMAGED as u8;
const HIDDEN: u8 = DEFZONEF_HIDDEN as u8;

fn remaining_force(force: f32, percentage: f32) -> f32 {
    sub(force, mul(mul(percentage, 0.01), force))
}

/// A cursor into the checked, live S_DEFORM_ZONE range, never a copy of it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Zone(u32);

impl Zone {
    fn flags(self, memory: &mut VehicleFrameMemory) -> Result<u8, String> {
        memory.read_byte(self.0 + ZONE_FLAGS).map_err(zone_error)
    }

    fn set_flags(self, memory: &mut VehicleFrameMemory, flags: u8) -> Result<(), String> {
        memory
            .write_byte(self.0 + ZONE_FLAGS, flags)
            .map_err(zone_error)
    }

    pub(super) fn kind(self, memory: &mut VehicleFrameMemory) -> Result<u16, String> {
        Ok(u16::from_le_bytes([
            memory.read_byte(self.0 + KIND).map_err(zone_error)?,
            memory.read_byte(self.0 + KIND + 1).map_err(zone_error)?,
        ]))
    }

    fn frame(self, memory: &mut VehicleFrameMemory) -> Result<u32, String> {
        memory.read_word(self.0).map_err(zone_error)
    }

    pub(super) fn number(self, memory: &mut VehicleFrameMemory, field: u32) -> Result<f32, String> {
        memory
            .read_word(self.0 + field)
            .map(f32::from_bits)
            .map_err(zone_error)
    }

    fn set_energy(self, memory: &mut VehicleFrameMemory, energy: f32) -> Result<(), String> {
        memory
            .write_word(self.0 + REMAINING, energy.to_bits())
            .map_err(zone_error)
    }

    fn clamp_energy(self, memory: &mut VehicleFrameMemory) -> Result<(), String> {
        if self.number(memory, REMAINING)? < 0.0 {
            self.set_energy(memory, 0.0)?;
        }
        Ok(())
    }
}

impl CarActorState {
    pub(super) fn live_zones(&self) -> Result<impl ExactSizeIterator<Item = Zone>, String> {
        let (start, count) = self.deform_zones(LIVE_ZONES)?;
        Ok((0..count)
            .rev()
            .map(move |index| Zone(start + index * ZONE_BYTES)))
    }

    fn damage_enabled(&self) -> Result<bool, String> {
        Ok(self.detail_flags().ok_or("car detail flags unavailable")? & VEHDETAIL_DAMAGE != 0)
    }

    fn add_damage_flags(&mut self, bits: u32) -> Result<(), String> {
        self.write_vehicle_word(DAMAGE_FLAGS, self.energy_word(DAMAGE_FLAGS)? | bits)
    }

    fn energy_value(&self, field: u32) -> Result<f32, String> {
        self.energy_word(field).map(f32::from_bits)
    }

    // The host GameInit path bypasses the vehicle dynamics reset. Establish
    // the same initial damage flags as car_game_init_vehicle and car Init.
    pub(super) fn init_hit_flags(&mut self) -> Result<(), String> {
        self.write_vehicle_word(DAMAGE_FLAGS, 0)?;
        self.write_vehicle_byte(BODY_TAKEN, 0)
    }

    /// Retry resets damage, without resetting script locks or the HUD mode.
    pub(crate) fn repair_hit_energy(
        &mut self,
        services: &mut CarActorServices,
    ) -> Result<(), String> {
        self.finish_hit_step(services)?;
        self.init_vehicle_energy(services)?;
        self.write_vehicle_word(BODY.0, self.energy_word(BODY.1)?)?;
        self.write_vehicle_word(MOTOR_POWER, 1.0_f32.to_bits())?;
        self.write_vehicle_byte(STALLED, 0)
    }

    /// Host frame boundary for cars hit during the previous step. The session
    /// does not run the full C_Vehicle::Update / C_car::Update pair here.
    pub(crate) fn finish_hit_step(
        &mut self,
        services: &mut CarActorServices,
    ) -> Result<(), String> {
        let flags = self.energy_word(DAMAGE_FLAGS)?;
        if flags & VEHDAMAGEF_PARTS != 0 {
            let memory = services.memory_mut();
            for zone in self.live_zones()? {
                let old = zone.flags(memory)?;
                if old & DAMAGED != 0 {
                    zone.set_flags(memory, old & !DAMAGED)?;
                }
            }
        }
        let transient = VEHDAMAGEF_PARTS | VEHDAMAGEF_MOTOR | VEHDAMAGEF_GEARBOX;
        self.write_vehicle_word(DAMAGE_FLAGS, flags & !transient)?;
        self.write_vehicle_byte(BODY_TAKEN, 0)
    }

    // GAME 0x42383a-0x4238a1. The energy store precedes both flag stores
    // and the subsequent reread for the zero floor.
    fn projectile_zone(
        &mut self,
        memory: &mut VehicleFrameMemory,
        zone: Zone,
        power: f32,
    ) -> Result<(), String> {
        let loss = remaining_force(power, zone.number(memory, ABSORB)?);
        let remaining = sub(zone.number(memory, REMAINING)?, loss);
        zone.set_energy(memory, remaining)?;
        self.add_damage_flags(VEHDAMAGEF_PARTS)?;
        let flags = zone.flags(memory)?;
        zone.set_flags(memory, flags | DAMAGED)?;
        zone.clamp_energy(memory)
    }

    /// mafia-re 2a0d9f5 game/vehicles/C_car.cpp:2355-2376,2418-2419.
    /// A shot spends part energy only. Repeated bullets in one step count.
    pub(crate) fn hit_by_shot(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
        mesh: FrameKey,
        power: f32,
    ) -> Result<bool, String> {
        if !self.damage_enabled()? {
            return Ok(false);
        }
        let frame = services
            .init_backend(arena, None)
            .frame_address(mesh)
            .map_err(|error| format!("shot frame: {error:?}"))?;
        let memory = services.memory_mut();
        for zone in self.live_zones()? {
            if zone.flags(memory)? & HIDDEN == 0 && zone.frame(memory)? == frame {
                self.projectile_zone(memory, zone, power)?;
                break;
            }
        }
        self.write_vehicle_byte(super::super::WAKE_REQUEST, 1)?;
        Ok(true)
    }

    fn impact_energy(&mut self, force: f32) -> Result<(), String> {
        let net = remaining_force(force, self.energy_value(BODY_ABSORB)?);
        let loss = mul(
            div(net, self.energy_value(BODY_FULL_FORCE)?),
            self.energy_value(BODY.1)?,
        );
        let left = sub(self.energy_value(BODY.0)?, loss);
        self.write_vehicle_word(BODY.0, left.to_bits())?;
        if left < 0.0 {
            self.write_vehicle_word(BODY.0, 0)?;
        }
        self.write_vehicle_byte(BODY_TAKEN, 1)
    }

    /// Forced deformation bypasses the zone minimum. Only vertices reached
    /// by the blow can spend a zone's energy. A bumper attenuates subsequent
    /// rows, even if it already paid for this step's first deformation.
    /// mafia-re 2a0d9f5 game/vehicles/C_car.cpp:2480-2502 and
    /// game/vehicles/C_Vehicle_effects.cpp:382-391,501-532. GAME 0x424407,
    /// 0x4245da, 0x4d5835, 0x4d5fd6, 0x4d6076.
    pub(crate) fn hit_by_stroke(
        &mut self,
        services: &mut CarActorServices,
        arena: &mut ModelArena,
        power: f32,
        mut contact: impl FnMut(&mut ModelArena, FrameKey) -> Result<bool, String>,
    ) -> Result<(), String> {
        let mut force = mul(power, 350.0);
        let mut zones = self.live_zones()?;
        while let Some(zone) = zones.next() {
            let memory = services.memory_mut();
            if zone.flags(memory)? & HIDDEN != 0 {
                continue;
            }
            let net = remaining_force(force, zone.number(memory, ABSORB)?);
            let full = zone.number(memory, FULL_FORCE)?;
            // GAME 0x4d58a0 reaches the matching original mesh only for
            // an admitted row. The reverse cursor leaves its index in len.
            if zones.len() >= self.deform_zones(ORIGINAL_ZONES)?.1 as usize {
                return Err("unpaired vehicle deform zone on stroke".into());
            }
            let frame = zone.frame(memory)?;
            let mesh = services
                .init_backend(arena, None)
                .frame_key(frame)
                .map_err(|error| format!("stroke zone frame: {error:?}"))?;
            if !contact(arena, mesh)? {
                continue;
            }
            let memory = services.memory_mut();
            if zone.kind(memory)? == DEFZONE_BUMPER {
                force = net;
            }
            self.add_damage_flags(VEHDAMAGEF_DEFORMED)?;
            let flags = zone.flags(memory)?;
            if flags & DAMAGED == 0 {
                let loss = mul(div(net, full), zone.number(memory, MAXIMUM)?);
                let left = sub(zone.number(memory, REMAINING)?, loss);
                zone.set_energy(memory, left)?;
                zone.clamp_energy(memory)?;
            }
            zone.set_flags(memory, flags | DAMAGED)?;
            self.add_damage_flags(VEHDAMAGEF_PARTS)?;
        }
        if self.damage_enabled()?
            && self
                .known_vehicle_range(BODY_TAKEN as usize, 1)
                .ok_or("car impact latch unavailable")?[0]
                == 0
        {
            self.impact_energy(mul(self.energy_value(MASS)?, 4.0))?;
        }
        self.write_vehicle_byte(super::super::WAKE_REQUEST, 1)
    }

    /// mafia-re 2a0d9f5 game/vehicles/C_car.cpp:2933-2945. Host contact speed
    /// supplies the power, independently of the vehicle escape timer.
    pub(crate) fn hit_by_collision(&mut self, power: f32) -> Result<(), String> {
        let impact = mul(self.energy_value(MASS)?, power);
        if impact > self.energy_value(BODY_MIN_FORCE)? {
            self.impact_energy(impact)?;
        }
        self.write_vehicle_word(
            DAMAGE_FLAGS,
            self.energy_word(DAMAGE_FLAGS)? & !VEHDAMAGEF_DEFORMED,
        )
    }

    fn burn_component(
        &mut self,
        field: u32,
        absorb: u32,
        power: f32,
        floor: f32,
    ) -> Result<f32, String> {
        let loss = remaining_force(power, self.energy_value(absorb)?);
        let left = sub(self.energy_value(field)?, loss);
        let left = if left < floor { 0.0 } else { left };
        self.write_vehicle_word(field, left.to_bits())?;
        Ok(left)
    }

    /// mafia-re 2a0d9f5 game/vehicles/C_car.cpp:2503-2514. GAME 0x42464d.
    pub(crate) fn hit_by_fire(&mut self, power: f32) -> Result<bool, String> {
        if !self.damage_enabled()? {
            return Ok(false);
        }
        self.burn_component(MOTOR.0, MOTOR_ABSORB, power, 0.1)?;
        self.burn_component(BODY.0, BODY_ABSORB, power, 0.1)?;
        Ok(true)
    }

    /// mafia-re 2a0d9f5 game/vehicles/C_car.cpp:2443-2478. GAME 0x424032,
    /// 0x424131, 0x424213. Glass and the global impact are outside the
    /// motor/gearbox detail gate. Magnitude associates the x,z lanes first.
    pub(crate) fn hit_by_blast(
        &mut self,
        services: &mut CarActorServices,
        delta: [f32; 3],
        power: f32,
    ) -> Result<(), String> {
        let [x, y, z] = delta;
        let length = vector_length([x, z, y]);
        let direction = if length == 0.0 {
            vector_set_normalized(delta)
        } else {
            let scale = div(1.0, length);
            delta.map(|v| mul(v, scale))
        };
        let impulse_scale = mul(power, 18.0);
        let impulse = direction.map(|v| mul(v, impulse_scale));
        let memory = services.memory_mut();
        for zone in self.live_zones()? {
            if zone.flags(memory)? & HIDDEN == 0 && zone.kind(memory)? == DEFZONE_GLASS {
                self.projectile_zone(memory, zone, power)?;
            }
        }
        if self.damage_enabled()? {
            let energy = self.burn_component(MOTOR.0, MOTOR_ABSORB, power, 0.0)?;
            let fraction = div(energy, self.energy_value(MOTOR.1)?);
            self.add_damage_flags(VEHDAMAGEF_MOTOR)?;
            let floor = self.energy_value(MOTOR_FLOOR)?;
            let factor = add(mul(fraction, sub(1.0, floor)), floor);
            self.write_vehicle_word(MOTOR_POWER, factor.to_bits())?;
            if energy <= 0.0 {
                self.write_vehicle_byte(STALLED, 1)?;
            }
            self.burn_component(GEARBOX.0, GEARBOX_ABSORB, power, 0.0)?;
            self.add_damage_flags(VEHDAMAGEF_GEARBOX)?;
        }
        let [x, y, z] = impulse;
        self.impact_energy(mul(vector_length([x, z, y]), 10.0))?;
        self.write_vehicle_byte(super::super::WAKE_REQUEST, 1)
    }
}
