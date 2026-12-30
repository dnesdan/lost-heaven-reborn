//! Canonical typed views over `C_Vehicle` (`0x0000..0x2194`, embedded at
//! `C_car + 0x70`) and heap-allocated `S_wheel` (`0x00..0x124`) records.
//!
//! All verified byte offsets (`mafia-re/game/vehicles/C_Vehicle.h`,
//! `game/vehicles/C_car.h`, and pinned PC `Game.exe`) live privately inside
//! this module so gameplay, audio, calm-settling, and usability consumers
//! access vehicle state through zero-cost typed wrappers rather than duplicated
//! hex literals.
#![forbid(unsafe_code)]

use crate::car_actor::CarActorState;
use crate::native_transform::SMatrix;
use crate::vehicle_frame_backend::{VehicleFrameMemory, VehicleMemoryError};
use crate::vehicle_init::{VehicleInitBackend, VehicleInitState};

/// Minimum allocation span (bytes) for an `S_wheel` record covering through `flags` (`+0x120..+0x124`).
pub const WHEEL_RECORD_BYTES: u32 = 0x124;

// ---------------------------------------------------------------------------
// Private `C_Vehicle` byte offsets (relative to embedded `vehicle = car + 0x70`)
// ---------------------------------------------------------------------------

// Axle & geometry
const OFF_FRONT_AXLE_POS: usize = 0x4c;
const OFF_REAR_AXLE_POS: usize = 0x58;
const OFF_VEHICLE_SIZE: usize = 0x158;
const OFF_VEHICLE_SIZE_SECOND: usize = 0x164;
const OFF_PIVOT_POS: usize = 0x170;
const OFF_PIVOT_POS_SECOND: usize = 0x17c;
const OFF_BOX_MIN: usize = 0x364;
const OFF_BOX_MAX: usize = 0x370;
const OFF_CENTER_OF_MASS: usize = 0x3f8;

// Damage, flags & powertrain health
const OFF_DAMAGE_FLAGS: usize = 0xf8;
const OFF_VEHICLE_FLAGS: usize = 0x1a4;
const OFF_MOTOR_DAMAGE: usize = 0x1b4;
const OFF_GEARBOX_DAMAGE: usize = 0x1ec;

// Pose, kinematics & wake state
const OFF_MODEL_POS: usize = 0x320;
const OFF_VELOCITY_DIR: usize = 0x358;
const OFF_WORLD_POS: usize = 0x398;
const OFF_ANGULAR_VELOCITY: usize = 0x420;
const OFF_MODEL_DIR: usize = 0xc3c;
const OFF_MODEL_RIGHT: usize = 0xc48;
const OFF_MODEL_UP: usize = 0xc54;
const OFF_WAKE_REQUEST: usize = 0xc60;
const OFF_MODEL_MATRIX: usize = 0xce8;
const OFF_INV_MODEL_MATRIX: usize = 0xd28;
const OFF_MODEL_ROT_MATRIX: usize = 0xd68;
const OFF_INV_MODEL_ROT_MATRIX: usize = 0xda8;
const OFF_VELOCITY: usize = 0x1f90;

// Engine & 4-point torque curve
const OFF_ENGINE_INERTIA: usize = 0x41c;
const OFF_MOMENT_AT_IDLE: usize = 0x474;
const OFF_MOMENT_PEAK: usize = 0x478;
const OFF_MOMENT_AT_POWER: usize = 0x47c;
const OFF_MOMENT_AT_MAX: usize = 0x480;
const OFF_PEAK_START_ROT: usize = 0x484;
const OFF_PEAK_END_ROT: usize = 0x488;
const OFF_POWER_ROT: usize = 0x48c;
const OFF_MOTOR_ROT: usize = 0x548;
const OFF_ENGINE_BRAKING: usize = 0x5bc;
const OFF_CLUTCH: usize = 0x5dc;
const OFF_MIN_ROTATIONS: usize = 0x5ec;
const OFF_MAX_ROTATIONS: usize = 0x1f9c;

// Gearbox & speed
const OFF_TOP_GEAR_SPEED: usize = 0x388;
const OFF_MAX_SPEED: usize = 0x468;
const OFF_UPSHIFT_ROT: usize = 0x4d4;
const OFF_DOWNSHIFT_ROT: usize = 0x504;
const OFF_CURRENT_GEAR: usize = 0x55c;
const OFF_WANTED_GEAR: usize = 0x560;
const OFF_NUM_GEARS: usize = 0x568;
const OFF_REVERSE_GEAR_RATIO: usize = 0x56c;
const OFF_GEAR_RATIOS: usize = 0x570;
const OFF_SPEED: usize = 0x59c;

const MAX_GEAR_RATIO_INDEX: usize = 10;
const SHIFT_ROT_TABLE_LEN: usize = 12;

// Brakes, aero, mass & steering
const OFF_BRAKE_FORCE_MAX: usize = 0x148;
const OFF_HANDBRAKE_FORCE: usize = 0x3b0;
const OFF_BRAKE_FORCE: usize = 0x3c4;
const OFF_DRAG_COEF: usize = 0x538;
const OFF_DRAG_AREA: usize = 0x53c;
const OFF_MASS: usize = 0x5f4;
const OFF_EMPTY_MASS: usize = 0x5f8;
const OFF_STEER_MAX_SLOW: usize = 0x608;
const OFF_STEER_MAX_FAST: usize = 0x60c;
const OFF_STEER_SPEED_SLOW: usize = 0x614;
const OFF_STEER_BACK_SPEED_SLOW: usize = 0x618;
const OFF_STEER_ANGLE: usize = 0x628;

// Wheels, fuel & usability
const OFF_WHEEL_COUNT: usize = 0x4c4;
const OFF_DRIVE_WHEEL_CIRCUMFERENCE: usize = 0x5ac;
const OFF_DRIVE_WHEEL_RADIUS: usize = 0x5b0;
const OFF_TANK_FUEL: usize = 0xc30;
const OFF_WHEEL_ORDER_PTR: usize = 0xc38;
const OFF_TANK_CAPACITY: usize = 0x1fa0;
const OFF_DRIVER_KILLED: usize = 0x20c1;

// Car-tail fields relative to embedded `vehicle = car + 0x70`
const OFF_CAR_ACTUAL_LEVEL: usize = 0x213c; // car + 0x21ac
const OFF_CAR_V_LEVELS_BEGIN: usize = 0x2144; // car + 0x21b4
const OFF_CAR_V_LEVELS_END: usize = 0x2148; // car + 0x21b8
const OFF_CAR_SEAT_OBJECTS: usize = 0x2150; // car + 0x21c0
const OFF_CAR_ENTER_PROTECT: usize = 0x2154; // car + 0x21c4

// ---------------------------------------------------------------------------
// Private `S_wheel` byte offsets (in `VehicleFrameMemory`)
// ---------------------------------------------------------------------------

const WHEEL_OFF_FRAME_PTR: u32 = 0x04;
const WHEEL_OFF_PARENT_PTR: u32 = 0x08;
const WHEEL_OFF_CAM_OFFSET: u32 = 0x0c;
const WHEEL_OFF_LOCAL_POS: u32 = 0x10;
const WHEEL_OFF_CONTACT_POS: u32 = 0x28;
const WHEEL_OFF_GROUND_NORMAL: u32 = 0x40;
const WHEEL_OFF_SPRING_STIFFNESS: u32 = 0x88;
const WHEEL_OFF_SPRING_LENGTH: u32 = 0x8c;
const WHEEL_OFF_SPRING_FORCE: u32 = 0x90;
const WHEEL_OFF_COMPRESSION: u32 = 0x94;
const WHEEL_OFF_DAMPING_EXTEND: u32 = 0x98;
const WHEEL_OFF_DAMPING_COMPRESS: u32 = 0x9c;
const WHEEL_OFF_SURFACE_MATERIAL: u32 = 0xb4;
const WHEEL_OFF_RADIUS: u32 = 0x10c;
const WHEEL_OFF_STEER_ANGLE: u32 = 0x110;
const WHEEL_OFF_FLAGS: u32 = 0x120;

