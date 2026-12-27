//! Chase controls on the live car. Only this compatibility boundary knows
//! the offsets relative to the embedded C_Vehicle.
#![forbid(unsafe_code)]

use super::level_table_host::LEVEL_TABLE_RECORD_BYTES;
use super::CarActorState;
use crate::native_transform::SMatrix;

#[path = "placement.rs"]
mod placement;

// mafia-re 2a0d9f5 game/vehicles/C_car.h:719-723,783-785,843-845,912-915
// and game/vehicles/C_Vehicle.h:1620,1695,1732-1734,1760-1763,1806-1809,
// 1818-1819,1858,1880,1968-1973,2057-2072.
const AXIS: u32 = 0x2088;
const MAX_CUT_TIME: u32 = 0x2090;
const ACTUAL_LEVEL: usize = 0x213c;
const LEVELS_BEGIN: usize = 0x2144;
const LEVELS_END: usize = 0x2148;
const HANDBRAKE_LOCK: u32 = 0xbc;
const HAS_DRIVER: u32 = 0x2c0;
const VEHICLE_POS: usize = 0x398;
const HORN: u32 = 0x430;
const SIREN: u32 = 0x431;
const AUTO_GEARING: u32 = 0x4cc;
const FORWARD_APPLIED: usize = 0x540;
const REVERSE_APPLIED: usize = 0x544;
const ENGINE_STALLED: u32 = 0x5f0;
const ENGINE_STARTING: u32 = 0x638;
const START_TIMER: u32 = 0xc20;
const ENGINE_ON: u32 = 0xc2c;

// mafia-re 2a0d9f5 game/vehicles/C_Vehicle.h:1718-1724,1732-1734,
// 1750-1756,1835-1836,1977-1981,2001-2010. The host driver keeps the
// model origin, world centre of mass and velocity projections distinct.
const MODEL_POS: u32 = 0x320;
const VELOCITY_DIR: u32 = 0x358;
const CENTER_OF_MASS: usize = 0x3f8;
const SPEED: u32 = 0x59c;
const MODEL_DIR: u32 = 0xc3c;
const MODEL_RIGHT: u32 = 0xc48;
const MODEL_UP: u32 = 0xc54;
const MODEL_MATRIX: u32 = 0xce8;
const INV_MODEL_MATRIX: u32 = 0xd28;
const MODEL_ROT_MATRIX: u32 = 0xd68;
const INV_MODEL_ROT_MATRIX: u32 = 0xda8;
const VELOCITY: u32 = 0x1f90;

impl CarActorState {
    fn write_drive_floats(&mut self, offset: u32, values: &[f32]) -> Result<(), String> {
        for (index, value) in values.iter().enumerate() {
            self.write_vehicle_word(offset + index as u32 * 4, value.to_bits())?;
        }
        Ok(())
    }

    pub(crate) fn set_drive_motion(
        &mut self,
        speed: f32,
        direction: [f32; 3],
    ) -> Result<(), String> {
        let heading = if speed == 0.0 {
            [0.0; 3]
        } else {
            direction.map(|v| v * speed.signum())
        };
        self.write_drive_floats(VELOCITY_DIR, &heading)?;
        self.write_drive_floats(VELOCITY, &direction.map(|v| v * speed))?;
        self.write_vehicle_word(SPEED, speed.abs().to_bits())?;
        self.set_script_speed_mps(speed);
        Ok(())
    }

    /// A host driver that relinquishes motion has no subsequent physics
    /// step to integrate its last brake request or release the throttle.
    pub(crate) fn stop_drive_motion(&mut self) -> Result<(), String> {
        self.publish_drive_power(0.0)?;
        self.set_drive_motion(0.0, [0.0; 3])
    }

    /// Publish the live host drivetrain's signed applied pedal. Both
    /// channels belong to one car, even across a direction change.
    /// mafia-re 2a0d9f5 game/vehicles/C_Vehicle.h:1433-1440,1818-1819.
    pub(crate) fn publish_drive_power(&mut self, applied: f32) -> Result<(), String> {
        let (forward, reverse) = if applied < 0.0 {
            (0.0, -applied)
        } else {
            (applied, 0.0)
        };
        self.write_vehicle_word(FORWARD_APPLIED as u32, forward.to_bits())?;
        self.write_vehicle_word(REVERSE_APPLIED as u32, reverse.to_bits())
    }

    /// Player and traffic motion can publish a new frame without having
    /// run a native vehicle step. Project their live centre for pursuit.
    pub(crate) fn drive_position_at(&self, matrix: &SMatrix) -> Result<[f32; 3], String> {
        let com = self
            .known_vehicle_vec3(CENTER_OF_MASS)
            .ok_or("missing vehicle centre of mass")?;
        matrix
            .try_transform_point(com)
            .map_err(|e| format!("chase centre of mass: {e:?}"))
    }

    pub(crate) fn set_drive_pose(
        &mut self,
        matrix: &SMatrix,
        direction: [f32; 3],
        speed: f32,
    ) -> Result<(), String> {
        let world_pos = self.drive_position_at(matrix)?;
        let (mut inverse, valid) = matrix
            .inverse()
            .map_err(|e| format!("chase matrix inverse: {e:?}"))?;
        if !valid {
            return Err("singular chase model transform".into());
        }
        let mut rotation = *matrix;
        self.write_drive_floats(MODEL_MATRIX, &matrix.elements)?;
        self.write_drive_floats(INV_MODEL_MATRIX, &inverse.elements)?;
        rotation.elements[12..15].fill(0.0);
        inverse.elements[12..15].fill(0.0);
        self.write_drive_floats(MODEL_ROT_MATRIX, &rotation.elements)?;
        self.write_drive_floats(INV_MODEL_ROT_MATRIX, &inverse.elements)?;
        self.write_drive_floats(MODEL_RIGHT, &matrix.elements[0..3])?;
        self.write_drive_floats(MODEL_UP, &matrix.elements[4..7])?;
        self.write_drive_floats(MODEL_DIR, &matrix.elements[8..11])?;
        self.write_drive_floats(MODEL_POS, &matrix.elements[12..15])?;
        self.write_drive_floats(VEHICLE_POS as u32, &world_pos)?;
        self.set_drive_motion(speed, direction)
    }

    pub(crate) fn set_drive_axis(&mut self, axis: u32) -> Result<(), String> {
        self.write_vehicle_word(AXIS, axis)
    }

    pub(crate) fn set_drive_max_cut_time(&mut self, seconds: f32) -> Result<(), String> {
        self.write_vehicle_word(MAX_CUT_TIME, seconds.to_bits())
    }

    pub(crate) fn drive_level_count(&self) -> Result<i32, String> {
        let start = self
            .known_vehicle_word(LEVELS_BEGIN)
            .ok_or("car tuning start unavailable")?;
        let end = self
            .known_vehicle_word(LEVELS_END)
            .ok_or("car tuning end unavailable")?;
        let bytes = end
            .checked_sub(start)
            .filter(|n| n.is_multiple_of(LEVEL_TABLE_RECORD_BYTES))
            .ok_or("invalid car tuning extent")?;
        Ok((bytes / LEVEL_TABLE_RECORD_BYTES) as i32)
    }

    pub(crate) fn drive_level(&self) -> Result<i32, String> {
        self.known_vehicle_word(ACTUAL_LEVEL)
            .map(|v| v as i32)
            .ok_or_else(|| "car tuning level unavailable".into())
    }

    pub(crate) fn set_drive_handbrake_lock(&mut self, locked: bool) -> Result<(), String> {
        self.write_vehicle_byte(HANDBRAKE_LOCK, u8::from(locked))
    }

    pub(crate) fn set_drive_horn(&mut self, on: bool) -> Result<(), String> {
        self.write_vehicle_byte(HORN, u8::from(on))
    }

    /// mafia-re 2a0d9f5 game/vehicles/C_Vehicle.h:1760-1763,2077-2080.
    pub(crate) fn set_police_siren(&mut self, on: bool) -> Result<(), String> {
        self.write_vehicle_byte(SIREN, u8::from(on))
    }

    #[cfg(test)]
    pub(crate) fn police_siren_on(&self) -> bool {
        self.known_vehicle_range(SIREN as usize, 1).unwrap()[0] != 0
    }

    pub(crate) fn set_drive_auto_gearing(&mut self, on: bool) -> Result<(), String> {
        self.write_vehicle_byte(AUTO_GEARING, u8::from(on))
    }

    /// mafia-re 2a0d9f5 game/vehicles/C_car.cpp:746-751.
    pub(crate) fn set_drive_has_driver(&mut self, has_driver: bool) -> Result<(), String> {
        self.write_vehicle_byte(HAS_DRIVER, u8::from(has_driver))
    }