/// Crate-internal offset re-exports strictly for unmigrated child module
/// `car_actor/placement_wheels.rs` (`use super::*;`). Do not use in new code.
pub(crate) mod placement_compat {
    pub(crate) const WHEEL_FRAME: u32 = super::WHEEL_OFF_FRAME_PTR;
    pub(crate) const RADIUS: u32 = super::WHEEL_OFF_RADIUS;
    pub(crate) const FLAGS: u32 = super::WHEEL_OFF_FLAGS;
    #[cfg(test)]
    pub(crate) const WHEEL_COUNT: usize = super::OFF_WHEEL_COUNT;
    #[cfg(test)]
    pub(crate) const WHEEL_ORDER: usize = super::OFF_WHEEL_ORDER_PTR;
}

// ---------------------------------------------------------------------------
// `VehicleView<'a>`
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
enum VehicleReadBacking<'a> {
    State(&'a VehicleInitState),
    Slice(&'a [u8]),
    Empty,
}

/// Zero-cost typed read-only view over canonical `C_Vehicle` storage
/// (`0x0000..0x2194`, embedded at `C_car + 0x70`).
///
/// Reads from [`CarActorState`] / [`VehicleInitState`] enforce per-byte
/// initialization validity (`known_range`), returning `None` for any field that
/// is uninitialized or unconstructed. Reads from `&[u8]` return `None` only
/// when the field lies outside the slice bounds.
#[derive(Clone, Copy, Debug)]
pub struct VehicleView<'a> {
    backing: VehicleReadBacking<'a>,
}

impl<'a> VehicleView<'a> {
    /// Construct a typed view borrowing a [`CarActorState`]'s embedded vehicle.
    pub fn from_car(car: &'a CarActorState) -> Self {
        match car.vehicle_state() {
            Some(state) => Self {
                backing: VehicleReadBacking::State(state),
            },
            None => Self {
                backing: VehicleReadBacking::Empty,
            },
        }
    }

    /// Construct a typed view borrowing a [`VehicleInitState`] directly.
    pub fn from_vehicle_state(state: &'a VehicleInitState) -> Self {
        Self {
            backing: VehicleReadBacking::State(state),
        }
    }

    /// Construct a typed view borrowing raw `C_Vehicle` storage bytes.
    pub fn from_bytes(bytes: &'a [u8]) -> Self {
        Self {
            backing: VehicleReadBacking::Slice(bytes),
        }
    }

    /// Returns `true` when underlying vehicle storage is present.
    pub fn is_present(&self) -> bool {
        !matches!(self.backing, VehicleReadBacking::Empty)
    }

    fn range(&self, offset: usize, width: usize) -> Option<&'a [u8]> {
        match self.backing {
            VehicleReadBacking::State(state) => state.known_range(offset, width),
            VehicleReadBacking::Slice(bytes) => {
                let end = offset.checked_add(width)?;
                bytes.get(offset..end)
            }
            VehicleReadBacking::Empty => None,
        }
    }

    fn read_u8(&self, offset: usize) -> Option<u8> {
        Some(self.range(offset, 1)?[0])
    }

    fn read_u32(&self, offset: usize) -> Option<u32> {
        let bytes = self.range(offset, 4)?;
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_i32(&self, offset: usize) -> Option<i32> {
        self.read_u32(offset).map(|w| w as i32)
    }

    fn read_f32(&self, offset: usize) -> Option<f32> {
        self.read_u32(offset).map(f32::from_bits)
    }

    fn read_vec3(&self, offset: usize) -> Option<[f32; 3]> {
        let bytes = self.range(offset, 12)?;
        Some([
            f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            f32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
            f32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]),
        ])
    }

    // -- Axle & geometry ----------------------------------------------------

    pub fn front_axle_pos(&self) -> Option<[f32; 3]> {
        self.read_vec3(OFF_FRONT_AXLE_POS)
    }

    pub fn rear_axle_pos(&self) -> Option<[f32; 3]> {
        self.read_vec3(OFF_REAR_AXLE_POS)
    }

    pub fn vehicle_size(&self) -> Option<[f32; 3]> {
        self.read_vec3(OFF_VEHICLE_SIZE)
    }

    pub fn vehicle_size_alt(&self, second: bool) -> Option<[f32; 3]> {
        self.read_vec3(if second {
            OFF_VEHICLE_SIZE_SECOND
        } else {
            OFF_VEHICLE_SIZE
        })
    }

    pub fn pivot_pos(&self, second: bool) -> Option<[f32; 3]> {
        self.read_vec3(if second {
            OFF_PIVOT_POS_SECOND
        } else {
            OFF_PIVOT_POS
        })
    }

    pub fn box_min(&self) -> Option<[f32; 3]> {
        self.read_vec3(OFF_BOX_MIN)
    }

    pub fn box_max(&self) -> Option<[f32; 3]> {
        self.read_vec3(OFF_BOX_MAX)
    }

    pub fn center_of_mass(&self) -> Option<[f32; 3]> {
        self.read_vec3(OFF_CENTER_OF_MASS)
    }

    // -- Engine & 4-point torque curve --------------------------------------

    pub fn engine_inertia(&self) -> Option<f32> {
        self.read_f32(OFF_ENGINE_INERTIA)
    }

    pub fn moment_at_idle(&self) -> Option<f32> {
        self.read_f32(OFF_MOMENT_AT_IDLE)
    }

    pub fn moment_peak(&self) -> Option<f32> {
        self.read_f32(OFF_MOMENT_PEAK)
    }

    pub fn moment_at_power(&self) -> Option<f32> {
        self.read_f32(OFF_MOMENT_AT_POWER)
    }

    pub fn moment_at_max(&self) -> Option<f32> {
        self.read_f32(OFF_MOMENT_AT_MAX)
    }

    pub fn peak_start_rot(&self) -> Option<f32> {
        self.read_f32(OFF_PEAK_START_ROT)
    }

    pub fn peak_end_rot(&self) -> Option<f32> {
        self.read_f32(OFF_PEAK_END_ROT)
    }

    pub fn power_rot(&self) -> Option<f32> {
        self.read_f32(OFF_POWER_ROT)
    }

    pub fn min_rotations(&self) -> Option<f32> {
        self.read_f32(OFF_MIN_ROTATIONS)
    }

    pub fn max_rotations(&self) -> Option<f32> {
        self.read_f32(OFF_MAX_ROTATIONS)
    }

    pub fn engine_braking(&self) -> Option<f32> {
        self.read_f32(OFF_ENGINE_BRAKING)
    }

    pub fn motor_damage(&self) -> Option<f32> {
        self.read_f32(OFF_MOTOR_DAMAGE)
    }

    pub fn motor_rot(&self) -> Option<f32> {
        self.read_f32(OFF_MOTOR_ROT)
    }

    pub fn clutch(&self) -> Option<f32> {
        self.read_f32(OFF_CLUTCH)
    }

    // -- Gearbox & speed ----------------------------------------------------

    pub fn num_gears(&self) -> Option<i32> {
        self.read_i32(OFF_NUM_GEARS)
    }

    pub fn reverse_gear_ratio(&self) -> Option<f32> {
        self.read_f32(OFF_REVERSE_GEAR_RATIO)
    }

    /// Reads `C_Vehicle::gear_ratios[gear]` (`0` = neutral, `1..=10` = forward gears).
    pub fn gear_ratio(&self, gear: usize) -> Option<f32> {
        if gear > MAX_GEAR_RATIO_INDEX {
            return None;
        }
        self.read_f32(OFF_GEAR_RATIOS + gear * 4)
    }

    /// Reads `C_Vehicle::upshift_rotations[gear]` (rev/s).
    pub fn upshift_rot(&self, gear: usize) -> Option<f32> {
        if gear >= SHIFT_ROT_TABLE_LEN {
            return None;
        }
        self.read_f32(OFF_UPSHIFT_ROT + gear * 4)
    }

    /// Reads `C_Vehicle::downshift_rotations[gear]` (rev/s).
    pub fn downshift_rot(&self, gear: usize) -> Option<f32> {
        if gear >= SHIFT_ROT_TABLE_LEN {
            return None;
        }
        self.read_f32(OFF_DOWNSHIFT_ROT + gear * 4)
    }

    pub fn current_gear(&self) -> Option<i32> {
        self.read_i32(OFF_CURRENT_GEAR)
    }

    pub fn wanted_gear(&self) -> Option<i32> {
        self.read_i32(OFF_WANTED_GEAR)
    }

    pub fn gearbox_damage(&self) -> Option<f32> {
        self.read_f32(OFF_GEARBOX_DAMAGE)
    }

    pub fn top_gear_speed(&self) -> Option<f32> {
        self.read_f32(OFF_TOP_GEAR_SPEED)
    }

    pub fn max_speed(&self) -> Option<f32> {
        self.read_f32(OFF_MAX_SPEED)
    }

    pub fn speed(&self) -> Option<f32> {
        self.read_f32(OFF_SPEED)
    }

    // -- Brakes, aero, mass & steering --------------------------------------

    pub fn brake_force(&self) -> Option<f32> {
        self.read_f32(OFF_BRAKE_FORCE)
    }

    pub fn brake_force_max(&self) -> Option<f32> {
        self.read_f32(OFF_BRAKE_FORCE_MAX)
    }

    pub fn handbrake_force(&self) -> Option<f32> {
        self.read_f32(OFF_HANDBRAKE_FORCE)
    }

    pub fn drag_coef(&self) -> Option<f32> {
        self.read_f32(OFF_DRAG_COEF)
    }

    pub fn drag_area(&self) -> Option<f32> {
        self.read_f32(OFF_DRAG_AREA)
    }

    pub fn mass(&self) -> Option<f32> {
        self.read_f32(OFF_MASS)
    }

    pub fn empty_mass(&self) -> Option<f32> {
        self.read_f32(OFF_EMPTY_MASS)
    }

    pub fn steer_max_slow(&self) -> Option<f32> {
        self.read_f32(OFF_STEER_MAX_SLOW)
    }

    pub fn steer_max_fast(&self) -> Option<f32> {
        self.read_f32(OFF_STEER_MAX_FAST)
    }

    pub fn steer_speed_slow(&self) -> Option<f32> {
        self.read_f32(OFF_STEER_SPEED_SLOW)
    }

    pub fn steer_back_speed_slow(&self) -> Option<f32> {
        self.read_f32(OFF_STEER_BACK_SPEED_SLOW)
    }

    pub fn steer_angle(&self) -> Option<f32> {
        self.read_f32(OFF_STEER_ANGLE)
    }

    // -- Wheels, fuel & usability -------------------------------------------

    pub fn wheel_count(&self) -> Option<u32> {
        self.read_u32(OFF_WHEEL_COUNT)
    }

    pub fn wheel_order_ptr(&self) -> Option<u32> {
        self.read_u32(OFF_WHEEL_ORDER_PTR)
    }

    /// Resolves `wheels[index]` pointer through `wheel_order_ptr` in `memory`.
    pub fn wheel_addr(&self, memory: &VehicleFrameMemory, index: u32) -> Result<u32, String> {
        let order = self.wheel_order_ptr().ok_or("missing wheel order")?;
        let entry = order.wrapping_add(index.wrapping_mul(4));
        memory
            .checked_word(entry)
            .map_err(|e| format!("vehicle wheel {index}: {e:?}"))
    }

    /// Returns a typed read-only wheel handle for `wheels[index]`.
    pub fn wheel<'m>(
        &self,
        memory: &'m VehicleFrameMemory,
        index: u32,
    ) -> Result<WheelRecordRef<'m>, String> {
        let addr = self.wheel_addr(memory, index)?;
        Ok(WheelRecordRef::new(addr, memory))
    }

    /// Returns a typed mutable wheel handle for `wheels[index]`.
    pub fn wheel_mut<'m>(
        &self,
        memory: &'m mut VehicleFrameMemory,
        index: u32,
    ) -> Result<WheelRecordMut<'m>, String> {
        let addr = self.wheel_addr(memory, index)?;
        Ok(WheelRecordMut::new(addr, memory))
    }

    pub fn drive_wheel_circumference(&self) -> Option<f32> {
        self.read_f32(OFF_DRIVE_WHEEL_CIRCUMFERENCE)
    }

    pub fn drive_wheel_radius(&self) -> Option<f32> {
        self.read_f32(OFF_DRIVE_WHEEL_RADIUS)
    }

    pub fn tank_fuel(&self) -> Option<f32> {
        self.read_f32(OFF_TANK_FUEL)
    }

    pub fn tank_capacity(&self) -> Option<f32> {
        self.read_f32(OFF_TANK_CAPACITY)
    }

    pub fn driver_killed(&self) -> Option<bool> {
        self.read_u8(OFF_DRIVER_KILLED).map(|b| b != 0)
    }

    pub fn vehicle_flags(&self) -> Option<u32> {
        self.read_u32(OFF_VEHICLE_FLAGS)
    }

    pub fn damage_flags(&self) -> Option<u32> {
        self.read_u32(OFF_DAMAGE_FLAGS)
    }

    // -- Pose & kinematics --------------------------------------------------

    pub fn velocity(&self) -> Option<[f32; 3]> {
        self.read_vec3(OFF_VELOCITY)
    }

    pub fn velocity_dir(&self) -> Option<[f32; 3]> {
        self.read_vec3(OFF_VELOCITY_DIR)
    }

    pub fn angular_velocity(&self) -> Option<[f32; 3]> {
        self.read_vec3(OFF_ANGULAR_VELOCITY)
    }

    pub fn model_pos(&self) -> Option<[f32; 3]> {
        self.read_vec3(OFF_MODEL_POS)
    }

    pub fn world_pos(&self) -> Option<[f32; 3]> {
        self.read_vec3(OFF_WORLD_POS)
    }

    pub fn model_dir(&self) -> Option<[f32; 3]> {
        self.read_vec3(OFF_MODEL_DIR)
    }

    pub fn model_right(&self) -> Option<[f32; 3]> {
        self.read_vec3(OFF_MODEL_RIGHT)
    }

    pub fn model_up(&self) -> Option<[f32; 3]> {
        self.read_vec3(OFF_MODEL_UP)
    }

    pub fn wake_request(&self) -> Option<bool> {
        self.read_u8(OFF_WAKE_REQUEST).map(|b| b != 0)
    }

    // -- Car-tail metadata (embedded after `C_Vehicle`) ---------------------

    pub fn car_actual_level(&self) -> Option<u32> {
        self.read_u32(OFF_CAR_ACTUAL_LEVEL)
    }

    pub fn car_v_levels_begin(&self) -> Option<u32> {
        self.read_u32(OFF_CAR_V_LEVELS_BEGIN)
    }

    pub fn car_v_levels_end(&self) -> Option<u32> {
        self.read_u32(OFF_CAR_V_LEVELS_END)
    }

    pub fn car_seat_objects_mask(&self) -> Option<u32> {
        self.read_u32(OFF_CAR_SEAT_OBJECTS)
    }

    pub fn car_enter_protect(&self) -> Option<u32> {
        self.read_u32(OFF_CAR_ENTER_PROTECT)
    }
}

// ---------------------------------------------------------------------------
// `VehicleMut<'a>`
// ---------------------------------------------------------------------------

#[derive(Debug)]
enum VehicleWriteBacking<'a> {
    Car(&'a mut CarActorState),
    Slice(&'a mut [u8]),
}

/// Zero-cost typed mutable view over canonical `C_Vehicle` storage.
///
/// Writes into [`CarActorState`] update both the embedded byte buffer and its
/// per-byte initialization validity mask through `car_live_memory`.
#[derive(Debug)]
pub struct VehicleMut<'a> {
    backing: VehicleWriteBacking<'a>,
}

impl<'a> VehicleMut<'a> {
    /// Construct a mutable typed view borrowing a [`CarActorState`].
    pub fn from_car(car: &'a mut CarActorState) -> Self {
        Self {
            backing: VehicleWriteBacking::Car(car),
        }
    }