    /// Only the immediate start used by both AddCar calls. No sound path.
    /// mafia-re 2a0d9f5 game/vehicles/C_Vehicle.cpp:4138-4149.
    /// Store order follows Game.exe RVAs 0xcb5c2-0xcb5e4.
    pub(crate) fn start_drive_engine(&mut self) -> Result<(), String> {
        self.write_vehicle_word(START_TIMER, 5000.0f32.to_bits())?;
        self.write_vehicle_byte(ENGINE_STALLED, 0)?;
        self.write_vehicle_byte(ENGINE_ON, 1)?;
        self.write_vehicle_byte(ENGINE_STARTING, 1)?;
        self.write_vehicle_word(START_TIMER, 0)
    }

    /// Immediate engine stop on a dead car. No sound or delayed restart.
    /// mafia-re 2a0d9f5 game/vehicles/C_car.cpp:1309-1311 and
    /// game/vehicles/C_Vehicle.cpp:4138-4157.
    pub(crate) fn disable_drive(&mut self) -> Result<(), String> {
        self.write_vehicle_word(START_TIMER, 5000.0f32.to_bits())?;
        self.write_vehicle_byte(ENGINE_ON, 0)?;
        self.write_vehicle_byte(ENGINE_STARTING, 0)?;
        self.write_vehicle_byte(ENGINE_STALLED, 0)?;
        self.stop_drive_motion()
    }

    pub(crate) fn drive_engine_on(&self) -> Result<bool, String> {
        self.known_vehicle_range(ENGINE_ON as usize, 1)
            .map(|bytes| bytes[0] != 0)
            .ok_or_else(|| "vehicle engine state unavailable".into())
    }

    pub(crate) fn drive_position(&self) -> Result<[f32; 3], String> {
        self.known_vehicle_vec3(VEHICLE_POS)
            .filter(|pos| pos.iter().all(|n| n.is_finite()))
            .ok_or_else(|| "vehicle position unavailable".into())
    }

    /// IsPowerApplied reads applied throttle, independent of speed and
    /// current pedal requests. mafia-re 2a0d9f5 game/vehicles/C_Vehicle.h:1433-1440.
    pub(crate) fn drive_power_applied(&self) -> Result<bool, String> {
        for field in [FORWARD_APPLIED, REVERSE_APPLIED] {
            let bits = self
                .known_vehicle_word(field)
                .ok_or("applied vehicle throttle unavailable")?;
            if f32::from_bits(bits) != 0.0 {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn drive_controls(
        &mut self,
    ) -> Result<crate::vehicle_controls::VehicleControlState<&mut [u8]>, String> {
        let vehicle = self.vehicle_state_mut().ok_or("missing vehicle controls")?;
        vehicle
            .known_bytes()
            .ok_or("vehicle controls require initialized storage")?;
        Ok(vehicle.controls())
    }

    pub(crate) fn set_drive_power(&mut self, power: f32, primary: bool) -> Result<(), String> {
        self.drive_controls()?
            .set_power(power, primary)
            .map_err(|e| format!("chase throttle: {e:?}"))?;
        Ok(())
    }

    pub(crate) fn set_drive_brake(&mut self, brake: f32) -> Result<(), String> {
        self.drive_controls()?
            .set_brake(brake)
            .map_err(|e| format!("chase brake: {e:?}"))?;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn test_applied_throttles(&self) -> [f32; 2] {
        [FORWARD_APPLIED, REVERSE_APPLIED]
            .map(|field| f32::from_bits(self.known_vehicle_word(field).unwrap()))
    }

    #[cfg(test)]
    pub(crate) fn set_test_analog_brake(&mut self) {
        // The synthetic sedan has no vehicles.bin ramp calibration.
        // Use the analog brake channel (C_Vehicle.h:1795-1800).
        self.write_vehicle_byte(0x4aa, 1).unwrap();
    }

    #[cfg(test)]
    pub(crate) fn script_drive_state(&self) -> (u32, bool, bool, f32) {
        (
            self.known_vehicle_word(AXIS as usize).unwrap(),
            self.known_vehicle_range(HANDBRAKE_LOCK as usize, 1)
                .unwrap()[0]
                != 0,
            self.known_vehicle_range(HAS_DRIVER as usize, 1).unwrap()[0] != 0,
            f32::from_bits(self.known_vehicle_word(MAX_CUT_TIME as usize).unwrap()),
        )
    }
}