    /// Construct a mutable typed view borrowing raw `C_Vehicle` storage bytes.
    pub fn from_bytes(bytes: &'a mut [u8]) -> Self {
        Self {
            backing: VehicleWriteBacking::Slice(bytes),
        }
    }

    /// Borrow a read-only [`VehicleView`] over the same backing storage.
    pub fn view(&self) -> VehicleView<'_> {
        match &self.backing {
            VehicleWriteBacking::Car(car) => VehicleView::from_car(car),
            VehicleWriteBacking::Slice(bytes) => VehicleView::from_bytes(bytes),
        }
    }

    fn write_words(&mut self, offset: usize, words: &[u32]) -> Result<(), String> {
        match &mut self.backing {
            VehicleWriteBacking::Car(car) => car.write_vehicle_words(offset as u32, words),
            VehicleWriteBacking::Slice(bytes) => {
                let width = words
                    .len()
                    .checked_mul(4)
                    .ok_or("vehicle word span overflow")?;
                let end = offset
                    .checked_add(width)
                    .ok_or("vehicle word offset overflow")?;
                let dst = bytes.get_mut(offset..end).ok_or_else(|| {
                    format!("vehicle words at {offset:#x}..{end:#x} outside storage")
                })?;
                for (index, &word) in words.iter().enumerate() {
                    dst[index * 4..index * 4 + 4].copy_from_slice(&word.to_le_bytes());
                }
                Ok(())
            }
        }
    }

    fn write_word(&mut self, offset: usize, value: u32) -> Result<(), String> {
        self.write_words(offset, &[value])
    }

    fn write_byte(&mut self, offset: usize, value: u8) -> Result<(), String> {
        match &mut self.backing {
            VehicleWriteBacking::Car(car) => car.write_vehicle_byte(offset as u32, value),
            VehicleWriteBacking::Slice(bytes) => {
                let slot = bytes
                    .get_mut(offset)
                    .ok_or_else(|| format!("vehicle byte at {offset:#x} outside storage"))?;
                *slot = value;
                Ok(())
            }
        }
    }

    fn write_vec3(&mut self, offset: usize, v: [f32; 3]) -> Result<(), String> {
        let words = v.map(f32::to_bits);
        self.write_words(offset, &words)
    }

    fn write_matrix(&mut self, offset: usize, m: &SMatrix) -> Result<(), String> {
        let words = m.elements.map(f32::to_bits);
        self.write_words(offset, &words)
    }

    /// Publishes model/inverse/rotation matrices, basis axes, model position,
    /// and world center-of-mass position into `C_Vehicle`.
    pub fn set_pose_matrices(
        &mut self,
        model: &SMatrix,
        inv: &SMatrix,
        rot: &SMatrix,
        inv_rot: &SMatrix,
        world_pos: [f32; 3],
        world_com: [f32; 3],
    ) -> Result<(), String> {
        self.write_matrix(OFF_MODEL_MATRIX, model)?;
        self.write_matrix(OFF_INV_MODEL_MATRIX, inv)?;
        self.write_matrix(OFF_MODEL_ROT_MATRIX, rot)?;
        self.write_matrix(OFF_INV_MODEL_ROT_MATRIX, inv_rot)?;
        self.write_vec3(
            OFF_MODEL_RIGHT,
            [model.elements[0], model.elements[1], model.elements[2]],
        )?;
        self.write_vec3(
            OFF_MODEL_UP,
            [model.elements[4], model.elements[5], model.elements[6]],
        )?;
        self.write_vec3(
            OFF_MODEL_DIR,
            [model.elements[8], model.elements[9], model.elements[10]],
        )?;
        self.write_vec3(OFF_MODEL_POS, world_pos)?;
        self.write_vec3(OFF_WORLD_POS, world_com)
    }

    /// Publishes linear velocity, normalized velocity direction, angular
    /// velocity, and scalar speed into `C_Vehicle`.
    pub fn set_kinematics(
        &mut self,
        velocity: [f32; 3],
        velocity_dir: [f32; 3],
        angular_velocity: [f32; 3],
        speed: f32,
    ) -> Result<(), String> {
        self.write_vec3(OFF_VELOCITY, velocity)?;
        self.write_vec3(OFF_VELOCITY_DIR, velocity_dir)?;
        self.write_vec3(OFF_ANGULAR_VELOCITY, angular_velocity)?;
        self.write_word(OFF_SPEED, speed.to_bits())
    }

    pub fn set_velocity(&mut self, velocity: [f32; 3]) -> Result<(), String> {
        self.write_vec3(OFF_VELOCITY, velocity)
    }

    pub fn set_velocity_dir(&mut self, velocity_dir: [f32; 3]) -> Result<(), String> {
        self.write_vec3(OFF_VELOCITY_DIR, velocity_dir)
    }

    pub fn set_angular_velocity(&mut self, angular_velocity: [f32; 3]) -> Result<(), String> {
        self.write_vec3(OFF_ANGULAR_VELOCITY, angular_velocity)
    }

    pub fn set_speed(&mut self, speed: f32) -> Result<(), String> {
        self.write_word(OFF_SPEED, speed.to_bits())
    }

    pub fn set_vehicle_flags(&mut self, flags: u32) -> Result<(), String> {
        self.write_word(OFF_VEHICLE_FLAGS, flags)
    }

    pub fn set_wake_request(&mut self, on: bool) -> Result<(), String> {
        self.write_byte(OFF_WAKE_REQUEST, u8::from(on))
    }

    pub fn set_tank_fuel(&mut self, fuel: f32) -> Result<(), String> {
        self.write_word(OFF_TANK_FUEL, fuel.to_bits())
    }

    pub fn set_tank_capacity(&mut self, capacity: f32) -> Result<(), String> {
        self.write_word(OFF_TANK_CAPACITY, capacity.to_bits())
    }

    pub fn set_motor_damage(&mut self, damage: f32) -> Result<(), String> {
        self.write_word(OFF_MOTOR_DAMAGE, damage.to_bits())
    }

    pub fn set_gearbox_damage(&mut self, damage: f32) -> Result<(), String> {
        self.write_word(OFF_GEARBOX_DAMAGE, damage.to_bits())
    }

    pub fn set_damage_flags(&mut self, flags: u32) -> Result<(), String> {
        self.write_word(OFF_DAMAGE_FLAGS, flags)
    }

    pub fn set_driver_killed(&mut self, killed: bool) -> Result<(), String> {
        self.write_byte(OFF_DRIVER_KILLED, u8::from(killed))
    }

    pub fn set_wheel_count(&mut self, count: u32) -> Result<(), String> {
        self.write_word(OFF_WHEEL_COUNT, count)
    }

    pub fn set_wheel_order_ptr(&mut self, ptr: u32) -> Result<(), String> {
        self.write_word(OFF_WHEEL_ORDER_PTR, ptr)
    }

    pub fn set_car_actual_level(&mut self, level: u32) -> Result<(), String> {
        self.write_word(OFF_CAR_ACTUAL_LEVEL, level)
    }

    pub fn set_car_v_levels_end(&mut self, end: u32) -> Result<(), String> {
        self.write_word(OFF_CAR_V_LEVELS_END, end)
    }

    pub fn set_car_seat_objects_mask(&mut self, mask: u32) -> Result<(), String> {
        self.write_word(OFF_CAR_SEAT_OBJECTS, mask)
    }

    pub fn set_car_enter_protect(&mut self, value: u32) -> Result<(), String> {
        self.write_word(OFF_CAR_ENTER_PROTECT, value)
    }
}

// ---------------------------------------------------------------------------
// `WheelRecordRef<'a>` & `WheelRecordMut<'a>`
// ---------------------------------------------------------------------------

/// Zero-cost typed read-only view over one heap-allocated `S_wheel` record in
/// [`VehicleFrameMemory`].
#[derive(Clone, Copy)]
pub struct WheelRecordRef<'a> {
    addr: u32,
    memory: &'a VehicleFrameMemory,
}

impl std::fmt::Debug for WheelRecordRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WheelRecordRef")
            .field("addr", &format_args!("{:#x}", self.addr))
            .finish()
    }
}

impl<'a> WheelRecordRef<'a> {
    pub fn new(addr: u32, memory: &'a VehicleFrameMemory) -> Self {
        Self { addr, memory }
    }

    pub fn addr(&self) -> u32 {
        self.addr
    }

    fn read_word(&self, offset: u32) -> Result<u32, VehicleMemoryError> {
        self.memory.checked_word(self.addr.wrapping_add(offset))
    }

    fn read_f32(&self, offset: u32) -> Result<f32, VehicleMemoryError> {
        self.read_word(offset).map(f32::from_bits)
    }

    fn read_vec3(&self, offset: u32) -> Result<[f32; 3], VehicleMemoryError> {
        Ok([
            self.read_f32(offset)?,
            self.read_f32(offset.wrapping_add(4))?,
            self.read_f32(offset.wrapping_add(8))?,
        ])
    }

    pub fn frame_ptr(&self) -> Result<u32, VehicleMemoryError> {
        self.read_word(WHEEL_OFF_FRAME_PTR)
    }

    pub fn parent_ptr(&self) -> Result<u32, VehicleMemoryError> {
        self.read_word(WHEEL_OFF_PARENT_PTR)
    }

    pub fn cam_offset(&self) -> Result<f32, VehicleMemoryError> {
        self.read_f32(WHEEL_OFF_CAM_OFFSET)
    }

    pub fn local_pos(&self) -> Result<[f32; 3], VehicleMemoryError> {
        self.read_vec3(WHEEL_OFF_LOCAL_POS)
    }

    pub fn contact_pos(&self) -> Result<[f32; 3], VehicleMemoryError> {
        self.read_vec3(WHEEL_OFF_CONTACT_POS)
    }

    pub fn ground_normal(&self) -> Result<[f32; 3], VehicleMemoryError> {
        self.read_vec3(WHEEL_OFF_GROUND_NORMAL)
    }

    pub fn spring_stiffness(&self) -> Result<f32, VehicleMemoryError> {
        self.read_f32(WHEEL_OFF_SPRING_STIFFNESS)
    }

    pub fn spring_length(&self) -> Result<f32, VehicleMemoryError> {
        self.read_f32(WHEEL_OFF_SPRING_LENGTH)
    }

    pub fn spring_force(&self) -> Result<f32, VehicleMemoryError> {
        self.read_f32(WHEEL_OFF_SPRING_FORCE)
    }

    pub fn compression(&self) -> Result<f32, VehicleMemoryError> {
        self.read_f32(WHEEL_OFF_COMPRESSION)
    }

    pub fn damping_extend(&self) -> Result<f32, VehicleMemoryError> {
        self.read_f32(WHEEL_OFF_DAMPING_EXTEND)
    }

    pub fn damping_compress(&self) -> Result<f32, VehicleMemoryError> {
        self.read_f32(WHEEL_OFF_DAMPING_COMPRESS)
    }

    pub fn surface_material(&self) -> Result<u32, VehicleMemoryError> {
        self.read_word(WHEEL_OFF_SURFACE_MATERIAL)
    }

    pub fn radius(&self) -> Result<f32, VehicleMemoryError> {
        self.read_f32(WHEEL_OFF_RADIUS)
    }

    pub fn steer_angle(&self) -> Result<f32, VehicleMemoryError> {
        self.read_f32(WHEEL_OFF_STEER_ANGLE)
    }

    pub fn flags(&self) -> Result<u32, VehicleMemoryError> {
        self.read_word(WHEEL_OFF_FLAGS)
    }
}

/// Zero-cost typed mutable view over one heap-allocated `S_wheel` record in
/// [`VehicleFrameMemory`].
pub struct WheelRecordMut<'a> {
    addr: u32,
    memory: &'a mut VehicleFrameMemory,
}

impl std::fmt::Debug for WheelRecordMut<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WheelRecordMut")
            .field("addr", &format_args!("{:#x}", self.addr))
            .finish()
    }
}

impl<'a> WheelRecordMut<'a> {
    pub fn new(addr: u32, memory: &'a mut VehicleFrameMemory) -> Self {
        Self { addr, memory }
    }

    pub fn addr(&self) -> u32 {
        self.addr
    }

    pub fn view(&self) -> WheelRecordRef<'_> {
        WheelRecordRef::new(self.addr, self.memory)
    }

    fn write_word(&mut self, offset: u32, value: u32) -> Result<(), VehicleMemoryError> {
        VehicleInitBackend::write_word(self.memory, self.addr.wrapping_add(offset), value)
    }

    fn write_f32(&mut self, offset: u32, value: f32) -> Result<(), VehicleMemoryError> {
        self.write_word(offset, value.to_bits())
    }

    fn write_vec3(&mut self, offset: u32, v: [f32; 3]) -> Result<(), VehicleMemoryError> {
        self.write_f32(offset, v[0])?;
        self.write_f32(offset.wrapping_add(4), v[1])?;
        self.write_f32(offset.wrapping_add(8), v[2])
    }

    pub fn frame_ptr(&self) -> Result<u32, VehicleMemoryError> {
        self.view().frame_ptr()
    }

    pub fn set_frame_ptr(&mut self, ptr: u32) -> Result<(), VehicleMemoryError> {
        self.write_word(WHEEL_OFF_FRAME_PTR, ptr)
    }

    pub fn parent_ptr(&self) -> Result<u32, VehicleMemoryError> {
        self.view().parent_ptr()
    }

    pub fn set_parent_ptr(&mut self, ptr: u32) -> Result<(), VehicleMemoryError> {
        self.write_word(WHEEL_OFF_PARENT_PTR, ptr)
    }

    pub fn cam_offset(&self) -> Result<f32, VehicleMemoryError> {
        self.view().cam_offset()
    }

    pub fn set_cam_offset(&mut self, value: f32) -> Result<(), VehicleMemoryError> {
        self.write_f32(WHEEL_OFF_CAM_OFFSET, value)
    }

    pub fn local_pos(&self) -> Result<[f32; 3], VehicleMemoryError> {
        self.view().local_pos()
    }

    pub fn set_local_pos(&mut self, pos: [f32; 3]) -> Result<(), VehicleMemoryError> {
        self.write_vec3(WHEEL_OFF_LOCAL_POS, pos)
    }

    pub fn contact_pos(&self) -> Result<[f32; 3], VehicleMemoryError> {
        self.view().contact_pos()
    }

    pub fn set_contact_pos(&mut self, pos: [f32; 3]) -> Result<(), VehicleMemoryError> {
        self.write_vec3(WHEEL_OFF_CONTACT_POS, pos)
    }

    pub fn ground_normal(&self) -> Result<[f32; 3], VehicleMemoryError> {
        self.view().ground_normal()
    }

    pub fn set_ground_normal(&mut self, normal: [f32; 3]) -> Result<(), VehicleMemoryError> {
        self.write_vec3(WHEEL_OFF_GROUND_NORMAL, normal)
    }

    pub fn spring_stiffness(&self) -> Result<f32, VehicleMemoryError> {
        self.view().spring_stiffness()
    }

    pub fn set_spring_stiffness(&mut self, value: f32) -> Result<(), VehicleMemoryError> {
        self.write_f32(WHEEL_OFF_SPRING_STIFFNESS, value)
    }

    pub fn spring_length(&self) -> Result<f32, VehicleMemoryError> {
        self.view().spring_length()
    }

    pub fn set_spring_length(&mut self, value: f32) -> Result<(), VehicleMemoryError> {
        self.write_f32(WHEEL_OFF_SPRING_LENGTH, value)
    }

    pub fn spring_force(&self) -> Result<f32, VehicleMemoryError> {
        self.view().spring_force()
    }

    pub fn set_spring_force(&mut self, value: f32) -> Result<(), VehicleMemoryError> {
        self.write_f32(WHEEL_OFF_SPRING_FORCE, value)
    }

    pub fn compression(&self) -> Result<f32, VehicleMemoryError> {
        self.view().compression()
    }

    pub fn set_compression(&mut self, value: f32) -> Result<(), VehicleMemoryError> {
        self.write_f32(WHEEL_OFF_COMPRESSION, value)
    }

    pub fn damping_extend(&self) -> Result<f32, VehicleMemoryError> {
        self.view().damping_extend()
    }

    pub fn set_damping_extend(&mut self, value: f32) -> Result<(), VehicleMemoryError> {
        self.write_f32(WHEEL_OFF_DAMPING_EXTEND, value)
    }

    pub fn damping_compress(&self) -> Result<f32, VehicleMemoryError> {
        self.view().damping_compress()
    }

    pub fn set_damping_compress(&mut self, value: f32) -> Result<(), VehicleMemoryError> {
        self.write_f32(WHEEL_OFF_DAMPING_COMPRESS, value)
    }

    pub fn surface_material(&self) -> Result<u32, VehicleMemoryError> {
        self.view().surface_material()
    }

    pub fn set_surface_material(&mut self, material: u32) -> Result<(), VehicleMemoryError> {
        self.write_word(WHEEL_OFF_SURFACE_MATERIAL, material)
    }

    pub fn radius(&self) -> Result<f32, VehicleMemoryError> {
        self.view().radius()
    }

    pub fn set_radius(&mut self, value: f32) -> Result<(), VehicleMemoryError> {
        self.write_f32(WHEEL_OFF_RADIUS, value)
    }

    pub fn steer_angle(&self) -> Result<f32, VehicleMemoryError> {
        self.view().steer_angle()
    }

    pub fn set_steer_angle(&mut self, value: f32) -> Result<(), VehicleMemoryError> {
        self.write_f32(WHEEL_OFF_STEER_ANGLE, value)
    }

    pub fn flags(&self) -> Result<u32, VehicleMemoryError> {
        self.view().flags()
    }

    pub fn set_flags(&mut self, flags: u32) -> Result<(), VehicleMemoryError> {
        self.write_word(WHEEL_OFF_FLAGS, flags)
    }
}

// ---------------------------------------------------------------------------
// `#[cfg(test)] pub struct VehicleSpecBuilder`
// ---------------------------------------------------------------------------

/// Test-only typed builder for seeding synthetic `C_Vehicle` byte buffers
/// (`0x0000..0x21ac`) without raw hex offsets.
#[cfg(test)]
#[derive(Clone, Debug)]
pub struct VehicleSpecBuilder {
    bytes: Vec<u8>,
}

#[cfg(test)]
impl Default for VehicleSpecBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
impl VehicleSpecBuilder {
    /// Embedded vehicle + car-tail buffer length (`0x221c - 0x70`).
    pub const DEFAULT_LEN: usize = 0x21ac;

    pub fn new() -> Self {
        Self::filled(0)
    }

    pub fn filled(byte: u8) -> Self {
        Self {
            bytes: vec![byte; Self::DEFAULT_LEN],
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn view(&self) -> VehicleView<'_> {
        VehicleView::from_bytes(&self.bytes)
    }

    pub fn build(self) -> Vec<u8> {
        self.bytes
    }

    fn put_u8(mut self, offset: usize, value: u8) -> Self {
        self.bytes[offset] = value;
        self
    }

    fn put_u32(mut self, offset: usize, value: u32) -> Self {
        self.bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        self
    }

    fn put_i32(self, offset: usize, value: i32) -> Self {
        self.put_u32(offset, value as u32)
    }

    fn put_f32(self, offset: usize, value: f32) -> Self {
        self.put_u32(offset, value.to_bits())
    }

    fn put_vec3(self, offset: usize, v: [f32; 3]) -> Self {
        self.put_f32(offset, v[0])
            .put_f32(offset + 4, v[1])
            .put_f32(offset + 8, v[2])
    }

    pub fn front_axle_pos(self, pos: [f32; 3]) -> Self {
        self.put_vec3(OFF_FRONT_AXLE_POS, pos)
    }

    pub fn rear_axle_pos(self, pos: [f32; 3]) -> Self {
        self.put_vec3(OFF_REAR_AXLE_POS, pos)
    }

    pub fn vehicle_size(self, size: [f32; 3]) -> Self {
        self.put_vec3(OFF_VEHICLE_SIZE, size)
    }

    pub fn box_min(self, min: [f32; 3]) -> Self {
        self.put_vec3(OFF_BOX_MIN, min)
    }

    pub fn box_max(self, max: [f32; 3]) -> Self {
        self.put_vec3(OFF_BOX_MAX, max)
    }

    pub fn center_of_mass(self, com: [f32; 3]) -> Self {
        self.put_vec3(OFF_CENTER_OF_MASS, com)
    }

    pub fn engine_inertia(self, value: f32) -> Self {
        self.put_f32(OFF_ENGINE_INERTIA, value)
    }

    pub fn moment_at_idle(self, value: f32) -> Self {
        self.put_f32(OFF_MOMENT_AT_IDLE, value)
    }

    pub fn moment_peak(self, value: f32) -> Self {
        self.put_f32(OFF_MOMENT_PEAK, value)
    }

    pub fn moment_at_power(self, value: f32) -> Self {
        self.put_f32(OFF_MOMENT_AT_POWER, value)
    }

    pub fn moment_at_max(self, value: f32) -> Self {
        self.put_f32(OFF_MOMENT_AT_MAX, value)
    }

    pub fn peak_start_rot(self, value: f32) -> Self {
        self.put_f32(OFF_PEAK_START_ROT, value)
    }

    pub fn peak_end_rot(self, value: f32) -> Self {
        self.put_f32(OFF_PEAK_END_ROT, value)
    }

    pub fn power_rot(self, value: f32) -> Self {
        self.put_f32(OFF_POWER_ROT, value)
    }

    pub fn min_rotations(self, value: f32) -> Self {
        self.put_f32(OFF_MIN_ROTATIONS, value)
    }

    pub fn max_rotations(self, value: f32) -> Self {
        self.put_f32(OFF_MAX_ROTATIONS, value)
    }

    pub fn engine_braking(self, value: f32) -> Self {
        self.put_f32(OFF_ENGINE_BRAKING, value)
    }

    pub fn motor_damage(self, value: f32) -> Self {
        self.put_f32(OFF_MOTOR_DAMAGE, value)
    }

    pub fn motor_rot(self, value: f32) -> Self {
        self.put_f32(OFF_MOTOR_ROT, value)
    }

    pub fn clutch(self, value: f32) -> Self {
        self.put_f32(OFF_CLUTCH, value)
    }

    pub fn num_gears(self, gears: i32) -> Self {
        self.put_i32(OFF_NUM_GEARS, gears)
    }

    pub fn reverse_gear_ratio(self, ratio: f32) -> Self {
        self.put_f32(OFF_REVERSE_GEAR_RATIO, ratio)
    }

    pub fn gear_ratio(self, gear: usize, ratio: f32) -> Self {
        assert!(
            gear <= MAX_GEAR_RATIO_INDEX,
            "gear index {gear} out of range (0..={MAX_GEAR_RATIO_INDEX})"
        );
        self.put_f32(OFF_GEAR_RATIOS + gear * 4, ratio)
    }

    pub fn upshift_rot(self, gear: usize, rot: f32) -> Self {
        assert!(
            gear < SHIFT_ROT_TABLE_LEN,
            "upshift gear index {gear} out of range (0..{SHIFT_ROT_TABLE_LEN})"
        );
        self.put_f32(OFF_UPSHIFT_ROT + gear * 4, rot)
    }

    pub fn downshift_rot(self, gear: usize, rot: f32) -> Self {
        assert!(
            gear < SHIFT_ROT_TABLE_LEN,
            "downshift gear index {gear} out of range (0..{SHIFT_ROT_TABLE_LEN})"
        );
        self.put_f32(OFF_DOWNSHIFT_ROT + gear * 4, rot)
    }

    pub fn current_gear(self, gear: i32) -> Self {
        self.put_i32(OFF_CURRENT_GEAR, gear)
    }

    pub fn wanted_gear(self, gear: i32) -> Self {
        self.put_i32(OFF_WANTED_GEAR, gear)
    }

    pub fn gearbox_damage(self, value: f32) -> Self {
        self.put_f32(OFF_GEARBOX_DAMAGE, value)
    }

    pub fn top_gear_speed(self, value: f32) -> Self {
        self.put_f32(OFF_TOP_GEAR_SPEED, value)
    }

    pub fn max_speed(self, value: f32) -> Self {
        self.put_f32(OFF_MAX_SPEED, value)
    }

    pub fn speed(self, value: f32) -> Self {
        self.put_f32(OFF_SPEED, value)
    }

    pub fn brake_force(self, value: f32) -> Self {
        self.put_f32(OFF_BRAKE_FORCE, value)
    }

    pub fn brake_force_max(self, value: f32) -> Self {
        self.put_f32(OFF_BRAKE_FORCE_MAX, value)
    }

    pub fn handbrake_force(self, value: f32) -> Self {
        self.put_f32(OFF_HANDBRAKE_FORCE, value)
    }

    pub fn drag_coef(self, value: f32) -> Self {
        self.put_f32(OFF_DRAG_COEF, value)
    }

    pub fn drag_area(self, value: f32) -> Self {
        self.put_f32(OFF_DRAG_AREA, value)
    }

    pub fn mass(self, value: f32) -> Self {
        self.put_f32(OFF_MASS, value)
    }

    pub fn empty_mass(self, value: f32) -> Self {
        self.put_f32(OFF_EMPTY_MASS, value)
    }

    pub fn steer_max_slow(self, value: f32) -> Self {
        self.put_f32(OFF_STEER_MAX_SLOW, value)
    }

    pub fn steer_max_fast(self, value: f32) -> Self {
        self.put_f32(OFF_STEER_MAX_FAST, value)
    }

    pub fn steer_speed_slow(self, value: f32) -> Self {
        self.put_f32(OFF_STEER_SPEED_SLOW, value)
    }

    pub fn steer_back_speed_slow(self, value: f32) -> Self {
        self.put_f32(OFF_STEER_BACK_SPEED_SLOW, value)
    }

    pub fn steer_angle(self, value: f32) -> Self {
        self.put_f32(OFF_STEER_ANGLE, value)
    }

    pub fn wheel_count(self, count: u32) -> Self {
        self.put_u32(OFF_WHEEL_COUNT, count)
    }

    pub fn wheel_order_ptr(self, ptr: u32) -> Self {
        self.put_u32(OFF_WHEEL_ORDER_PTR, ptr)
    }

    pub fn drive_wheel_circumference(self, value: f32) -> Self {
        self.put_f32(OFF_DRIVE_WHEEL_CIRCUMFERENCE, value)
    }

    pub fn drive_wheel_radius(self, value: f32) -> Self {
        self.put_f32(OFF_DRIVE_WHEEL_RADIUS, value)
    }

    pub fn tank_fuel(self, value: f32) -> Self {
        self.put_f32(OFF_TANK_FUEL, value)
    }

    pub fn tank_capacity(self, value: f32) -> Self {
        self.put_f32(OFF_TANK_CAPACITY, value)
    }

    pub fn driver_killed(self, killed: bool) -> Self {
        self.put_u8(OFF_DRIVER_KILLED, u8::from(killed))
    }

    pub fn vehicle_flags(self, flags: u32) -> Self {
        self.put_u32(OFF_VEHICLE_FLAGS, flags)
    }

    pub fn damage_flags(self, flags: u32) -> Self {
        self.put_u32(OFF_DAMAGE_FLAGS, flags)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_actor::{CarActorServices, CarSeed};
    use crate::model_loading::ModelArena;
    use crate::script_lookup::ActorLifetime;

    #[test]
    fn vehicle_spec_builder_and_view_round_trip_all_fields() {
        let builder = VehicleSpecBuilder::new()
            .front_axle_pos([0.1, 0.2, 1.5])
            .rear_axle_pos([-0.1, 0.2, -1.4])
            .vehicle_size([1.8, 1.5, 4.3])
            .box_min([-0.9, 0.0, -2.1])
            .box_max([0.9, 1.5, 2.2])
            .center_of_mass([0.0, 0.5, 0.1])
            .engine_inertia(0.28)
            .moment_at_idle(120.0)
            .moment_peak(240.0)
            .moment_at_power(200.0)
            .moment_at_max(150.0)
            .peak_start_rot(30.0)
            .peak_end_rot(55.0)
            .power_rot(68.0)
            .min_rotations(12.5)
            .max_rotations(85.0)
            .engine_braking(45.0)
            .motor_damage(75.0)
            .motor_rot(42.0)
            .clutch(0.95)
            .num_gears(4)
            .reverse_gear_ratio(14.0)
            .gear_ratio(1, 12.0)
            .gear_ratio(4, 3.9)
            .upshift_rot(1, 65.0)
            .downshift_rot(2, 32.0)
            .current_gear(2)
            .wanted_gear(3)
            .gearbox_damage(88.0)
            .top_gear_speed(42.0)
            .max_speed(38.0)
            .speed(19.5)
            .brake_force(18_000.0)
            .brake_force_max(22_000.0)
            .handbrake_force(24_000.0)
            .drag_coef(0.52)
            .drag_area(2.2)
            .mass(1320.0)
            .empty_mass(1250.0)
            .steer_max_slow(0.55)
            .steer_max_fast(0.20)
            .steer_speed_slow(3.5)
            .steer_back_speed_slow(5.0)
            .steer_angle(-0.15)
            .wheel_count(4)
            .wheel_order_ptr(0x0100_0040)
            .drive_wheel_circumference(2.35)
            .drive_wheel_radius(0.37)
            .tank_fuel(32.5)
            .tank_capacity(60.0)
            .driver_killed(true)
            .vehicle_flags(0x105)
            .damage_flags(0x3);

        let view = builder.view();
        assert!(view.is_present());
        assert_eq!(view.front_axle_pos(), Some([0.1, 0.2, 1.5]));
        assert_eq!(view.rear_axle_pos(), Some([-0.1, 0.2, -1.4]));
        assert_eq!(view.vehicle_size(), Some([1.8, 1.5, 4.3]));
        assert_eq!(view.box_min(), Some([-0.9, 0.0, -2.1]));
        assert_eq!(view.box_max(), Some([0.9, 1.5, 2.2]));
        assert_eq!(view.center_of_mass(), Some([0.0, 0.5, 0.1]));
        assert_eq!(view.engine_inertia(), Some(0.28));
        assert_eq!(view.moment_at_idle(), Some(120.0));
        assert_eq!(view.moment_peak(), Some(240.0));
        assert_eq!(view.moment_at_power(), Some(200.0));
        assert_eq!(view.moment_at_max(), Some(150.0));
        assert_eq!(view.peak_start_rot(), Some(30.0));
        assert_eq!(view.peak_end_rot(), Some(55.0));
        assert_eq!(view.power_rot(), Some(68.0));
        assert_eq!(view.min_rotations(), Some(12.5));
        assert_eq!(view.max_rotations(), Some(85.0));
        assert_eq!(view.engine_braking(), Some(45.0));
        assert_eq!(view.motor_damage(), Some(75.0));
        assert_eq!(view.motor_rot(), Some(42.0));
        assert_eq!(view.clutch(), Some(0.95));
        assert_eq!(view.num_gears(), Some(4));
        assert_eq!(view.reverse_gear_ratio(), Some(14.0));
        assert_eq!(view.gear_ratio(1), Some(12.0));
        assert_eq!(view.gear_ratio(4), Some(3.9));
        assert_eq!(view.gear_ratio(11), None);
        assert_eq!(view.upshift_rot(1), Some(65.0));
        assert_eq!(view.upshift_rot(12), None);
        assert_eq!(view.downshift_rot(2), Some(32.0));
        assert_eq!(view.downshift_rot(12), None);
        assert_eq!(view.current_gear(), Some(2));
        assert_eq!(view.wanted_gear(), Some(3));
        assert_eq!(view.gearbox_damage(), Some(88.0));
        assert_eq!(view.top_gear_speed(), Some(42.0));
        assert_eq!(view.max_speed(), Some(38.0));
        assert_eq!(view.speed(), Some(19.5));
        assert_eq!(view.brake_force(), Some(18_000.0));
        assert_eq!(view.brake_force_max(), Some(22_000.0));
        assert_eq!(view.handbrake_force(), Some(24_000.0));
        assert_eq!(view.drag_coef(), Some(0.52));
        assert_eq!(view.drag_area(), Some(2.2));
        assert_eq!(view.mass(), Some(1320.0));
        assert_eq!(view.empty_mass(), Some(1250.0));
        assert_eq!(view.steer_max_slow(), Some(0.55));
        assert_eq!(view.steer_max_fast(), Some(0.20));
        assert_eq!(view.steer_speed_slow(), Some(3.5));
        assert_eq!(view.steer_back_speed_slow(), Some(5.0));
        assert_eq!(view.steer_angle(), Some(-0.15));
        assert_eq!(view.wheel_count(), Some(4));
        assert_eq!(view.wheel_order_ptr(), Some(0x0100_0040));
        assert_eq!(view.drive_wheel_circumference(), Some(2.35));
        assert_eq!(view.drive_wheel_radius(), Some(0.37));
        assert_eq!(view.tank_fuel(), Some(32.5));
        assert_eq!(view.tank_capacity(), Some(60.0));
        assert_eq!(view.driver_killed(), Some(true));
        assert_eq!(view.vehicle_flags(), Some(0x105));
        assert_eq!(view.damage_flags(), Some(0x3));
    }

    #[test]
    fn vehicle_mut_writes_pose_kinematics_and_flags_on_live_car() {
        let mut services = CarActorServices::new(1).unwrap();
        let mut car = CarActorState::allocation(
            ActorLifetime::for_existing(42).reference(),
            CarSeed {
                allocator_fill: 0,
                constructor_allocator_tag: 0x79,
                vehicle_allocator_tag: 0xb3,
            },
        )
        .unwrap();
        // Unconstructed car exposes an empty view and rejects writes.
        assert!(!car.vehicle_view().is_present());
        assert_eq!(car.vehicle_view().mass(), None);
        assert!(car.vehicle_mut().set_vehicle_flags(1).is_err());

        car.construct(&mut services, || Ok(())).unwrap();
        assert!(car.vehicle_view().is_present());

        let mut model = SMatrix::identity();
        model.elements[0] = 0.0;
        model.elements[2] = 1.0;
        model.elements[8] = -1.0;
        model.elements[10] = 0.0;
        model.elements[12] = 10.0;
        model.elements[13] = 2.0;
        model.elements[14] = -5.0;
        let inv = SMatrix::identity();
        let mut rot = model;
        rot.elements[12] = 0.0;
        rot.elements[13] = 0.0;
        rot.elements[14] = 0.0;

        {
            let mut vehicle = car.vehicle_mut();
            vehicle
                .set_pose_matrices(
                    &model,
                    &inv,
                    &rot,
                    &inv,
                    [10.0, 2.0, -5.0],
                    [10.0, 2.5, -5.0],
                )
                .unwrap();
            vehicle
                .set_kinematics([3.0, 0.0, 4.0], [0.6, 0.0, 0.8], [0.0, 0.25, 0.0], 5.0)
                .unwrap();
            vehicle.set_vehicle_flags(0x41).unwrap();
            vehicle.set_wake_request(true).unwrap();
            vehicle.set_tank_fuel(42.0).unwrap();
            vehicle.set_motor_damage(90.0).unwrap();
            vehicle.set_gearbox_damage(85.0).unwrap();
            vehicle.set_damage_flags(0x2).unwrap();
        }

        let view = car.vehicle_view();
        assert_eq!(view.model_right(), Some([0.0, 0.0, 1.0]));
        assert_eq!(view.model_up(), Some([0.0, 1.0, 0.0]));
        assert_eq!(view.model_dir(), Some([-1.0, 0.0, 0.0]));
        assert_eq!(view.model_pos(), Some([10.0, 2.0, -5.0]));
        assert_eq!(view.world_pos(), Some([10.0, 2.5, -5.0]));
        assert_eq!(view.velocity(), Some([3.0, 0.0, 4.0]));
        assert_eq!(view.velocity_dir(), Some([0.6, 0.0, 0.8]));
        assert_eq!(view.angular_velocity(), Some([0.0, 0.25, 0.0]));
        assert_eq!(view.speed(), Some(5.0));
        assert_eq!(view.vehicle_flags(), Some(0x41));
        assert_eq!(view.wake_request(), Some(true));
        assert_eq!(view.tank_fuel(), Some(42.0));
        assert_eq!(view.motor_damage(), Some(90.0));
        assert_eq!(view.gearbox_damage(), Some(85.0));
        assert_eq!(view.damage_flags(), Some(0x2));

        car.destroy_derived(&mut services, &mut ModelArena::default())
            .unwrap();
        assert_eq!(services.allocations(), 0);
    }

    #[test]
    fn wheel_record_views_round_trip_and_reject_uninitialized_memory() {
        let mut memory = VehicleFrameMemory::default();
        let addr = memory.allocate(WHEEL_RECORD_BYTES).unwrap();

        // Uninitialized bytes must fail with Uninitialized rather than reading 0.
        assert!(matches!(
            WheelRecordRef::new(addr, &memory).flags(),
            Err(VehicleMemoryError::Uninitialized(_))
        ));

        {
            let mut wheel = WheelRecordMut::new(addr, &mut memory);
            wheel.set_frame_ptr(0x2000_1000).unwrap();
            wheel.set_parent_ptr(0x2000_2000).unwrap();
            wheel.set_cam_offset(0.05).unwrap();
            wheel.set_local_pos([-0.8, 0.35, 1.4]).unwrap();
            wheel.set_contact_pos([-0.8, 0.0, 1.4]).unwrap();
            wheel.set_ground_normal([0.0, 1.0, 0.0]).unwrap();
            wheel.set_spring_stiffness(28_000.0).unwrap();
            wheel.set_spring_length(0.28).unwrap();
            wheel.set_spring_force(3_200.0).unwrap();
            wheel.set_compression(0.11).unwrap();
            wheel.set_damping_extend(1_800.0).unwrap();
            wheel.set_damping_compress(2_400.0).unwrap();
            wheel.set_surface_material(7).unwrap();
            wheel.set_radius(0.36).unwrap();
            wheel.set_steer_angle(0.22).unwrap();
            wheel.set_flags(0x9).unwrap();
        }

        let wheel = WheelRecordRef::new(addr, &memory);
        assert_eq!(wheel.addr(), addr);
        assert_eq!(wheel.frame_ptr(), Ok(0x2000_1000));
        assert_eq!(wheel.parent_ptr(), Ok(0x2000_2000));
        assert_eq!(wheel.cam_offset(), Ok(0.05));
        assert_eq!(wheel.local_pos(), Ok([-0.8, 0.35, 1.4]));
        assert_eq!(wheel.contact_pos(), Ok([-0.8, 0.0, 1.4]));
        assert_eq!(wheel.ground_normal(), Ok([0.0, 1.0, 0.0]));
        assert_eq!(wheel.spring_stiffness(), Ok(28_000.0));
        assert_eq!(wheel.spring_length(), Ok(0.28));
        assert_eq!(wheel.spring_force(), Ok(3_200.0));
        assert_eq!(wheel.compression(), Ok(0.11));
        assert_eq!(wheel.damping_extend(), Ok(1_800.0));
        assert_eq!(wheel.damping_compress(), Ok(2_400.0));
        assert_eq!(wheel.surface_material(), Ok(7));
        assert_eq!(wheel.radius(), Ok(0.36));
        assert_eq!(wheel.steer_angle(), Ok(0.22));
        assert_eq!(wheel.flags(), Ok(0x9));

        memory.free(addr).unwrap();
        assert!(matches!(
            WheelRecordRef::new(addr, &memory).flags(),
            Err(VehicleMemoryError::Address(_))
        ));
    }
}
