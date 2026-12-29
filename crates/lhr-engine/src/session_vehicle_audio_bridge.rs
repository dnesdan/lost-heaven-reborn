//! Authentic `C_Vehicle` drivetrain/suspension physics adapter and live
//! `RuntimeAudio` driving & footstep audio bridge for [`MissionLoadSession`].
//!
//! Bridges the reconstructed `C_Vehicle` parameter layout (`mafia-re`
//! `game/vehicles/C_Vehicle.h`, `C_Vehicle.cpp`, `C_Vehicle_kernel.cpp`,
//! `C_Vehicle_sounds.cpp`) into interactive gameplay ticking without touching
//! global state or leaking audio slots:
//! - Extracts real per-car setup parameters (gear ratios, shift thresholds,
//!   engine idle/redline RPM, torque curve, mass, wheel radius, drag, brake
//!   force, and speed-sensitive steering lock) from a live [`CarActorState`] or
//!   [`VehicleOwnerState`], falling back field-by-field to authentic 1930s Bolt
//!   Model T / Schubert Six Taxi defaults when uninitialized.
//! - Steps drivetrain torque, automatic shifting (`-1`, `0`, `1..=max_gear`)
//!   with clutch/rev-match smoothing, aerodynamic drag, rolling resistance,
//!   service/handbrake deceleration, handbrake drift yaw boost, damped spring
//!   suspension body pitch/roll, and per-wheel rolling & steering angles.
//! - Evaluates and synchronizes live engine loop pitch/gain, tire skid, horn,
//!   gear-shift, and distance-synchronized on-foot footstep cues against
//!   [`RuntimeAudio`] with guaranteed zero-leak teardown via
//!   [`release_gameplay_audio_bridge`].
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_4, PI, SQRT_2, TAU};

use crate::car_actor::CarActorState;
use crate::combat_gameplay::{
    GAMEITEM_BASEBALL_BAT, GAMEITEM_COLT_1911, GAMEITEM_COLT_DETECTIVE, GAMEITEM_CROWBAR,
    GAMEITEM_KNIFE, GAMEITEM_KNUCKLEDUSTER, GAMEITEM_MOSIN_NAGANT, GAMEITEM_PUMP_SHOTGUN,
    GAMEITEM_SAWED_OFF, GAMEITEM_SPRINGFIELD, GAMEITEM_SW_MODEL_10, GAMEITEM_SW_MODEL_27,
    GAMEITEM_THOMPSON_1928,
};
use crate::frame_lookup::MAX_LOOKUP_VISITS;
use crate::frame_transform::{frm_wmat_valid, FrameKey, FrameKind};
use crate::mise01_mission::Mise01Phase;
use crate::mission_load_session::MissionLoadSession;
use crate::model_loading::ModelArena;
use crate::native_transform::SQuat;
use crate::runtime_audio::{PlaybackQuery, RuntimeAudio, SoundId, SoundKind};
use crate::script_scheduler::ActorReferenceId;
use crate::vehicle_owner::VehicleOwnerState;

#[path = "mafia_music.rs"]
pub mod mafia_music;
#[path = "session_vehicle_audio_bridge/speech.rs"]
pub(crate) mod speech;
#[path = "session_vehicle_audio_bridge/streams.rs"]
mod streams;

/// Default Mafia 1 gunshot WAV asset path (`Sounds/colt_l.wav`).
pub const SFX_GUNSHOT_PATH: &str = "sounds/colt_l.wav";
/// Default Mafia 1 car door WAV asset path (`Sounds/t-door.wav`).
pub const SFX_CAR_DOOR_PATH: &str = "sounds/t-door.wav";
/// Default Mafia 1 police siren WAV asset path (`Sounds/sirene1.wav`).
pub const SFX_SIREN_PATH: &str = "sounds/sirene1.wav";

/// Authentic 1930s 4-speed automatic gear upshift thresholds (`km/h`) used for
/// `C_Vehicle_sounds` engine RPM pitch modulation (`1->2`, `2->3`, `3->4`).
pub const VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH: [f32; 3] = [22.0, 48.0, 78.0];
/// Minimum smooth engine playback pitch ratio at idle (`C_Vehicle_sounds`).
pub const ENGINE_RPM_PITCH_MIN: f32 = 0.72;
/// Maximum smooth engine playback pitch ratio at redline (`C_Vehicle_sounds`).
pub const ENGINE_RPM_PITCH_MAX: f32 = 1.85;

/// Maximum forward gear count supported by `C_Vehicle::gear_ratios[11]` (`1..=10`).
pub const MAX_FORWARD_GEARS: usize = 10;

/// Gravity constant matching `C_Vehicle` default (`m/s^2`).
const GRAVITY_MPS2: f32 = 9.81;
/// Air density factor `0.5 * rho` (Mafia `C_Vehicle::Engine` uses `0.65`).
const AERO_DRAG_FACTOR: f32 = 0.65;
/// Tire longitudinal friction coefficient for drive-force clamping.
const TIRE_LONG_MU: f32 = 0.92;
/// Default dry asphalt tire-surface grip multiplier.
pub const SURFACE_GRIP_ASPHALT: f32 = 1.0;
/// Cobblestone / brick street tire-surface grip multiplier.
pub const SURFACE_GRIP_COBBLE: f32 = 0.88;
/// Dirt / grass / park terrain tire-surface grip multiplier.
pub const SURFACE_GRIP_DIRT: f32 = 0.65;
/// Rain / wet-surface grip multiplier (applied on top of base road grip).
pub const SURFACE_GRIP_WET_MULTIPLIER: f32 = 0.82;
/// Rollover angle threshold (`±1.35 rad`) beyond which a vehicle latches `flipped = true`.
pub const ROLLOVER_FLIP_THRESHOLD_RAD: f32 = 1.35;
/// Vertical clearance above `ground_y` (`0.18 m`) that triggers airborne freefall.
pub const AIRBORNE_LAUNCH_CLEARANCE_M: f32 = 0.18;
/// Minimum skid intensity required before tire-screech audio engages.
pub const SKID_AUDIO_THRESHOLD: f32 = 0.15;
/// Dedicated high handle base for bridge-owned `RuntimeAudio` slots (disjoint
/// from `ModelArena` frame keys and legacy vehicle handles).
const BRIDGE_SOUND_HANDLE_BASE: u32 = 0x7f00_0001;
const BRIDGE_SOUND_HANDLE_LIMIT: u32 = 0x7f00_0100;

// Verified `C_Vehicle` byte offsets (`mafia-re/game/vehicles/C_Vehicle.h`).
const VEH_OFF_FRONT_AXLE_POS: usize = 0x4c;
const VEH_OFF_REAR_AXLE_POS: usize = 0x58;
const VEH_OFF_BRAKE_FORCE_MAX: usize = 0x148;
const VEH_OFF_VEHICLE_SIZE: usize = 0x158;
const VEH_OFF_TOP_GEAR_SPEED: usize = 0x388;
const VEH_OFF_HANDBRAKE_FORCE: usize = 0x3b0;
const VEH_OFF_BRAKE_FORCE: usize = 0x3c4;
const VEH_OFF_ENGINE_INERTIA: usize = 0x41c;
const VEH_OFF_MAX_SPEED: usize = 0x468;
const VEH_OFF_MOMENT_AT_IDLE: usize = 0x474;
const VEH_OFF_MOMENT_PEAK: usize = 0x478;
const VEH_OFF_MOMENT_AT_POWER: usize = 0x47c;
const VEH_OFF_MOMENT_AT_MAX: usize = 0x480;
const VEH_OFF_PEAK_START_ROT: usize = 0x484;
const VEH_OFF_PEAK_END_ROT: usize = 0x488;
const VEH_OFF_POWER_ROT: usize = 0x48c;
const VEH_OFF_UPSHIFT_ROT: usize = 0x4d4;
const VEH_OFF_DOWNSHIFT_ROT: usize = 0x504;
const VEH_OFF_DRAG_COEF: usize = 0x538;
const VEH_OFF_DRAG_AREA: usize = 0x53c;
const VEH_OFF_NUM_GEARS: usize = 0x568;
const VEH_OFF_REVERSE_GEAR_RATIO: usize = 0x56c;
const VEH_OFF_GEAR_RATIOS: usize = 0x570;
const VEH_OFF_DRIVE_WHEEL_CIRCUMFERENCE: usize = 0x5ac;
const VEH_OFF_DRIVE_WHEEL_RADIUS: usize = 0x5b0;
const VEH_OFF_ENGINE_BRAKING: usize = 0x5bc;
const VEH_OFF_MIN_ROTATIONS: usize = 0x5ec;
const VEH_OFF_MASS: usize = 0x5f4;
const VEH_OFF_EMPTY_MASS: usize = 0x5f8;
const VEH_OFF_STEER_MAX_SLOW: usize = 0x608;
const VEH_OFF_STEER_MAX_FAST: usize = 0x60c;
const VEH_OFF_STEER_SPEED_SLOW: usize = 0x614;
const VEH_OFF_STEER_BACK_SPEED_SLOW: usize = 0x618;
const VEH_OFF_MAX_ROTATIONS: usize = 0x1f9c;

/// Default 1930s Bolt Model T / Taxi idle RPM.
const DEFAULT_IDLE_RPM: f32 = 750.0;
/// Default 1930s Bolt Model T / Taxi redline RPM.
const DEFAULT_REDLINE_RPM: f32 = 4600.0;
/// On-foot walk stride length in meters (~3.33 steps/sec at 2.6 m/s).
const FOOTSTEP_WALK_STRIDE_M: f32 = 0.78;
/// On-foot sprint stride length in meters (~4.64 steps/sec at 5.2 m/s).
const FOOTSTEP_SPRINT_STRIDE_M: f32 = 1.12;
const FOOTSTEP_WALK_REF_SPEED_MPS: f32 = 2.6;
const FOOTSTEP_SPRINT_REF_SPEED_MPS: f32 = 5.2;
const FOOTSTEP_MIN_SPEED_MPS: f32 = 0.25;

// ============================================================================
// Pure float / angle / vector helpers (PC24-safe, normal-or-zero)
// ============================================================================

fn flush_normal(value: f32) -> f32 {
    if !value.is_finite() || value.abs() < 1e-12 {
        0.0
    } else {
        value
    }
}

fn clamp01(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn clamp_signed(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

fn wrap_tau(mut angle: f32) -> f32 {
    if !angle.is_finite() {
        return 0.0;
    }
    angle %= TAU;
    if angle < 0.0 {
        angle += TAU;
    }
    flush_normal(angle)
}

fn move_toward(current: f32, target: f32, max_delta: f32) -> f32 {
    let diff = target - current;
    if diff.abs() <= max_delta {
        target
    } else {
        current + diff.signum() * max_delta
    }
}

fn sanitize_direction(raw: [f32; 3]) -> [f32; 3] {
    let cleaned = raw.map(|c| {
        if !c.is_finite() || c.abs() < 1e-6 {
            0.0
        } else {
            c
        }
    });
    let len_sq = cleaned[0] * cleaned[0] + cleaned[1] * cleaned[1] + cleaned[2] * cleaned[2];
    if !len_sq.is_finite() || len_sq < 1e-10 {
        return [0.0, 0.0, 1.0];
    }
    let inv = 1.0 / len_sq.sqrt();
    let mut dir = [cleaned[0] * inv, cleaned[1] * inv, cleaned[2] * inv];
    if dir[1].abs() > 0.98 {
        dir[1] = dir[1].signum() * 0.98;
        let horiz = (dir[0] * dir[0] + dir[2] * dir[2]).sqrt();
        let target_horiz = (1.0 - dir[1] * dir[1]).sqrt();
        if horiz > 1e-5 {
            let scale = target_horiz / horiz;
            dir[0] *= scale;
            dir[2] *= scale;
        } else {
            dir[0] = 0.0;
            dir[2] = target_horiz;
        }
    }
    [
        if dir[0].abs() < 1e-6 { 0.0 } else { dir[0] },
        if dir[1].abs() < 1e-6 { 0.0 } else { dir[1] },
        if dir[2].abs() < 1e-6 { 0.0 } else { dir[2] },
    ]
}

fn read_f32_from_slice(bytes: &[u8], offset: usize) -> Option<f32> {
    let end = offset.checked_add(4)?;
    let slice = bytes.get(offset..end)?;
    let val = f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]);
    if val.is_finite() {
        Some(val)
    } else {
        None
    }
}

fn read_i32_from_slice(bytes: &[u8], offset: usize) -> Option<i32> {
    let end = offset.checked_add(4)?;
    let slice = bytes.get(offset..end)?;
    Some(i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_vec3_from_slice(bytes: &[u8], offset: usize) -> Option<[f32; 3]> {
    Some([
        read_f32_from_slice(bytes, offset)?,
        read_f32_from_slice(bytes, offset + 4)?,
        read_f32_from_slice(bytes, offset + 8)?,
    ])
}

// ============================================================================
// Part 1: Per-Car Drivetrain & Chassis Parameters (`VehicleDriveParams`)
// ============================================================================

/// Per-vehicle physical and drivetrain setup parameters extracted from a live
/// `C_Vehicle` / [`CarActorState`] (with authentic 1930s Bolt Model T / Taxi
/// defaults for any unset or uninitialized field).
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleDriveParams {
    /// Vehicle mass in kilograms (`C_Vehicle::mass` / `empty_mass`).
    pub mass_kg: f32,
    /// Driven wheel outer radius in meters (`C_Vehicle::drive_wheel_radius`).
    pub wheel_radius_m: f32,
    /// Axle wheelbase in meters (derived from front/rear axle positions or
    /// bounding length).
    pub wheelbase_m: f32,
    /// Forward redline limit in m/s, derived from the live top gear.
    pub max_forward_speed_mps: f32,
    /// Top reverse speed magnitude in `m/s` (positive).
    pub max_reverse_speed_mps: f32,
    /// Engine idle speed in RPM (`C_Vehicle::min_rotations * 60.0`).
    pub idle_rpm: f32,
    /// Engine redline speed in RPM (`C_Vehicle::max_rotations * 60.0`).
    pub redline_rpm: f32,
    /// Start of peak-torque plateau in RPM (`peak_start_rotations * 60.0`).
    pub peak_start_rpm: f32,
    /// End of peak-torque plateau in RPM (`peak_end_rotations * 60.0`).
    pub peak_end_rpm: f32,
    /// Peak-power speed in RPM (`power_rotations * 60.0`).
    pub power_rpm: f32,
    /// Torque at idle in N·m (`C_Vehicle::moment_at_idle`).
    pub torque_idle_nm: f32,
    /// Peak torque plateau in N·m (`C_Vehicle::moment_peak`).
    pub torque_peak_nm: f32,
    /// Torque at peak-power RPM in N·m (`C_Vehicle::moment_at_power`).
    pub torque_power_nm: f32,
    /// Torque at redline in N·m (`C_Vehicle::moment_at_max`).
    pub torque_redline_nm: f32,
    /// Engine braking drag torque at redline in N·m (`C_Vehicle::engine_braking`).
    pub engine_braking_nm: f32,
    /// Effective flywheel/drivetrain inertia (`C_Vehicle::engine_inertia`).
    pub engine_inertia: f32,
    /// Number of forward gears (`1..=MAX_FORWARD_GEARS`).
    pub max_gear: i32,
    /// Combined reverse gear + final-drive ratio (`C_Vehicle::reverse_gear_ratio`).
    pub reverse_gear_ratio: f32,
    /// Combined forward gear + final-drive ratios (`index 0` = gear 1, ...).
    pub forward_gear_ratios: [f32; MAX_FORWARD_GEARS],
    /// Automatic upshift RPM per forward gear (`index 0` = gear 1 -> 2, ...).
    pub upshift_rpms: [f32; MAX_FORWARD_GEARS],
    /// Automatic downshift RPM per forward gear (`index 1` = gear 2 -> 1, ...).
    pub downshift_rpms: [f32; MAX_FORWARD_GEARS],
    /// Aerodynamic drag coefficient (`C_Vehicle::drag_coef`).
    pub drag_coef: f32,
    /// Frontal drag area in `m^2` (`C_Vehicle::drag_area`).
    pub drag_area_m2: f32,
    /// Rolling resistance coefficient (`C_rr`).
    pub rolling_resistance_coef: f32,
    /// Service brake deceleration in `m/s^2`.
    pub brake_decel_mps2: f32,
    /// Handbrake deceleration in `m/s^2`.
    pub handbrake_decel_mps2: f32,
    /// Low-speed maximum front wheel steering lock in radians (`steer_max_slow`).
    pub steer_max_slow_rad: f32,
    /// High-speed maximum front wheel steering lock in radians (`steer_max_fast`).
    pub steer_max_fast_rad: f32,
    /// Front wheel steering turn-in rate in `rad/s`.
    pub steer_speed_rad_s: f32,
    /// Front wheel steering self-centering rate in `rad/s`.
    pub steer_return_speed_rad_s: f32,
    /// Yaw-rate multiplier while sliding with handbrake engaged.
    pub handbrake_yaw_boost: f32,
    /// Suspension pitch spring stiffness (`1/s^2`).
    pub pitch_stiffness: f32,
    /// Suspension pitch damping (`1/s`).
    pub pitch_damping: f32,
    /// Suspension pitch sensitivity (`rad / (m/s^2)`).
    pub pitch_accel_gain: f32,
    /// Maximum suspension pitch magnitude in radians.
    pub max_pitch_rad: f32,
    /// Suspension roll spring stiffness (`1/s^2`).
    pub roll_stiffness: f32,
    /// Suspension roll damping (`1/s`).
    pub roll_damping: f32,
    /// Suspension roll sensitivity (`rad / (m/s^2)`).
    pub roll_accel_gain: f32,
    /// Maximum suspension roll magnitude in radians.
    pub max_roll_rad: f32,
}

impl Default for VehicleDriveParams {
    fn default() -> Self {
        Self::bolt_taxi_defaults()
    }
}

impl VehicleDriveParams {
    /// Authentic 1930s Bolt Model T / Schubert Six Taxi drivetrain & chassis
    /// defaults (3-speed gearbox, 1180 kg sedan, tall 0.36 m tires, soft
    /// 1930s leaf-spring suspension).
    pub fn bolt_taxi_defaults() -> Self {
        let mut forward_gear_ratios = [5.18; MAX_FORWARD_GEARS];
        forward_gear_ratios[0] = 13.8; // Gear 1 (~45 km/h redline)
        forward_gear_ratios[1] = 8.0; // Gear 2 (~78 km/h redline)
        forward_gear_ratios[2] = 5.18; // Gear 3 (~120 km/h redline)
        forward_gear_ratios[3] = 4.10;
        forward_gear_ratios[4] = 3.40;

        let mut upshift_rpms = [3950.0; MAX_FORWARD_GEARS];
        upshift_rpms[0] = 3900.0;
        upshift_rpms[1] = 3980.0;
        upshift_rpms[2] = 4150.0;
        upshift_rpms[3] = 4200.0;

        let mut downshift_rpms = [2050.0; MAX_FORWARD_GEARS];
        downshift_rpms[0] = 0.0;
        downshift_rpms[1] = 1980.0;
        downshift_rpms[2] = 2130.0;
        downshift_rpms[3] = 2250.0;

        Self {
            mass_kg: 1180.0,
            wheel_radius_m: 0.36,
            wheelbase_m: 2.75,
            max_forward_speed_mps: 33.5,
            max_reverse_speed_mps: 8.5,
            idle_rpm: DEFAULT_IDLE_RPM,
            redline_rpm: DEFAULT_REDLINE_RPM,
            peak_start_rpm: 1800.0,
            peak_end_rpm: 3100.0,
            power_rpm: 3900.0,
            torque_idle_nm: 115.0,
            torque_peak_nm: 215.0,
            torque_power_nm: 185.0,
            torque_redline_nm: 135.0,
            engine_braking_nm: 42.0,
            engine_inertia: 0.24,
            max_gear: 3,
            reverse_gear_ratio: 15.0,
            forward_gear_ratios,
            upshift_rpms,
            downshift_rpms,
            drag_coef: 0.58,
            drag_area_m2: 2.35,
            rolling_resistance_coef: 0.018,
            brake_decel_mps2: 14.5,
            handbrake_decel_mps2: 18.5,
            steer_max_slow_rad: 0.56,
            steer_max_fast_rad: 0.22,
            steer_speed_rad_s: 3.4,
            steer_return_speed_rad_s: 4.8,
            handbrake_yaw_boost: 1.45,
            pitch_stiffness: 34.0,
            pitch_damping: 7.5,
            pitch_accel_gain: 0.0055,
            max_pitch_rad: 0.09,
            roll_stiffness: 28.0,
            roll_damping: 6.8,
            roll_accel_gain: 0.011,
            max_roll_rad: 0.13,
        }
    }

    /// Extract per-car setup parameters from a live [`CarActorState`] using
    /// `known_vehicle_range`, falling back to [`Self::bolt_taxi_defaults`] for
    /// any field that is unset, uninitialized, or outside physical bounds.
    pub fn from_car_actor(car: &CarActorState) -> Self {
        let mut params = Self::bolt_taxi_defaults();
        let read_f32 = |offset: usize| -> Option<f32> {
            let slice = car.known_vehicle_range(offset, 4)?;
            let val = f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]);
            if val.is_finite() {
                Some(val)
            } else {
                None
            }
        };
        let read_i32 = |offset: usize| -> Option<i32> {
            let slice = car.known_vehicle_range(offset, 4)?;
            Some(i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
        };
        let read_vec3 = |offset: usize| -> Option<[f32; 3]> {
            let slice = car.known_vehicle_range(offset, 12)?;
            let v = [
                f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]),
                f32::from_le_bytes([slice[4], slice[5], slice[6], slice[7]]),
                f32::from_le_bytes([slice[8], slice[9], slice[10], slice[11]]),
            ];
            if v[0].is_finite() && v[1].is_finite() && v[2].is_finite() {
                Some(v)
            } else {
                None
            }
        };
        Self::apply_vehicle_reads(&mut params, read_f32, read_i32, read_vec3);
        params
    }

    /// Extract per-car setup parameters from raw `C_Vehicle` storage bytes.
    pub fn from_vehicle_bytes(bytes: &[u8]) -> Self {
        let mut params = Self::bolt_taxi_defaults();
        Self::apply_vehicle_reads(
            &mut params,
            |offset| read_f32_from_slice(bytes, offset),
            |offset| read_i32_from_slice(bytes, offset),
            |offset| read_vec3_from_slice(bytes, offset),
        );
        params
    }

    /// Extract per-car setup parameters from a [`VehicleOwnerState`].
    pub fn from_vehicle_owner(owner: &VehicleOwnerState) -> Self {
        Self::from_vehicle_bytes(owner.as_bytes())
    }

    /// Look up `car_actor` inside `session` and extract its live per-car setup
    /// parameters, falling back cleanly to [`Self::bolt_taxi_defaults`].
    pub fn from_session_car(session: &MissionLoadSession, car_actor: ActorReferenceId) -> Self {
        if let Some(loader) = session.loader() {
            if let Ok(car) = loader.content.actors.world.car(car_actor) {
                return Self::from_car_actor(car);
            }
        }
        Self::bolt_taxi_defaults()
    }

    fn apply_vehicle_reads(
        params: &mut Self,
        read_f32: impl Fn(usize) -> Option<f32>,
        read_i32: impl Fn(usize) -> Option<i32>,
        read_vec3: impl Fn(usize) -> Option<[f32; 3]>,
    ) {
        // Mass (kg): prefer live `mass`, fall back to `empty_mass`.
        let mass = read_f32(VEH_OFF_MASS)
            .filter(|&m| (300.0..=15_000.0).contains(&m))
            .or_else(|| read_f32(VEH_OFF_EMPTY_MASS).filter(|&m| (300.0..=15_000.0).contains(&m)));
        if let Some(m) = mass {
            params.mass_kg = m;
        }

        // Driven wheel radius (m): `drive_wheel_radius` or `circumference / TAU`.
        let wheel_radius = read_f32(VEH_OFF_DRIVE_WHEEL_RADIUS)
            .filter(|&r| (0.15..=1.2).contains(&r))
            .or_else(|| {
                read_f32(VEH_OFF_DRIVE_WHEEL_CIRCUMFERENCE)
                    .map(|c| c / TAU)
                    .filter(|&r| (0.15..=1.2).contains(&r))
            });
        if let Some(r) = wheel_radius {
            params.wheel_radius_m = r;
        }

        // Wheelbase (m): axle-to-axle Z span if initialized, else 62% of body length.
        let mut wheelbase_found = false;
        if let Some(front) = read_vec3(VEH_OFF_FRONT_AXLE_POS) {
            if let Some(rear) = read_vec3(VEH_OFF_REAR_AXLE_POS) {
                let span = (front[2] - rear[2]).abs();
                if (1.4..=6.5).contains(&span) {
                    params.wheelbase_m = span;
                    wheelbase_found = true;
                }
            }
        }
        if !wheelbase_found {
            if let Some(size) = read_vec3(VEH_OFF_VEHICLE_SIZE) {
                let est = size[2].abs() * 0.62;
                if (1.4..=6.5).contains(&est) {
                    params.wheelbase_m = est;
                }
            }
        }

        // Idle & redline RPM (`C_Vehicle` stores revolutions per second).
        if let Some(min_rps) = read_f32(VEH_OFF_MIN_ROTATIONS) {
            let idle_rpm = min_rps * 60.0;
            if (300.0..=2500.0).contains(&idle_rpm) {
                params.idle_rpm = idle_rpm;
            }
        }
        if let Some(max_rps) = read_f32(VEH_OFF_MAX_ROTATIONS) {
            let redline_rpm = max_rps * 60.0;
            if redline_rpm > params.idle_rpm + 800.0 && redline_rpm <= 12_000.0 {
                params.redline_rpm = redline_rpm;
            }
        }

        // Torque curve RPM knots (ordered strictly within [idle..redline]).
        let rpm_span = (params.redline_rpm - params.idle_rpm).max(800.0);
        params.peak_start_rpm = read_f32(VEH_OFF_PEAK_START_ROT)
            .map(|r| r * 60.0)
            .filter(|&r| r > params.idle_rpm + 50.0 && r < params.redline_rpm - 200.0)
            .unwrap_or(params.idle_rpm + rpm_span * 0.27);
        params.peak_end_rpm = read_f32(VEH_OFF_PEAK_END_ROT)
            .map(|r| r * 60.0)
            .filter(|&r| r >= params.peak_start_rpm && r < params.redline_rpm - 100.0)
            .unwrap_or((params.peak_start_rpm + rpm_span * 0.34).min(params.redline_rpm - 150.0));
        params.power_rpm = read_f32(VEH_OFF_POWER_ROT)
            .map(|r| r * 60.0)
            .filter(|&r| r > params.peak_end_rpm && r < params.redline_rpm)
            .unwrap_or((params.peak_end_rpm + rpm_span * 0.20).min(params.redline_rpm - 50.0));

        // Torque curve magnitudes (N·m).
        if let Some(t) = read_f32(VEH_OFF_MOMENT_AT_IDLE) {
            if (10.0..=2500.0).contains(&t) {
                params.torque_idle_nm = t;
            }
        }
        if let Some(t) = read_f32(VEH_OFF_MOMENT_PEAK) {
            if (20.0..=3000.0).contains(&t) {
                params.torque_peak_nm = t;
            }
        }
        if let Some(t) = read_f32(VEH_OFF_MOMENT_AT_POWER) {
            if (15.0..=3000.0).contains(&t) {
                params.torque_power_nm = t;
            }
        }
        if let Some(t) = read_f32(VEH_OFF_MOMENT_AT_MAX) {
            if (5.0..=2500.0).contains(&t) {
                params.torque_redline_nm = t;
            }
        }
        if let Some(b) = read_f32(VEH_OFF_ENGINE_BRAKING) {
            if (5.0..=600.0).contains(&b) {
                params.engine_braking_nm = b;
            }
        }
        if let Some(inertia) = read_f32(VEH_OFF_ENGINE_INERTIA) {
            if (0.04..=4.0).contains(&inertia) {
                params.engine_inertia = inertia;
            }
        }

        // Gear count & gear ratios (`gear_ratios[1..=max_gear]`).
        if let Some(gears) = read_i32(VEH_OFF_NUM_GEARS) {
            if (1..=MAX_FORWARD_GEARS as i32).contains(&gears) {
                params.max_gear = gears;
            }
        }
        if let Some(rev) = read_f32(VEH_OFF_REVERSE_GEAR_RATIO) {
            if (1.0..=45.0).contains(&rev) {
                params.reverse_gear_ratio = rev;
            }
        }

        let mut loaded_ratios = 0usize;
        for g in 1..=(params.max_gear as usize) {
            if let Some(ratio) = read_f32(VEH_OFF_GEAR_RATIOS + g * 4) {
                if (0.8..=45.0).contains(&ratio) {
                    params.forward_gear_ratios[g - 1] = ratio;
                    loaded_ratios += 1;
                }
            }
        }
        // If only a partial table was populated, keep ratios monotonically non-increasing.
        if loaded_ratios > 0 {
            for g in 1..(params.max_gear as usize) {
                if params.forward_gear_ratios[g] > params.forward_gear_ratios[g - 1] {
                    params.forward_gear_ratios[g] = params.forward_gear_ratios[g - 1] * 0.72;
                }
            }
        }

        // Shift points (`upshift_rotations[g]` / `downshift_rotations[g]` in rev/s).
        for g in 1..=(params.max_gear as usize) {
            let default_up = params.idle_rpm + rpm_span * 0.83;
            let default_down = if g == 1 {
                0.0
            } else {
                params.idle_rpm + rpm_span * 0.34
            };
            params.upshift_rpms[g - 1] = read_f32(VEH_OFF_UPSHIFT_ROT + g * 4)
                .map(|r| r * 60.0)
                .filter(|&r| r > params.idle_rpm + 300.0 && r <= params.redline_rpm)
                .unwrap_or(default_up);
            params.downshift_rpms[g - 1] = if g == 1 {
                0.0
            } else {
                read_f32(VEH_OFF_DOWNSHIFT_ROT + g * 4)
                    .map(|r| r * 60.0)
                    .filter(|&r| r >= params.idle_rpm && r < params.upshift_rpms[g - 1] - 250.0)
                    .unwrap_or(default_down)
            };
        }

        // Use the physical limit from wheel circumference, final gear and
        // engine rotations (mafia-re 2a0d9f5 game/vehicles/C_Vehicle.cpp:2892).
        // The separate max_speed field can still contain the constructor's
        // 35 km/h value after tuning. It is not a suitable drivetrain limiter.
        let top_speed = read_f32(VEH_OFF_TOP_GEAR_SPEED)
            .filter(|&s| (6.0..=90.0).contains(&s))
            .or_else(|| read_f32(VEH_OFF_MAX_SPEED).filter(|&s| (6.0..=90.0).contains(&s)));
        if let Some(s) = top_speed {
            params.max_forward_speed_mps = s;
        } else if loaded_ratios > 0 {
            let top_ratio = params.forward_gear_ratios[(params.max_gear as usize) - 1];
            let computed = (TAU * params.wheel_radius_m) / top_ratio * (params.redline_rpm / 60.0);
            if (8.0..=85.0).contains(&computed) {
                params.max_forward_speed_mps = computed;
            }
        }

        // Aerodynamic drag.
        if let Some(cd) = read_f32(VEH_OFF_DRAG_COEF) {
            if (0.03..=1.5).contains(&cd) {
                params.drag_coef = cd;
            }
        }
        if let Some(area) = read_f32(VEH_OFF_DRAG_AREA) {
            if (0.3..=8.0).contains(&area) {
                params.drag_area_m2 = area;
            }
        }

        // Brake & handbrake deceleration derived from force / mass.
        let brake_force = read_f32(VEH_OFF_BRAKE_FORCE)
            .filter(|&f| (2000.0..=80_000.0).contains(&f))
            .or_else(|| {
                read_f32(VEH_OFF_BRAKE_FORCE_MAX).filter(|&f| (2000.0..=80_000.0).contains(&f))
            });
        if let Some(f) = brake_force {
            params.brake_decel_mps2 = (f / params.mass_kg).clamp(8.0, 26.0);
        }
        if let Some(hf) = read_f32(VEH_OFF_HANDBRAKE_FORCE) {
            if (2000.0..=90_000.0).contains(&hf) {
                params.handbrake_decel_mps2 = (hf / params.mass_kg).clamp(10.0, 30.0);
            }
        }

        // Steering lock & turn-in speed.
        if let Some(slow) = read_f32(VEH_OFF_STEER_MAX_SLOW) {
            if (0.15..=0.90).contains(&slow) {
                params.steer_max_slow_rad = slow;
            }
        }
        if let Some(fast) = read_f32(VEH_OFF_STEER_MAX_FAST) {
            if (0.06..=params.steer_max_slow_rad).contains(&fast) {
                params.steer_max_fast_rad = fast;
            }
        }
        if let Some(speed) = read_f32(VEH_OFF_STEER_SPEED_SLOW) {
            if (0.5..=12.0).contains(&speed) {
                params.steer_speed_rad_s = speed;
            }
        }
        if let Some(ret) = read_f32(VEH_OFF_STEER_BACK_SPEED_SLOW) {
            if (0.5..=14.0).contains(&ret) {
                params.steer_return_speed_rad_s = ret;
            }
        }
    }

    /// Wheel circumference in meters (`2 * PI * wheel_radius_m`).
    pub fn wheel_circumference_m(&self) -> f32 {
        TAU * self.wheel_radius_m.max(0.15)
    }

    /// Combined drivetrain ratio for `gear` (`-1` = reverse, `0` = neutral,
    /// `1..=max_gear` = forward gears).
    pub fn gear_ratio(&self, gear: i32) -> f32 {
        if gear < 0 {
            self.reverse_gear_ratio.max(1.0)
        } else if gear == 0 {
            0.0
        } else {
            let idx = (gear as usize)
                .saturating_sub(1)
                .min(self.max_gear.clamp(1, MAX_FORWARD_GEARS as i32) as usize - 1);
            self.forward_gear_ratios[idx].max(0.8)
        }
    }

    /// Automatic upshift RPM threshold for forward `gear`.
    pub fn upshift_rpm(&self, gear: i32) -> f32 {
        if gear < 1 {
            return self.redline_rpm;
        }
        let idx = (gear as usize).saturating_sub(1).min(MAX_FORWARD_GEARS - 1);
        self.upshift_rpms[idx]
    }

    /// Automatic downshift RPM threshold for forward `gear`.
    pub fn downshift_rpm(&self, gear: i32) -> f32 {
        if gear <= 1 {
            return 0.0;
        }
        let idx = (gear as usize).saturating_sub(1).min(MAX_FORWARD_GEARS - 1);
        self.downshift_rpms[idx]
    }

    /// Idle throttle floor matching `C_Vehicle::InitCar` (`C_Vehicle.cpp:2989`)
    /// so the engine holds idle RPM against its own internal braking drag.
    pub fn idle_throttle(&self) -> f32 {
        let drag = (self.idle_rpm / self.redline_rpm.max(1.0)) * self.engine_braking_nm;
        let denom = drag + self.torque_idle_nm.max(1.0);
        (drag / denom).clamp(0.01, 0.35)
    }

    /// Piecewise-linear 4-segment torque curve matching `C_Vehicle::ComputeMoment`
    /// (`C_Vehicle_kernel.cpp:737-766`), returning net engine torque in N·m.
    pub fn compute_engine_torque_nm(&self, rpm: f32, throttle: f32) -> f32 {
        let t = clamp01(throttle);
        let min_rpm = if self.idle_rpm.is_finite() {
            self.idle_rpm.max(0.0)
        } else {
            800.0
        };
        let max_rpm = if self.redline_rpm.is_finite() {
            self.redline_rpm.max(min_rpm)
        } else {
            min_rpm.max(5000.0)
        };
        let r = if rpm.is_finite() {
            rpm.clamp(min_rpm, max_rpm)
        } else {
            min_rpm
        };
        let curve = if r <= self.peak_start_rpm {
            let span = (self.peak_start_rpm - min_rpm).max(1.0);
            let frac = ((r - min_rpm) / span).clamp(0.0, 1.0);
            self.torque_idle_nm + (self.torque_peak_nm - self.torque_idle_nm) * frac
        } else if r <= self.peak_end_rpm {
            self.torque_peak_nm
        } else if r <= self.power_rpm {
            let span = (self.power_rpm - self.peak_end_rpm).max(1.0);
            let frac = ((r - self.peak_end_rpm) / span).clamp(0.0, 1.0);
            self.torque_peak_nm + (self.torque_power_nm - self.torque_peak_nm) * frac
        } else {
            let span = (max_rpm - self.power_rpm).max(1.0);
            let frac = ((r - self.power_rpm) / span).clamp(0.0, 1.0);
            self.torque_power_nm + (self.torque_redline_nm - self.torque_power_nm) * frac
        };

        let engine_drag = (r / max_rpm.max(1.0)) * self.engine_braking_nm;
        let torque = (curve + engine_drag) * t - engine_drag;
        if torque.is_finite() {
            torque
        } else {
            0.0
        }
    }
}

// ============================================================================
// Part 2: Drivetrain, Suspension & Wheel Simulation
// ============================================================================

/// Persistent live vehicle drivetrain, suspension, and wheel rotation state.
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleDriveState {
    /// Longitudinal vehicle speed in `m/s` (positive forward, negative reverse).
    pub speed_mps: f32,
    /// Active gear (`-1` = reverse, `0` = neutral, `1..=max_gear` = forward).
    pub gear: i32,
    /// Pending gear during a clutch shift transition.
    pub target_gear: i32,
    /// Engine rotational speed in RPM.
    pub rpm: f32,
    /// Smoothed engine load (`0.0..=1.0`, matching `C_Vehicle::engine_load`).
    pub engine_load: f32,
    /// Clutch engagement (`0.0` disengaged .. `1.0` fully coupled).
    pub clutch_engagement: f32,
    /// Remaining shift clutch-transition time in seconds.
    pub shift_timer_s: f32,
    /// Cooldown preventing rapid back-to-back gear hunting.
    pub shift_cooldown_s: f32,
    /// Hold timer while braking at standstill before shifting into reverse.
    pub reverse_hold_s: f32,
    /// Current front-wheel steering angle in radians (`+` right, `-` left).
    pub front_steer_rad: f32,
    /// Smoothed handbrake rear-slip drift factor (`0.0..=1.0`).
    pub drift_slip: f32,
    /// Suspension chassis pitch angle in radians (`+` squat/nose-up, `-` brake dive).
    pub body_pitch_rad: f32,
    /// Suspension chassis pitch angular velocity (`rad/s`).
    pub body_pitch_vel: f32,
    /// Suspension chassis roll angle in radians (`+` lean left on right turn, `-` lean right).
    pub body_roll_rad: f32,
    /// Suspension chassis roll angular velocity (`rad/s`).
    pub body_roll_vel: f32,
    /// Accumulated front wheel rolling angle in radians `[0, TAU)`.
    pub wheel_spin_rad: f32,
    /// Accumulated rear wheel rolling angle in radians `[0, TAU)` (locks under handbrake).
    pub rear_wheel_spin_rad: f32,
    /// Real 2D lateral drift velocity in local vehicle `+right` direction (`m/s`),
    /// damped by tire cornering stiffness × `surface_grip` and reduced during
    /// handbrake for authentic 1930s oversteer/drift.
    pub lateral_slip_mps: f32,
    /// Vertical velocity (`m/s`, positive upward) while airborne or launching off crests.
    pub vertical_vel_mps: f32,
    /// Tracked vertical world height `Y` (`m`) when `ground_y` is provided.
    pub current_y: f32,
    /// `true` while the vehicle is airborne above `ground_y + AIRBORNE_LAUNCH_CLEARANCE_M`.
    pub airborne: bool,
    /// Downward impact speed (`m/s`, positive) emitted on the frame of touchdown, else `0.0`.
    pub landing_impact_mps: f32,
    /// Residual yaw angular spin velocity (`rad/s`) from off-center PIT/T-bone impacts
    /// and drift oversteer.
    pub yaw_vel_rps: f32,
    /// Catastrophic chassis rollover angle in radians (triggers `flipped` past `±1.35 rad`).
    pub rollover_angle_rad: f32,
    /// Catastrophic chassis rollover angular velocity (`rad/s`).
    pub rollover_vel_rps: f32,
    /// `true` when the vehicle has rolled over past `±ROLLOVER_FLIP_THRESHOLD_RAD`.
    pub flipped: bool,
}

impl Default for VehicleDriveState {
    fn default() -> Self {
        Self::new(&VehicleDriveParams::bolt_taxi_defaults())
    }
}

impl VehicleDriveState {
    /// Construct a fresh stationary drivetrain state initialized to `params.idle_rpm`
    /// in Neutral (`gear = 0`).
    pub fn new(params: &VehicleDriveParams) -> Self {
        Self {
            speed_mps: 0.0,
            gear: 0,
            target_gear: 0,
            rpm: if params.idle_rpm.is_finite() {
                params.idle_rpm.max(300.0)
            } else {
                DEFAULT_IDLE_RPM
            },
            engine_load: 0.0,
            clutch_engagement: 1.0,
            shift_timer_s: 0.0,
            shift_cooldown_s: 0.0,
            reverse_hold_s: 0.0,
            front_steer_rad: 0.0,
            drift_slip: 0.0,
            body_pitch_rad: 0.0,
            body_pitch_vel: 0.0,
            body_roll_rad: 0.0,
            body_roll_vel: 0.0,
            wheel_spin_rad: 0.0,
            rear_wheel_spin_rad: 0.0,
            lateral_slip_mps: 0.0,
            vertical_vel_mps: 0.0,
            current_y: 0.0,
            airborne: false,
            landing_impact_mps: 0.0,
            yaw_vel_rps: 0.0,
            rollover_angle_rad: 0.0,
            rollover_vel_rps: 0.0,
            flipped: false,
        }
    }

    /// Reset to a clean stationary idle state (e.g. when boarding or exiting a car).
    pub fn reset(&mut self, params: &VehicleDriveParams) {
        *self = Self::new(params);
    }

    /// Right a flipped or heavily rolled vehicle back onto its wheels cleanly.
    pub fn right_flipped_vehicle(&mut self) {
        self.rollover_angle_rad = 0.0;
        self.rollover_vel_rps = 0.0;
        self.flipped = false;
        self.body_roll_rad = 0.0;
        self.body_roll_vel = 0.0;
        self.lateral_slip_mps = 0.0;
        self.yaw_vel_rps = 0.0;
        self.vertical_vel_mps = 0.0;
        self.landing_impact_mps = 0.0;
    }

    /// Apply a one-shot world-space horizontal velocity impulse `[vx, vz]` (`m/s`)
    /// and yaw spin impulse (`rad/s`) projected into the vehicle's heading frame
    /// (Mafia LH: `fwd = [sin(yaw), cos(yaw)]`, `right = [cos(yaw), -sin(yaw)]`).
    pub fn apply_external_impulse(
        &mut self,
        vel_impulse_xz: [f32; 2],
        yaw_impulse: f32,
        heading_yaw_rad: f32,
    ) {
        let yaw = if heading_yaw_rad.is_finite() {
            heading_yaw_rad
        } else {
            0.0
        };
        let (sin_y, cos_y) = yaw.sin_cos();
        let fwd = [sin_y, cos_y];
        let right = [cos_y, -sin_y];
        let ix = if vel_impulse_xz[0].is_finite() {
            vel_impulse_xz[0].clamp(-40.0, 40.0)
        } else {
            0.0
        };
        let iz = if vel_impulse_xz[1].is_finite() {
            vel_impulse_xz[1].clamp(-40.0, 40.0)
        } else {
            0.0
        };
        let long_imp = ix * fwd[0] + iz * fwd[1];
        let lat_imp = ix * right[0] + iz * right[1];
        if long_imp.abs() > 1e-6 {
            self.speed_mps = flush_normal((self.speed_mps + long_imp).clamp(-60.0, 90.0));
        }
        if lat_imp.abs() > 1e-6 {
            self.lateral_slip_mps =
                flush_normal((self.lateral_slip_mps + lat_imp).clamp(-35.0, 35.0));
            self.body_roll_vel =
                flush_normal((self.body_roll_vel + lat_imp * 0.45).clamp(-12.0, 12.0));
            // Extreme lateral impacts (> 4.5 m/s delta-v) impart rollover angular momentum.
            if lat_imp.abs() > 4.5 {
                let excess = lat_imp.abs() - 4.5;
                let roll_kick = lat_imp.signum() * excess * 0.65;
                self.rollover_vel_rps =
                    flush_normal((self.rollover_vel_rps + roll_kick).clamp(-16.0, 16.0));
            }
        }
        if yaw_impulse.is_finite() && yaw_impulse.abs() > 1e-6 {
            let yaw_imp = yaw_impulse.clamp(-12.0, 12.0);
            self.yaw_vel_rps = flush_normal((self.yaw_vel_rps + yaw_imp).clamp(-12.0, 12.0));
        }
    }

    /// Combine longitudinal speed and lateral drift velocity into world-space XZ
    /// velocity `[vx, vz]` (`m/s`) for Mafia LH heading `heading_yaw_rad`.
    pub fn world_velocity_xz(&self, heading_yaw_rad: f32) -> [f32; 2] {
        let yaw = if heading_yaw_rad.is_finite() {
            heading_yaw_rad
        } else {
            0.0
        };
        let (sin_y, cos_y) = yaw.sin_cos();
        let fwd = [sin_y, cos_y];
        let right = [cos_y, -sin_y];
        let v_long = flush_normal(self.speed_mps);
        let v_lat = flush_normal(self.lateral_slip_mps);
        [
            flush_normal(fwd[0] * v_long + right[0] * v_lat),
            flush_normal(fwd[1] * v_long + right[1] * v_lat),
        ]
    }
}

/// Per-frame output of [`step_vehicle_drive`] used by `session_game_tick.rs`,
/// HUD telemetry, chassis/wheel visual updates, and [`GameplayAudioBridge`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VehicleDriveStepOutput {
    pub speed_mps: f32,
    /// Signed pedal fraction that supplied wheel power after gear selection,
    /// clutch, service brake, handbrake and the drivetrain speed limit.
    pub applied_throttle: f32,
    pub speed_kmh: f32,
    pub yaw_rate_rad_s: f32,
    pub gear: i32,
    pub rpm: f32,
    pub rpm_norm: f32,
    pub engine_load: f32,
    pub clutch_engagement: f32,
    pub just_shifted: bool,
    pub long_accel_mps2: f32,
    pub lat_accel_mps2: f32,
    /// Positive = squat (nose up on acceleration), negative = nose-dive (braking).
    pub body_pitch_rad: f32,
    /// Positive = lean left (right turn), negative = lean right (left turn).
    pub body_roll_rad: f32,
    pub front_steer_rad: f32,
    pub wheel_spin_rad: f32,
    pub rear_wheel_spin_rad: f32,
    pub skid_intensity: f32,
    /// Local lateral drift velocity (`m/s`).
    pub lateral_slip_mps: f32,
    /// Tracked vertical world height `Y` (`m`).
    pub current_y: f32,
    /// `true` while airborne above `ground_y + AIRBORNE_LAUNCH_CLEARANCE_M`.
    pub airborne: bool,
    /// Touchdown vertical impact speed (`m/s`) on landing frame, else `0.0`.
    pub landing_impact_mps: f32,
    /// Catastrophic rollover angle (`rad`).
    pub rollover_angle_rad: f32,
    /// `true` when flipped beyond `±ROLLOVER_FLIP_THRESHOLD_RAD`.
    pub flipped: bool,
}

/// Per-frame control inputs for [`step_vehicle_drive_with_input`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VehicleDriveInput {
    /// Accelerator pedal (`0.0..=1.0`).
    pub throttle: f32,
    /// Brake / reverse pedal (`0.0..=1.0`).
    pub brake: f32,
    /// Handbrake / rear-wheel lockup toggle.
    pub handbrake: bool,
    /// Steering wheel input (`-1.0` full left .. `+1.0` full right).
    pub steer: f32,
    /// When `true`, disables automatic upshift/downshift and holds the
    /// player's selected gear (`-1` Reverse, `0` Neutral, `1..=max_gear`).
    pub manual_transmission: bool,
    /// One-shot manual shift request (`+1` shift up, `-1` shift down, `0` hold).
    pub manual_shift_delta: i8,
    /// When `true`, the fuel tank is empty: engine drive power is cut and engine RPM stalls to `0.0`,
    /// while coasting drag, service braking, handbrake, and steering continue to work cleanly.
    pub fuel_empty: bool,
}

/// Per-frame 6-DOF environment and external-impact inputs for
/// [`step_vehicle_drive_6dof`].
///
/// Kept as a companion struct to [`VehicleDriveInput`] so all existing callers
/// constructing `VehicleDriveInput` struct literals keep compiling unchanged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehicleDrive6DofInput {
    /// Longitudinal road grade sine (`> 0.0` uphill, `< 0.0` downhill; default `0.0`).
    pub slope_sin: f32,
    /// Surface grip multiplier (asphalt `1.0`, cobble `0.88`, dirt/grass `0.65`,
    /// wet `×0.82`; default `1.0`).
    pub surface_grip: f32,
    /// Terrain height `Y` directly beneath the vehicle when known (`Some(gy)`
    /// enables vertical gravity, crest launch, airborne freefall, and touchdown
    /// landing impact; default `None`).
    pub ground_y: Option<f32>,
    /// One-shot world-space horizontal velocity impulse `[vx, vz]` (`m/s`; default `[0.0, 0.0]`).
    pub external_vel_impulse_xz: [f32; 2],
    /// One-shot yaw angular-velocity impulse (`rad/s`) from PIT/T-bone impacts (default `0.0`).
    pub external_yaw_impulse: f32,
    /// Vehicle heading yaw in radians (Mafia LH: `fwd = [sin(yaw), cos(yaw)]`,
    /// `right = [cos(yaw), -sin(yaw)]`; default `0.0`).
    pub heading_yaw_rad: f32,
}

impl Default for VehicleDrive6DofInput {
    fn default() -> Self {
        Self {
            slope_sin: 0.0,
            surface_grip: SURFACE_GRIP_ASPHALT,
            ground_y: None,
            external_vel_impulse_xz: [0.0, 0.0],
            external_yaw_impulse: 0.0,
            heading_yaw_rad: 0.0,
        }
    }
}

/// Step one frame of authentic `C_Vehicle`-grounded drivetrain, braking,
/// handbrake drift, spring-damper suspension, and wheel rolling/steering
/// using Mafia's automatic gearbox (`manual_transmission = false`).
///
/// Control mapping matches Mafia's automatic gearbox (`C_Vehicle::SetPower` /
/// `SetBrake` with `auto_gearing = true`):
/// - `throttle` (`0..=1`): accelerates forward (or brakes & shifts to gear 1 while reversing).
/// - `brake` (`0..=1`): brakes while moving forward; at standstill engages Reverse (`-1`)
///   and accelerates backward.
/// - `handbrake`: locks rear wheels with strong deceleration and adds rear-slip yaw
///   boost while cornering at speed.
/// - `steer` (`-1..=1`): `-1` = full left, `+1` = full right.
pub fn step_vehicle_drive(
    state: &mut VehicleDriveState,
    params: &VehicleDriveParams,
    throttle: f32,
    brake: f32,
    handbrake: bool,
    steer: f32,
    dt_s: f32,
) -> VehicleDriveStepOutput {
    step_vehicle_drive_with_input(
        state,
        params,
        VehicleDriveInput {
            throttle,
            brake,
            handbrake,
            steer,
            manual_transmission: false,
            manual_shift_delta: 0,
            fuel_empty: false,
        },
        dt_s,
    )
}

/// Step one frame of authentic `C_Vehicle`-grounded drivetrain, braking,
/// handbrake drift, spring-damper suspension, and wheel rolling/steering with
/// full [`VehicleDriveInput`] support (including manual transmission).
pub fn step_vehicle_drive_with_input(
    state: &mut VehicleDriveState,
    params: &VehicleDriveParams,
    input: VehicleDriveInput,
    dt_s: f32,
) -> VehicleDriveStepOutput {
    step_vehicle_drive_6dof(state, params, input, VehicleDrive6DofInput::default(), dt_s)
}

/// Step one frame of full 6-DOF vehicle dynamics: authentic `C_Vehicle`
/// drivetrain, slope gravity (`-9.81 * slope_sin`), surface-grip-scaled tire
/// traction and 2D lateral drift (`lateral_slip_mps`), airborne gravity &
/// touchdown impact (`ground_y`), PIT/T-bone yaw spin (`yaw_vel_rps`), and
/// catastrophic rollover (`rollover_angle_rad` / `flipped`).
pub fn step_vehicle_drive_6dof(
    state: &mut VehicleDriveState,
    params: &VehicleDriveParams,
    input: VehicleDriveInput,
    env: VehicleDrive6DofInput,
    dt_s: f32,
) -> VehicleDriveStepOutput {
    let throttle = clamp01(input.throttle);
    let brake = clamp01(input.brake);
    let handbrake = input.handbrake;
    let steer_input = clamp_signed(input.steer);
    let manual_transmission = input.manual_transmission;
    let manual_shift_delta = input.manual_shift_delta.signum() as i32;
    let fuel_empty = input.fuel_empty;
    let slope_sin = if env.slope_sin.is_finite() {
        env.slope_sin.clamp(-0.75, 0.75)
    } else {
        0.0
    };
    let slope_cos = (1.0 - slope_sin * slope_sin).max(0.0).sqrt();
    let surface_grip = if env.surface_grip.is_finite() && env.surface_grip > 0.0 {
        env.surface_grip.clamp(0.15, 1.5)
    } else {
        SURFACE_GRIP_ASPHALT
    };
    let ground_y = env.ground_y.filter(|y| y.is_finite());
    let dt = if dt_s.is_finite() && dt_s > 0.0 {
        dt_s.min(0.1)
    } else {
        0.0
    };

    let idle_rpm = if params.idle_rpm.is_finite() {
        params.idle_rpm.max(300.0)
    } else {
        800.0
    };
    let redline_rpm = if params.redline_rpm.is_finite() {
        params.redline_rpm.max(idle_rpm + 600.0)
    } else {
        idle_rpm + 4200.0
    };
    let max_gear = params.max_gear.clamp(1, MAX_FORWARD_GEARS as i32);
    let mass = params.mass_kg.max(300.0);
    let wheel_radius = params.wheel_radius_m.max(0.15);
    let circumference = TAU * wheel_radius;
    let wheelbase = params.wheelbase_m.max(1.2);

    if fuel_empty {
        state.rpm = 0.0;
        state.engine_load = 0.0;
    } else if !state.rpm.is_finite() || state.rpm < idle_rpm {
        state.rpm = idle_rpm;
    }

    if dt <= 0.0 {
        let (rpm_out, rpm_norm) = if fuel_empty {
            (0.0, 0.0)
        } else {
            let clamped = flush_normal(state.rpm.clamp(idle_rpm, redline_rpm));
            (
                clamped,
                clamp01((clamped - idle_rpm) / (redline_rpm - idle_rpm)),
            )
        };
        return VehicleDriveStepOutput {
            speed_mps: flush_normal(state.speed_mps),
            applied_throttle: 0.0,
            speed_kmh: flush_normal(state.speed_mps.abs() * 3.6),
            yaw_rate_rad_s: 0.0,
            gear: state.gear,
            rpm: rpm_out,
            rpm_norm,
            engine_load: if fuel_empty {
                0.0
            } else {
                clamp01(state.engine_load)
            },
            clutch_engagement: clamp01(state.clutch_engagement),
            just_shifted: false,
            long_accel_mps2: 0.0,
            lat_accel_mps2: 0.0,
            body_pitch_rad: flush_normal(state.body_pitch_rad),
            body_roll_rad: flush_normal(state.body_roll_rad),
            front_steer_rad: flush_normal(state.front_steer_rad),
            wheel_spin_rad: state.wheel_spin_rad,
            rear_wheel_spin_rad: state.rear_wheel_spin_rad,
            skid_intensity: 0.0,
            lateral_slip_mps: flush_normal(state.lateral_slip_mps),
            current_y: flush_normal(state.current_y),
            airborne: state.airborne,
            landing_impact_mps: 0.0,
            rollover_angle_rad: flush_normal(state.rollover_angle_rad),
            flipped: state.flipped,
        };
    }

    // 0a. Clear transient per-frame landing impact and apply any one-shot external
    //     velocity/yaw collision impulses (PIT maneuvers, T-bones, tram hits).
    state.landing_impact_mps = 0.0;
    state.apply_external_impulse(
        env.external_vel_impulse_xz,
        env.external_yaw_impulse,
        env.heading_yaw_rad,
    );

    // 0b. Vertical gravity / airborne freefall / touchdown tracking when `ground_y` is supplied.
    if let Some(gy) = ground_y {
        if !state.current_y.is_finite() {
            state.current_y = gy;
        }
        if !state.vertical_vel_mps.is_finite() {
            state.vertical_vel_mps = 0.0;
        }
        if !state.airborne {
            if state.current_y > gy + AIRBORNE_LAUNCH_CLEARANCE_M || state.vertical_vel_mps > 0.5 {
                state.airborne = true;
            } else {
                state.current_y = flush_normal(gy);
                state.vertical_vel_mps = 0.0;
            }
        }
        if state.airborne {
            state.vertical_vel_mps = flush_normal(state.vertical_vel_mps - GRAVITY_MPS2 * dt);
            state.current_y = flush_normal(state.current_y + state.vertical_vel_mps * dt);
            if state.current_y <= gy {
                let impact = (-state.vertical_vel_mps).max(0.0);
                state.current_y = flush_normal(gy);
                state.vertical_vel_mps = 0.0;
                state.airborne = false;
                state.landing_impact_mps = flush_normal(impact);
                if impact > 1.0 {
                    state.body_pitch_vel = flush_normal(
                        (state.body_pitch_vel - (impact * 0.25).min(2.0)).clamp(-6.0, 6.0),
                    );
                }
            }
        }
    } else {
        state.airborne = false;
        state.vertical_vel_mps = 0.0;
    }

    let tires_on_ground = !state.airborne && !state.flipped;

    state.shift_cooldown_s = (state.shift_cooldown_s - dt).max(0.0);
    let prev_speed = flush_normal(state.speed_mps);
    let mut just_shifted = false;

    // 1. Gear selection & clutch transition (manual or automatic).
    if manual_transmission {
        state.shift_timer_s = 0.0;
        state.reverse_hold_s = 0.0;
        state.gear = state.gear.clamp(-1, max_gear);
        state.target_gear = state.gear;
        if manual_shift_delta != 0 {
            let next_gear = (state.gear + manual_shift_delta).clamp(-1, max_gear);
            if next_gear != state.gear {
                state.gear = next_gear;
                state.target_gear = next_gear;
                state.clutch_engagement = 0.25;
                state.shift_cooldown_s = 0.0;
                just_shifted = true;
            }
        } else {
            state.clutch_engagement = move_toward(state.clutch_engagement, 1.0, 5.5 * dt);
        }
    } else if state.shift_timer_s > 0.0 {
        state.shift_timer_s = (state.shift_timer_s - dt).max(0.0);
        // First half disengages clutch, midpoint commits new gear, second half re-engages.
        const SHIFT_TOTAL_S: f32 = 0.18;
        let progress = 1.0 - (state.shift_timer_s / SHIFT_TOTAL_S).clamp(0.0, 1.0);
        if progress < 0.45 {
            state.clutch_engagement = (1.0 - (progress / 0.45) * 0.85).clamp(0.15, 1.0);
        } else {
            if state.gear != state.target_gear {
                state.gear = state.target_gear;
                just_shifted = true;
            }
            let reengage = ((progress - 0.45) / 0.55).clamp(0.0, 1.0);
            state.clutch_engagement = (0.15 + reengage * 0.85).clamp(0.15, 1.0);
        }
    } else {
        state.clutch_engagement = move_toward(state.clutch_engagement, 1.0, 5.5 * dt);

        if fuel_empty {
            state.reverse_hold_s = 0.0;
        } else if state.gear == 0 {
            // Neutral: rev freely if handbrake is held, otherwise engage gear 1 or Reverse.
            if !handbrake {
                if throttle > 0.05 && prev_speed >= -0.35 {
                    state.gear = 1;
                    state.target_gear = 1;
                    state.reverse_hold_s = 0.0;
                    just_shifted = true;
                } else if brake > 0.05 && throttle <= 0.05 && prev_speed <= 0.35 {
                    state.gear = -1;
                    state.target_gear = -1;
                    state.reverse_hold_s = 0.0;
                    just_shifted = true;
                }
            }
        } else if state.gear > 0 {
            // Forward gear automatic upshift / downshift / reverse engagement.
            let ratio = params.gear_ratio(state.gear);
            let coupled_rpm = (prev_speed.abs() / circumference) * ratio * 60.0;
            let shift_eval_rpm = state.rpm.max(coupled_rpm);

            if brake > 0.20 && throttle <= 0.05 && prev_speed <= 0.30 && !handbrake {
                state.reverse_hold_s += dt;
                if state.reverse_hold_s >= 0.08 || prev_speed <= 0.05 {
                    state.gear = -1;
                    state.target_gear = -1;
                    state.reverse_hold_s = 0.0;
                    state.shift_cooldown_s = 0.25;
                    just_shifted = true;
                }
            } else {
                state.reverse_hold_s = 0.0;
                if state.shift_cooldown_s <= 0.0 && !handbrake {
                    let up_rpm = params.upshift_rpm(state.gear);
                    let down_rpm = params.downshift_rpm(state.gear);
                    if state.gear < max_gear
                        && throttle > 0.15
                        && brake < 0.1
                        && shift_eval_rpm >= up_rpm
                    {
                        state.target_gear = state.gear + 1;
                        state.shift_timer_s = 0.18;
                        state.shift_cooldown_s = 0.35;
                    } else if state.gear > 1 && coupled_rpm <= down_rpm {
                        state.target_gear = state.gear - 1;
                        state.shift_timer_s = 0.14;
                        state.shift_cooldown_s = 0.30;
                    } else if state.gear > 1 && throttle > 0.78 && brake < 0.05 {
                        // Kickdown when flooring throttle in a tall gear if lower gear stays safe.
                        let lower_ratio = params.gear_ratio(state.gear - 1);
                        let lower_rpm = (prev_speed.abs() / circumference) * lower_ratio * 60.0;
                        if lower_rpm < redline_rpm * 0.84
                            && coupled_rpm < params.upshift_rpm(state.gear) * 0.62
                        {
                            state.target_gear = state.gear - 1;
                            state.shift_timer_s = 0.14;
                            state.shift_cooldown_s = 0.35;
                        }
                    }
                }
            }
        } else {
            // Reverse gear (`gear == -1`): forward pedal brakes then shifts back to gear 1.
            if throttle > 0.10 && prev_speed >= -0.35 && !handbrake {
                state.gear = 1;
                state.target_gear = 1;
                state.reverse_hold_s = 0.0;
                state.shift_cooldown_s = 0.25;
                just_shifted = true;
            }
        }
    }

    // 2. Resolve effective engine throttle & service braking for current gear.
    let (engine_throttle, service_brake) = if fuel_empty {
        // Empty tank cuts both forward and reverse drive power while preserving braking.
        let effective_brake = if manual_transmission {
            brake
        } else if prev_speed < -0.05 {
            throttle.max(brake)
        } else {
            brake
        };
        (0.0, effective_brake)
    } else if manual_transmission {
        // In manual mode: accelerator always drives the selected gear (including Reverse),
        // and brake pedal always applies service brakes without auto-reversing.
        (throttle, brake)
    } else if state.gear < 0 {
        // In automatic reverse: `brake` pedal drives backward, `throttle` pedal brakes forward.
        (brake, throttle)
    } else {
        (throttle, brake)
    };

    // 3. Engine torque & RPM integration with clutch / rev-match smoothing.
    let active_throttle = if fuel_empty {
        0.0
    } else if handbrake && state.gear != 0 {
        params.idle_throttle()
    } else {
        engine_throttle.max(params.idle_throttle())
    };
    let torque_nm = if fuel_empty {
        0.0
    } else {
        params.compute_engine_torque_nm(state.rpm, active_throttle)
    };

    // Smooth engine load (0..1) for audio modulation.
    if fuel_empty {
        state.engine_load = 0.0;
    } else {
        let target_load = if state.gear == 0 {
            engine_throttle * 0.75
        } else if torque_nm > 0.0 {
            (engine_throttle * 0.75
                + (torque_nm / params.torque_peak_nm.max(1.0)).clamp(0.0, 1.0) * 0.25)
                .clamp(0.0, 1.0)
        } else {
            0.0
        };
        let load_rate = if target_load > state.engine_load {
            6.5
        } else {
            4.5
        };
        state.engine_load = move_toward(state.engine_load, target_load, load_rate * dt);
    }

    let gear_ratio = params.gear_ratio(state.gear);
    let wheel_coupled_rpm = if state.gear == 0 {
        idle_rpm
    } else {
        ((prev_speed.abs() / circumference) * gear_ratio * 60.0).clamp(idle_rpm, redline_rpm)
    };

    if fuel_empty {
        // Stalled engine: RPM drops to 0.0 cleanly.
        state.rpm = 0.0;
    } else if state.gear == 0 || (handbrake && prev_speed.abs() < 0.2) || !tires_on_ground {
        // Free-revving in Neutral, held stationary by handbrake, or wheels unloaded in midair.
        let free_accel_rpm_s = (torque_nm / (params.engine_inertia.max(0.05) * TAU)) * 18.0;
        let target_free = (idle_rpm + engine_throttle * (redline_rpm - idle_rpm) * 0.92)
            .clamp(idle_rpm, redline_rpm);
        let raw_next = (state.rpm + free_accel_rpm_s * dt).clamp(idle_rpm, redline_rpm);
        let alpha = (6.0 * dt).min(1.0);
        state.rpm = (raw_next + (target_free - raw_next) * alpha).clamp(idle_rpm, redline_rpm);
    } else if state.shift_timer_s > 0.0 {
        // Clutch rev-match smoothing toward the destination gear's coupled RPM.
        let next_ratio = params.gear_ratio(state.target_gear);
        let match_rpm =
            ((prev_speed.abs() / circumference) * next_ratio * 60.0).clamp(idle_rpm, redline_rpm);
        let rev_match_alpha = (11.0 * dt).min(1.0);
        state.rpm =
            (state.rpm + (match_rpm - state.rpm) * rev_match_alpha).clamp(idle_rpm, redline_rpm);
    } else {
        // Coupled drivetrain with realistic low-speed launch slip below ~1750 RPM.
        let slip_rpm = (idle_rpm + (redline_rpm - idle_rpm) * 0.26).min(redline_rpm);
        let launch_rev = if prev_speed.abs() < 4.0 && engine_throttle > 0.05 {
            idle_rpm + engine_throttle * (slip_rpm - idle_rpm)
        } else {
            idle_rpm
        };
        let target_rpm = wheel_coupled_rpm
            .max(launch_rev)
            .clamp(idle_rpm, redline_rpm);
        let couple_rate = 10.0 + 8.0 * state.clutch_engagement;
        let alpha = (couple_rate * dt).min(1.0);
        state.rpm = (state.rpm + (target_rpm - state.rpm) * alpha).clamp(idle_rpm, redline_rpm);
    }

    // 4. Longitudinal forces: drive, slope gravity (`-9.81 * slope_sin`),
    //    aero drag, rolling resistance, braking, and handbrake.
    let max_grip_force = TIRE_LONG_MU * surface_grip * mass * GRAVITY_MPS2 * slope_cos;
    let drive_sign = if state.gear < 0 {
        -1.0_f32
    } else if state.gear > 0 {
        1.0_f32
    } else {
        0.0_f32
    };

    let gear_redline_speed_mps = if gear_ratio > 0.0 {
        (redline_rpm / 60.0) * circumference / gear_ratio
    } else {
        0.0
    };
    let active_forward_cap = if manual_transmission && state.gear > 0 {
        params.max_forward_speed_mps.min(gear_redline_speed_mps)
    } else {
        params.max_forward_speed_mps
    };

    let speed_cap_reached = (state.gear > 0 && prev_speed >= active_forward_cap)
        || (state.gear < 0 && prev_speed <= -params.max_reverse_speed_mps);

    let mut wheel_drive_force =
        if tires_on_ground && !fuel_empty && state.gear != 0 && !handbrake && service_brake <= 0.05
        {
            let raw_force = (torque_nm * gear_ratio * state.clutch_engagement) / wheel_radius;
            let clamped_force = if speed_cap_reached && raw_force > 0.0 {
                0.0
            } else {
                raw_force.clamp(-max_grip_force * 0.45, max_grip_force)
            };
            // Engine braking should not push a stopped car backward.
            if clamped_force < 0.0 && prev_speed.abs() < 0.15 {
                0.0
            } else {
                drive_sign * clamped_force
            }
        } else {
            0.0
        };

    // If reversing with forward pedal or moving forward with brake pedal, cut drive force.
    if service_brake > 0.05 && prev_speed.abs() > 0.05 {
        wheel_drive_force = 0.0;
    }

    // Longitudinal slope gravity acceleration (`-9.81 * slope_sin`, uphill slows car,
    // downhill rolls unbraked/neutral cars cleanly).
    let slope_accel = if !state.airborne {
        -GRAVITY_MPS2 * slope_sin
    } else {
        0.0
    };

    let aero_drag_force =
        AERO_DRAG_FACTOR * params.drag_coef * params.drag_area_m2 * prev_speed * prev_speed;
    let roll_resist_force = if tires_on_ground {
        params.rolling_resistance_coef * mass * GRAVITY_MPS2 * slope_cos
    } else if state.flipped {
        // Roof-slide metal friction decelerates a flipped chassis.
        0.65 * mass * GRAVITY_MPS2
    } else {
        0.0
    };
    let roll_resist_accel = roll_resist_force / mass;

    let mut next_speed = prev_speed + (wheel_drive_force / mass + slope_accel) * dt;
    if manual_transmission
        && state.gear > 0
        && wheel_drive_force > 0.0
        && prev_speed <= active_forward_cap
        && next_speed > active_forward_cap
    {
        next_speed = active_forward_cap;
    }

    // Apply opposing drag & rolling/roof resistance smoothly without crossing zero.
    let passive_decel = (aero_drag_force + roll_resist_force) / mass;
    if next_speed.abs() > 1e-4 {
        next_speed = move_toward(next_speed, 0.0, passive_decel * dt);
    }

    // Apply service brake deceleration (always opposes current motion, scaled on low grip).
    let brake_grip_scale = surface_grip.clamp(0.45, 1.15);
    let mut active_brake_decel = 0.0_f32;
    if tires_on_ground && service_brake > 0.01 && next_speed.abs() > 1e-4 {
        let decel = service_brake * params.brake_decel_mps2 * brake_grip_scale;
        active_brake_decel = decel;
        next_speed = move_toward(next_speed, 0.0, decel * dt);
    }

    // Apply handbrake deceleration (strong rear lockup, scaled on low grip).
    if tires_on_ground && handbrake && next_speed.abs() > 1e-4 {
        let decel = params.handbrake_decel_mps2 * brake_grip_scale;
        active_brake_decel = active_brake_decel.max(decel);
        next_speed = move_toward(next_speed, 0.0, decel * dt);
    }

    // Settle tiny residual crawl to exact zero when no throttle is pressed and slope
    // gravity does not overcome rolling resistance (or when brakes hold the vehicle).
    let held_by_brakes = tires_on_ground && (handbrake || service_brake > 0.05);
    if engine_throttle <= 0.02
        && next_speed.abs() < 0.03
        && (held_by_brakes || slope_accel.abs() <= roll_resist_accel + 1e-4)
    {
        next_speed = 0.0;
    }

    let max_reverse = if params.max_reverse_speed_mps.is_finite() {
        params.max_reverse_speed_mps.max(0.0)
    } else {
        0.0
    };
    let max_forward = if params.max_forward_speed_mps.is_finite() {
        params.max_forward_speed_mps.max(0.0)
    } else {
        0.0
    };
    next_speed = if next_speed.is_finite() {
        flush_normal(next_speed.clamp(-max_reverse, max_forward))
    } else {
        0.0
    };
    state.speed_mps = next_speed;

    let long_accel_mps2 = ((next_speed - prev_speed) / dt).clamp(-28.0, 20.0);

    // 5. Speed-sensitive front wheel steering, handbrake drift, 2D lateral slip
    //    (`lateral_slip_mps`), and residual yaw spin (`yaw_vel_rps`).
    let speed_blend =
        (1.0 - (next_speed.abs() / params.max_forward_speed_mps.max(1.0))).clamp(0.0, 1.0);
    let max_steer = params.steer_max_fast_rad
        + (params.steer_max_slow_rad - params.steer_max_fast_rad) * speed_blend;
    let target_steer = steer_input * max_steer;
    let turning_outward = target_steer.abs() > state.front_steer_rad.abs()
        && target_steer * state.front_steer_rad >= 0.0;
    let steer_rate = if turning_outward {
        params.steer_speed_rad_s
    } else {
        params.steer_return_speed_rad_s
    };
    state.front_steer_rad = flush_normal(move_toward(
        state.front_steer_rad,
        target_steer,
        steer_rate * dt,
    ));

    // Handbrake drift slip ramps up when handbrake is pulled while cornering at speed.
    let drifting = tires_on_ground
        && handbrake
        && next_speed.abs() > 2.5
        && state.front_steer_rad.abs() > 0.02;
    let drift_target = if drifting {
        ((next_speed.abs() - 2.5) / 8.0).clamp(0.25, 1.0)
    } else {
        0.0
    };
    let drift_rate = if drifting { 5.5 } else { 4.0 };
    state.drift_slip = move_toward(state.drift_slip, drift_target, drift_rate * dt);

    let yaw_boost = 1.0 + (params.handbrake_yaw_boost - 1.0).max(0.0) * state.drift_slip;
    let ackermann_yaw = if tires_on_ground {
        (next_speed / wheelbase) * state.front_steer_rad.tan() * yaw_boost
    } else {
        0.0
    };

    // Oversteer yaw kick when drifting under handbrake or sliding laterally on low grip.
    if drifting {
        let oversteer_kick =
            state.front_steer_rad.signum() * state.drift_slip * (1.2 / surface_grip.max(0.4)) * dt;
        state.yaw_vel_rps = flush_normal((state.yaw_vel_rps + oversteer_kick).clamp(-8.0, 8.0));
    }

    // Damp residual yaw spin velocity via tire self-aligning torque × surface_grip.
    let yaw_damp_rate = if state.airborne {
        0.35
    } else if state.flipped {
        4.5
    } else if handbrake {
        2.0 * surface_grip
    } else {
        5.2 * surface_grip
    };
    let yaw_decay = (-yaw_damp_rate * dt).exp();
    state.yaw_vel_rps = flush_normal(state.yaw_vel_rps * yaw_decay);
    if state.yaw_vel_rps.abs() < 1e-4 {
        state.yaw_vel_rps = 0.0;
    }

    let yaw_rate_rad_s = flush_normal(ackermann_yaw + state.yaw_vel_rps);
    let lat_accel_mps2 = flush_normal((next_speed * yaw_rate_rad_s).clamp(-18.0, 18.0));

    // 2D lateral drift velocity (`lateral_slip_mps`):
    // Excess lateral centripetal demand beyond tire grip budget kicks the tail outward;
    // tire cornering stiffness × `surface_grip` (reduced under handbrake) damps slip.
    if !state.lateral_slip_mps.is_finite() {
        state.lateral_slip_mps = 0.0;
    }
    if tires_on_ground {
        let base_lat_grip = 8.5 * surface_grip * slope_cos;
        let lat_grip_budget = if handbrake {
            base_lat_grip * 0.28
        } else {
            base_lat_grip
        };
        let demanded_lat = (next_speed * yaw_rate_rad_s).clamp(-22.0, 22.0);
        let supported_lat = demanded_lat.clamp(-lat_grip_budget, lat_grip_budget);
        let slip_drive = -(demanded_lat - supported_lat);
        let cornering_stiffness = if handbrake {
            2.1 * surface_grip
        } else {
            7.8 * surface_grip
        };
        let next_lat =
            (state.lateral_slip_mps + slip_drive * dt) * (-cornering_stiffness * dt).exp();
        state.lateral_slip_mps = flush_normal(next_lat.clamp(-30.0, 30.0));
        if state.lateral_slip_mps.abs() < 1e-3 && slip_drive.abs() < 0.05 {
            state.lateral_slip_mps = 0.0;
        }
    } else if state.flipped {
        state.lateral_slip_mps = flush_normal(move_toward(state.lateral_slip_mps, 0.0, 6.5 * dt));
    } else {
        // Airborne: minimal aerodynamic lateral damping.
        state.lateral_slip_mps = flush_normal(state.lateral_slip_mps * (-0.25 * dt).exp());
    }

    // 6. Spring-damper suspension body pitch (squat/dive) & body roll (corner lean),
    //    plus catastrophic rollover integration (`rollover_angle_rad` / `flipped`).
    // Positive `long_accel` (accelerating forward) -> rear squats, nose pitches UP (+pitch).
    // Negative `long_accel` (braking forward) -> nose dives DOWN (-pitch).
    // Positive `lat_accel` (turning right) -> body leans outward LEFT (+roll in LS3DF).
    let max_pitch = params.max_pitch_rad.abs().max(0.01);
    let max_roll = params.max_roll_rad.abs().max(0.01);
    let target_pitch = (long_accel_mps2 * params.pitch_accel_gain).clamp(-max_pitch, max_pitch);
    let target_roll = (lat_accel_mps2 * params.roll_accel_gain).clamp(-max_roll, max_roll);

    if !state.rollover_angle_rad.is_finite() {
        state.rollover_angle_rad = 0.0;
    }
    if !state.rollover_vel_rps.is_finite() {
        state.rollover_vel_rps = 0.0;
    }
    // Extreme sideways tripping on high-grip pavement can also excite rollover momentum.
    if tires_on_ground && state.lateral_slip_mps.abs() > 11.0 && surface_grip >= 0.85 {
        let trip =
            state.lateral_slip_mps.signum() * (state.lateral_slip_mps.abs() - 11.0) * 1.4 * dt;
        state.rollover_vel_rps = flush_normal((state.rollover_vel_rps + trip).clamp(-16.0, 16.0));
    }

    // Sub-step suspension & rollover integration for unconditional stability up to dt = 0.1s.
    let sub_steps = ((dt / 0.016).ceil() as u32).clamp(1, 8);
    let sub_dt = dt / (sub_steps as f32);
    for _ in 0..sub_steps {
        let pitch_acc = params.pitch_stiffness * (target_pitch - state.body_pitch_rad)
            - params.pitch_damping * state.body_pitch_vel;
        state.body_pitch_vel += pitch_acc * sub_dt;
        state.body_pitch_rad =
            (state.body_pitch_rad + state.body_pitch_vel * sub_dt).clamp(-max_pitch, max_pitch);
        if state.body_pitch_rad.abs() >= max_pitch - 1e-6
            && state.body_pitch_rad * state.body_pitch_vel > 0.0
        {
            state.body_pitch_vel = 0.0;
        }

        let roll_acc = params.roll_stiffness * (target_roll - state.body_roll_rad)
            - params.roll_damping * state.body_roll_vel;
        state.body_roll_vel += roll_acc * sub_dt;
        state.body_roll_rad =
            (state.body_roll_rad + state.body_roll_vel * sub_dt).clamp(-max_roll, max_roll);
        if state.body_roll_rad.abs() >= max_roll - 1e-6
            && state.body_roll_rad * state.body_roll_vel > 0.0
        {
            state.body_roll_vel = 0.0;
        }

        if state.flipped {
            let roof_target = if state.rollover_angle_rad < 0.0 {
                -PI
            } else {
                PI
            };
            let acc =
                10.0 * (roof_target - state.rollover_angle_rad) - 5.5 * state.rollover_vel_rps;
            state.rollover_vel_rps += acc * sub_dt;
            state.rollover_angle_rad =
                (state.rollover_angle_rad + state.rollover_vel_rps * sub_dt).clamp(-PI, PI);
            if state.rollover_angle_rad.abs() < ROLLOVER_FLIP_THRESHOLD_RAD {
                state.rollover_angle_rad =
                    state.rollover_angle_rad.signum() * ROLLOVER_FLIP_THRESHOLD_RAD;
            }
        } else if state.rollover_angle_rad.abs() > 1e-5 || state.rollover_vel_rps.abs() > 1e-5 {
            // Below 0.85 rad gravity restores the car upright; past 0.85 rad the CG tips over.
            let acc = if state.rollover_angle_rad.abs() < 0.85 {
                -14.0 * state.rollover_angle_rad - 3.2 * state.rollover_vel_rps
            } else {
                12.0 * state.rollover_angle_rad.signum() - 2.4 * state.rollover_vel_rps
            };
            state.rollover_vel_rps += acc * sub_dt;
            state.rollover_angle_rad =
                (state.rollover_angle_rad + state.rollover_vel_rps * sub_dt).clamp(-PI, PI);
            if state.rollover_angle_rad.abs() >= ROLLOVER_FLIP_THRESHOLD_RAD {
                state.flipped = true;
            } else if state.rollover_angle_rad.abs() < 1e-4 && state.rollover_vel_rps.abs() < 1e-3 {
                state.rollover_angle_rad = 0.0;
                state.rollover_vel_rps = 0.0;
            }
        }
    }
    state.body_pitch_rad = flush_normal(state.body_pitch_rad);
    state.body_pitch_vel = flush_normal(state.body_pitch_vel);
    state.body_roll_rad = flush_normal(state.body_roll_rad);
    state.body_roll_vel = flush_normal(state.body_roll_vel);
    state.rollover_angle_rad = flush_normal(state.rollover_angle_rad);
    state.rollover_vel_rps = flush_normal(state.rollover_vel_rps);

    // 7. Per-wheel rolling rotation angles (`WHL0`/`WHR0`/`WHL1`/`WHR1`).
    let spin_delta = (next_speed * dt) / wheel_radius;
    state.wheel_spin_rad = wrap_tau(state.wheel_spin_rad + spin_delta);
    // Handbrake locks the rear axle; front wheels keep rolling with ground speed.
    if !handbrake {
        state.rear_wheel_spin_rad = wrap_tau(state.rear_wheel_spin_rad + spin_delta);
    }

    // 8. Tire skid intensity (0..1) for audio & skid threshold cues.
    let speed_skid_scale = ((next_speed.abs() - 1.5) / 4.0).clamp(0.0, 1.0);
    let handbrake_skid = if tires_on_ground && handbrake {
        0.95 * speed_skid_scale
    } else {
        0.0
    };
    let hard_brake_skid = if tires_on_ground && active_brake_decel > 9.5 {
        ((active_brake_decel - 9.5) / 8.0).clamp(0.0, 1.0) * speed_skid_scale
    } else {
        0.0
    };
    let corner_skid = if tires_on_ground && lat_accel_mps2.abs() > 5.5 {
        ((lat_accel_mps2.abs() - 5.5) / 6.0).clamp(0.0, 1.0) * speed_skid_scale
    } else {
        0.0
    };
    let lateral_slip_skid = if tires_on_ground && state.lateral_slip_mps.abs() > 1.2 {
        ((state.lateral_slip_mps.abs() - 1.2) / 4.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let skid_intensity = if tires_on_ground {
        handbrake_skid
            .max(hard_brake_skid)
            .max(corner_skid)
            .max(lateral_slip_skid)
            .max(state.drift_slip * 0.9)
            .clamp(0.0, 1.0)
    } else {
        0.0
    };

    let rpm_norm = if fuel_empty {
        0.0
    } else {
        clamp01((state.rpm - idle_rpm) / (redline_rpm - idle_rpm))
    };

    VehicleDriveStepOutput {
        speed_mps: state.speed_mps,
        applied_throttle: if tires_on_ground && !fuel_empty && wheel_drive_force * drive_sign > 0.0
        {
            drive_sign * engine_throttle
        } else {
            0.0
        },
        speed_kmh: flush_normal(state.speed_mps.abs() * 3.6),
        yaw_rate_rad_s,
        gear: state.gear,
        rpm: flush_normal(state.rpm),
        rpm_norm: flush_normal(rpm_norm),
        engine_load: flush_normal(state.engine_load),
        clutch_engagement: flush_normal(state.clutch_engagement),
        just_shifted,
        long_accel_mps2: flush_normal(long_accel_mps2),
        lat_accel_mps2,
        body_pitch_rad: state.body_pitch_rad,
        body_roll_rad: state.body_roll_rad,
        front_steer_rad: state.front_steer_rad,
        wheel_spin_rad: state.wheel_spin_rad,
        rear_wheel_spin_rad: state.rear_wheel_spin_rad,
        skid_intensity: flush_normal(skid_intensity),
        lateral_slip_mps: state.lateral_slip_mps,
        current_y: state.current_y,
        airborne: state.airborne,
        landing_impact_mps: state.landing_impact_mps,
        rollover_angle_rad: state.rollover_angle_rad,
        flipped: state.flipped,
    }
}

/// Combine car heading yaw, terrain ground slope, and suspension pitch/roll
/// into a PC24-clean `(direction, roll)` pair ready for
/// `ModelArena::set_frame_direction(car_frame, dir, roll)`.
pub fn chassis_direction_and_roll(
    yaw_rad: f32,
    slope_dy: f32,
    body_pitch_rad: f32,
    body_roll_rad: f32,
) -> ([f32; 3], f32) {
    let yaw = if yaw_rad.is_finite() { yaw_rad } else { 0.0 };
    let slope = if slope_dy.is_finite() {
        slope_dy.clamp(-0.45, 0.45)
    } else {
        0.0
    };
    let pitch = if body_pitch_rad.is_finite() {
        body_pitch_rad.clamp(-0.25, 0.25)
    } else {
        0.0
    };
    let roll = if body_roll_rad.is_finite() {
        flush_normal(body_roll_rad.clamp(-0.30, 0.30))
    } else {
        0.0
    };
    let (fwd_x, fwd_z) = yaw.sin_cos();
    let total_dy = (slope + pitch.tan()).clamp(-0.55, 0.55);
    let dir = sanitize_direction([fwd_x, total_dy, fwd_z]);
    (dir, roll)
}

/// Front (`WHL0`/`WHR0`) and rear (`WHL1`/`WHR1`, etc.) wheel frame keys
/// collected from a car model's frame hierarchy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CarWheelFrames {
    pub front: Vec<FrameKey>,
    pub rear: Vec<FrameKey>,
}

fn classify_wheel_frame_name(name: &[u8]) -> Option<bool> {
    if name.len() < 4 {
        return None;
    }
    let tail = &name[name.len() - 4..];
    if tail.eq_ignore_ascii_case(b"WHL0") || tail.eq_ignore_ascii_case(b"WHR0") {
        return Some(true);
    }
    let prefix = &tail[..3];
    let digit = tail[3];
    if (prefix.eq_ignore_ascii_case(b"WHL") || prefix.eq_ignore_ascii_case(b"WHR"))
        && digit.is_ascii_digit()
        && digit != b'0'
    {
        return Some(false);
    }
    None
}

/// Collect front (`WHL0`/`WHR0`) and rear (`WHL1`/`WHR1`, ...) wheel child
/// frames under `car_frame`.
pub fn collect_car_wheel_frames(arena: &ModelArena, car_frame: FrameKey) -> CarWheelFrames {
    let mut result = CarWheelFrames::default();
    let mut stack = Vec::new();
    if let Ok(links) = arena.links(car_frame) {
        let mut child = links.child;
        while let Some(c) = child {
            stack.push(c);
            child = arena.links(c).ok().and_then(|l| l.next);
        }
    }
    let mut visited = 0usize;
    while let Some(key) = stack.pop() {
        if visited >= MAX_LOOKUP_VISITS {
            break;
        }
        visited += 1;
        if let Ok(name) = arena.frame_name_or_empty(key) {
            if let Some(is_front) = classify_wheel_frame_name(name) {
                if is_front {
                    result.front.push(key);
                } else {
                    result.rear.push(key);
                }
                continue;
            }
        }
        if let Ok(links) = arena.links(key) {
            let mut child = links.child;
            while let Some(c) = child {
                stack.push(c);
                child = arena.links(c).ok().and_then(|l| l.next);
            }
        }
    }
    result
}

/// Build an LS3DF unit quaternion [`SQuat`] representing a wheel's local rolling
/// spin (`spin_rad` around local `+X`, positive = rolling forward) composed
/// with front steering lock (`steer_rad` around vertical `+Y`, positive = right).
///
/// Gimbal-lock-free across full 360-degree wheel rotation and strictly
/// normal-or-zero for `I3dFrameGraph::assign_rotation`.
pub fn wheel_local_rotation_quat(steer_rad: f32, spin_rad: f32) -> SQuat {
    let steer = if steer_rad.is_finite() {
        steer_rad.clamp(-PI * 0.45, PI * 0.45)
    } else {
        0.0
    };
    let spin = wrap_tau(spin_rad);

    // In LS3DF row-vector `SMatrix::set_rot3`, positive Y-yaw (turning +Z -> +X)
    // has `q_y = -sin(steer/2)` and positive X-roll (top +Y moving forward -> +Z)
    // has `q_x = -sin(spin/2)`.
    let (sy, cy) = (-0.5 * steer).sin_cos();
    let (sx, cx) = (-0.5 * spin).sin_cos();

    let q_spin = SQuat {
        wxyz: [flush_normal(cx), flush_normal(sx), 0.0, 0.0],
    };
    let q_steer = SQuat {
        wxyz: [flush_normal(cy), 0.0, flush_normal(sy), 0.0],
    };

    // Row-vector `q_spin.compose(q_steer)` applies wheel spin around its local
    // axle first, then turns the wheel around the vertical steering axis.
    let mut combined = q_spin.compose(q_steer);
    let len_sq = combined.wxyz[0] * combined.wxyz[0]
        + combined.wxyz[1] * combined.wxyz[1]
        + combined.wxyz[2] * combined.wxyz[2]
        + combined.wxyz[3] * combined.wxyz[3];
    if len_sq.is_finite() && len_sq > 1e-8 {
        let inv = 1.0 / len_sq.sqrt();
        for c in &mut combined.wxyz {
            *c = flush_normal(*c * inv);
        }
        combined
    } else {
        SQuat {
            wxyz: [1.0, 0.0, 0.0, 0.0],
        }
    }
}

// ============================================================================
// Part 3: Live Gameplay Audio Bridge (`GameplayAudioBridge`)
// ============================================================================

/// Authentic retail Mafia 1 WAV paths resolved for each [`GameplayAudioSlot`],
/// preferring seamless `A0.dta` vehicle, weapon, and footstep loops over
/// cutscene foley WAVs (`01b_motoron.wav`, `014a_kroky1a.wav`, etc.).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameplaySoundPaths {
    pub engine: Option<String>,
    pub skid: Option<String>,
    pub horn: Option<String>,
    pub gear_shift: Option<String>,
    pub footstep: Option<String>,
    pub gunshot: Option<String>,
    pub car_door: Option<String>,
    pub siren: Option<String>,
    pub glass_shatter: Option<String>,
    pub vehicle_explosion: Option<String>,
    pub reload: Option<String>,
    pub car_crash: Option<String>,
}

impl GameplaySoundPaths {
    /// Return the selected WAV path for `slot`, if discovered.
    pub fn path_for(&self, slot: GameplayAudioSlot) -> Option<&str> {
        match slot {
            GameplayAudioSlot::Engine => self.engine.as_deref(),
            GameplayAudioSlot::Skid => self.skid.as_deref(),
            GameplayAudioSlot::Horn => self.horn.as_deref(),
            GameplayAudioSlot::GearShift => self.gear_shift.as_deref(),
            GameplayAudioSlot::Footstep => self.footstep.as_deref(),
            GameplayAudioSlot::Gunshot => self.gunshot.as_deref(),
            GameplayAudioSlot::CarDoor => self.car_door.as_deref(),
            GameplayAudioSlot::Siren => self.siren.as_deref(),
            GameplayAudioSlot::GlassShatter => self.glass_shatter.as_deref(),
            GameplayAudioSlot::VehicleExplosion => self.vehicle_explosion.as_deref(),
            GameplayAudioSlot::Reload => self.reload.as_deref(),
            GameplayAudioSlot::CarCrash => self.car_crash.as_deref(),
        }
    }

    /// Iterate gameplay audio slots with their selected optional WAV paths.
    pub fn iter_slots(&self) -> [(GameplayAudioSlot, Option<&str>); 12] {
        [
            (GameplayAudioSlot::Engine, self.engine.as_deref()),
            (GameplayAudioSlot::Skid, self.skid.as_deref()),
            (GameplayAudioSlot::Horn, self.horn.as_deref()),
            (GameplayAudioSlot::GearShift, self.gear_shift.as_deref()),
            (GameplayAudioSlot::Footstep, self.footstep.as_deref()),
            (GameplayAudioSlot::Gunshot, self.gunshot.as_deref()),
            (GameplayAudioSlot::CarDoor, self.car_door.as_deref()),
            (GameplayAudioSlot::Siren, self.siren.as_deref()),
            (
                GameplayAudioSlot::GlassShatter,
                self.glass_shatter.as_deref(),
            ),
            (
                GameplayAudioSlot::VehicleExplosion,
                self.vehicle_explosion.as_deref(),
            ),
            (GameplayAudioSlot::Reload, self.reload.as_deref()),
            (GameplayAudioSlot::CarCrash, self.car_crash.as_deref()),
        ]
    }
}

/// Number of dedicated per-weapon gunshot WAV pool slots cached alongside the
/// base Colt 1911 (`GameplayAudioSlot::Gunshot`) slot.
const WEAPON_GUNSHOT_POOL_LEN: usize = 5;

/// Weapon audio family used to route per-weapon gunshot WAVs and fallback
/// pitch differentiation when a specific retail WAV is absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponSoundFamily {
    Colt1911,
    ColtDetective,
    Magnum,
    Thompson,
    Shotgun,
    Rifle,
    Melee,
}

impl WeaponSoundFamily {
    /// Map a retail `predmety.def` `item_id` to its weapon gunshot audio family.
    pub const fn from_item_id(item_id: u16) -> Self {
        match item_id {
            GAMEITEM_COLT_DETECTIVE | GAMEITEM_SW_MODEL_10 => Self::ColtDetective,
            GAMEITEM_SW_MODEL_27 => Self::Magnum,
            GAMEITEM_THOMPSON_1928 => Self::Thompson,
            GAMEITEM_PUMP_SHOTGUN | GAMEITEM_SAWED_OFF => Self::Shotgun,
            GAMEITEM_SPRINGFIELD | GAMEITEM_MOSIN_NAGANT => Self::Rifle,
            GAMEITEM_KNUCKLEDUSTER | GAMEITEM_KNIFE | GAMEITEM_BASEBALL_BAT | GAMEITEM_CROWBAR => {
                Self::Melee
            }
            _ => Self::Colt1911,
        }
    }

    /// Pool index for weapon families that probe a dedicated retail `A0.dta` WAV.
    const fn pool_index(self) -> Option<usize> {
        match self {
            Self::Thompson => Some(0),
            Self::Shotgun => Some(1),
            Self::Rifle => Some(2),
            Self::Magnum => Some(3),
            Self::Melee => Some(4),
            Self::Colt1911 | Self::ColtDetective => None,
        }
    }

    /// Retail `A0.dta` candidate WAV paths for this weapon family.
    const fn retail_candidates(self) -> &'static [&'static str] {
        match self {
            Self::Thompson => &["sounds/tommy_1.wav", "sounds/tommy.wav"],
            Self::Shotgun => &[
                "sounds/shotgun1.wav",
                "sounds/shotgun.wav",
                "sounds/brok.wav",
            ],
            Self::Rifle => &["sounds/mosin.wav", "sounds/spring.wav", "sounds/rifle.wav"],
            Self::Magnum => &["sounds/magnum.wav", "sounds/sw27.wav"],
            Self::Melee => &["sounds/melee.wav", "sounds/hit1.wav"],
            Self::Colt1911 | Self::ColtDetective => &["sounds/colt_l.wav"],
        }
    }

    /// Fallback playback pitch ratio applied to `colt_l.wav` when a dedicated
    /// weapon WAV is not present in the archive, keeping every weapon audibly distinct.
    pub const fn fallback_pitch(self) -> f32 {
        match self {
            Self::Colt1911 => 1.0,
            Self::ColtDetective => 1.06,
            Self::Magnum => 0.85,
            Self::Thompson => 1.12,
            Self::Shotgun => 0.68,
            Self::Rifle => 0.78,
            Self::Melee => 1.25,
        }
    }

    const POOLED_FAMILIES: [Self; WEAPON_GUNSHOT_POOL_LEN] = [
        Self::Thompson,
        Self::Shotgun,
        Self::Rifle,
        Self::Magnum,
        Self::Melee,
    ];
}

fn is_cutscene_foley_basename(base: &str) -> bool {
    base.as_bytes().first().is_some_and(u8::is_ascii_digit)
        || base.starts_with("copy of ")
        || base.starts_with("intro")
}

/// Select preferred seamless `A0.dta` gameplay WAV paths from a catalog of
/// `sounds/*.wav` asset paths, avoiding cutscene foley (`01b_motoron.wav`,
/// `014a_kroky1a.wav`, etc.) whenever clean loop/SFX candidates exist.
pub fn select_authentic_gameplay_sound_paths_from_catalog(
    asset_paths: &[String],
) -> GameplaySoundPaths {
    let mut wavs: Vec<(String, String)> = asset_paths
        .iter()
        .filter_map(|raw| {
            let norm = raw.replace('\\', "/");
            let lower = norm.to_ascii_lowercase();
            if lower.ends_with(".wav") {
                Some((lower, norm))
            } else {
                None
            }
        })
        .collect();
    wavs.sort_unstable_by(|a, b| a.0.cmp(&b.0));

    let find_preferred = |preferred: &[&str]| -> Option<String> {
        for &target in preferred {
            let target_base = target.rsplit('/').next().unwrap_or(target);
            if let Some((_, orig)) = wavs
                .iter()
                .find(|(lower, _)| lower == target || lower.rsplit('/').next() == Some(target_base))
            {
                return Some(orig.clone());
            }
        }
        None
    };

    let find_matching = |predicate: &dyn Fn(&str) -> bool| -> Option<String> {
        wavs.iter()
            .find(|(lower, _)| {
                let base = lower.rsplit('/').next().unwrap_or(lower.as_str());
                predicate(base)
            })
            .map(|(_, orig)| orig.clone())
    };

    let engine = find_preferred(&[
        "sounds/fordt_0.wav",
        "sounds/forda_0.wav",
        "sounds/fordv8_0.wav",
        "sounds/chev6_0.wav",
        "sounds/engine1.wav",
    ])
    .or_else(|| {
        find_matching(&|base| {
            !is_cutscene_foley_basename(base)
                && ((base.contains("ford") && base.ends_with("_0.wav"))
                    || (base.contains("chev") && base.ends_with("_0.wav"))
                    || base.contains("engine")
                    || base.contains("motor")
                    || base.contains("mot_")
                    || base.contains("idle"))
        })
    })
    .or_else(|| {
        find_matching(&|base| {
            base.contains("engine")
                || base.contains("motor")
                || base.contains("mot_")
                || base.contains("idle")
        })
    });

    let skid = find_preferred(&["sounds/pneu.wav", "sounds/pneu1.wav", "sounds/slip1.wav"])
        .or_else(|| {
            find_matching(&|base| {
                !is_cutscene_foley_basename(base)
                    && !base.contains("punc")
                    && (base.contains("pneu")
                        || base.contains("slip")
                        || base.contains("skid")
                        || base.contains("smyk")
                        || base.contains("brzd"))
            })
        })
        .or_else(|| {
            find_matching(&|base| {
                base.contains("pneu")
                    || base.contains("slip")
                    || base.contains("skid")
                    || base.contains("smyk")
                    || base.contains("brzd")
            })
        });

    let horn = find_preferred(&["sounds/horn1.wav", "sounds/horn2.wav"])
        .or_else(|| {
            find_matching(&|base| {
                !is_cutscene_foley_basename(base)
                    && !base.contains("boat")
                    && (base.contains("horn") || base.contains("klakson"))
            })
        })
        .or_else(|| find_matching(&|base| base.contains("horn") || base.contains("klakson")));

    let gear_shift = find_preferred(&["sounds/gear1.wav", "sounds/gear2.wav"])
        .or_else(|| {
            find_matching(&|base| {
                !is_cutscene_foley_basename(base)
                    && (base.contains("gear") || base.contains("razen") || base.contains("shift"))
            })
        })
        .or_else(|| {
            find_matching(&|base| {
                base.contains("gear") || base.contains("razen") || base.contains("shift")
            })
        });

    let car_door = find_preferred(&["sounds/t-door.wav", "sounds/door01op.wav"])
        .or_else(|| {
            find_matching(&|base| {
                !is_cutscene_foley_basename(base)
                    && (base.contains("t-door")
                        || base.contains("cardoor")
                        || base.contains("door"))
            })
        })
        .or_else(|| {
            find_matching(&|base| {
                base.contains("t-door") || base.contains("cardoor") || base.contains("door")
            })
        });

    let siren = find_preferred(&["sounds/sirene1.wav", "sounds/sirene2.wav"])
        .or_else(|| {
            find_matching(&|base| !is_cutscene_foley_basename(base) && base.contains("siren"))
        })
        .or_else(|| find_matching(&|base| base.contains("siren")));

    let gunshot = find_preferred(&["sounds/colt_l.wav", "sounds/revolver_l.wav"])
        .or_else(|| {
            find_matching(&|base| {
                !is_cutscene_foley_basename(base)
                    && (base.contains("colt")
                        || base.contains("revolver")
                        || base.contains("gunshot"))
            })
        })
        .or_else(|| {
            find_matching(&|base| {
                base.contains("colt") || base.contains("revolver") || base.contains("gunshot")
            })
        });

    // Prefer clean non-cutscene footstep WAVs (excluding digit-prefixed cutscene
    // foley like `014a_kroky1a.wav`), with authentic `A0.dta` concrete steps
    // (`c_conc1_1.wav`, `t_conc1_1.wav`, `b_conc1.wav`) and safe last-resort fallback.
    let footstep = find_matching(&|base| {
        !is_cutscene_foley_basename(base)
            && (base.starts_with("step")
                || base.starts_with("walk")
                || base.starts_with("krok")
                || base.starts_with("foot")
                || base.contains("footstep"))
    })
    .or_else(|| {
        find_preferred(&[
            "sounds/c_conc1_1.wav",
            "sounds/t_conc1_1.wav",
            "sounds/b_conc1.wav",
            "sounds/c_conc1_2.wav",
            "sounds/t_conc1_2.wav",
        ])
    })
    .or_else(|| {
        find_matching(&|base| {
            !is_cutscene_foley_basename(base)
                && (base.contains("step")
                    || base.contains("walk")
                    || base.contains("krok")
                    || base.contains("foot"))
        })
    })
    .or_else(|| {
        find_matching(&|base| {
            base.contains("foot")
                || base.contains("step")
                || base.contains("krok")
                || base.contains("walk")
        })
    });

    let glass_shatter = find_preferred(&[
        "sounds/glass_1.wav",
        "sounds/glass1.wav",
        "sounds/glass.wav",
        "sounds/sklo1.wav",
        "sounds/sklo.wav",
    ])
    .or_else(|| {
        find_matching(&|base| {
            !is_cutscene_foley_basename(base)
                && (base.contains("glass")
                    || base.contains("sklo")
                    || base.contains("window")
                    || base.contains("okno"))
        })
    })
    .or_else(|| {
        find_matching(&|base| {
            base.contains("glass")
                || base.contains("sklo")
                || base.contains("window")
                || base.contains("okno")
        })
    });

    let reload = find_preferred(&[
        "sounds/c_reload.wav",
        "sounds/reload.wav",
        "sounds/t_reload.wav",
        "sounds/s_reload.wav",
        "sounds/colt_r.wav",
        "sounds/r_colt.wav",
    ])
    .or_else(|| find_matching(&|base| !is_cutscene_foley_basename(base) && base.contains("reload")))
    .or_else(|| find_matching(&|base| base.contains("reload")));

    let car_crash = find_preferred(&[
        "sounds/c1_1.wav",
        "sounds/c2_1.wav",
        "sounds/crash1.wav",
        "sounds/crash.wav",
    ])
    .or_else(|| {
        find_matching(&|base| {
            !is_cutscene_foley_basename(base)
                && (base.contains("crash") || base.starts_with("c1_") || base.starts_with("c2_"))
        })
    })
    .or_else(|| find_matching(&|base| base.contains("crash")));

    GameplaySoundPaths {
        engine,
        skid,
        horn,
        gear_shift,
        footstep,
        gunshot,
        car_door,
        siren,
        glass_shatter,
        // The local sounds.dat row for CAR_EXPLOSION_SOUND (0xb7) has a
        // single file. Keep this optional like the other retail one-shots.
        vehicle_explosion: find_preferred(&["sounds/cardeath.wav"]),
        reload,
        car_crash,
    }
}

fn select_weapon_gunshot_paths_from_catalog(
    asset_paths: &[String],
) -> [Option<String>; WEAPON_GUNSHOT_POOL_LEN] {
    let mut wavs: Vec<(String, String)> = asset_paths
        .iter()
        .filter_map(|raw| {
            let norm = raw.replace('\\', "/");
            let lower = norm.to_ascii_lowercase();
            if lower.ends_with(".wav") {
                Some((lower, norm))
            } else {
                None
            }
        })
        .collect();
    wavs.sort_unstable_by(|a, b| a.0.cmp(&b.0));

    let find_preferred = |preferred: &[&str]| -> Option<String> {
        for &target in preferred {
            let target_base = target.rsplit('/').next().unwrap_or(target);
            if let Some((_, orig)) = wavs
                .iter()
                .find(|(lower, _)| lower == target || lower.rsplit('/').next() == Some(target_base))
            {
                return Some(orig.clone());
            }
        }
        None
    };

    let mut out: [Option<String>; WEAPON_GUNSHOT_POOL_LEN] = Default::default();
    for family in WeaponSoundFamily::POOLED_FAMILIES {
        if let Some(idx) = family.pool_index() {
            out[idx] = find_preferred(family.retail_candidates());
        }
    }
    out
}

/// Discover authentic seamless `A0.dta` vehicle, weapon, and footstep WAV paths
/// from `installation`, gracefully returning empty slots if `sounds/` is absent.
pub fn select_authentic_gameplay_sound_paths(
    installation: &lhr_assets::Installation,
) -> GameplaySoundPaths {
    let Ok(asset_paths) = installation.asset_paths("sounds") else {
        return GameplaySoundPaths::default();
    };
    select_authentic_gameplay_sound_paths_from_catalog(&asset_paths)
}

// ============================================================================
// Per-Vehicle `C_Vehicle_sounds` Banks & Surface-Material Footstep Contracts
// ============================================================================

/// Maximum concurrent 3D spatialized voice-over channels mixed by
/// [`GameplayAudioBridge`].
pub const MAX_SPATIAL_VOICE_CHANNELS: usize = 4;

/// Maximum per-surface footstep WAV variants bound per [`FootstepSurface`].
const MAX_SURFACE_FOOTSTEP_VARIANTS: usize = 4;

/// Surface material classification for on-foot footsteps (shared contract with M58-C).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FootstepSurface {
    #[default]
    AsphaltConcrete,
    GrassDirt,
    Wood,
    Metal,
    Water,
}

impl FootstepSurface {
    /// Total number of surface variants.
    pub const COUNT: usize = 5;

    /// All surface variants in canonical index order.
    pub const ALL: [Self; Self::COUNT] = [
        Self::AsphaltConcrete,
        Self::GrassDirt,
        Self::Wood,
        Self::Metal,
        Self::Water,
    ];

    const fn index(self) -> usize {
        match self {
            Self::AsphaltConcrete => 0,
            Self::GrassDirt => 1,
            Self::Wood => 2,
            Self::Metal => 3,
            Self::Water => 4,
        }
    }

    /// Classify a 4DS/KLZ/texture material name (English or Czech Mafia 1 naming)
    /// into its [`FootstepSurface`], defaulting to [`Self::AsphaltConcrete`].
    pub fn from_material_name(name: &str) -> Self {
        let lower = name.trim().to_ascii_lowercase();
        if lower.is_empty() {
            return Self::AsphaltConcrete;
        }
        if lower.contains("water")
            || lower.contains("voda")
            || lower.contains("river")
            || lower.contains("reka")
            || lower.contains("puddle")
            || lower.contains("kaluze")
            || lower.contains("pond")
            || lower.contains("lake")
            || lower.contains("stream")
            || lower.contains("potok")
            || lower.contains("splash")
            || lower.contains("canal")
            || lower.contains("fountain")
            || lower.contains("c_wat")
            || lower.contains("_wat")
        {
            return Self::Water;
        }
        if lower.contains("metal")
            || lower.contains("plech")
            || lower.contains("iron")
            || lower.contains("steel")
            || lower.contains("ocel")
            || lower.contains("zelezo")
            || lower.contains("kov")
            || lower.contains("grate")
            || lower.contains("mriz")
            || lower.contains("rail")
            || lower.contains("kolej")
            || lower.contains("copper")
            || lower.contains("brass")
            || lower.contains("alumin")
            || lower.contains("pipe")
            || lower.contains("trubk")
            || lower.contains("duct")
            || lower.contains("ladder")
            || lower.contains("zebrik")
        {
            return Self::Metal;
        }
        if lower.contains("wood")
            || lower.contains("drevo")
            || lower.contains("drev")
            || lower.contains("plank")
            || lower.contains("prkn")
            || lower.contains("board")
            || lower.contains("parquet")
            || lower.contains("parket")
            || lower.contains("timber")
            || lower.contains("lumber")
            || lower.contains("crate")
            || lower.contains("bedna")
            || lower.contains("dock")
            || lower.contains("molo")
            || lower.contains("pier")
            || lower.contains("deck")
            || lower.contains("palub")
            || lower.contains("porch")
            || lower.contains("oak")
            || lower.contains("pine")
        {
            return Self::Wood;
        }
        if lower.contains("grass")
            || lower.contains("trava")
            || lower.contains("trav")
            || lower.contains("dirt")
            || lower.contains("hlina")
            || lower.contains("hlin")
            || lower.contains("mud")
            || lower.contains("blato")
            || lower.contains("soil")
            || lower.contains("earth")
            || lower.contains("zeme")
            || lower.contains("sand")
            || lower.contains("pisek")
            || lower.contains("gravel")
            || lower.contains("sterk")
            || lower.contains("bush")
            || lower.contains("leaf")
            || lower.contains("forest")
            || lower.contains("les")
            || lower.contains("park")
            || lower.contains("lawn")
            || lower.contains("meadow")
            || lower.contains("louk")
            || lower.contains("garden")
            || lower.contains("zahrad")
            || lower.contains("turf")
            || lower.contains("moss")
            || lower.contains("clay")
        {
            return Self::GrassDirt;
        }
        Self::AsphaltConcrete
    }
}

/// Discovered `A0.dta` footstep WAV path pools grouped by [`FootstepSurface`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SurfaceFootstepPaths {
    pub concrete: Vec<String>,
    pub grass_dirt: Vec<String>,
    pub wood: Vec<String>,
    pub metal: Vec<String>,
    pub water: Vec<String>,
}

impl SurfaceFootstepPaths {
    /// Return discovered WAV paths for `surface`, falling back to concrete when empty.
    pub fn paths_for(&self, surface: FootstepSurface) -> &[String] {
        let primary = self.raw_paths_for(surface);
        if primary.is_empty() {
            &self.concrete
        } else {
            primary
        }
    }

    /// Return raw discovered WAV paths for `surface` without concrete fallback.
    pub fn raw_paths_for(&self, surface: FootstepSurface) -> &[String] {
        match surface {
            FootstepSurface::AsphaltConcrete => &self.concrete,
            FootstepSurface::GrassDirt => &self.grass_dirt,
            FootstepSurface::Wood => &self.wood,
            FootstepSurface::Metal => &self.metal,
            FootstepSurface::Water => &self.water,
        }
    }
}

/// Select per-surface `A0.dta` footstep WAV pools from `asset_paths`, avoiding
/// cutscene foley and collecting up to 4 clean variants per surface.
pub fn select_surface_footstep_paths_from_catalog(asset_paths: &[String]) -> SurfaceFootstepPaths {
    let mut wavs: Vec<(String, String)> = asset_paths
        .iter()
        .filter_map(|raw| {
            let norm = raw.replace('\\', "/");
            let lower = norm.to_ascii_lowercase();
            if lower.ends_with(".wav") {
                Some((lower, norm))
            } else {
                None
            }
        })
        .collect();
    wavs.sort_unstable_by(|a, b| a.0.cmp(&b.0));

    let collect_surface =
        |primary: &dyn Fn(&str) -> bool, secondary: &dyn Fn(&str) -> bool| -> Vec<String> {
            let mut out = Vec::new();
            for pred in [primary, secondary] {
                for (lower, orig) in &wavs {
                    if out.len() >= MAX_SURFACE_FOOTSTEP_VARIANTS {
                        break;
                    }
                    let base = lower.rsplit('/').next().unwrap_or(lower.as_str());
                    if !is_cutscene_foley_basename(base) && pred(base) && !out.contains(orig) {
                        out.push(orig.clone());
                    }
                }
                if !out.is_empty() {
                    break;
                }
            }
            out
        };

    let concrete = collect_surface(
        &|b| b.starts_with("c_conc") || b.starts_with("step") || b.starts_with("foot"),
        &|b| b.starts_with("t_conc") || b.starts_with("b_conc") || b.starts_with("f00_conc"),
    );
    let grass_dirt = collect_surface(
        &|b| {
            b.starts_with("c_grass")
                || b.starts_with("c_dirt")
                || b.starts_with("c_hlina")
                || b.starts_with("c_gravel")
        },
        &|b| {
            b.starts_with("t_grass")
                || b.starts_with("t_grav")
                || b.starts_with("t_sand")
                || b.starts_with("b_grass")
                || b.starts_with("f00_gras")
        },
    );
    let wood = collect_surface(
        &|b| b.starts_with("c_wood") || b.starts_with("c_drevo"),
        &|b| b.starts_with("t_wood") || b.starts_with("f00_wood") || b.starts_with("f09_wood"),
    );
    let metal = collect_surface(
        &|b| b.starts_with("c_metal") || b.starts_with("c_plech") || b.starts_with("c_iron"),
        &|b| {
            b.starts_with("t_metal")
                || b.starts_with("p_iron")
                || b.starts_with("p_metal")
                || b.starts_with("f00_metal")
        },
    );
    let water = collect_surface(
        &|b| b.starts_with("c_water") || b.starts_with("c_voda") || b.starts_with("c_wat"),
        &|b| {
            b.starts_with("pa_wat")
                || b.starts_with("f00_wat")
                || b.starts_with("f08_wat")
                || b.starts_with("h_water")
        },
    );

    SurfaceFootstepPaths {
        concrete,
        grass_dirt,
        wood,
        metal,
        water,
    }
}

/// Vehicle acoustic class mapping Mafia 1 car model names to their authentic
/// `A0.dta` `C_Vehicle_sounds` engine & chassis WAV banks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VehicleSoundClass {
    #[default]
    BoltModelT,
    BoltModelA,
    BoltV8,
    SchubertSix,
    LassiterV16,
    Thor810,
    SilverFletcher,
    CelesteMarque,
    RaceCar,
    Truck,
    Bus,
    Police,
    CoupeSedan,
}

impl VehicleSoundClass {
    /// All vehicle sound classes for deterministic catalog caching.
    pub const ALL: [Self; 13] = [
        Self::BoltModelT,
        Self::BoltModelA,
        Self::BoltV8,
        Self::SchubertSix,
        Self::LassiterV16,
        Self::Thor810,
        Self::SilverFletcher,
        Self::CelesteMarque,
        Self::RaceCar,
        Self::Truck,
        Self::Bus,
        Self::Police,
        Self::CoupeSedan,
    ];

    /// Resolve a Mafia 1 vehicle model / garage / actor name (e.g. `"fordt"`,
    /// `"bolt_ace"`, `"taxi"`, `"schubert_six"`, `"lassiter_v16"`, `"thor_810"`,
    /// `"silver_fletcher"`, `"celeste_marque"`, `"car00"`, `"brubaker"`,
    /// `"trautenberg"`, `"boltc"`, `"truck"`, `"bus"`, `"police"`) into its
    /// [`VehicleSoundClass`].
    pub fn from_model_name(model_name: &str) -> Self {
        let trimmed = model_name.trim().to_ascii_lowercase().replace('\\', "/");
        let base = trimmed
            .rsplit('/')
            .next()
            .unwrap_or(&trimmed)
            .trim_end_matches(".4ds");
        if base.is_empty() {
            return Self::BoltModelT;
        }
        if base.contains("police") || base.contains("polic") {
            return Self::Police;
        }
        if base.contains("bus") || base.contains("m6h") {
            return Self::Bus;
        }
        if base.contains("truck")
            || base.contains("boltc")
            || base.contains("boltr")
            || base.contains("naklad")
        {
            return Self::Truck;
        }
        if base.contains("taxi") || base.contains("yellowcar") {
            return Self::SchubertSix;
        }
        if base.contains("race")
            || base.contains("brubaker")
            || base.contains("trautenberg")
            || base.contains("dues")
            || base.contains("alfa")
            || base.contains("bruno")
            || base.contains("bug")
            || base.contains("miller")
            || base.contains("aubur")
            || base.contains("speedster")
            || base.contains("flamer")
            || base.contains("hotrod")
            || base.contains("fordhot")
            || base.contains("thunder")
            || base.contains("dragon")
            || base.contains("manta")
        {
            return Self::RaceCar;
        }
        if base.contains("lassiter")
            || base.contains("cad")
            || base.contains("phaeton")
            || base.contains("phant")
        {
            return Self::LassiterV16;
        }
        if base.contains("thor") || base.contains("cord") {
            return Self::Thor810;
        }
        if base.contains("silver") || base.contains("arrow") || base.contains("pierce") {
            return Self::SilverFletcher;
        }
        if base.contains("celeste") || base.contains("merc") {
            return Self::CelesteMarque;
        }
        if base.contains("schubert") || base.contains("shubert") || base.contains("chev") {
            return Self::SchubertSix;
        }
        if base.contains("fordv8") || base.contains("bolt_v8") || base.contains("boltv8") {
            return Self::BoltV8;
        }
        if base.contains("forda") || base.contains("bolt_model_b") || base.contains("boltmodelb") {
            return Self::BoltModelA;
        }
        if base.contains("fordt") || base.contains("bolt") {
            return Self::BoltModelT;
        }
        if base.contains("buick")
            || base.contains("wright")
            || base.contains("hudson")
            || base.contains("guardian")
            || base.contains("terraplane")
            || base.contains("airflow")
            || base.contains("ulver")
            || base.contains("chrysler")
            || base.contains("falconer")
            || base.contains("blackha")
            || base.contains("pontiac")
        {
            return Self::CoupeSedan;
        }
        if base == "car"
            || (base.starts_with("car")
                && base[3..].bytes().all(|b| b.is_ascii_digit() || b == b'_'))
        {
            return Self::RaceCar;
        }
        Self::BoltModelT
    }

    /// Subtle per-class engine pitch character multiplier (`1.0` for default
    /// `BoltModelT` so baseline 4-gear pitch sweeps remain exact).
    pub const fn pitch_scale(self) -> f32 {
        match self {
            Self::BoltModelT => 1.0,
            Self::BoltModelA => 0.98,
            Self::BoltV8 => 0.95,
            Self::SchubertSix => 1.02,
            Self::LassiterV16 => 0.90,
            Self::Thor810 => 1.04,
            Self::SilverFletcher => 0.96,
            Self::CelesteMarque => 1.05,
            Self::RaceCar => 1.12,
            Self::Truck => 0.84,
            Self::Bus => 0.82,
            Self::Police => 1.03,
            Self::CoupeSedan => 0.97,
        }
    }

    const fn idle_candidates(self) -> &'static [&'static str] {
        match self {
            Self::BoltModelT => &["sounds/fordt_0.wav", "sounds/forda_0.wav"],
            Self::BoltModelA => &["sounds/forda_0.wav", "sounds/fordt_0.wav"],
            Self::BoltV8 => &[
                "sounds/fordv8_0.wav",
                "sounds/forda_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::SchubertSix => &[
                "sounds/chev6_0.wav",
                "sounds/cheve_0.wav",
                "sounds/forda_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::LassiterV16 => &[
                "sounds/cad_0.wav",
                "sounds/phant_0.wav",
                "sounds/fordv8_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::Thor810 => &[
                "sounds/cord_0.wav",
                "sounds/fordv8_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::SilverFletcher => &[
                "sounds/arrow_0.wav",
                "sounds/cad_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::CelesteMarque => &[
                "sounds/merc_0.wav",
                "sounds/cord_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::RaceCar => &[
                "sounds/alfa8c_0.wav",
                "sounds/miller_0.wav",
                "sounds/dues_0.wav",
                "sounds/bug_0.wav",
                "sounds/aubur_0.wav",
                "sounds/th_0.wav",
                "sounds/fordv8_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::Truck => &[
                "sounds/truck_0.wav",
                "sounds/m6h_0.wav",
                "sounds/forda_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::Bus => &[
                "sounds/m6h_0.wav",
                "sounds/truck_0.wav",
                "sounds/forda_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::Police => &[
                "sounds/fordv8_0.wav",
                "sounds/chev6_0.wav",
                "sounds/forda_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::CoupeSedan => &[
                "sounds/buick_0.wav",
                "sounds/airflow_0.wav",
                "sounds/hudson_0.wav",
                "sounds/black_0.wav",
                "sounds/pontiac_1.wav",
                "sounds/forda_0.wav",
                "sounds/fordt_0.wav",
            ],
        }
    }

    const fn accel_candidates(self) -> &'static [&'static str] {
        match self {
            Self::BoltModelT => &[
                "sounds/fordt_2.wav",
                "sounds/fordt_1.wav",
                "sounds/fordt_0.wav",
            ],
            Self::BoltModelA => &[
                "sounds/forda_2.wav",
                "sounds/forda_1.wav",
                "sounds/forda_0.wav",
            ],
            Self::BoltV8 => &[
                "sounds/fordv8_2.wav",
                "sounds/fordv8_1.wav",
                "sounds/fordv8_0.wav",
            ],
            Self::SchubertSix => &[
                "sounds/chev6_2.wav",
                "sounds/cheve_2.wav",
                "sounds/chev6_1.wav",
                "sounds/chev6_0.wav",
            ],
            Self::LassiterV16 => &[
                "sounds/cad_2.wav",
                "sounds/cad_3.wav",
                "sounds/phant_1.wav",
                "sounds/cad_0.wav",
            ],
            Self::Thor810 => &[
                "sounds/cord_2.wav",
                "sounds/cord_1.wav",
                "sounds/cord_0.wav",
            ],
            Self::SilverFletcher => &[
                "sounds/arrow_2.wav",
                "sounds/arrow_1.wav",
                "sounds/arrow_0.wav",
            ],
            Self::CelesteMarque => &[
                "sounds/merc_2.wav",
                "sounds/merc_1.wav",
                "sounds/merc_0.wav",
            ],
            Self::RaceCar => &[
                "sounds/alfa8c_2.wav",
                "sounds/miller_2.wav",
                "sounds/dues_2.wav",
                "sounds/bug_2.wav",
                "sounds/aubur_2.wav",
            ],
            Self::Truck => &[
                "sounds/truck_2.wav",
                "sounds/truck_1.wav",
                "sounds/truck_0.wav",
            ],
            Self::Bus => &["sounds/m6h_2.wav", "sounds/truck_2.wav", "sounds/m6h_0.wav"],
            Self::Police => &[
                "sounds/fordv8_2.wav",
                "sounds/chev6_2.wav",
                "sounds/fordv8_0.wav",
            ],
            Self::CoupeSedan => &[
                "sounds/buick_2.wav",
                "sounds/airflow_2.wav",
                "sounds/hudson_2.wav",
                "sounds/black_1.wav",
            ],
        }
    }

    const fn decel_candidates(self) -> &'static [&'static str] {
        match self {
            Self::BoltModelT => &["sounds/fordt_x.wav", "sounds/forda_x.wav"],
            Self::BoltModelA => &["sounds/forda_x.wav", "sounds/fordt_x.wav"],
            Self::BoltV8 => &["sounds/fordv8_x.wav", "sounds/fordt_x.wav"],
            Self::SchubertSix => &[
                "sounds/cheve_x.wav",
                "sounds/forda_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::LassiterV16 => &[
                "sounds/cad_x.wav",
                "sounds/phant_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::Thor810 => &[
                "sounds/cord_x.wav",
                "sounds/fordv8_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::SilverFletcher => &[
                "sounds/arrow_x.wav",
                "sounds/cad_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::CelesteMarque => &[
                "sounds/merc_x.wav",
                "sounds/cord_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::RaceCar => &[
                "sounds/alfa8c_x.wav",
                "sounds/miller_x.wav",
                "sounds/dues_x.wav",
                "sounds/bug_x.wav",
                "sounds/aubur_x.wav",
                "sounds/fordv8_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::Truck => &[
                "sounds/truck_x.wav",
                "sounds/m6h_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::Bus => &[
                "sounds/m6h_x.wav",
                "sounds/truck_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::Police => &[
                "sounds/fordv8_x.wav",
                "sounds/cheve_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::CoupeSedan => &[
                "sounds/buick_x.wav",
                "sounds/airflow_x.wav",
                "sounds/hudson_x.wav",
                "sounds/pontiac_x.wav",
                "sounds/fordt_x.wav",
            ],
        }
    }

    const fn reverse_candidates(self) -> &'static [&'static str] {
        match self {
            Self::Truck | Self::Bus => &[
                "sounds/truck_r.wav",
                "sounds/revers1.wav",
                "sounds/revers2.wav",
                "sounds/revers3.wav",
            ],
            _ => &[
                "sounds/revers1.wav",
                "sounds/revers2.wav",
                "sounds/revers3.wav",
                "sounds/truck_r.wav",
            ],
        }
    }

    const fn brake_squeal_candidates(self) -> &'static [&'static str] {
        match self {
            Self::RaceCar => &[
                "sounds/pneu_race.wav",
                "sounds/pneu.wav",
                "sounds/pneu1.wav",
                "sounds/slip1.wav",
            ],
            _ => &[
                "sounds/pneu.wav",
                "sounds/pneu1.wav",
                "sounds/slip1.wav",
                "sounds/hand1.wav",
            ],
        }
    }

    const fn ignition_candidates(self) -> &'static [&'static str] {
        match self {
            Self::BoltModelT => &[
                "sounds/fordt_on.wav",
                "sounds/forda_on.wav",
                "sounds/startbad1.wav",
            ],
            Self::BoltModelA => &[
                "sounds/forda_on.wav",
                "sounds/fordt_on.wav",
                "sounds/startbad1.wav",
            ],
            Self::BoltV8 => &[
                "sounds/fordv8_on.wav",
                "sounds/fordt_on.wav",
                "sounds/startbad1.wav",
            ],
            Self::SchubertSix => &[
                "sounds/chev6_on.wav",
                "sounds/cheve_on.wav",
                "sounds/fordt_on.wav",
                "sounds/startbad1.wav",
            ],
            Self::LassiterV16 => &[
                "sounds/cad_on.wav",
                "sounds/phant_on.wav",
                "sounds/fordt_on.wav",
                "sounds/startbad1.wav",
            ],
            Self::Thor810 => &[
                "sounds/cord_on.wav",
                "sounds/fordt_on.wav",
                "sounds/startbad1.wav",
            ],
            Self::SilverFletcher => &[
                "sounds/arrow_on.wav",
                "sounds/cad_on.wav",
                "sounds/fordt_on.wav",
            ],
            Self::CelesteMarque => &[
                "sounds/merc_on.wav",
                "sounds/cord_on.wav",
                "sounds/fordt_on.wav",
            ],
            Self::RaceCar => &[
                "sounds/alfa8c_on.wav",
                "sounds/dues_on.wav",
                "sounds/bug_on.wav",
                "sounds/aubur_on.wav",
                "sounds/fordv8_on.wav",
                "sounds/fordt_on.wav",
            ],
            Self::Truck => &[
                "sounds/truck_on.wav",
                "sounds/m6h_on.wav",
                "sounds/fordt_on.wav",
            ],
            Self::Bus => &[
                "sounds/m6h_on.wav",
                "sounds/truck_on.wav",
                "sounds/fordt_on.wav",
            ],
            Self::Police => &[
                "sounds/fordv8_on.wav",
                "sounds/chev6_on.wav",
                "sounds/fordt_on.wav",
            ],
            Self::CoupeSedan => &[
                "sounds/buick_on.wav",
                "sounds/airflow_on.wav",
                "sounds/hudson_on.wav",
                "sounds/black_on.wav",
                "sounds/fordt_on.wav",
            ],
        }
    }
}

/// Resolved per-vehicle `A0.dta` WAV asset paths for one vehicle model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VehicleSoundBankPaths {
    pub class: VehicleSoundClass,
    pub idle: Option<String>,
    pub accel: Option<String>,
    pub decel: Option<String>,
    pub reverse: Option<String>,
    pub wind_road: Option<String>,
    pub brake_squeal: Option<String>,
    pub tire_puncture: Option<String>,
    pub ignition: Option<String>,
}

/// Resolve authentic `A0.dta` per-vehicle engine & chassis WAV candidates for
/// `model_name` from `asset_paths`, safely falling back to `fordt_0.wav` if a
/// model-specific WAV is absent.
pub fn resolve_vehicle_sound_bank_from_catalog(
    model_name: &str,
    asset_paths: &[String],
) -> VehicleSoundBankPaths {
    let class = VehicleSoundClass::from_model_name(model_name);
    let mut wavs: Vec<(String, String)> = asset_paths
        .iter()
        .filter_map(|raw| {
            let norm = raw.replace('\\', "/");
            let lower = norm.to_ascii_lowercase();
            if lower.ends_with(".wav") {
                Some((lower, norm))
            } else {
                None
            }
        })
        .collect();
    wavs.sort_unstable_by(|a, b| a.0.cmp(&b.0));

    let find_preferred = |preferred: &[&str]| -> Option<String> {
        for &target in preferred {
            let target_base = target.rsplit('/').next().unwrap_or(target);
            if let Some((_, orig)) = wavs
                .iter()
                .find(|(lower, _)| lower == target || lower.rsplit('/').next() == Some(target_base))
            {
                return Some(orig.clone());
            }
        }
        None
    };

    let idle = find_preferred(class.idle_candidates()).or_else(|| {
        find_preferred(&[
            "sounds/fordt_0.wav",
            "sounds/forda_0.wav",
            "sounds/fordv8_0.wav",
            "sounds/chev6_0.wav",
            "sounds/engine1.wav",
        ])
    });
    let accel = find_preferred(class.accel_candidates()).or_else(|| idle.clone());
    let decel = find_preferred(class.decel_candidates());
    let reverse = find_preferred(class.reverse_candidates());
    let wind_road = find_preferred(&[
        "sounds/air1.1.wav",
        "sounds/air1.2.wav",
        "sounds/air2.wav",
        "sounds/air4.wav",
        "sounds/out_wind1.wav",
        "sounds/out_air.wav",
    ]);
    let brake_squeal = find_preferred(class.brake_squeal_candidates());
    let tire_puncture = find_preferred(&["sounds/pneu_punc.wav"]);
    let ignition = find_preferred(class.ignition_candidates());

    VehicleSoundBankPaths {
        class,
        idle,
        accel,
        decel,
        reverse,
        wind_road,
        brake_squeal,
        tire_puncture,
        ignition,
    }
}

/// Resolve per-vehicle `A0.dta` WAV paths from `installation` for `model_name`.
pub fn resolve_vehicle_sound_bank(
    model_name: &str,
    installation: &lhr_assets::Installation,
) -> VehicleSoundBankPaths {
    let Ok(asset_paths) = installation.asset_paths("sounds") else {
        return VehicleSoundBankPaths {
            class: VehicleSoundClass::from_model_name(model_name),
            ..VehicleSoundBankPaths::default()
        };
    };
    resolve_vehicle_sound_bank_from_catalog(model_name, &asset_paths)
}

#[derive(Clone, Debug, PartialEq)]
struct SpatialVoiceChannel {
    pcm: Vec<f32>,
    cursor: usize,
    gain: f32,
    world_pos: Option<[f32; 3]>,
    age_seq: u64,
    speech: Option<speech::SpeechPlayback>,
}

impl SpatialVoiceChannel {
    fn is_active(&self) -> bool {
        self.cursor + 1 < self.pcm.len()
            && self.gain > 0.0
            && self.speech.as_ref().is_none_or(|s| !s.stop.stopped())
    }
}

/// Real `A0.dta` stereo 44.1 kHz WAV buffers replacing procedural sine-wave
/// ambient/explosion synths whenever archive WAVs are available.
#[derive(Clone, Debug, Default, PartialEq)]
struct AmbientWavBank {
    traffic_loop_pcm: Vec<f32>,
    traffic_cursor: usize,
    tram_roll_pcm: Vec<f32>,
    tram_roll_cursor: usize,
    tram_bell_pcm: Vec<f32>,
    tram_bell_cursor: usize,
    tram_bell_active: bool,
    tram_bell_cooldown_samples: u32,
    pursuer_engine_pcm: Vec<f32>,
    pursuer_engine_cursor: usize,
    pursuer_siren_pcm: Vec<f32>,
    pursuer_siren_cursor: usize,
    explosion_pcm: Vec<f32>,
    explosion_cursor: usize,
}

/// Cached per-vehicle driving audio layer PCM buffers (wind/road rush,
/// off-throttle decel, and reverse gear whine) plus raw WAV bytes for zero-leak
/// dynamic engine bank swapping in [`sync_gameplay_audio`].
#[derive(Clone, Debug, Default, PartialEq)]
struct VehicleDrivingLayerBank {
    wind_road_pcm: Vec<f32>,
    wind_road_cursor: usize,
    decel_pcm: Vec<f32>,
    decel_cursor: usize,
    reverse_pcm: Vec<f32>,
    reverse_cursor: f64,
    cached_engine_wavs: BTreeMap<VehicleSoundClass, (String, Vec<u8>)>,
    cached_decel_pcm: BTreeMap<VehicleSoundClass, Vec<f32>>,
    cached_reverse_pcm: BTreeMap<VehicleSoundClass, Vec<f32>>,
}

/// Compute target 1930s 4-speed gear (`1..=4`) and smooth target engine pitch
/// (`0.72..=1.85`) from vehicle speed (`km/h`) and normalized throttle (`0.0..=1.0`).
///
/// Shifts at authentic 1930s speed thresholds (`22`, `48`, `78` km/h) with a
/// natural RPM drop across each upshift.
pub fn compute_engine_gear_and_pitch(speed_kmh: f32, throttle: f32) -> (u8, f32) {
    let speed = if speed_kmh.is_finite() {
        speed_kmh.abs()
    } else {
        0.0
    };
    let gear = if speed < VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH[0] {
        1
    } else if speed < VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH[1] {
        2
    } else if speed < VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH[2] {
        3
    } else {
        4
    };
    let pitch = engine_target_pitch_for_gear(gear, speed, throttle);
    (gear, pitch)
}

fn engine_target_pitch_for_gear(gear: u8, speed_kmh: f32, throttle: f32) -> f32 {
    let speed = if speed_kmh.is_finite() {
        speed_kmh.abs()
    } else {
        0.0
    };
    let thr = clamp01(throttle);
    let (band_min, band_max) = match gear.clamp(1, 4) {
        1 => (0.0_f32, VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH[0]),
        2 => (14.0_f32, VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH[1]),
        3 => (34.0_f32, VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH[2]),
        _ => (56.0_f32, 132.0_f32),
    };
    let span = (band_max - band_min).max(1.0);
    let gear_progress = ((speed - band_min) / span).clamp(0.0, 1.0);
    let rpm_factor = (gear_progress * 0.88 + thr * 0.12).clamp(0.0, 1.0);
    let pitch = ENGINE_RPM_PITCH_MIN + rpm_factor * (ENGINE_RPM_PITCH_MAX - ENGINE_RPM_PITCH_MIN);
    pitch.clamp(ENGINE_RPM_PITCH_MIN, ENGINE_RPM_PITCH_MAX)
}

/// Logical gameplay audio cue channels managed by [`GameplayAudioBridge`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameplayAudioSlot {
    Engine,
    Skid,
    Horn,
    GearShift,
    Footstep,
    Gunshot,
    CarDoor,
    Siren,
    GlassShatter,
    VehicleExplosion,
    Reload,
    CarCrash,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct BoundSoundSlot {
    id: SoundId,
    handle: u32,
    owned: bool,
}

/// Per-frame gameplay state fed into [`sync_gameplay_audio`] and
/// [`GameplayAudioBridge::evaluate_cues`].
#[derive(Clone, Debug, PartialEq)]
pub struct AudioCueInput {
    pub dt_s: f32,
    pub in_car: bool,
    pub engine_running: bool,
    pub car_speed_mps: f32,
    pub car_gear: i32,
    pub car_rpm_norm: f32,
    pub engine_load: f32,
    pub clutch_engagement: f32,
    pub just_shifted: bool,
    pub skid_intensity: f32,
    pub brake_input: f32,
    pub handbrake: bool,
    pub horn_pressed: bool,
    pub on_foot_speed_mps: f32,
    pub player_pos: [f32; 3],
    pub player_velocity: [f32; 3],
    pub camera_pos: [f32; 3],
    pub camera_target: [f32; 3],
    pub master_volume: f32,
}

impl Default for AudioCueInput {
    fn default() -> Self {
        Self {
            dt_s: 1.0 / 60.0,
            in_car: false,
            engine_running: true,
            car_speed_mps: 0.0,
            car_gear: 0,
            car_rpm_norm: 0.0,
            engine_load: 0.0,
            clutch_engagement: 1.0,
            just_shifted: false,
            skid_intensity: 0.0,
            brake_input: 0.0,
            handbrake: false,
            horn_pressed: false,
            on_foot_speed_mps: 0.0,
            player_pos: [0.0; 3],
            player_velocity: [0.0; 3],
            camera_pos: [0.0; 3],
            camera_target: [0.0, 0.0, 1.0],
            master_volume: 1.0,
        }
    }
}

/// Evaluated live audio parameters for the current frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AudioCueSnapshot {
    pub engine_active: bool,
    pub engine_pitch: f32,
    pub engine_gain: f32,
    pub skid_active: bool,
    pub skid_pitch: f32,
    pub skid_gain: f32,
    pub horn_active: bool,
    pub horn_started: bool,
    pub horn_stopped: bool,
    pub horn_gain: f32,
    pub gear_shift_triggered: bool,
    pub gear_shift_gain: f32,
    pub footstep_triggered: bool,
    pub footstep_left_foot: bool,
    pub footstep_phase: f32,
    pub footstep_pitch: f32,
    pub footstep_gain: f32,
    pub gunshot_triggered: bool,
    pub gunshot_gain: f32,
    pub gunshot_pitch: f32,
    pub car_door_triggered: bool,
    pub car_door_gain: f32,
    pub siren_active: bool,
    pub siren_gain: f32,
    pub glass_shatter_triggered: bool,
    pub glass_shatter_gain: f32,
    pub reload_triggered: bool,
    pub reload_gain: f32,
    pub car_crash_triggered: bool,
    pub car_crash_gain: f32,
}

/// Observable result of [`sync_gameplay_audio`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AudioSyncReport {
    pub cues: AudioCueSnapshot,
    pub listener_pos: [f32; 3],
    pub listener_right: [f32; 3],
    pub listener_sector: Option<u32>,
    pub listener_updated: bool,
    pub engine_synced: bool,
    pub skid_synced: bool,
    pub horn_synced: bool,
    pub gear_shift_synced: bool,
    pub footstep_synced: bool,
    pub gunshot_synced: bool,
    pub car_door_synced: bool,
    pub siren_synced: bool,
    pub glass_shatter_synced: bool,
    pub reload_synced: bool,
    pub car_crash_synced: bool,
    /// Position consumed from the session when a vehicle blast was played.
    pub vehicle_explosion_pos: Option<[f32; 3]>,
}

/// Default master music volume multiplier (`0.0..=1.0`).
const DEFAULT_MUSIC_VOLUME: f32 = 0.75;
/// Default master SFX volume multiplier (`0.0..=1.0`).
const DEFAULT_SFX_VOLUME: f32 = 0.85;
/// Assumed stereo sample rate for procedural spatial ambient synthesis (44.1 kHz).
const SPATIAL_AMBIENT_SAMPLE_RATE_HZ: f32 = 44_100.0;
/// Spatial rolloff reference and maximum distances (meters) for nearby traffic cars.
const SPATIAL_TRAFFIC_REF_M: f32 = 6.0;
const SPATIAL_TRAFFIC_MAX_M: f32 = 48.0;
/// Spatial rolloff reference and maximum distances (meters) for nearby streetcar/trams.
const SPATIAL_TRAM_REF_M: f32 = 8.0;
const SPATIAL_TRAM_MAX_M: f32 = 60.0;
/// Spatial rolloff reference and maximum distances (meters) for an approaching pursuer.
const SPATIAL_PURSUER_REF_M: f32 = 5.0;
const SPATIAL_PURSUER_MAX_M: f32 = 45.0;
/// Spatial rolloff reference and maximum distances (meters) for a 3D explosion boom.
const SPATIAL_EXPLOSION_REF_M: f32 = 12.0;
const SPATIAL_EXPLOSION_MAX_M: f32 = 120.0;
/// Spatial rolloff reference and maximum distances (meters) for an NPC 3D voice-over.
const SPATIAL_VOICE_REF_M: f32 = 4.0;
const SPATIAL_VOICE_MAX_M: f32 = 35.0;
/// Duration of the procedural 3D explosion rumble burst at 44,100 Hz (~1.25 s).
const EXPLOSION_BOOM_SAMPLES: u32 = 55_125;

/// Compute finite-guarded inverse-distance spatial attenuation gain in `0.0..=1.0`.
///
/// - Returns `0.0` when `distance_m >= max_distance_m`, when `distance_m < 0.0`,
///   when any argument is non-finite, or when `ref_distance_m <= 0.0` or
///   `max_distance_m <= 0.0`.
/// - Returns `1.0` when `0.0 <= distance_m <= ref_distance_m` (and `< max_distance_m`).
/// - Monotonically decays via inverse-distance rolloff to `0.0` at `max_distance_m`.
pub fn spatial_distance_gain(distance_m: f32, ref_distance_m: f32, max_distance_m: f32) -> f32 {
    if !distance_m.is_finite()
        || !ref_distance_m.is_finite()
        || !max_distance_m.is_finite()
        || distance_m < 0.0
        || ref_distance_m <= 0.0
        || max_distance_m <= 0.0
        || distance_m >= max_distance_m
    {
        return 0.0;
    }
    if distance_m <= ref_distance_m || max_distance_m <= ref_distance_m {
        return 1.0;
    }
    let raw = ref_distance_m / distance_m;
    let floor = ref_distance_m / max_distance_m;
    let denom = 1.0 - floor;
    if denom <= 1e-6 {
        return 0.0;
    }
    ((raw - floor) / denom).clamp(0.0, 1.0)
}

fn sanitize_finite_pos3(pos: [f32; 3]) -> Option<[f32; 3]> {
    if pos[0].is_finite() && pos[1].is_finite() && pos[2].is_finite() {
        Some(pos)
    } else {
        None
    }
}

fn vec3_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Compute constant-power 3D stereo panning gains `(gain_l, gain_r)` with
/// finite-guarded inverse-distance attenuation via [`spatial_distance_gain`].
///
/// - Centered (`pan == 0.0`) yields `(atten, atten)`.
/// - Hard-left (`pan == -1.0`) yields `(atten * SQRT_2, 0.0)`.
/// - Hard-right (`pan == +1.0`) yields `(0.0, atten * SQRT_2)`.
/// - Non-finite inputs or distances `>= max_dist_m` yield `(0.0, 0.0)`.
pub fn stereo_pan_gains(
    source_pos: [f32; 3],
    cam_pos: [f32; 3],
    cam_right: [f32; 3],
    ref_dist_m: f32,
    max_dist_m: f32,
) -> (f32, f32) {
    if sanitize_finite_pos3(source_pos).is_none()
        || sanitize_finite_pos3(cam_pos).is_none()
        || sanitize_finite_pos3(cam_right).is_none()
        || !ref_dist_m.is_finite()
        || !max_dist_m.is_finite()
    {
        return (0.0, 0.0);
    }

    let delta = [
        source_pos[0] - cam_pos[0],
        source_pos[1] - cam_pos[1],
        source_pos[2] - cam_pos[2],
    ];
    let dist_sq = delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2];
    if !dist_sq.is_finite() {
        return (0.0, 0.0);
    }
    let dist = dist_sq.sqrt();
    let atten = spatial_distance_gain(dist, ref_dist_m, max_dist_m);
    if atten <= 0.0 {
        return (0.0, 0.0);
    }

    let pan = if dist <= 1e-5 {
        0.0
    } else {
        let right_len_sq =
            cam_right[0] * cam_right[0] + cam_right[1] * cam_right[1] + cam_right[2] * cam_right[2];
        if !right_len_sq.is_finite() || right_len_sq <= 1e-12 {
            0.0
        } else {
            let inv_right = 1.0 / right_len_sq.sqrt();
            let rx = cam_right[0] * inv_right;
            let ry = cam_right[1] * inv_right;
            let rz = cam_right[2] * inv_right;
            let dot = delta[0] * rx + delta[1] * ry + delta[2] * rz;
            if dot.is_finite() {
                (dot / dist).clamp(-1.0, 1.0)
            } else {
                0.0
            }
        }
    };

    let angle = (pan + 1.0) * FRAC_PI_4;
    let raw_l = atten * angle.cos() * SQRT_2;
    let raw_r = atten * angle.sin() * SQRT_2;
    let gain_l = if raw_l.is_finite() && raw_l > 1e-6 {
        raw_l
    } else {
        0.0
    };
    let gain_r = if raw_r.is_finite() && raw_r > 1e-6 {
        raw_r
    } else {
        0.0
    };
    (gain_l, gain_r)
}

/// 3D world-space listener pose and optional spatial sound source positions
/// consumed by [`GameplayAudioBridge::set_spatial_sources`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialAudioSources {
    pub listener_pos: [f32; 3],
    pub listener_right: [f32; 3],
    pub nearest_traffic_pos: Option<[f32; 3]>,
    pub nearest_tram_pos: Option<[f32; 3]>,
    pub pursuer_pos: Option<[f32; 3]>,
    pub siren_pos: Option<[f32; 3]>,
    pub gunshot_pos: Option<[f32; 3]>,
    pub explosion_pos: Option<[f32; 3]>,
    pub voice_pos: Option<[f32; 3]>,
}

impl Default for SpatialAudioSources {
    fn default() -> Self {
        Self {
            listener_pos: [0.0; 3],
            listener_right: [1.0, 0.0, 0.0],
            nearest_traffic_pos: None,
            nearest_tram_pos: None,
            pursuer_pos: None,
            siren_pos: None,
            gunshot_pos: None,
            explosion_pos: None,
            voice_pos: None,
        }
    }
}

/// Persistent gameplay audio state and leak-tracked `RuntimeAudio` slot
/// bindings for engine loop, tire skid, horn, gear-shift, and rhythmic
/// footstep playback.
///
/// Every sound slot allocated via [`Self::attach_owned_sound_from_installation`]
/// or [`Self::attach_owned_sound_from_handle`] is recorded in `owned_sounds` and
/// released cleanly by [`release_gameplay_audio_bridge`], guaranteeing zero
/// leaks across all 44 `MissionOwnedCounts`.
#[derive(Clone, Debug, PartialEq)]
pub struct GameplayAudioBridge {
    /// Whether [`sync_gameplay_audio`] may discover already-loaded matching
    /// sounds in `session.audio()` as read-only borrowed slots.
    pub auto_discover_session_sounds: bool,
    /// Master volume multiplier for background `.ogg` soundtrack mixing (`0.0..=1.0`).
    pub music_volume: f32,
    /// Master volume multiplier for SFX, engine, horn, gunshot, siren, voiceover,
    /// and 3D spatial ambient audio (`0.0..=1.0`).
    pub sfx_volume: f32,
    /// Distance in meters to the nearest nearby traffic vehicle, if any.
    pub nearest_traffic_dist_m: Option<f32>,
    /// Distance in meters to the nearest nearby streetcar/tram, if any.
    pub nearest_tram_dist_m: Option<f32>,
    /// Distance in meters to an approaching pursuer vehicle, if any.
    pub pursuer_dist_m: Option<f32>,
    /// When `true`, a user car-radio override track is playing and
    /// `stage_script_streams` preserves `music_pcm` while no script `IShow`
    /// stream is playing. Cleared automatically when a script stream starts.
    pub radio_override_active: bool,
    engine_gain: f32,
    engine_pitch: f32,
    current_gear: u8,
    engine_rpm_pitch: f32,
    skid_gain: f32,
    horn_active: bool,
    last_in_car: bool,
    last_gear: i32,
    gear_shift_cooldown_s: f32,
    footstep_distance_m: f32,
    footstep_left_foot: bool,
    footstep_count: u64,
    listener_set: bool,
    next_bridge_handle: u32,
    engine_slot: Option<BoundSoundSlot>,
    skid_slot: Option<BoundSoundSlot>,
    horn_slot: Option<BoundSoundSlot>,
    gear_shift_slot: Option<BoundSoundSlot>,
    footstep_slot: Option<BoundSoundSlot>,
    gunshot_slot: Option<BoundSoundSlot>,
    car_door_slot: Option<BoundSoundSlot>,
    siren_slot: Option<BoundSoundSlot>,
    glass_shatter_slot: Option<BoundSoundSlot>,
    vehicle_explosion_slot: Option<BoundSoundSlot>,
    reload_slot: Option<BoundSoundSlot>,
    car_crash_slot: Option<BoundSoundSlot>,
    tire_puncture_slot: Option<BoundSoundSlot>,
    ignition_slot: Option<BoundSoundSlot>,
    weapon_gunshot_slots: [Option<BoundSoundSlot>; WEAPON_GUNSHOT_POOL_LEN],
    surface_footstep_slots: [Vec<BoundSoundSlot>; FootstepSurface::COUNT],
    footstep_surface: FootstepSurface,
    player_vehicle_model: String,
    player_vehicle_sound_class: VehicleSoundClass,
    pending_vehicle_bank_reload: bool,
    tire_punctured: bool,
    pending_ignition: bool,
    driving_wind_gain: f32,
    driving_decel_gain: f32,
    driving_reverse_gain: f32,
    driving_reverse_pitch: f32,
    driving_puncture_gain: f32,
    ignition_triggered_this_frame: bool,
    pending_gunshot: bool,
    pending_gunshot_item_id: u16,
    active_gunshot_item_id: u16,
    pending_car_door: bool,
    pending_glass_shatter: bool,
    pending_reload: bool,
    pending_car_crash_intensity: Option<f32>,
    siren_active: bool,
    music_pcm: Vec<f32>,
    music_cursor: usize,
    music_gain: f32,
    music_track: Option<String>,
    streams: streams::StreamAudio,
    voice_pcm: Vec<f32>,
    voice_cursor: usize,
    voice_gain: f32,
    voice_world_pos: Option<[f32; 3]>,
    voice_use_spatial_source_pos: bool,
    voice_age_seq: u64,
    next_voice_seq: u64,
    spatial_voices: Vec<SpatialVoiceChannel>,
    speech: Option<speech::SpeechPlayback>,
    ambient_wavs: AmbientWavBank,
    vehicle_layers: VehicleDrivingLayerBank,
    spatial_sample_index: u64,
    spatial_sources: SpatialAudioSources,
    explosion_boom_pos: Option<[f32; 3]>,
    explosion_boom_remaining_samples: u32,
    explosion_boom_elapsed_samples: u32,
    owned_sounds: Vec<SoundId>,
}

impl Default for GameplayAudioBridge {
    fn default() -> Self {
        Self {
            auto_discover_session_sounds: true,
            music_volume: DEFAULT_MUSIC_VOLUME,
            sfx_volume: DEFAULT_SFX_VOLUME,
            nearest_traffic_dist_m: None,
            nearest_tram_dist_m: None,
            pursuer_dist_m: None,
            radio_override_active: false,
            engine_gain: 0.0,
            engine_pitch: ENGINE_RPM_PITCH_MIN,
            current_gear: 1,
            engine_rpm_pitch: ENGINE_RPM_PITCH_MIN,
            skid_gain: 0.0,
            horn_active: false,
            last_in_car: false,
            last_gear: 0,
            gear_shift_cooldown_s: 0.0,
            footstep_distance_m: 0.0,
            footstep_left_foot: false,
            footstep_count: 0,
            listener_set: false,
            next_bridge_handle: BRIDGE_SOUND_HANDLE_BASE,
            engine_slot: None,
            skid_slot: None,
            horn_slot: None,
            gear_shift_slot: None,
            footstep_slot: None,
            gunshot_slot: None,
            car_door_slot: None,
            siren_slot: None,
            glass_shatter_slot: None,
            vehicle_explosion_slot: None,
            reload_slot: None,
            car_crash_slot: None,
            tire_puncture_slot: None,
            ignition_slot: None,
            weapon_gunshot_slots: [None, None, None, None, None],
            surface_footstep_slots: [Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            footstep_surface: FootstepSurface::default(),
            player_vehicle_model: String::new(),
            player_vehicle_sound_class: VehicleSoundClass::default(),
            pending_vehicle_bank_reload: false,
            tire_punctured: false,
            pending_ignition: false,
            driving_wind_gain: 0.0,
            driving_decel_gain: 0.0,
            driving_reverse_gain: 0.0,
            driving_reverse_pitch: 1.0,
            driving_puncture_gain: 0.0,
            ignition_triggered_this_frame: false,
            pending_gunshot: false,
            pending_gunshot_item_id: GAMEITEM_COLT_1911,
            active_gunshot_item_id: GAMEITEM_COLT_1911,
            pending_car_door: false,
            pending_glass_shatter: false,
            pending_reload: false,
            pending_car_crash_intensity: None,
            siren_active: false,
            music_pcm: Vec::new(),
            music_cursor: 0,
            music_gain: 0.0,
            music_track: None,
            streams: streams::StreamAudio::default(),
            voice_pcm: Vec::new(),
            voice_cursor: 0,
            voice_gain: 0.0,
            voice_world_pos: None,
            voice_use_spatial_source_pos: true,
            voice_age_seq: 0,
            next_voice_seq: 1,
            spatial_voices: Vec::new(),
            speech: None,
            ambient_wavs: AmbientWavBank::default(),
            vehicle_layers: VehicleDrivingLayerBank::default(),
            spatial_sample_index: 0,
            spatial_sources: SpatialAudioSources::default(),
            explosion_boom_pos: None,
            explosion_boom_remaining_samples: 0,
            explosion_boom_elapsed_samples: 0,
            owned_sounds: Vec::new(),
        }
    }
}

impl GameplayAudioBridge {
    /// Set master music and SFX volume multipliers, finite-clamped to `0.0..=1.0`.
    pub fn set_volume_levels(&mut self, music_volume: f32, sfx_volume: f32) {
        self.music_volume = clamp01(music_volume);
        self.sfx_volume = clamp01(sfx_volume);
    }

    /// Update 3D distances (in meters) to nearby traffic cars, streetcar/trams,
    /// and approaching pursuers for distance-attenuated spatial ambient mixing.
    /// Non-finite or negative distances are normalized to `None`.
    pub fn set_spatial_distances(
        &mut self,
        nearest_traffic_dist_m: Option<f32>,
        nearest_tram_dist_m: Option<f32>,
        pursuer_dist_m: Option<f32>,
    ) {
        let sanitize = |d: Option<f32>| d.filter(|v| v.is_finite() && *v >= 0.0);
        self.nearest_traffic_dist_m = sanitize(nearest_traffic_dist_m);
        self.nearest_tram_dist_m = sanitize(nearest_tram_dist_m);
        self.pursuer_dist_m = sanitize(pursuer_dist_m);
        self.spatial_sources.nearest_traffic_pos = None;
        self.spatial_sources.nearest_tram_pos = None;
        self.spatial_sources.pursuer_pos = None;
    }

    /// Update 3D listener pose and spatial sound source positions for stereo
    /// panning in [`Self::mix_music_into`] and 3D `RuntimeAudio` placement in
    /// [`sync_gameplay_audio`].
    ///
    /// Also refreshes `nearest_traffic_dist_m`, `nearest_tram_dist_m`, and
    /// `pursuer_dist_m` for compatibility with distance-based observers.
    pub fn set_spatial_sources(&mut self, sources: SpatialAudioSources) {
        let listener_pos = sanitize_finite_pos3(sources.listener_pos).unwrap_or([0.0; 3]);
        let listener_right = sanitize_finite_pos3(sources.listener_right)
            .filter(|r| (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]) > 1e-12)
            .unwrap_or([1.0, 0.0, 0.0]);
        let sanitized = SpatialAudioSources {
            listener_pos,
            listener_right,
            nearest_traffic_pos: sources.nearest_traffic_pos.and_then(sanitize_finite_pos3),
            nearest_tram_pos: sources.nearest_tram_pos.and_then(sanitize_finite_pos3),
            pursuer_pos: sources.pursuer_pos.and_then(sanitize_finite_pos3),
            siren_pos: sources.siren_pos.and_then(sanitize_finite_pos3),
            gunshot_pos: sources.gunshot_pos.and_then(sanitize_finite_pos3),
            explosion_pos: sources.explosion_pos.and_then(sanitize_finite_pos3),
            voice_pos: sources.voice_pos.and_then(sanitize_finite_pos3),
        };
        self.nearest_traffic_dist_m = sanitized
            .nearest_traffic_pos
            .map(|p| vec3_distance(listener_pos, p));
        self.nearest_tram_dist_m = sanitized
            .nearest_tram_pos
            .map(|p| vec3_distance(listener_pos, p));
        self.pursuer_dist_m = sanitized
            .pursuer_pos
            .map(|p| vec3_distance(listener_pos, p));
        self.spatial_sources = sanitized;
    }

    /// Trigger a 3D stereo-panned explosion blast mixed inside
    /// [`Self::mix_music_into`] (playing the real `A0.dta` explosion WAV when
    /// loaded, falling back to procedural sub-rumble in archive-less tests).
    /// When `source_pos` is `None`, falls back to `spatial_sources.explosion_pos`
    /// or centered stereo if unset.
    pub fn trigger_explosion_boom(&mut self, source_pos: Option<[f32; 3]>) {
        self.explosion_boom_pos = source_pos
            .and_then(sanitize_finite_pos3)
            .or(self.spatial_sources.explosion_pos);
        self.ambient_wavs.explosion_cursor = 0;
        let wav_frames = (self.ambient_wavs.explosion_pcm.len() / 2) as u32;
        self.explosion_boom_remaining_samples = if wav_frames > 0 {
            wav_frames
        } else {
            EXPLOSION_BOOM_SAMPLES
        };
        self.explosion_boom_elapsed_samples = 0;
    }

    /// Update the active 3D listener `(pos, forward)` pose used for spatial
    /// voice-over and ambient stereo panning (left-handed LS3DF:
    /// `right = up × forward`).
    pub fn set_listener_pose(&mut self, listener_pos: [f32; 3], listener_forward: [f32; 3]) {
        let pos = sanitize_finite_pos3(listener_pos).unwrap_or([0.0; 3]);
        let fwd = sanitize_direction(listener_forward);
        let right = sanitize_direction([fwd[2], 0.0, -fwd[0]]);
        self.spatial_sources.listener_pos = pos;
        self.spatial_sources.listener_right = right;
    }

    /// Switch the player's active vehicle model name so engine sound banks and
    /// driving layers (decel/reverse/pitch character) adapt dynamically when
    /// Tommy enters a different car. The next [`sync_gameplay_audio`] call
    /// performs the zero-leak `RuntimeAudio` engine slot swap automatically.
    pub fn set_player_vehicle_model(&mut self, model_name: &str) {
        let trimmed = model_name.trim();
        let next_class = VehicleSoundClass::from_model_name(trimmed);
        let changed = !self.player_vehicle_model.eq_ignore_ascii_case(trimmed)
            || self.player_vehicle_sound_class != next_class;
        self.player_vehicle_model = trimmed.to_string();
        if changed {
            self.player_vehicle_sound_class = next_class;
            self.pending_vehicle_bank_reload = true;
            if let Some(decel) = self.vehicle_layers.cached_decel_pcm.get(&next_class) {
                self.vehicle_layers.decel_pcm = decel.clone();
                self.vehicle_layers.decel_cursor = 0;
            }
            if let Some(rev) = self.vehicle_layers.cached_reverse_pcm.get(&next_class) {
                self.vehicle_layers.reverse_pcm = rev.clone();
                self.vehicle_layers.reverse_cursor = 0.0;
            }
        }
    }

    /// Active player vehicle model identifier set via [`Self::set_player_vehicle_model`].
    pub fn player_vehicle_model(&self) -> &str {
        &self.player_vehicle_model
    }

    /// Resolved [`VehicleSoundClass`] for the active player vehicle.
    pub fn player_vehicle_sound_class(&self) -> VehicleSoundClass {
        self.player_vehicle_sound_class
    }

    /// Immediately switch the active player vehicle sound bank against `audio`
    /// and `installation` with guaranteed zero-leak slot replacement.
    pub fn switch_player_vehicle_model_from_installation(
        &mut self,
        audio: &RuntimeAudio,
        installation: &lhr_assets::Installation,
        model_name: &str,
    ) -> Result<bool, String> {
        self.set_player_vehicle_model(model_name);
        let bank = resolve_vehicle_sound_bank(model_name, installation);
        let mut swapped = false;
        if let Some(idle_path) = bank.idle.as_deref() {
            swapped = self.attach_owned_sound_from_installation(
                GameplayAudioSlot::Engine,
                audio,
                installation,
                idle_path,
            )?;
        }
        if let Some(decel_path) = bank.decel.as_deref() {
            if let Ok(Some(pcm)) =
                Self::decode_installation_wav_stereo_f32_bounded(installation, decel_path, 6.0)
            {
                self.vehicle_layers.decel_pcm = pcm;
                self.vehicle_layers.decel_cursor = 0;
            }
        }
        if let Some(rev_path) = bank.reverse.as_deref() {
            if let Ok(Some(pcm)) =
                Self::decode_installation_wav_stereo_f32_bounded(installation, rev_path, 6.0)
            {
                self.vehicle_layers.reverse_pcm = pcm;
                self.vehicle_layers.reverse_cursor = 0.0;
            }
        }
        if let Some(wind_path) = bank.wind_road.as_deref() {
            if self.vehicle_layers.wind_road_pcm.is_empty() {
                if let Ok(Some(pcm)) =
                    Self::decode_installation_wav_stereo_f32_bounded(installation, wind_path, 6.0)
                {
                    self.vehicle_layers.wind_road_pcm = pcm;
                    self.vehicle_layers.wind_road_cursor = 0;
                }
            }
        }
        self.pending_vehicle_bank_reload = false;
        Ok(swapped)
    }

    /// Set the active ground surface material for on-foot footsteps.
    pub fn set_footstep_surface(&mut self, surface: FootstepSurface) {
        self.footstep_surface = surface;
    }

    /// Current active [`FootstepSurface`] used for footstep cue selection.
    pub fn footstep_surface(&self) -> FootstepSurface {
        self.footstep_surface
    }

    /// Whether a dedicated `RuntimeAudio` footstep WAV pool is bound for `surface`.
    pub fn has_footstep_surface_slot(&self, surface: FootstepSurface) -> bool {
        if !self.surface_footstep_slots[surface.index()].is_empty() {
            return true;
        }
        surface == FootstepSurface::AsphaltConcrete && self.footstep_slot.is_some()
    }

    /// Enable or disable the rolling tire-puncture (`pneu_punc.wav`) cue layer.
    pub fn set_tire_punctured(&mut self, punctured: bool) {
        self.tire_punctured = punctured;
    }

    /// Queue a one-shot engine ignition/starter cue (`*_on.wav`).
    pub fn trigger_ignition(&mut self) {
        self.pending_ignition = true;
    }

    /// Current subtle speed-scaled wind/road rush gain (`0.0..=1.0`).
    pub fn driving_wind_gain(&self) -> f32 {
        self.driving_wind_gain
    }

    /// Current off-throttle deceleration layer gain (`0.0..=1.0`).
    pub fn driving_decel_gain(&self) -> f32 {
        self.driving_decel_gain
    }

    /// Current reverse gear whine gain (`0.0..=1.0`).
    pub fn driving_reverse_gain(&self) -> f32 {
        self.driving_reverse_gain
    }

    /// Whether real `A0.dta` traffic engine loop PCM is loaded.
    pub fn has_ambient_wav_traffic(&self) -> bool {
        self.ambient_wavs.traffic_loop_pcm.len() >= 2
    }

    /// Whether real `A0.dta` streetcar/tram roll loop PCM is loaded.
    pub fn has_ambient_wav_tram(&self) -> bool {
        self.ambient_wavs.tram_roll_pcm.len() >= 2
    }

    /// Whether real `A0.dta` pursuer engine or siren loop PCM is loaded.
    pub fn has_ambient_wav_pursuer(&self) -> bool {
        self.ambient_wavs.pursuer_engine_pcm.len() >= 2
            || self.ambient_wavs.pursuer_siren_pcm.len() >= 2
    }

    /// Whether real `A0.dta` explosion blast WAV PCM is loaded.
    pub fn has_ambient_wav_explosion(&self) -> bool {
        self.ambient_wavs.explosion_pcm.len() >= 2
    }

    /// Load real `A0.dta` stereo WAV loops/one-shots for nearby traffic engines,
    /// streetcar/tram roll & bell, police pursuit engine & siren, and explosion
    /// blasts. Missing WAVs leave their buffers empty so procedural fallbacks
    /// continue working automatically in synthetic unit tests.
    pub fn load_ambient_wav_bank_from_installation(
        &mut self,
        installation: &lhr_assets::Installation,
    ) -> usize {
        let Ok(asset_paths) = installation.asset_paths("sounds") else {
            return 0;
        };
        self.load_ambient_wav_bank_from_catalog(installation, &asset_paths)
    }

    fn load_ambient_wav_bank_from_catalog(
        &mut self,
        installation: &lhr_assets::Installation,
        asset_paths: &[String],
    ) -> usize {
        let mut wavs: Vec<(String, String)> = asset_paths
            .iter()
            .filter_map(|raw| {
                let norm = raw.replace('\\', "/");
                let lower = norm.to_ascii_lowercase();
                if lower.ends_with(".wav") {
                    Some((lower, norm))
                } else {
                    None
                }
            })
            .collect();
        wavs.sort_unstable_by(|a, b| a.0.cmp(&b.0));

        let find_preferred = |preferred: &[&str]| -> Option<String> {
            for &target in preferred {
                let target_base = target.rsplit('/').next().unwrap_or(target);
                if let Some((_, orig)) = wavs.iter().find(|(lower, _)| {
                    lower == target || lower.rsplit('/').next() == Some(target_base)
                }) {
                    return Some(orig.clone());
                }
            }
            None
        };

        let mut loaded = 0usize;
        let load_buf = |path: Option<String>, max_s: f32| -> Option<Vec<f32>> {
            let path = path?;
            Self::decode_installation_wav_stereo_f32_bounded(installation, &path, max_s)
                .ok()
                .flatten()
                .filter(|pcm| pcm.len() >= 2)
        };

        if self.ambient_wavs.traffic_loop_pcm.is_empty() {
            if let Some(pcm) = load_buf(
                find_preferred(&[
                    "sounds/forda_npc.wav",
                    "sounds/fordt_npc.wav",
                    "sounds/chev6_npc.wav",
                    "sounds/fordv8_npc.wav",
                    "sounds/buick_npc.wav",
                    "sounds/cad_npc.wav",
                    "sounds/truck_npc.wav",
                ]),
                6.0,
            ) {
                self.ambient_wavs.traffic_loop_pcm = pcm;
                self.ambient_wavs.traffic_cursor = 0;
                loaded += 1;
            }
        }
        if self.ambient_wavs.tram_roll_pcm.is_empty() {
            if let Some(pcm) = load_buf(
                find_preferred(&[
                    "sounds/tram1.wav",
                    "sounds/tram2.1.wav",
                    "sounds/tram3.1.wav",
                    "sounds/railway.wav",
                ]),
                6.0,
            ) {
                self.ambient_wavs.tram_roll_pcm = pcm;
                self.ambient_wavs.tram_roll_cursor = 0;
                loaded += 1;
            }
        }
        if self.ambient_wavs.tram_bell_pcm.is_empty() {
            if let Some(pcm) = load_buf(
                find_preferred(&[
                    "sounds/m_bell1.wav",
                    "sounds/m_bell2.wav",
                    "sounds/tram2.2.wav",
                ]),
                4.0,
            ) {
                self.ambient_wavs.tram_bell_pcm = pcm;
                self.ambient_wavs.tram_bell_cursor = 0;
                loaded += 1;
            }
        }
        if self.ambient_wavs.pursuer_engine_pcm.is_empty() {
            if let Some(pcm) = load_buf(
                find_preferred(&[
                    "sounds/fordv8_npc.wav",
                    "sounds/chev6_npc.wav",
                    "sounds/forda_npc.wav",
                    "sounds/fordv8_0.wav",
                ]),
                6.0,
            ) {
                self.ambient_wavs.pursuer_engine_pcm = pcm;
                self.ambient_wavs.pursuer_engine_cursor = 0;
                loaded += 1;
            }
        }
        if self.ambient_wavs.pursuer_siren_pcm.is_empty() {
            if let Some(pcm) = load_buf(
                find_preferred(&[
                    "sounds/sirene1.wav",
                    "sounds/sirene2.wav",
                    "sounds/m_police.wav",
                ]),
                6.0,
            ) {
                self.ambient_wavs.pursuer_siren_pcm = pcm;
                self.ambient_wavs.pursuer_siren_cursor = 0;
                loaded += 1;
            }
        }
        if self.ambient_wavs.explosion_pcm.is_empty() {
            if let Some(pcm) = load_buf(
                find_preferred(&["sounds/expl1.wav", "sounds/cardeath.wav"]),
                6.0,
            ) {
                self.ambient_wavs.explosion_pcm = pcm;
                self.ambient_wavs.explosion_cursor = 0;
                loaded += 1;
            }
        }
        loaded
    }

    fn load_vehicle_layers_from_catalog(
        &mut self,
        installation: &lhr_assets::Installation,
        asset_paths: &[String],
    ) {
        let active_bank =
            resolve_vehicle_sound_bank_from_catalog(&self.player_vehicle_model, asset_paths);
        if self.vehicle_layers.wind_road_pcm.is_empty() {
            if let Some(path) = active_bank.wind_road.as_deref() {
                if let Ok(Some(pcm)) =
                    Self::decode_installation_wav_stereo_f32_bounded(installation, path, 6.0)
                {
                    if pcm.len() >= 2 {
                        self.vehicle_layers.wind_road_pcm = pcm;
                        self.vehicle_layers.wind_road_cursor = 0;
                    }
                }
            }
        }

        // Cache per-class engine WAV bytes (deduplicated by path) and decel/reverse PCM
        // so `set_player_vehicle_model(&mut self, model_name)` can swap banks dynamically
        // during `sync_gameplay_audio` with zero leaks and zero extra upfront slots.
        let mut raw_cache: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut decel_cache: BTreeMap<String, Vec<f32>> = BTreeMap::new();
        let mut reverse_cache: BTreeMap<String, Vec<f32>> = BTreeMap::new();

        for class in VehicleSoundClass::ALL {
            let probe_name = match class {
                VehicleSoundClass::BoltModelT => "fordt",
                VehicleSoundClass::BoltModelA => "forda",
                VehicleSoundClass::BoltV8 => "fordv8",
                VehicleSoundClass::SchubertSix => "schubert",
                VehicleSoundClass::LassiterV16 => "lassiter",
                VehicleSoundClass::Thor810 => "thor",
                VehicleSoundClass::SilverFletcher => "silver",
                VehicleSoundClass::CelesteMarque => "celeste",
                VehicleSoundClass::RaceCar => "race",
                VehicleSoundClass::Truck => "truck",
                VehicleSoundClass::Bus => "bus",
                VehicleSoundClass::Police => "police",
                VehicleSoundClass::CoupeSedan => "buick",
            };
            let bank = resolve_vehicle_sound_bank_from_catalog(probe_name, asset_paths);
            if let Some(idle_path) = bank.idle {
                let normalized = idle_path.replace('\\', "/");
                let bytes = raw_cache.entry(normalized.clone()).or_insert_with(|| {
                    installation
                        .read_optional(&normalized)
                        .ok()
                        .flatten()
                        .unwrap_or_default()
                });
                if !bytes.is_empty() {
                    self.vehicle_layers
                        .cached_engine_wavs
                        .insert(class, (normalized, bytes.clone()));
                }
            }
            if let Some(decel_path) = bank.decel {
                let normalized = decel_path.replace('\\', "/");
                let pcm = decel_cache.entry(normalized.clone()).or_insert_with(|| {
                    Self::decode_installation_wav_stereo_f32_bounded(installation, &normalized, 6.0)
                        .ok()
                        .flatten()
                        .unwrap_or_default()
                });
                if pcm.len() >= 2 {
                    self.vehicle_layers
                        .cached_decel_pcm
                        .insert(class, pcm.clone());
                }
            }
            if let Some(rev_path) = bank.reverse {
                let normalized = rev_path.replace('\\', "/");
                let pcm = reverse_cache.entry(normalized.clone()).or_insert_with(|| {
                    Self::decode_installation_wav_stereo_f32_bounded(installation, &normalized, 6.0)
                        .ok()
                        .flatten()
                        .unwrap_or_default()
                });
                if pcm.len() >= 2 {
                    self.vehicle_layers
                        .cached_reverse_pcm
                        .insert(class, pcm.clone());
                }
            }
        }

        if let Some(decel) = self
            .vehicle_layers
            .cached_decel_pcm
            .get(&self.player_vehicle_sound_class)
        {
            self.vehicle_layers.decel_pcm = decel.clone();
            self.vehicle_layers.decel_cursor = 0;
        }
        if let Some(rev) = self
            .vehicle_layers
            .cached_reverse_pcm
            .get(&self.player_vehicle_sound_class)
        {
            self.vehicle_layers.reverse_pcm = rev.clone();
            self.vehicle_layers.reverse_cursor = 0.0;
        }
    }

    fn apply_pending_vehicle_bank_swap(&mut self, audio: &RuntimeAudio) {
        if !self.pending_vehicle_bank_reload {
            return;
        }
        self.pending_vehicle_bank_reload = false;
        let class = self.player_vehicle_sound_class;
        let Some((path, wav_bytes)) = self
            .vehicle_layers
            .cached_engine_wavs
            .get(&class)
            .or_else(|| {
                self.vehicle_layers
                    .cached_engine_wavs
                    .get(&VehicleSoundClass::BoltModelT)
            })
            .cloned()
        else {
            return;
        };
        let Ok(handle) = self.allocate_bridge_handle(audio) else {
            return;
        };
        if audio.create_sound_at(handle).is_err() {
            return;
        }
        let Ok(id) = audio.sound_id_from_handle(handle) else {
            return;
        };
        let opened = matches!(audio.open_wav_bytes(handle, &path, &wav_bytes), Ok(true));
        if !opened {
            let _ = audio.release_sound(&id);
            return;
        }
        let config_res = audio
            .set_sound_kind(&id, SoundKind::Point)
            .and_then(|()| audio.set_sound_range(&id, [4.0, 60.0, 0.3, 0.2]))
            .and_then(|()| audio.set_sound_looping(&id, true))
            .and_then(|()| audio.set_sound_volume(&id, 0.0));
        if config_res.is_err() {
            let _ = audio.release_sound(&id);
            return;
        }
        if self
            .detach_slot_if_owned(GameplayAudioSlot::Engine, audio)
            .is_err()
        {
            let _ = audio.release_sound(&id);
            return;
        }
        self.owned_sounds.push(id.clone());
        self.engine_slot = Some(BoundSoundSlot {
            id,
            handle,
            owned: true,
        });
    }

    /// Current active automatic 4-speed audio gear (`1..=4`) tracked for
    /// `C_Vehicle_sounds` RPM pitch modulation.
    pub fn current_gear(&self) -> u8 {
        self.current_gear.clamp(1, 4)
    }

    /// Current smoothed engine RPM playback pitch ratio (`0.72..=1.85`).
    pub fn engine_rpm_pitch(&self) -> f32 {
        self.engine_rpm_pitch
            .clamp(ENGINE_RPM_PITCH_MIN, ENGINE_RPM_PITCH_MAX)
    }

    /// Advance 4-gear automatic audio shifting (`22`, `48`, `78` km/h) and smooth
    /// `engine_rpm_pitch` (`0.72..=1.85`) from vehicle speed (`km/h`) and throttle.
    ///
    /// Returns `(current_gear, engine_rpm_pitch, upshifted)`.
    pub fn update_engine_rpm_and_gear(
        &mut self,
        speed_kmh: f32,
        throttle: f32,
        dt_s: f32,
    ) -> (u8, f32, bool) {
        let speed = if speed_kmh.is_finite() {
            speed_kmh.abs()
        } else {
            0.0
        };
        let dt = if dt_s.is_finite() && dt_s > 0.0 {
            dt_s.min(0.1)
        } else {
            0.0
        };

        const DOWNSHIFT_THRESHOLDS_KMH: [f32; 3] = [18.0, 42.0, 70.0];
        let prev_gear = self.current_gear.clamp(1, 4);
        let mut next_gear = prev_gear;
        while next_gear < 4 && speed >= VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH[(next_gear - 1) as usize]
        {
            next_gear += 1;
        }
        while next_gear > 1 && speed < DOWNSHIFT_THRESHOLDS_KMH[(next_gear - 2) as usize] {
            next_gear -= 1;
        }
        let upshifted = next_gear > prev_gear;
        self.current_gear = next_gear;

        let target_pitch = engine_target_pitch_for_gear(next_gear, speed, throttle);
        if dt > 0.0 {
            let alpha = (14.0 * dt).min(1.0);
            self.engine_rpm_pitch = (self.engine_rpm_pitch
                + (target_pitch - self.engine_rpm_pitch) * alpha)
                .clamp(ENGINE_RPM_PITCH_MIN, ENGINE_RPM_PITCH_MAX);
        } else {
            self.engine_rpm_pitch = target_pitch;
        }
        self.engine_pitch = self.engine_rpm_pitch;
        (self.current_gear, self.engine_rpm_pitch, upshifted)
    }

    /// Total footsteps triggered since creation or last release.
    pub fn footstep_count(&self) -> u64 {
        self.footstep_count
    }

    /// Number of bridge-owned `RuntimeAudio` sound handles currently tracked
    /// for release in [`release_gameplay_audio_bridge`].
    pub fn owned_sound_count(&self) -> usize {
        self.owned_sounds.len()
    }

    /// Whether `slot` currently has a bound `RuntimeAudio` handle.
    pub fn has_slot(&self, slot: GameplayAudioSlot) -> bool {
        self.slot_ref(slot).is_some()
    }

    fn slot_ref(&self, slot: GameplayAudioSlot) -> Option<&BoundSoundSlot> {
        match slot {
            GameplayAudioSlot::Engine => self.engine_slot.as_ref(),
            GameplayAudioSlot::Skid => self.skid_slot.as_ref(),
            GameplayAudioSlot::Horn => self.horn_slot.as_ref(),
            GameplayAudioSlot::GearShift => self.gear_shift_slot.as_ref(),
            GameplayAudioSlot::Footstep => self.footstep_slot.as_ref(),
            GameplayAudioSlot::Gunshot => self.gunshot_slot.as_ref(),
            GameplayAudioSlot::CarDoor => self.car_door_slot.as_ref(),
            GameplayAudioSlot::Siren => self.siren_slot.as_ref(),
            GameplayAudioSlot::GlassShatter => self.glass_shatter_slot.as_ref(),
            GameplayAudioSlot::VehicleExplosion => self.vehicle_explosion_slot.as_ref(),
            GameplayAudioSlot::Reload => self.reload_slot.as_ref(),
            GameplayAudioSlot::CarCrash => self.car_crash_slot.as_ref(),
        }
    }

    fn slot_mut(&mut self, slot: GameplayAudioSlot) -> &mut Option<BoundSoundSlot> {
        match slot {
            GameplayAudioSlot::Engine => &mut self.engine_slot,
            GameplayAudioSlot::Skid => &mut self.skid_slot,
            GameplayAudioSlot::Horn => &mut self.horn_slot,
            GameplayAudioSlot::GearShift => &mut self.gear_shift_slot,
            GameplayAudioSlot::Footstep => &mut self.footstep_slot,
            GameplayAudioSlot::Gunshot => &mut self.gunshot_slot,
            GameplayAudioSlot::CarDoor => &mut self.car_door_slot,
            GameplayAudioSlot::Siren => &mut self.siren_slot,
            GameplayAudioSlot::GlassShatter => &mut self.glass_shatter_slot,
            GameplayAudioSlot::VehicleExplosion => &mut self.vehicle_explosion_slot,
            GameplayAudioSlot::Reload => &mut self.reload_slot,
            GameplayAudioSlot::CarCrash => &mut self.car_crash_slot,
        }
    }

    /// Whether a dedicated retail per-weapon gunshot WAV is cached for `item_id`.
    pub fn has_weapon_gunshot_slot(&self, item_id: u16) -> bool {
        WeaponSoundFamily::from_item_id(item_id)
            .pool_index()
            .is_some_and(|idx| self.weapon_gunshot_slots[idx].is_some())
    }

    /// Resolve the playback pitch ratio for `item_id`'s gunshot: `1.0` when a
    /// dedicated retail WAV is cached for its weapon family, or the family's
    /// pitch-differentiated fallback ratio when sharing `colt_l.wav`.
    pub fn gunshot_pitch_for_item(&self, item_id: u16) -> f32 {
        let family = WeaponSoundFamily::from_item_id(item_id);
        if family
            .pool_index()
            .is_some_and(|idx| self.weapon_gunshot_slots[idx].is_some())
        {
            1.0
        } else {
            family.fallback_pitch()
        }
    }

    fn weapon_slot_mut(
        &mut self,
        family: WeaponSoundFamily,
    ) -> Option<&mut Option<BoundSoundSlot>> {
        family
            .pool_index()
            .map(|idx| &mut self.weapon_gunshot_slots[idx])
    }

    /// Replace the looping background music buffer (interleaved stereo `f32` at
    /// 44,100 Hz) and set its mix gain (`0.0..=1.0`).
    pub fn set_music_pcm(&mut self, mut stereo_f32: Vec<f32>, gain: f32) {
        if !stereo_f32.len().is_multiple_of(2) {
            stereo_f32.pop();
        }
        for sample in &mut stereo_f32 {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }
        self.music_pcm = stereo_f32;
        self.music_cursor = 0;
        self.music_gain = clamp01(gain);
        self.music_track = None;
    }

    /// Stop and clear any loaded looping background music PCM.
    pub fn clear_music(&mut self) {
        self.streams = streams::StreamAudio::default();
        self.music_pcm.clear();
        self.music_cursor = 0;
        self.music_gain = 0.0;
        self.music_track = None;
    }

    /// Whether a non-empty background music track is currently active.
    pub fn has_music(&self) -> bool {
        self.music_pcm.len() >= 2 && self.music_gain > 0.0
    }

    /// Currently loaded mission music track path, if loaded via
    /// [`Self::load_and_play_mission_music`].
    pub fn music_track(&self) -> Option<&str> {
        self.music_track.as_deref()
    }

    /// Current background music mix gain (`0.0..=1.0`).
    pub fn music_gain(&self) -> f32 {
        self.music_gain
    }

    /// Update the background music mix gain (`0.0..=1.0`) without resetting
    /// the playback cursor.
    pub fn set_music_gain(&mut self, gain: f32) {
        self.music_gain = clamp01(gain);
    }

    /// Decode an explicit OGG soundtrack asset at `track_path` from
    /// `installation` (bounded by `max_seconds`) and start looping playback at
    /// `gain`, reusing [`mafia_music::decode_ogg_to_stereo_f32`] and
    /// [`Self::set_music_pcm`].
    ///
    /// Returns `Ok(false)` if the OGG file is absent from `installation`, or
    /// `Ok(true)` if the track is loaded (or already active).
    pub fn load_and_play_track_path(
        &mut self,
        installation: &lhr_assets::Installation,
        track_path: &str,
        gain: f32,
        max_seconds: f32,
    ) -> Result<bool, String> {
        let normalized = track_path.replace('\\', "/");
        if self
            .music_track
            .as_deref()
            .is_some_and(|current| current.eq_ignore_ascii_case(&normalized))
            && self.music_pcm.len() >= 2
        {
            self.music_gain = clamp01(gain);
            return Ok(true);
        }
        let Some(ogg_bytes) = installation
            .read_optional(&normalized)
            .map_err(|error| format!("reading music track {track_path}: {error:?}"))?
        else {
            return Ok(false);
        };
        let pcm = mafia_music::decode_ogg_to_stereo_f32(&ogg_bytes, max_seconds)?;
        self.set_music_pcm(pcm, gain);
        self.music_track = Some(normalized);
        Ok(true)
    }

    /// Resolve the Mafia 1 OGG soundtrack for `mission` / `mise01_phase`,
    /// decode it from `installation` (bounded by `max_seconds`), and start
    /// looping playback at `gain`.
    ///
    /// Returns `Ok(false)` if the OGG file is absent from `installation`, or
    /// `Ok(true)` if the track is loaded (or already active).
    pub fn load_and_play_mission_music(
        &mut self,
        installation: &lhr_assets::Installation,
        mission: &str,
        mise01_phase: Option<Mise01Phase>,
        gain: f32,
        max_seconds: f32,
    ) -> Result<bool, String> {
        let track = mafia_music::music_track_for_mission(mission, mise01_phase);
        self.load_and_play_track_path(installation, track, gain, max_seconds)
    }

    /// Start a one-shot stereo voice-over PCM clip (interleaved stereo `f32` at
    /// 44,100 Hz) at `gain` (clamped to `0.0..=2.0`) on the primary voice channel.
    pub fn play_voice_pcm(&mut self, mut stereo_f32: Vec<f32>, gain: f32) {
        if !stereo_f32.len().is_multiple_of(2) {
            stereo_f32.pop();
        }
        let clamped_gain = if gain.is_finite() {
            gain.clamp(0.0, 2.0)
        } else {
            0.0
        };
        if stereo_f32.len() < 2 || clamped_gain <= 0.0 {
            self.clear_primary_voice();
            return;
        }
        for sample in &mut stereo_f32 {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }
        self.clear_primary_voice();
        self.voice_pcm = stereo_f32;
        self.voice_cursor = 0;
        self.voice_gain = clamped_gain;
        self.voice_world_pos = None;
        self.voice_use_spatial_source_pos = true;
        self.voice_age_seq = self.next_voice_seq;
        self.next_voice_seq = self.next_voice_seq.wrapping_add(1);
    }

    /// Queue a 3D spatialized voice-over PCM clip (interleaved stereo `f32` at
    /// 44,100 Hz) into the 4-channel spatial voice pool (`MAX_SPATIAL_VOICE_CHANNELS = 4`).
    ///
    /// When `world_pos` is `Some([x, y, z])`, applies constant-power 3D stereo
    /// panning and inverse-distance attenuation against the active listener pose;
    /// when `None` (narration/radio), plays centered stereo. Ducks music cleanly
    /// while any voice channel is active.
    pub fn play_spatial_voice(&mut self, pcm: Vec<f32>, world_pos: Option<[f32; 3]>) {
        self.play_spatial_voice_with_gain(pcm, 1.0, world_pos);
    }

    /// Queue a 3D spatialized voice-over PCM clip with explicit `gain` (`0.0..=2.0`)
    /// into the 4-channel spatial voice pool.
    pub fn play_spatial_voice_with_gain(
        &mut self,
        mut stereo_f32: Vec<f32>,
        gain: f32,
        world_pos: Option<[f32; 3]>,
    ) {
        if !stereo_f32.len().is_multiple_of(2) {
            stereo_f32.pop();
        }
        let clamped_gain = if gain.is_finite() {
            gain.clamp(0.0, 2.0)
        } else {
            0.0
        };
        if stereo_f32.len() < 2 || clamped_gain <= 0.0 {
            return;
        }
        for sample in &mut stereo_f32 {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }
        let sanitized_pos = world_pos.and_then(sanitize_finite_pos3);
        self.spatial_voices.retain(SpatialVoiceChannel::is_active);
        let seq = self.next_voice_seq;
        self.next_voice_seq = self.next_voice_seq.wrapping_add(1);

        if !self.has_primary_voice() {
            self.clear_primary_voice();
            self.voice_pcm = stereo_f32;
            self.voice_cursor = 0;
            self.voice_gain = clamped_gain;
            self.voice_world_pos = sanitized_pos;
            self.voice_use_spatial_source_pos = false;
            self.voice_age_seq = seq;
            return;
        }
        if self.spatial_voices.len() < MAX_SPATIAL_VOICE_CHANNELS - 1 {
            self.spatial_voices.push(SpatialVoiceChannel {
                pcm: stereo_f32,
                cursor: 0,
                gain: clamped_gain,
                world_pos: sanitized_pos,
                age_seq: seq,
                speech: None,
            });
            return;
        }
        // Pool full (4 active channels): evict the oldest channel, preferring
        // non-recorder channels over an active tracked `SpeechPlayback`.
        let oldest_extra = self
            .spatial_voices
            .iter()
            .enumerate()
            .min_by_key(|(_, ch)| ch.age_seq)
            .map(|(i, ch)| (i, ch.age_seq));
        let replace_primary = self.speech.is_none()
            && oldest_extra.is_none_or(|(_, extra_seq)| self.voice_age_seq <= extra_seq);
        if replace_primary {
            self.clear_primary_voice();
            self.voice_pcm = stereo_f32;
            self.voice_cursor = 0;
            self.voice_gain = clamped_gain;
            self.voice_world_pos = sanitized_pos;
            self.voice_use_spatial_source_pos = false;
            self.voice_age_seq = seq;
        } else if let Some((idx, _)) = oldest_extra {
            if let Some(old_speech) = self.spatial_voices[idx].speech.take() {
                old_speech.finish();
            }
            self.spatial_voices[idx] = SpatialVoiceChannel {
                pcm: stereo_f32,
                cursor: 0,
                gain: clamped_gain,
                world_pos: sanitized_pos,
                age_seq: seq,
                speech: None,
            };
        }
    }

    /// Move the active primary voice (including its live `SpeechPlayback` cursor)
    /// into the concurrent 4-channel spatial voice pool at `world_pos` without
    /// stopping or finishing it, freeing Channel 0 for a concurrent speaker.
    pub fn promote_primary_voice_to_spatial(&mut self, world_pos: Option<[f32; 3]>) -> bool {
        if !self.has_primary_voice() {
            return false;
        }
        self.prune_inactive_spatial_voices();
        let pcm = std::mem::take(&mut self.voice_pcm);
        let cursor = self.voice_cursor;
        let gain = self.voice_gain;
        let speech = self.speech.take();
        let seq = self.voice_age_seq;
        let pos = world_pos
            .and_then(sanitize_finite_pos3)
            .or(self.voice_world_pos);
        self.voice_cursor = 0;
        self.voice_gain = 0.0;
        self.voice_world_pos = None;
        self.voice_use_spatial_source_pos = true;

        if self.spatial_voices.len() >= MAX_SPATIAL_VOICE_CHANNELS - 1 {
            if let Some((idx, _)) = self
                .spatial_voices
                .iter()
                .enumerate()
                .min_by_key(|(_, ch)| ch.age_seq)
            {
                let mut evicted = self.spatial_voices.remove(idx);
                if let Some(old_speech) = evicted.speech.take() {
                    old_speech.finish();
                }
            }
        }
        self.spatial_voices.push(SpatialVoiceChannel {
            pcm,
            cursor,
            gain,
            world_pos: pos,
            age_seq: seq,
            speech,
        });
        true
    }

    fn prune_inactive_spatial_voices(&mut self) {
        for ch in &mut self.spatial_voices {
            if !ch.is_active() {
                if let Some(speech) = ch.speech.take() {
                    speech.finish();
                }
            }
        }
        self.spatial_voices.retain(SpatialVoiceChannel::is_active);
    }

    /// Number of currently active concurrent voice channels (`0..=4`).
    pub fn active_voice_count(&self) -> usize {
        usize::from(self.has_primary_voice())
            + self
                .spatial_voices
                .iter()
                .filter(|ch| ch.is_active())
                .count()
    }

    /// Decode a WAV asset at `path` from `installation` into 44,100 Hz
    /// interleaved stereo `f32` PCM — first via pure-Rust [`crate::runtime_audio::PcmSource::from_wav`]
    /// (requiring no external `ffmpeg`), falling back to `ffmpeg` via
    /// [`mafia_music::decode_audio_bytes_to_stereo_f32`] for non-PCM codecs.
    fn decode_installation_wav_stereo_f32(
        installation: &lhr_assets::Installation,
        path: &str,
    ) -> Result<Option<Vec<f32>>, String> {
        Self::decode_installation_wav_stereo_f32_bounded(
            installation,
            path,
            mafia_music::MAX_MUSIC_SECONDS,
        )
    }

    fn decode_installation_wav_stereo_f32_bounded(
        installation: &lhr_assets::Installation,
        path: &str,
        max_seconds: f32,
    ) -> Result<Option<Vec<f32>>, String> {
        let normalized = path.replace('\\', "/");
        let Some(wav_bytes) = installation
            .read_optional(&normalized)
            .map_err(|error| format!("reading voice track {path}: {error:?}"))?
        else {
            return Ok(None);
        };

        if let Ok(source) = crate::runtime_audio::PcmSource::from_wav(&normalized, &wav_bytes) {
            let src_frames = source.frames();
            if src_frames > 0 && source.sample_rate > 0 {
                let max_out_frames =
                    (max_seconds * mafia_music::MUSIC_SAMPLE_RATE as f32).ceil() as usize;
                let exact_out_frames = ((src_frames as f64)
                    * f64::from(mafia_music::MUSIC_SAMPLE_RATE)
                    / f64::from(source.sample_rate))
                .ceil() as usize;
                let out_frames = exact_out_frames.clamp(1, max_out_frames.max(1));

                let scratch = RuntimeAudio::default();
                let handle = BRIDGE_SOUND_HANDLE_BASE;
                if scratch.create_sound_at(handle).is_ok() {
                    if let Ok(id) = scratch.sound_id_from_handle(handle) {
                        if matches!(
                            scratch.open_wav_bytes(handle, &normalized, &wav_bytes),
                            Ok(true)
                        ) {
                            let prepared = scratch
                                .set_listener([0.0; 3], [1.0, 0.0, 0.0], None)
                                .and_then(|()| scratch.set_sound_kind(&id, SoundKind::Ambient))
                                .and_then(|()| scratch.set_sound_looping(&id, false))
                                .and_then(|()| scratch.set_sound_volume(&id, 1.0))
                                .and_then(|()| scratch.set_sound_frequency(&id, 1.0))
                                .and_then(|()| scratch.set_sound_playback(&id, true, true));
                            if prepared.is_ok() {
                                let mut stereo = vec![0.0_f32; out_frames * 2];
                                if scratch
                                    .mix_stereo(mafia_music::MUSIC_SAMPLE_RATE, &mut stereo)
                                    .is_ok()
                                {
                                    return Ok(Some(stereo));
                                }
                            }
                        }
                    }
                }
            }
        }

        let pcm = mafia_music::decode_audio_bytes_to_stereo_f32(&wav_bytes, "wav", max_seconds)?;
        Ok(Some(pcm))
    }

    /// Decode a WAV voice-over clip at `path` from `installation` and start
    /// one-shot stereo playback at `gain` (automatically ducking background
    /// music to `0.45x` during [`Self::mix_music_into`]).
    ///
    /// Uses pure-Rust [`crate::runtime_audio::PcmSource::from_wav`] first without
    /// requiring external `ffmpeg`, falling back to `decode_audio_bytes_to_stereo_f32`.
    /// Returns `Ok(false)` if `path` is absent from `installation`, or
    /// `Ok(true)` once queued for playback.
    pub fn play_voice_from_installation(
        &mut self,
        installation: &lhr_assets::Installation,
        path: &str,
        gain: f32,
    ) -> Result<bool, String> {
        let Some(pcm) = Self::decode_installation_wav_stereo_f32(installation, path)? else {
            return Ok(false);
        };
        if pcm.len() < 2 {
            return Ok(false);
        }
        self.play_voice_pcm(pcm, gain);
        Ok(self.has_voice())
    }

    /// Decode a chapter voice-over WAV at `rel_path` from `installation` (first
    /// via pure-Rust `PcmSource::from_wav`, falling back to
    /// `decode_audio_bytes_to_stereo_f32`) and queue it into `voice_pcm` at full
    /// voice gain with automatic `0.45x` music ducking during mixing.
    ///
    /// Returns `true` if queued for playback, or `false` if absent or undecodable.
    pub fn play_voice_track(
        &mut self,
        installation: &lhr_assets::Installation,
        rel_path: &str,
    ) -> bool {
        matches!(
            self.play_voice_from_installation(installation, rel_path, 1.0),
            Ok(true)
        )
    }

    fn clear_primary_voice(&mut self) {
        if let Some(speech) = self.speech.take() {
            speech.finish();
        }
        self.voice_pcm.clear();
        self.voice_cursor = 0;
        self.voice_gain = 0.0;
        self.voice_world_pos = None;
        self.voice_use_spatial_source_pos = true;
    }

    fn has_primary_voice(&self) -> bool {
        self.voice_cursor + 1 < self.voice_pcm.len()
            && self.voice_gain > 0.0
            && self.speech.as_ref().is_none_or(|s| !s.stop.stopped())
    }

    /// Stop and clear all active one-shot voice-over PCM buffers across the
    /// primary channel and all concurrent 3D spatial voice channels.
    pub fn clear_voice(&mut self) {
        self.clear_primary_voice();
        for mut ch in self.spatial_voices.drain(..) {
            if let Some(speech) = ch.speech.take() {
                speech.finish();
            }
        }
    }

    /// Whether any one-shot voice-over channel is currently playing.
    pub fn has_voice(&self) -> bool {
        self.has_primary_voice()
            || self
                .spatial_voices
                .iter()
                .any(SpatialVoiceChannel::is_active)
    }

    /// Additively mix looping background music, up to 4 concurrent 3D
    /// spatialized voice-over channels, real `A0.dta` driving layers (wind/road
    /// rush, off-throttle decel, reverse whine), and 3D distance-attenuated
    /// ambient/explosion audio (real `A0.dta` WAVs with procedural fallback)
    /// underneath already-mixed stereo `f32` SFX/engine PCM.
    ///
    /// Wraps music smoothly at the end of the track, ducks music to `0.45`
    /// while any voice channel plays, applies `music_volume` to background
    /// music and `sfx_volume` to voice-over and ambient/driving audio, and
    /// auto-clears finished voice channels.
    ///
    /// Returns the number of stereo frames mixed.
    pub fn mix_music_into(&mut self, stereo_out: &mut [f32]) -> usize {
        self.discard_stopped_speech();
        self.mix_audio_block(stereo_out, None)
    }

    fn mix_audio_block(
        &mut self,
        stereo_out: &mut [f32],
        mut voice: Option<&mut crate::runtime_audio::VoiceMix>,
    ) -> usize {
        if stereo_out.len() < 2 {
            return 0;
        }
        let music_vol = clamp01(self.music_volume);
        let sfx_vol = clamp01(self.sfx_volume);

        let music_gain = clamp01(self.music_gain) * music_vol;
        let scripted = !self.streams.block.is_empty();
        let music_active = if scripted {
            music_vol > 0.0
        } else {
            self.music_pcm.len() >= 2 && music_gain > 0.0
        };

        let block_samples = stereo_out.len() & !1;
        let voice_len = self.voice_pcm.len() & !1;
        let primary_voice_gain = if self.voice_gain.is_finite() {
            self.voice_gain.clamp(0.0, 2.0) * sfx_vol
        } else {
            0.0
        };
        // Muted speech advances without contributing any mixed frames or
        // ducking music. It must not hold subsequent lines behind a silent clip.
        if primary_voice_gain == 0.0 && self.has_primary_voice() {
            self.voice_cursor = self.voice_cursor.saturating_add(block_samples);
            if self.voice_cursor >= voice_len {
                self.clear_primary_voice();
            } else if let Some(speech) = self.speech.as_ref() {
                speech.advance_to(self.voice_cursor / 2);
            }
        }
        let mut primary_voice_active = primary_voice_gain > 0.0 && self.has_primary_voice();

        // Prune stopped spatial channels and advance muted ones so they expire cleanly.
        self.prune_inactive_spatial_voices();
        if sfx_vol == 0.0 && !self.spatial_voices.is_empty() {
            for ch in &mut self.spatial_voices {
                let ch_len = ch.pcm.len() & !1;
                ch.cursor = ch.cursor.saturating_add(block_samples);
                if ch.cursor >= ch_len {
                    if let Some(speech) = ch.speech.take() {
                        speech.finish();
                    }
                } else if let Some(speech) = ch.speech.as_ref() {
                    speech.advance_to(ch.cursor / 2);
                }
            }
            self.spatial_voices.retain(SpatialVoiceChannel::is_active);
        }

        let listener_pos = self.spatial_sources.listener_pos;
        let listener_right = self.spatial_sources.listener_right;

        let (traffic_gain_l, traffic_gain_r) =
            if let Some(pos) = self.spatial_sources.nearest_traffic_pos {
                let (gl, gr) = stereo_pan_gains(
                    pos,
                    listener_pos,
                    listener_right,
                    SPATIAL_TRAFFIC_REF_M,
                    SPATIAL_TRAFFIC_MAX_M,
                );
                (gl * sfx_vol, gr * sfx_vol)
            } else {
                let g = self.nearest_traffic_dist_m.map_or(0.0, |d| {
                    spatial_distance_gain(d, SPATIAL_TRAFFIC_REF_M, SPATIAL_TRAFFIC_MAX_M)
                }) * sfx_vol;
                (g, g)
            };
        let (tram_gain_l, tram_gain_r) = if let Some(pos) = self.spatial_sources.nearest_tram_pos {
            let (gl, gr) = stereo_pan_gains(
                pos,
                listener_pos,
                listener_right,
                SPATIAL_TRAM_REF_M,
                SPATIAL_TRAM_MAX_M,
            );
            (gl * sfx_vol, gr * sfx_vol)
        } else {
            let g = self.nearest_tram_dist_m.map_or(0.0, |d| {
                spatial_distance_gain(d, SPATIAL_TRAM_REF_M, SPATIAL_TRAM_MAX_M)
            }) * sfx_vol;
            (g, g)
        };
        let (pursuer_gain_l, pursuer_gain_r) = if let Some(pos) = self.spatial_sources.pursuer_pos {
            let (gl, gr) = stereo_pan_gains(
                pos,
                listener_pos,
                listener_right,
                SPATIAL_PURSUER_REF_M,
                SPATIAL_PURSUER_MAX_M,
            );
            (gl * sfx_vol, gr * sfx_vol)
        } else {
            let g = self.pursuer_dist_m.map_or(0.0, |d| {
                spatial_distance_gain(d, SPATIAL_PURSUER_REF_M, SPATIAL_PURSUER_MAX_M)
            }) * sfx_vol;
            (g, g)
        };
        let (boom_gain_l, boom_gain_r) = if self.explosion_boom_remaining_samples > 0 {
            if let Some(pos) = self
                .explosion_boom_pos
                .or(self.spatial_sources.explosion_pos)
            {
                let (gl, gr) = stereo_pan_gains(
                    pos,
                    listener_pos,
                    listener_right,
                    SPATIAL_EXPLOSION_REF_M,
                    SPATIAL_EXPLOSION_MAX_M,
                );
                (gl * sfx_vol, gr * sfx_vol)
            } else {
                (sfx_vol, sfx_vol)
            }
        } else {
            (0.0, 0.0)
        };

        let primary_voice_world_pos = self.voice_world_pos.or_else(|| {
            self.voice_use_spatial_source_pos
                .then_some(self.spatial_sources.voice_pos)
                .flatten()
        });
        let (voice_pan_l, voice_pan_r) = if let Some(pos) = primary_voice_world_pos {
            stereo_pan_gains(
                pos,
                listener_pos,
                listener_right,
                SPATIAL_VOICE_REF_M,
                SPATIAL_VOICE_MAX_M,
            )
        } else {
            (1.0, 1.0)
        };

        let mut extra_voice_params: [(f32, f32, f32); MAX_SPATIAL_VOICE_CHANNELS] =
            [(0.0, 0.0, 0.0); MAX_SPATIAL_VOICE_CHANNELS];
        let mut extra_voices_active = false;
        for (idx, ch) in self
            .spatial_voices
            .iter()
            .take(MAX_SPATIAL_VOICE_CHANNELS)
            .enumerate()
        {
            if ch.is_active() && sfx_vol > 0.0 {
                let g = ch.gain * sfx_vol;
                let (pl, pr) = if let Some(pos) = ch.world_pos {
                    stereo_pan_gains(
                        pos,
                        listener_pos,
                        listener_right,
                        SPATIAL_VOICE_REF_M,
                        SPATIAL_VOICE_MAX_M,
                    )
                } else {
                    (1.0, 1.0)
                };
                extra_voice_params[idx] = (g, pl, pr);
                if g > 0.0 {
                    extra_voices_active = true;
                }
            }
        }

        let traffic_active = traffic_gain_l > 1e-4 || traffic_gain_r > 1e-4;
        let tram_active = tram_gain_l > 1e-4 || tram_gain_r > 1e-4;
        let pursuer_active = pursuer_gain_l > 1e-4 || pursuer_gain_r > 1e-4;
        let mut boom_active =
            self.explosion_boom_remaining_samples > 0 && (boom_gain_l > 1e-4 || boom_gain_r > 1e-4);
        if self.explosion_boom_remaining_samples > 0 && !boom_active {
            // Advance muted/out-of-range explosion burst so it expires naturally.
            let frames = (stereo_out.len() / 2) as u32;
            self.explosion_boom_remaining_samples =
                self.explosion_boom_remaining_samples.saturating_sub(frames);
            self.explosion_boom_elapsed_samples =
                self.explosion_boom_elapsed_samples.saturating_add(frames);
        }
        let mut spatial_active = traffic_active || tram_active || pursuer_active || boom_active;

        let wind_gain = if sfx_vol > 0.0 {
            self.driving_wind_gain
        } else {
            0.0
        };
        let decel_gain = if sfx_vol > 0.0 {
            self.driving_decel_gain
        } else {
            0.0
        };
        let reverse_gain = if sfx_vol > 0.0 {
            self.driving_reverse_gain
        } else {
            0.0
        };
        let reverse_pitch = f64::from(self.driving_reverse_pitch.clamp(0.5, 2.0));
        let driving_layers_active = wind_gain > 1e-4 || decel_gain > 1e-4 || reverse_gain > 1e-4;

        if !music_active
            && !primary_voice_active
            && !extra_voices_active
            && !spatial_active
            && !driving_layers_active
        {
            self.streams.block.clear();
            return 0;
        }

        const VOICE_MUSIC_DUCK: f32 = 0.45;
        let music_len = self.music_pcm.len() & !1;
        let mut mixed_frames = 0usize;

        for frame in stereo_out.as_chunks_mut::<2>().0 {
            let mut mix_l = 0.0_f32;
            let mut mix_r = 0.0_f32;
            let primary_voiced = primary_voice_active && (voice_pan_l > 1e-4 || voice_pan_r > 1e-4);
            let extra_voiced = extra_voices_active
                && self
                    .spatial_voices
                    .iter()
                    .enumerate()
                    .take(MAX_SPATIAL_VOICE_CHANNELS)
                    .any(|(i, ch)| {
                        let (g, pl, pr) = extra_voice_params[i];
                        ch.is_active() && g > 0.0 && (pl > 1e-4 || pr > 1e-4)
                    });
            let any_voiced = primary_voiced || extra_voiced;
            let duck = if any_voiced { VOICE_MUSIC_DUCK } else { 1.0 };
            let mut background = [0.0_f32; 2];

            if scripted {
                if let Some([left, right]) = self.streams.block.as_chunks::<2>().0.get(mixed_frames)
                {
                    background = [left * music_vol, right * music_vol];
                    mix_l += background[0] * duck;
                    mix_r += background[1] * duck;
                }
            } else if music_active {
                if self.music_cursor + 1 >= music_len {
                    self.music_cursor = 0;
                }
                let ml = self.music_pcm[self.music_cursor];
                let mr = self.music_pcm[self.music_cursor + 1];
                if ml.is_finite() {
                    background[0] = ml * music_gain;
                    mix_l += background[0] * duck;
                }
                if mr.is_finite() {
                    background[1] = mr * music_gain;
                    mix_r += background[1] * duck;
                }
                self.music_cursor += 2;
                if self.music_cursor >= music_len {
                    self.music_cursor = 0;
                }
            }

            if primary_voice_active {
                let vl = self.voice_pcm[self.voice_cursor];
                let vr = self.voice_pcm[self.voice_cursor + 1];
                if vl.is_finite() {
                    mix_l += vl * primary_voice_gain * voice_pan_l;
                }
                if vr.is_finite() {
                    mix_r += vr * primary_voice_gain * voice_pan_r;
                }
                self.voice_cursor += 2;
                if self.voice_cursor + 1 >= voice_len {
                    self.clear_primary_voice();
                    primary_voice_active = false;
                }
            }

            if extra_voices_active {
                let mut any_extra_left = false;
                for (idx, ch) in self
                    .spatial_voices
                    .iter_mut()
                    .take(MAX_SPATIAL_VOICE_CHANNELS)
                    .enumerate()
                {
                    if !ch.is_active() {
                        continue;
                    }
                    let (g, pl, pr) = extra_voice_params[idx];
                    if g > 0.0 {
                        let vl = ch.pcm[ch.cursor];
                        let vr = ch.pcm[ch.cursor + 1];
                        let contrib_l = if vl.is_finite() { vl * g * pl } else { 0.0 };
                        let contrib_r = if vr.is_finite() { vr * g * pr } else { 0.0 };
                        mix_l += contrib_l;
                        mix_r += contrib_r;
                        background[0] += contrib_l;
                        background[1] += contrib_r;
                    }
                    ch.cursor += 2;
                    if ch.is_active() {
                        any_extra_left = true;
                    } else if let Some(speech) = ch.speech.take() {
                        speech.finish();
                    }
                }
                extra_voices_active = any_extra_left;
            }

            if spatial_active {
                let mut add_spatial = |left: f32, right: f32| {
                    mix_l += left;
                    mix_r += right;
                    background[0] += left;
                    background[1] += right;
                };
                let t =
                    (self.spatial_sample_index as f64) / f64::from(SPATIAL_AMBIENT_SAMPLE_RATE_HZ);
                self.spatial_sample_index = self.spatial_sample_index.wrapping_add(1);
                let sin_phase = |freq_hz: f64, offset: f64| -> f32 {
                    let phase = (std::f64::consts::TAU * freq_hz * t + offset)
                        .rem_euclid(std::f64::consts::TAU);
                    phase.sin() as f32
                };

                // Nearby traffic engine: real `A0.dta` NPC engine loop WAV, or procedural fallback.
                if traffic_active {
                    let traffic_len = self.ambient_wavs.traffic_loop_pcm.len() & !1;
                    if traffic_len >= 2 {
                        if self.ambient_wavs.traffic_cursor + 1 >= traffic_len {
                            self.ambient_wavs.traffic_cursor = 0;
                        }
                        let sl =
                            self.ambient_wavs.traffic_loop_pcm[self.ambient_wavs.traffic_cursor];
                        let sr = self.ambient_wavs.traffic_loop_pcm
                            [self.ambient_wavs.traffic_cursor + 1];
                        self.ambient_wavs.traffic_cursor += 2;
                        if self.ambient_wavs.traffic_cursor >= traffic_len {
                            self.ambient_wavs.traffic_cursor = 0;
                        }
                        let mono = 0.5 * (sl + sr);
                        add_spatial(mono * 0.28 * traffic_gain_l, mono * 0.28 * traffic_gain_r);
                    } else {
                        let throb = 0.80 + 0.20 * sin_phase(4.5, 0.0);
                        let sig_l = (0.65 * sin_phase(58.0, 0.0) + 0.35 * sin_phase(116.0, 0.0))
                            * throb
                            * 0.10
                            * traffic_gain_l;
                        let sig_r = (0.65 * sin_phase(58.0, 0.25) + 0.35 * sin_phase(116.0, 0.50))
                            * throb
                            * 0.10
                            * traffic_gain_r;
                        add_spatial(sig_l, sig_r);
                    }
                }

                // Nearby streetcar/tram: real `A0.dta` tram roll + periodic bell WAVs, or procedural fallback.
                if tram_active {
                    let tram_len = self.ambient_wavs.tram_roll_pcm.len() & !1;
                    if tram_len >= 2 {
                        if self.ambient_wavs.tram_roll_cursor + 1 >= tram_len {
                            self.ambient_wavs.tram_roll_cursor = 0;
                        }
                        let sl =
                            self.ambient_wavs.tram_roll_pcm[self.ambient_wavs.tram_roll_cursor];
                        let sr =
                            self.ambient_wavs.tram_roll_pcm[self.ambient_wavs.tram_roll_cursor + 1];
                        self.ambient_wavs.tram_roll_cursor += 2;
                        if self.ambient_wavs.tram_roll_cursor >= tram_len {
                            self.ambient_wavs.tram_roll_cursor = 0;
                        }
                        let mut mono = 0.5 * (sl + sr) * 0.30;

                        let bell_len = self.ambient_wavs.tram_bell_pcm.len() & !1;
                        if bell_len >= 2 {
                            if !self.ambient_wavs.tram_bell_active {
                                if self.ambient_wavs.tram_bell_cooldown_samples == 0
                                    && tram_gain_l.max(tram_gain_r) > 0.35 * sfx_vol
                                {
                                    self.ambient_wavs.tram_bell_active = true;
                                    self.ambient_wavs.tram_bell_cursor = 0;
                                    self.ambient_wavs.tram_bell_cooldown_samples =
                                        (SPATIAL_AMBIENT_SAMPLE_RATE_HZ as u32) * 5;
                                } else {
                                    self.ambient_wavs.tram_bell_cooldown_samples = self
                                        .ambient_wavs
                                        .tram_bell_cooldown_samples
                                        .saturating_sub(1);
                                }
                            }
                            if self.ambient_wavs.tram_bell_active {
                                let bl = self.ambient_wavs.tram_bell_pcm
                                    [self.ambient_wavs.tram_bell_cursor];
                                let br = self.ambient_wavs.tram_bell_pcm
                                    [self.ambient_wavs.tram_bell_cursor + 1];
                                mono += 0.5 * (bl + br) * 0.22;
                                self.ambient_wavs.tram_bell_cursor += 2;
                                if self.ambient_wavs.tram_bell_cursor + 1 >= bell_len {
                                    self.ambient_wavs.tram_bell_active = false;
                                    self.ambient_wavs.tram_bell_cursor = 0;
                                }
                            }
                        }
                        add_spatial(mono * tram_gain_l, mono * tram_gain_r);
                    } else {
                        let rail_base = sin_phase(46.0, 0.0) * 0.55;
                        let clack_pulse = (0.5 + 0.5 * sin_phase(2.4, 0.0)).powi(4);
                        let metallic_l = (0.60 * sin_phase(185.0, 0.0)
                            + 0.40 * sin_phase(310.0, 0.0))
                            * (0.25 + 0.75 * clack_pulse);
                        let metallic_r = (0.60 * sin_phase(185.0, 0.35)
                            + 0.40 * sin_phase(310.0, 0.60))
                            * (0.25 + 0.75 * clack_pulse);
                        add_spatial(
                            (rail_base + 0.45 * metallic_l) * 0.11 * tram_gain_l,
                            (rail_base + 0.45 * metallic_r) * 0.11 * tram_gain_r,
                        );
                    }
                }

                // Approaching pursuer: real `A0.dta` police engine/siren WAV loops, or procedural fallback.
                if pursuer_active {
                    let eng_len = self.ambient_wavs.pursuer_engine_pcm.len() & !1;
                    let sir_len = self.ambient_wavs.pursuer_siren_pcm.len() & !1;
                    if eng_len >= 2 || sir_len >= 2 {
                        let mut mono = 0.0_f32;
                        if eng_len >= 2 {
                            if self.ambient_wavs.pursuer_engine_cursor + 1 >= eng_len {
                                self.ambient_wavs.pursuer_engine_cursor = 0;
                            }
                            let el = self.ambient_wavs.pursuer_engine_pcm
                                [self.ambient_wavs.pursuer_engine_cursor];
                            let er = self.ambient_wavs.pursuer_engine_pcm
                                [self.ambient_wavs.pursuer_engine_cursor + 1];
                            self.ambient_wavs.pursuer_engine_cursor += 2;
                            if self.ambient_wavs.pursuer_engine_cursor >= eng_len {
                                self.ambient_wavs.pursuer_engine_cursor = 0;
                            }
                            mono += 0.5 * (el + er) * 0.28;
                        }
                        if sir_len >= 2 {
                            if self.ambient_wavs.pursuer_siren_cursor + 1 >= sir_len {
                                self.ambient_wavs.pursuer_siren_cursor = 0;
                            }
                            let sl = self.ambient_wavs.pursuer_siren_pcm
                                [self.ambient_wavs.pursuer_siren_cursor];
                            let sr = self.ambient_wavs.pursuer_siren_pcm
                                [self.ambient_wavs.pursuer_siren_cursor + 1];
                            self.ambient_wavs.pursuer_siren_cursor += 2;
                            if self.ambient_wavs.pursuer_siren_cursor >= sir_len {
                                self.ambient_wavs.pursuer_siren_cursor = 0;
                            }
                            mono += 0.5 * (sl + sr) * 0.22;
                        }
                        add_spatial(mono * pursuer_gain_l, mono * pursuer_gain_r);
                    } else {
                        let growl_mod = 0.72 + 0.28 * sin_phase(9.0, 0.0);
                        let growl_l = (0.55 * sin_phase(92.0, 0.0)
                            + 0.30 * sin_phase(184.0, 0.0)
                            + 0.15 * sin_phase(276.0, 0.0))
                            * growl_mod
                            * 0.13
                            * pursuer_gain_l;
                        let growl_r = (0.55 * sin_phase(92.0, 0.20)
                            + 0.30 * sin_phase(184.0, 0.40)
                            + 0.15 * sin_phase(276.0, 0.60))
                            * growl_mod
                            * 0.13
                            * pursuer_gain_r;
                        add_spatial(growl_l, growl_r);
                    }
                }

                // 3D explosion blast: real `A0.dta` explosion WAV one-shot, or procedural fallback.
                if boom_active {
                    let expl_len = self.ambient_wavs.explosion_pcm.len() & !1;
                    if expl_len >= 2 && self.ambient_wavs.explosion_cursor + 1 < expl_len {
                        let el =
                            self.ambient_wavs.explosion_pcm[self.ambient_wavs.explosion_cursor];
                        let er =
                            self.ambient_wavs.explosion_pcm[self.ambient_wavs.explosion_cursor + 1];
                        let mono = 0.5 * (el + er) * 0.85;
                        add_spatial(mono * boom_gain_l, mono * boom_gain_r);
                        self.ambient_wavs.explosion_cursor += 2;
                        self.explosion_boom_elapsed_samples =
                            self.explosion_boom_elapsed_samples.saturating_add(1);
                        self.explosion_boom_remaining_samples =
                            self.explosion_boom_remaining_samples.saturating_sub(1);
                        if self.explosion_boom_cursor_done(expl_len) {
                            self.explosion_boom_remaining_samples = 0;
                            boom_active = false;
                            spatial_active = traffic_active || tram_active || pursuer_active;
                        }
                    } else {
                        let bt = (self.explosion_boom_elapsed_samples as f32)
                            / SPATIAL_AMBIENT_SAMPLE_RATE_HZ;
                        let env = (-bt * 4.5).exp();
                        let sub_l = (0.55 * sin_phase(38.0, 0.0)
                            + 0.30 * sin_phase(64.0, 0.4)
                            + 0.15 * sin_phase(98.0, 0.9))
                            * env
                            * 0.42;
                        let sub_r = (0.55 * sin_phase(38.0, 0.15)
                            + 0.30 * sin_phase(64.0, 0.55)
                            + 0.15 * sin_phase(98.0, 1.05))
                            * env
                            * 0.42;
                        add_spatial(sub_l * boom_gain_l, sub_r * boom_gain_r);
                        self.explosion_boom_elapsed_samples =
                            self.explosion_boom_elapsed_samples.saturating_add(1);
                        self.explosion_boom_remaining_samples =
                            self.explosion_boom_remaining_samples.saturating_sub(1);
                        if self.explosion_boom_remaining_samples == 0 {
                            boom_active = false;
                            spatial_active = traffic_active || tram_active || pursuer_active;
                        }
                    }
                }
            }

            // Subtle driving layers: speed-scaled wind/road rush, off-throttle decel,
            // and reverse gear whine from real `A0.dta` WAV loops when driving.
            if driving_layers_active {
                let mut layer_l = 0.0_f32;
                let mut layer_r = 0.0_f32;
                if wind_gain > 1e-4 {
                    let wind_len = self.vehicle_layers.wind_road_pcm.len() & !1;
                    if wind_len >= 2 {
                        if self.vehicle_layers.wind_road_cursor + 1 >= wind_len {
                            self.vehicle_layers.wind_road_cursor = 0;
                        }
                        layer_l += self.vehicle_layers.wind_road_pcm
                            [self.vehicle_layers.wind_road_cursor]
                            * wind_gain;
                        layer_r += self.vehicle_layers.wind_road_pcm
                            [self.vehicle_layers.wind_road_cursor + 1]
                            * wind_gain;
                        self.vehicle_layers.wind_road_cursor += 2;
                        if self.vehicle_layers.wind_road_cursor >= wind_len {
                            self.vehicle_layers.wind_road_cursor = 0;
                        }
                    }
                }
                if decel_gain > 1e-4 {
                    let decel_len = self.vehicle_layers.decel_pcm.len() & !1;
                    if decel_len >= 2 {
                        if self.vehicle_layers.decel_cursor + 1 >= decel_len {
                            self.vehicle_layers.decel_cursor = 0;
                        }
                        layer_l += self.vehicle_layers.decel_pcm[self.vehicle_layers.decel_cursor]
                            * decel_gain;
                        layer_r += self.vehicle_layers.decel_pcm
                            [self.vehicle_layers.decel_cursor + 1]
                            * decel_gain;
                        self.vehicle_layers.decel_cursor += 2;
                        if self.vehicle_layers.decel_cursor >= decel_len {
                            self.vehicle_layers.decel_cursor = 0;
                        }
                    }
                }
                if reverse_gain > 1e-4 {
                    let rev_frames = self.vehicle_layers.reverse_pcm.len() / 2;
                    if rev_frames >= 1 {
                        let idx = (self.vehicle_layers.reverse_cursor as usize) % rev_frames;
                        layer_l += self.vehicle_layers.reverse_pcm[idx * 2] * reverse_gain;
                        layer_r += self.vehicle_layers.reverse_pcm[idx * 2 + 1] * reverse_gain;
                        self.vehicle_layers.reverse_cursor = (self.vehicle_layers.reverse_cursor
                            + reverse_pitch)
                            % (rev_frames as f64);
                    }
                }
                mix_l += layer_l;
                mix_r += layer_r;
                background[0] += layer_l;
                background[1] += layer_r;
            }

            let base_l = if frame[0].is_finite() { frame[0] } else { 0.0 };
            let base_r = if frame[1].is_finite() { frame[1] } else { 0.0 };
            let output = |base: f32, mix: f32| {
                let sum = base + if mix.is_finite() { mix } else { 0.0 };
                if sum.is_finite() {
                    sum.clamp(-1.0, 1.0)
                } else {
                    0.0
                }
            };
            if primary_voiced {
                if let Some(mix) = voice.as_deref_mut() {
                    mix.without_voice
                        .push([output(base_l, background[0]), output(base_r, background[1])]);
                }
            }
            frame[0] = output(base_l, mix_l);
            frame[1] = output(base_r, mix_r);
            mixed_frames += 1;

            if !music_active
                && !primary_voice_active
                && !extra_voices_active
                && !spatial_active
                && !driving_layers_active
            {
                break;
            }
        }
        for ch in &self.spatial_voices {
            if ch.is_active() {
                if let Some(speech) = ch.speech.as_ref() {
                    speech.advance_to(ch.cursor / 2);
                }
            }
        }
        self.prune_inactive_spatial_voices();
        self.streams.block.clear();
        if let Some(speech) = self.speech.as_ref() {
            speech.advance_to(self.voice_cursor / 2);
        }
        mixed_frames
    }

    fn explosion_boom_cursor_done(&self, expl_len: usize) -> bool {
        self.explosion_boom_remaining_samples == 0
            || self.ambient_wavs.explosion_cursor + 1 >= expl_len
    }

    /// Queue a one-shot gunshot SFX (`sounds/colt_l.wav`) for the next audio sync.
    /// Delegates to [`Self::trigger_gunshot_for_item`] with [`GAMEITEM_COLT_1911`].
    pub fn trigger_gunshot(&mut self) {
        self.trigger_gunshot_for_item(GAMEITEM_COLT_1911);
    }

    /// Queue a one-shot per-weapon gunshot SFX for retail `predmety.def`
    /// `item_id`, routing to a cached weapon-family WAV when present or falling
    /// back to pitch-differentiated `colt_l.wav`.
    pub fn trigger_gunshot_for_item(&mut self, item_id: u16) {
        self.pending_gunshot = true;
        self.pending_gunshot_item_id = item_id;
    }

    /// Queue a one-shot weapon reload SFX for the next audio sync.
    pub fn trigger_reload(&mut self) {
        self.pending_reload = true;
    }

    /// Queue a one-shot car crash SFX for the next audio sync with impact
    /// `intensity` clamped to `0.2..=1.0`, scaling gain proportionally.
    pub fn trigger_car_crash(&mut self, intensity: f32) {
        let clamped = if intensity.is_finite() {
            intensity.clamp(0.2, 1.0)
        } else {
            0.2
        };
        self.pending_car_crash_intensity = Some(
            self.pending_car_crash_intensity
                .map_or(clamped, |prev| prev.max(clamped)),
        );
    }

    /// Queue a one-shot car door SFX (`sounds/t-door.wav`) for the next audio sync.
    pub fn trigger_car_door(&mut self) {
        self.pending_car_door = true;
    }

    /// Queue a one-shot glass-shatter SFX for the next audio sync.
    pub fn trigger_glass_shatter(&mut self) {
        self.pending_glass_shatter = true;
    }

    /// Enable or disable the looping police siren SFX (`sounds/sirene1.wav`).
    pub fn set_siren(&mut self, active: bool) {
        self.siren_active = active;
    }

    /// Whether the looping police siren SFX is currently enabled.
    pub fn siren_active(&self) -> bool {
        self.siren_active
    }

    /// Discover and attach authentic seamless `A0.dta` vehicle, weapon, and
    /// footstep WAV loops from `installation` via [`select_authentic_gameplay_sound_paths`],
    /// plus per-weapon gunshot WAVs when present in the archive.
    ///
    /// Never fails if any optional sound is missing; returns the number of newly
    /// attached owned slots.
    pub fn attach_authentic_sounds_from_installation(
        &mut self,
        audio: &RuntimeAudio,
        installation: &lhr_assets::Installation,
    ) -> usize {
        let Ok(asset_paths) = installation.asset_paths("sounds") else {
            return 0;
        };
        let mut selected = select_authentic_gameplay_sound_paths_from_catalog(&asset_paths);
        if !self.player_vehicle_model.is_empty() {
            let veh_bank =
                resolve_vehicle_sound_bank_from_catalog(&self.player_vehicle_model, &asset_paths);
            if veh_bank.idle.is_some() {
                selected.engine = veh_bank.idle;
            }
            if veh_bank.brake_squeal.is_some() {
                selected.skid = veh_bank.brake_squeal;
            }
        }
        let mut attached = 0usize;
        for (slot, maybe_path) in selected.iter_slots() {
            if self.has_slot(slot) {
                continue;
            }
            if let Some(path) = maybe_path {
                if matches!(
                    self.attach_owned_sound_from_installation(slot, audio, installation, path),
                    Ok(true)
                ) {
                    attached += 1;
                }
            }
        }

        let weapon_paths = select_weapon_gunshot_paths_from_catalog(&asset_paths);
        for family in WeaponSoundFamily::POOLED_FAMILIES {
            let Some(idx) = family.pool_index() else {
                continue;
            };
            if self.weapon_gunshot_slots[idx].is_some() {
                continue;
            }
            if let Some(path) = weapon_paths[idx].as_deref() {
                if matches!(
                    self.attach_owned_weapon_gunshot_from_installation(
                        family,
                        audio,
                        installation,
                        path,
                    ),
                    Ok(true)
                ) {
                    attached += 1;
                }
            }
        }

        // Attach per-surface footstep pools for non-concrete surfaces (and extra
        // concrete variants) when dedicated surface WAVs exist in `A0.dta`.
        let surface_paths = select_surface_footstep_paths_from_catalog(&asset_paths);
        for surface in FootstepSurface::ALL {
            if !self.surface_footstep_slots[surface.index()].is_empty() {
                continue;
            }
            let candidates = surface_paths.raw_paths_for(surface);
            if surface == FootstepSurface::AsphaltConcrete {
                // Concrete primary already lives in `footstep_slot`; skip duplicating a single file.
                if candidates.len() <= 1 {
                    continue;
                }
                for path in candidates.iter().skip(1) {
                    if let Ok(Some(bound)) =
                        self.attach_owned_auxiliary_slot(audio, installation, path, false)
                    {
                        self.surface_footstep_slots[surface.index()].push(bound);
                        attached += 1;
                    }
                }
            } else {
                for path in candidates {
                    if let Ok(Some(bound)) =
                        self.attach_owned_auxiliary_slot(audio, installation, path, false)
                    {
                        self.surface_footstep_slots[surface.index()].push(bound);
                        attached += 1;
                    }
                }
            }
        }

        // Attach optional tire puncture (`pneu_punc.wav`) and vehicle ignition (`*_on.wav`).
        let veh_bank =
            resolve_vehicle_sound_bank_from_catalog(&self.player_vehicle_model, &asset_paths);
        if self.tire_puncture_slot.is_none() {
            if let Some(path) = veh_bank.tire_puncture.as_deref() {
                if let Ok(Some(bound)) =
                    self.attach_owned_auxiliary_slot(audio, installation, path, true)
                {
                    self.tire_puncture_slot = Some(bound);
                    attached += 1;
                }
            }
        }
        if self.ignition_slot.is_none() {
            if let Some(path) = veh_bank.ignition.as_deref() {
                if let Ok(Some(bound)) =
                    self.attach_owned_auxiliary_slot(audio, installation, path, false)
                {
                    self.ignition_slot = Some(bound);
                    attached += 1;
                }
            }
        }

        // Populate in-memory real `A0.dta` WAV caches for ambient loops/explosion
        // and per-vehicle driving layers (wind/decel/reverse + dynamic engine swap).
        let _ = self.load_ambient_wav_bank_from_catalog(installation, &asset_paths);
        self.load_vehicle_layers_from_catalog(installation, &asset_paths);
        self.pending_vehicle_bank_reload = false;
        attached
    }

    fn attach_owned_auxiliary_slot(
        &mut self,
        audio: &RuntimeAudio,
        installation: &lhr_assets::Installation,
        sound_path: &str,
        looping: bool,
    ) -> Result<Option<BoundSoundSlot>, String> {
        let handle = self.allocate_bridge_handle(audio)?;
        audio
            .create_sound_at(handle)
            .map_err(|error| format!("bridge create_sound_at({handle:#x}): {error}"))?;
        let id = audio
            .sound_id_from_handle(handle)
            .map_err(|error| format!("bridge sound_id({handle:#x}): {error}"))?;
        let open_result = audio.open_original_sound(handle, sound_path, 0, installation);
        let opened = match open_result {
            Ok(0) => true,
            Ok(_) => false,
            Err(error) => {
                let _ = audio.release_sound(&id);
                return Err(format!("bridge open_original_sound({sound_path}): {error}"));
            }
        };
        if !opened {
            let _ = audio.release_sound(&id);
            return Ok(None);
        }
        let config_res = audio
            .set_sound_kind(&id, SoundKind::Point)
            .and_then(|()| audio.set_sound_range(&id, [4.0, 60.0, 0.3, 0.2]))
            .and_then(|()| audio.set_sound_looping(&id, looping))
            .and_then(|()| audio.set_sound_volume(&id, 0.0));
        if let Err(error) = config_res {
            let _ = audio.release_sound(&id);
            return Err(format!("bridge configure sound({sound_path}): {error}"));
        }
        self.owned_sounds.push(id.clone());
        Ok(Some(BoundSoundSlot {
            id,
            handle,
            owned: true,
        }))
    }

    fn attach_owned_weapon_gunshot_from_installation(
        &mut self,
        family: WeaponSoundFamily,
        audio: &RuntimeAudio,
        installation: &lhr_assets::Installation,
        sound_path: &str,
    ) -> Result<bool, String> {
        let Some(idx) = family.pool_index() else {
            return Ok(false);
        };
        let handle = self.allocate_bridge_handle(audio)?;
        audio
            .create_sound_at(handle)
            .map_err(|error| format!("bridge create_sound_at({handle:#x}): {error}"))?;
        let id = audio
            .sound_id_from_handle(handle)
            .map_err(|error| format!("bridge sound_id({handle:#x}): {error}"))?;

        let open_result = audio.open_original_sound(handle, sound_path, 0, installation);
        let opened = match open_result {
            Ok(0) => true,
            Ok(_) => false,
            Err(error) => {
                let _ = audio.release_sound(&id);
                return Err(format!("bridge open_original_sound({sound_path}): {error}"));
            }
        };
        if !opened {
            let _ = audio.release_sound(&id);
            return Ok(false);
        }

        let config_res = audio
            .set_sound_kind(&id, SoundKind::Point)
            .and_then(|()| audio.set_sound_range(&id, [4.0, 60.0, 0.3, 0.2]))
            .and_then(|()| audio.set_sound_looping(&id, false))
            .and_then(|()| audio.set_sound_volume(&id, 0.0));
        if let Err(error) = config_res {
            let _ = audio.release_sound(&id);
            return Err(format!("bridge configure sound({sound_path}): {error}"));
        }

        if let Some(existing) = self.weapon_gunshot_slots[idx].take() {
            if existing.owned {
                let _ = audio.set_sound_playback(&existing.id, false, false);
                if audio.owns(existing.handle) {
                    let _ = audio.release_sound(&existing.id);
                }
                self.owned_sounds
                    .retain(|owned_id| owned_id != &existing.id);
            }
        }
        self.owned_sounds.push(id.clone());
        self.weapon_gunshot_slots[idx] = Some(BoundSoundSlot {
            id,
            handle,
            owned: true,
        });
        Ok(true)
    }

    /// Optionally attach the canonical Mafia 1 WAV SFX clips (`colt_l.wav`,
    /// `t-door.wav`, `sirene1.wav`) from `installation` when present.
    ///
    /// Never fails if any optional clip is missing or uses an unsupported codec;
    /// returns the number of newly attached slots.
    pub fn attach_default_sfx_from_installation(
        &mut self,
        audio: &RuntimeAudio,
        installation: &lhr_assets::Installation,
    ) -> usize {
        let mut attached = 0usize;
        for (slot, path) in [
            (GameplayAudioSlot::Gunshot, SFX_GUNSHOT_PATH),
            (GameplayAudioSlot::CarDoor, SFX_CAR_DOOR_PATH),
            (GameplayAudioSlot::Siren, SFX_SIREN_PATH),
        ] {
            if self.has_slot(slot) {
                continue;
            }
            if matches!(
                self.attach_owned_sound_from_installation(slot, audio, installation, path),
                Ok(true)
            ) {
                attached += 1;
            }
        }
        attached
    }

    /// Bind an existing externally-owned `RuntimeAudio` sound handle to `slot`.
    /// Borrowed slots are silenced on teardown and never double-released.
    pub fn attach_borrowed_slot(
        &mut self,
        slot: GameplayAudioSlot,
        audio: &RuntimeAudio,
        handle: u32,
    ) -> Result<(), String> {
        let id = audio
            .sound_id_from_handle(handle)
            .map_err(|error| format!("attach_borrowed_slot {handle:#x}: {error}"))?;
        if self.slot_ref(slot).is_some_and(|bound| bound.id == id) {
            if let Some(bound) = self.slot_mut(slot).as_mut() {
                bound.handle = handle;
            }
            return Ok(());
        }
        self.detach_slot_if_owned(slot, audio)?;
        *self.slot_mut(slot) = Some(BoundSoundSlot {
            id,
            handle,
            owned: false,
        });
        Ok(())
    }

    /// Register an already-created `RuntimeAudio` handle as bridge-owned for
    /// `slot`. [`release_gameplay_audio_bridge`] guarantees releasing it.
    pub fn attach_owned_sound_from_handle(
        &mut self,
        slot: GameplayAudioSlot,
        audio: &RuntimeAudio,
        handle: u32,
    ) -> Result<(), String> {
        let id = audio
            .sound_id_from_handle(handle)
            .map_err(|error| format!("attach_owned_sound_from_handle {handle:#x}: {error}"))?;
        if self.slot_ref(slot).is_some_and(|bound| bound.id == id) {
            if !self.owned_sounds.contains(&id) {
                self.owned_sounds.push(id.clone());
            }
            *self.slot_mut(slot) = Some(BoundSoundSlot {
                id,
                handle,
                owned: true,
            });
            return Ok(());
        }
        self.detach_slot_if_owned(slot, audio)?;
        if !self.owned_sounds.contains(&id) {
            self.owned_sounds.push(id.clone());
        }
        *self.slot_mut(slot) = Some(BoundSoundSlot {
            id,
            handle,
            owned: true,
        });
        Ok(())
    }

    /// Allocate a tracked bridge-owned `RuntimeAudio` slot and open `sound_path`
    /// from `installation`. Returns `Ok(false)` without leaking any handle if
    /// the sound file is absent from the installation.
    pub fn attach_owned_sound_from_installation(
        &mut self,
        slot: GameplayAudioSlot,
        audio: &RuntimeAudio,
        installation: &lhr_assets::Installation,
        sound_path: &str,
    ) -> Result<bool, String> {
        let handle = self.allocate_bridge_handle(audio)?;
        audio
            .create_sound_at(handle)
            .map_err(|error| format!("bridge create_sound_at({handle:#x}): {error}"))?;
        let id = match audio.sound_id_from_handle(handle) {
            Ok(id) => id,
            Err(error) => {
                return Err(format!("bridge sound_id({handle:#x}): {error}"));
            }
        };

        let open_result = audio.open_original_sound(handle, sound_path, 0, installation);
        let opened = match open_result {
            Ok(0) => true,
            Ok(_) => false,
            Err(error) => {
                let _ = audio.release_sound(&id);
                return Err(format!("bridge open_original_sound({sound_path}): {error}"));
            }
        };

        if !opened {
            let _ = audio.release_sound(&id);
            return Ok(false);
        }

        let looping = matches!(
            slot,
            GameplayAudioSlot::Engine
                | GameplayAudioSlot::Skid
                | GameplayAudioSlot::Horn
                | GameplayAudioSlot::Siren
        );
        let range = match slot {
            // Point-source range read from the same sounds.dat row as the WAV.
            GameplayAudioSlot::VehicleExplosion => [35.0, 120.0, 0.4, 0.4],
            _ => [4.0, 60.0, 0.3, 0.2],
        };
        let config_res = audio
            .set_sound_kind(&id, SoundKind::Point)
            .and_then(|()| audio.set_sound_range(&id, range))
            .and_then(|()| audio.set_sound_looping(&id, looping))
            .and_then(|()| audio.set_sound_volume(&id, 0.0));
        if let Err(error) = config_res {
            let _ = audio.release_sound(&id);
            return Err(format!("bridge configure sound({sound_path}): {error}"));
        }

        if let Err(error) = self.detach_slot_if_owned(slot, audio) {
            let _ = audio.release_sound(&id);
            return Err(error);
        }
        self.owned_sounds.push(id.clone());
        *self.slot_mut(slot) = Some(BoundSoundSlot {
            id,
            handle,
            owned: true,
        });
        Ok(true)
    }

    fn allocate_bridge_handle(&mut self, audio: &RuntimeAudio) -> Result<u32, String> {
        let start = self.next_bridge_handle;
        let span = BRIDGE_SOUND_HANDLE_LIMIT - BRIDGE_SOUND_HANDLE_BASE;
        for offset in 0..span {
            let candidate =
                BRIDGE_SOUND_HANDLE_BASE + ((start - BRIDGE_SOUND_HANDLE_BASE + offset) % span);
            if !audio.owns(candidate) {
                self.next_bridge_handle =
                    BRIDGE_SOUND_HANDLE_BASE + ((candidate - BRIDGE_SOUND_HANDLE_BASE + 1) % span);
                return Ok(candidate);
            }
        }
        Err("bridge sound handle pool exhausted".into())
    }

    fn detach_slot_if_owned(
        &mut self,
        slot: GameplayAudioSlot,
        audio: &RuntimeAudio,
    ) -> Result<(), String> {
        let existing = self.slot_mut(slot).take();
        if let Some(bound) = existing {
            if bound.owned {
                let _ = audio.set_sound_playback(&bound.id, false, false);
                if audio.owns(bound.handle) {
                    audio
                        .release_sound(&bound.id)
                        .map_err(|error| format!("release replaced bridge sound: {error}"))?;
                }
                self.owned_sounds.retain(|id| id != &bound.id);
            } else if audio.owns(bound.handle) {
                let _ = audio.set_sound_playback(&bound.id, false, true);
            }
        }
        Ok(())
    }

    /// Evaluate all live driving & footstep audio cues from `input`.
    pub fn evaluate_cues(&mut self, input: &AudioCueInput) -> AudioCueSnapshot {
        let dt = if input.dt_s.is_finite() && input.dt_s > 0.0 {
            input.dt_s.min(0.1)
        } else {
            0.0
        };
        let master = clamp01(input.master_volume) * clamp01(self.sfx_volume);
        let rpm_norm = clamp01(input.car_rpm_norm);
        let load = clamp01(input.engine_load);
        let clutch = clamp01(input.clutch_engagement);

        self.gear_shift_cooldown_s = (self.gear_shift_cooldown_s - dt).max(0.0);

        // 1. Engine loop pitch & gain with authentic 4-gear RPM pitch modulation
        //    (`current_gear: 1..=4` shifting at 22 / 48 / 78 km/h; `engine_rpm_pitch`
        //    smoothly bounded to `0.72..=1.85`).
        let engine_wanted = input.in_car && input.engine_running;
        let car_speed_abs = if input.car_speed_mps.is_finite() {
            input.car_speed_mps.abs()
        } else {
            0.0
        };
        let speed_kmh = car_speed_abs * 3.6;
        let auto_upshifted = if input.in_car {
            let clutch_dip = (1.0 - clutch) * 0.06;
            if speed_kmh <= 0.5 {
                // Stationary revving (neutral / dyno) modulates smoothly via `car_rpm_norm` + load.
                let target_rpm_pitch = (ENGINE_RPM_PITCH_MIN + rpm_norm * 1.05 + load * 0.08
                    - clutch_dip)
                    .clamp(ENGINE_RPM_PITCH_MIN, ENGINE_RPM_PITCH_MAX);
                if dt > 0.0 {
                    let pitch_alpha = (14.0 * dt).min(1.0);
                    self.engine_rpm_pitch = (self.engine_rpm_pitch
                        + (target_rpm_pitch - self.engine_rpm_pitch) * pitch_alpha)
                        .clamp(ENGINE_RPM_PITCH_MIN, ENGINE_RPM_PITCH_MAX);
                } else {
                    self.engine_rpm_pitch = target_rpm_pitch;
                }
                self.engine_pitch = self.engine_rpm_pitch;
                false
            } else {
                let throttle_hint = load.max(rpm_norm * 0.25);
                let (_gear, speed_pitch, upshifted) =
                    self.update_engine_rpm_and_gear(speed_kmh, throttle_hint, dt);
                if clutch_dip > 0.0 {
                    self.engine_rpm_pitch = (speed_pitch - clutch_dip)
                        .clamp(ENGINE_RPM_PITCH_MIN, ENGINE_RPM_PITCH_MAX);
                }
                self.engine_pitch = self.engine_rpm_pitch;
                self.last_in_car && upshifted
            }
        } else {
            self.current_gear = 1;
            if dt > 0.0 {
                let pitch_alpha = (14.0 * dt).min(1.0);
                self.engine_rpm_pitch = (self.engine_rpm_pitch
                    + (ENGINE_RPM_PITCH_MIN - self.engine_rpm_pitch) * pitch_alpha)
                    .clamp(ENGINE_RPM_PITCH_MIN, ENGINE_RPM_PITCH_MAX);
            } else {
                self.engine_rpm_pitch = ENGINE_RPM_PITCH_MIN;
            }
            self.engine_pitch = self.engine_rpm_pitch;
            false
        };

        let target_engine_gain = if engine_wanted {
            let effective_rpm = ((self.engine_rpm_pitch - ENGINE_RPM_PITCH_MIN)
                / (ENGINE_RPM_PITCH_MAX - ENGINE_RPM_PITCH_MIN))
                .clamp(0.0, 1.0)
                .max(rpm_norm);
            ((0.28 + effective_rpm * 0.30 + load * 0.32) * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if dt > 0.0 {
            let gain_rate = if target_engine_gain > self.engine_gain {
                5.0
            } else {
                7.5
            };
            self.engine_gain = move_toward(self.engine_gain, target_engine_gain, gain_rate * dt);
        } else {
            self.engine_gain = target_engine_gain;
        }
        let engine_active = self.engine_gain >= 0.01;

        // 2. Tire brake/drift skid threshold & envelope.
        let fallback_skid = if input.in_car
            && car_speed_abs > 3.0
            && (input.handbrake || clamp01(input.brake_input) > 0.75)
        {
            let spd = ((car_speed_abs - 3.0) / 8.0).clamp(0.2, 1.0);
            if input.handbrake {
                0.85 * spd
            } else {
                0.55 * spd
            }
        } else {
            0.0
        };
        let raw_skid = if input.in_car {
            clamp01(input.skid_intensity).max(fallback_skid)
        } else {
            0.0
        };
        let target_skid_gain = if raw_skid >= SKID_AUDIO_THRESHOLD {
            let norm =
                ((raw_skid - SKID_AUDIO_THRESHOLD) / (1.0 - SKID_AUDIO_THRESHOLD)).clamp(0.0, 1.0);
            (norm * 0.85 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if dt > 0.0 {
            let rate = if target_skid_gain > self.skid_gain {
                4.5
            } else {
                6.0
            };
            self.skid_gain = move_toward(self.skid_gain, target_skid_gain, rate * dt);
        } else {
            self.skid_gain = target_skid_gain;
        }
        let skid_active = self.skid_gain >= 0.02;
        let skid_pitch = (0.85 + (car_speed_abs / 35.0).clamp(0.0, 1.0) * 0.40).clamp(0.80, 1.30);

        // 3. Horn cue with rising/falling edge flags.
        let horn_now = input.in_car && input.horn_pressed;
        let horn_started = horn_now && !self.horn_active;
        let horn_stopped = !horn_now && self.horn_active;
        self.horn_active = horn_now;
        let horn_gain = if horn_now {
            (0.90 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };

        // 4. Gear-shift clunk cue with retrigger cooldown (fires on explicit
        //    drivetrain shifts OR automatic 22/48/78 km/h upshifts).
        let gear_changed = input.in_car && self.last_in_car && input.car_gear != self.last_gear;
        let gear_shift_triggered = input.in_car
            && (input.just_shifted || gear_changed || auto_upshifted)
            && self.gear_shift_cooldown_s <= 0.0;
        if gear_shift_triggered {
            self.gear_shift_cooldown_s = 0.25;
        }
        let gear_shift_gain = if gear_shift_triggered {
            (0.65 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };

        self.last_in_car = input.in_car;
        self.last_gear = input.car_gear;

        // 4b. Subtle driving layers: speed-scaled wind/road rush, off-throttle
        //     deceleration, reverse gear whine, punctured tire roll, ignition.
        let pitch_scale = self.player_vehicle_sound_class.pitch_scale();
        if (pitch_scale - 1.0).abs() > 1e-4 {
            self.engine_pitch = (self.engine_rpm_pitch * pitch_scale).clamp(0.55, 2.25);
        }
        let target_wind = if input.in_car && car_speed_abs > 5.0 {
            let norm = ((speed_kmh - 18.0) / 110.0).clamp(0.0, 1.0);
            (norm * norm * 0.22 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let target_decel = if engine_wanted && car_speed_abs > 3.5 && load < 0.20 {
            let off_thr = ((0.20 - load) / 0.20).clamp(0.0, 1.0);
            let spd = (car_speed_abs / 22.0).clamp(0.0, 1.0);
            (off_thr * spd * 0.26 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let target_reverse = if engine_wanted && input.car_gear < 0 && car_speed_abs > 0.4 {
            ((car_speed_abs / 6.0).clamp(0.0, 1.0) * 0.28 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if dt > 0.0 {
            self.driving_wind_gain = move_toward(self.driving_wind_gain, target_wind, 3.0 * dt);
            self.driving_decel_gain = move_toward(self.driving_decel_gain, target_decel, 4.5 * dt);
            self.driving_reverse_gain =
                move_toward(self.driving_reverse_gain, target_reverse, 6.0 * dt);
        } else {
            self.driving_wind_gain = target_wind;
            self.driving_decel_gain = target_decel;
            self.driving_reverse_gain = target_reverse;
        }
        self.driving_reverse_pitch =
            (0.75 + (car_speed_abs / 10.0).clamp(0.0, 1.0) * 0.85).clamp(0.70, 1.75);
        self.driving_puncture_gain = if input.in_car && self.tire_punctured && car_speed_abs > 1.5 {
            ((car_speed_abs / 16.0).clamp(0.2, 1.0) * 0.55 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.ignition_triggered_this_frame = std::mem::take(&mut self.pending_ignition);

        // 5. Rhythmic on-foot footsteps synchronized to walking distance/phase.
        let foot_speed = if !input.in_car && input.on_foot_speed_mps.is_finite() {
            input.on_foot_speed_mps.max(0.0)
        } else {
            0.0
        };
        let mut footstep_triggered = false;
        let mut footstep_pitch = 1.0_f32;
        let mut footstep_gain = 0.0_f32;
        let footstep_phase = if foot_speed >= FOOTSTEP_MIN_SPEED_MPS && dt > 0.0 {
            let sprint_blend = ((foot_speed - FOOTSTEP_WALK_REF_SPEED_MPS)
                / (FOOTSTEP_SPRINT_REF_SPEED_MPS - FOOTSTEP_WALK_REF_SPEED_MPS))
                .clamp(0.0, 1.0);
            let stride_m = FOOTSTEP_WALK_STRIDE_M
                + (FOOTSTEP_SPRINT_STRIDE_M - FOOTSTEP_WALK_STRIDE_M) * sprint_blend;
            self.footstep_distance_m += foot_speed * dt;
            if self.footstep_distance_m >= stride_m {
                let steps = (self.footstep_distance_m / stride_m).floor() as u64;
                self.footstep_distance_m -= (steps as f32) * stride_m;
                if self.footstep_distance_m < 0.0 {
                    self.footstep_distance_m = 0.0;
                }
                self.footstep_count = self.footstep_count.saturating_add(steps.max(1));
                if steps % 2 == 1 {
                    self.footstep_left_foot = !self.footstep_left_foot;
                }
                footstep_triggered = true;
                let foot_offset = if self.footstep_left_foot { -0.04 } else { 0.04 };
                footstep_pitch = (1.0 + foot_offset + sprint_blend * 0.08).clamp(0.85, 1.25);
                footstep_gain = ((0.45 + sprint_blend * 0.33) * master).clamp(0.0, 1.0);
            }
            (self.footstep_distance_m / stride_m).clamp(0.0, 1.0)
        } else {
            self.footstep_distance_m = 0.0;
            0.0
        };

        // 6. Optional one-shot gunshot / reload / car-crash / car-door SFX and looping police siren.
        let gunshot_triggered = std::mem::take(&mut self.pending_gunshot);
        let gunshot_pitch = if gunshot_triggered {
            self.active_gunshot_item_id = self.pending_gunshot_item_id;
            self.gunshot_pitch_for_item(self.active_gunshot_item_id)
        } else {
            1.0
        };
        let gunshot_gain = if gunshot_triggered {
            (0.95 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let car_door_triggered = std::mem::take(&mut self.pending_car_door);
        let car_door_gain = if car_door_triggered {
            (0.80 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let siren_active = self.siren_active;
        let siren_gain = if siren_active {
            (0.75 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let glass_shatter_triggered = std::mem::take(&mut self.pending_glass_shatter);
        let glass_shatter_gain = if glass_shatter_triggered {
            (0.92 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let reload_triggered = std::mem::take(&mut self.pending_reload);
        let reload_gain = if reload_triggered {
            (0.85 * master).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let car_crash_intensity = self.pending_car_crash_intensity.take();
        let car_crash_triggered = car_crash_intensity.is_some();
        let car_crash_gain = if let Some(intensity) = car_crash_intensity {
            let clamped = if intensity.is_finite() {
                intensity.clamp(0.2, 1.0)
            } else {
                0.2
            };
            (clamped * master).clamp(0.0, 1.0)
        } else {
            0.0
        };

        AudioCueSnapshot {
            engine_active,
            engine_pitch: flush_normal(self.engine_pitch),
            engine_gain: flush_normal(self.engine_gain),
            skid_active,
            skid_pitch: flush_normal(skid_pitch),
            skid_gain: flush_normal(self.skid_gain),
            horn_active: horn_now,
            horn_started,
            horn_stopped,
            horn_gain: flush_normal(horn_gain),
            gear_shift_triggered,
            gear_shift_gain: flush_normal(gear_shift_gain),
            footstep_triggered,
            footstep_left_foot: self.footstep_left_foot,
            footstep_phase: flush_normal(footstep_phase),
            footstep_pitch: flush_normal(footstep_pitch),
            footstep_gain: flush_normal(footstep_gain),
            gunshot_triggered,
            gunshot_gain: flush_normal(gunshot_gain),
            gunshot_pitch: flush_normal(gunshot_pitch),
            car_door_triggered,
            car_door_gain: flush_normal(car_door_gain),
            siren_active,
            siren_gain: flush_normal(siren_gain),
            glass_shatter_triggered,
            glass_shatter_gain: flush_normal(glass_shatter_gain),
            reload_triggered,
            reload_gain: flush_normal(reload_gain),
            car_crash_triggered,
            car_crash_gain: flush_normal(car_crash_gain),
        }
    }
}

fn classify_source_name(name: &str) -> Option<GameplayAudioSlot> {
    let lower = name.to_ascii_lowercase();
    let base = lower.rsplit('/').next().unwrap_or(lower.as_str());
    if base.contains("klakson") || base.contains("horn") {
        Some(GameplayAudioSlot::Horn)
    } else if base.contains("siren") {
        Some(GameplayAudioSlot::Siren)
    } else if base.contains("reload") || base == "colt_r.wav" || base == "r_colt.wav" {
        Some(GameplayAudioSlot::Reload)
    } else if base.contains("crash") || base.starts_with("c1_") || base.starts_with("c2_") {
        Some(GameplayAudioSlot::CarCrash)
    } else if base.contains("colt") || base.contains("revolver") || base.contains("gunshot") {
        Some(GameplayAudioSlot::Gunshot)
    } else if base.contains("t-door") || base.contains("cardoor") || base.starts_with("door0") {
        Some(GameplayAudioSlot::CarDoor)
    } else if base.contains("glass")
        || base.contains("sklo")
        || base.contains("window")
        || base.contains("okno")
    {
        Some(GameplayAudioSlot::GlassShatter)
    } else if base.contains("pneu")
        || base.contains("slip")
        || base.contains("skid")
        || base.contains("smyk")
        || base.contains("brzd")
    {
        Some(GameplayAudioSlot::Skid)
    } else if base.contains("gear") || base.contains("razen") || base.contains("shift") {
        Some(GameplayAudioSlot::GearShift)
    } else if base.contains("foot")
        || base.contains("step")
        || base.contains("krok")
        || base.contains("walk")
        || base.starts_with("c_conc")
        || base.starts_with("t_conc")
        || base.starts_with("b_conc")
    {
        Some(GameplayAudioSlot::Footstep)
    } else if base.starts_with("fordt_")
        || base.starts_with("forda_")
        || base.starts_with("fordv8_")
        || base.starts_with("chev6_")
        || base.contains("motor")
        || base.contains("engine")
        || base.contains("mot_")
        || base.contains("idle")
    {
        Some(GameplayAudioSlot::Engine)
    } else {
        None
    }
}

fn discover_existing_session_sounds(audio: &RuntimeAudio, bridge: &mut GameplayAudioBridge) {
    if !bridge.auto_discover_session_sounds {
        return;
    }
    let all_bound = bridge.engine_slot.is_some()
        && bridge.skid_slot.is_some()
        && bridge.horn_slot.is_some()
        && bridge.gear_shift_slot.is_some()
        && bridge.footstep_slot.is_some()
        && bridge.gunshot_slot.is_some()
        && bridge.car_door_slot.is_some()
        && bridge.siren_slot.is_some()
        && bridge.glass_shatter_slot.is_some()
        && bridge.reload_slot.is_some()
        && bridge.car_crash_slot.is_some();
    if all_bound {
        return;
    }
    let Ok(handles) = audio.sound_handles() else {
        return;
    };
    for handle in handles {
        let Ok(state) = audio.sound(handle) else {
            continue;
        };
        let Some(source) = state.source.as_ref() else {
            continue;
        };
        let Some(slot) = classify_source_name(&source.name) else {
            continue;
        };
        if bridge.slot_ref(slot).is_some() {
            continue;
        }
        if let Ok(id) = audio.sound_id_from_handle(handle) {
            // Never claim a handle that is already tracked as bridge-owned under another slot.
            if bridge.owned_sounds.contains(&id) {
                continue;
            }
            *bridge.slot_mut(slot) = Some(BoundSoundSlot {
                id,
                handle,
                owned: false,
            });
        }
    }
}

fn resolve_listener_pose(
    session: &MissionLoadSession,
    report: &AudioCueInput,
) -> ([f32; 3], [f32; 3], Option<u32>) {
    let mut sector = None;
    let arena = session.arena();
    if let Ok(Some(scene_key)) = session.scene() {
        if let Ok(primary) = arena.scene_primary_sector(scene_key) {
            sector = Some(primary.frame().0);
        }
        if let Ok(Some(cam_key)) = arena.scene_active_camera(scene_key) {
            let cam_frame = cam_key.frame();
            if let Ok(links) = arena.links(cam_frame) {
                if let Some(parent) = links.parent {
                    if let Ok(parent_state) = arena.state(parent) {
                        if parent_state.kind == FrameKind::Sector {
                            sector = Some(parent.0);
                        }
                    }
                }
            }
            if let Ok(cam_state) = arena.state(cam_frame) {
                let mat = if frm_wmat_valid(cam_state.flags) {
                    &cam_state.world
                } else {
                    &cam_state.local
                };
                let pos = [
                    flush_normal(mat.elements[12]),
                    flush_normal(mat.elements[13]),
                    flush_normal(mat.elements[14]),
                ];
                let right_raw = [mat.elements[0], mat.elements[1], mat.elements[2]];
                let r_sq = right_raw[0] * right_raw[0]
                    + right_raw[1] * right_raw[1]
                    + right_raw[2] * right_raw[2];
                if r_sq.is_finite() && r_sq > 1e-6 {
                    let inv = 1.0 / r_sq.sqrt();
                    let right = [
                        flush_normal(right_raw[0] * inv),
                        flush_normal(right_raw[1] * inv),
                        flush_normal(right_raw[2] * inv),
                    ];
                    return (pos, right, sector);
                }
            }
        }
    }

    // Fallback: compute listener right vector from `report.camera_pos` -> `report.camera_target`.
    let cam_pos = [
        flush_normal(report.camera_pos[0]),
        flush_normal(report.camera_pos[1]),
        flush_normal(report.camera_pos[2]),
    ];
    let fwd = sanitize_direction([
        report.camera_target[0] - cam_pos[0],
        report.camera_target[1] - cam_pos[1],
        report.camera_target[2] - cam_pos[2],
    ]);
    // Left-handed LS3DF: right = up (0, 1, 0) x forward = (fwd.z, 0, -fwd.x).
    let right = sanitize_direction([fwd[2], 0.0, -fwd[0]]);
    (cam_pos, right, sector)
}

fn sync_continuous_slot(
    audio: &RuntimeAudio,
    slot: &mut Option<BoundSoundSlot>,
    active: bool,
    gain: f32,
    pitch: Option<f32>,
    pos: [f32; 3],
    vel: [f32; 3],
) -> bool {
    let Some(bound) = slot.as_ref() else {
        return false;
    };
    if audio.sound_id_from_handle(bound.handle).ok().as_ref() != Some(&bound.id) {
        if !bound.owned {
            *slot = None;
        }
        return false;
    }

    let pos_clean = [
        flush_normal(pos[0]),
        flush_normal(pos[1]),
        flush_normal(pos[2]),
    ];
    let vel_clean = [
        flush_normal(vel[0]),
        flush_normal(vel[1]),
        flush_normal(vel[2]),
    ];
    let _ = audio.set_position(bound.handle, pos_clean, [0.0, 0.0, 1.0]);
    let _ = audio.set_velocity(bound.handle, vel_clean);

    if let Some(freq) = pitch {
        let clamped_freq = if freq.is_finite() {
            freq.clamp(0.25, 3.0)
        } else {
            1.0
        };
        let _ = audio.set_sound_frequency(&bound.id, clamped_freq);
    }
    let _ = audio.set_sound_volume(&bound.id, clamp01(gain));

    if active {
        let is_playing = audio
            .sound_is_playing(&bound.id, PlaybackQuery::Logical)
            .unwrap_or(false);
        if !is_playing {
            let _ = audio.set_sound_looping(&bound.id, true);
            let _ = audio.set_sound_playback(&bound.id, true, true);
        } else {
            let _ = audio.update_sound(&bound.id);
        }
    } else {
        let is_playing = audio
            .sound_is_playing(&bound.id, PlaybackQuery::Logical)
            .unwrap_or(false);
        if is_playing {
            let _ = audio.set_sound_playback(&bound.id, false, true);
        }
    }
    true
}

fn sync_oneshot_slot(
    audio: &RuntimeAudio,
    slot: &mut Option<BoundSoundSlot>,
    triggered: bool,
    gain: f32,
    pitch: Option<f32>,
    pos: [f32; 3],
) -> bool {
    let Some(bound) = slot.as_ref() else {
        return false;
    };
    if audio.sound_id_from_handle(bound.handle).ok().as_ref() != Some(&bound.id) {
        if !bound.owned {
            *slot = None;
        }
        return false;
    }
    if !triggered {
        return false;
    }

    let pos_clean = [
        flush_normal(pos[0]),
        flush_normal(pos[1]),
        flush_normal(pos[2]),
    ];
    let _ = audio.set_position(bound.handle, pos_clean, [0.0, 0.0, 1.0]);
    if let Some(freq) = pitch {
        let clamped_freq = if freq.is_finite() {
            freq.clamp(0.25, 3.0)
        } else {
            1.0
        };
        let _ = audio.set_sound_frequency(&bound.id, clamped_freq);
    }
    let _ = audio.set_sound_volume(&bound.id, clamp01(gain));
    let _ = audio.set_sound_looping(&bound.id, false);
    let _ = audio.seek_sound_ms(&bound.id, 0);
    let _ = audio.set_sound_playback(&bound.id, true, true);
    true
}

/// Synchronize live gameplay audio against `session`'s [`RuntimeAudio`]:
/// 1. Evaluates engine pitch/gain, brake/skid, horn, gear-shift, and footstep cues.
/// 2. Updates `RuntimeAudio` listener pose from the active scene camera (or
///    `report.camera_pos`/`camera_target` fallback).
/// 3. Modulates any bound or already-loaded car/footstep sound sources in
///    `session` WITHOUT allocating untracked/leaked sounds.
pub fn sync_gameplay_audio(
    session: &mut MissionLoadSession,
    bridge: &mut GameplayAudioBridge,
    report: &AudioCueInput,
) -> Result<AudioSyncReport, String> {
    let cues = if session.gameplay_tick_state().player_vehicle_disabled() {
        bridge.evaluate_cues(&AudioCueInput {
            engine_running: false,
            horn_pressed: false,
            ..report.clone()
        })
    } else {
        bridge.evaluate_cues(report)
    };
    let (listener_pos, listener_right, listener_sector) = resolve_listener_pose(session, report);

    // Both the session and the interactive host synchronize this listener.
    // Only the bridge with the explicit explosion slot owns the event.
    let vehicle_explosion = bridge
        .vehicle_explosion_slot
        .as_ref()
        .and_then(|_| session.take_vehicle_explosion_audio_trigger());
    let audio = session.audio();
    audio
        .set_listener(listener_pos, listener_right, listener_sector)
        .map_err(|error| format!("sync_gameplay_audio set_listener: {error}"))?;
    let _ = audio.set_listener_velocity(report.player_velocity);
    bridge.listener_set = true;

    discover_existing_session_sounds(audio, bridge);
    bridge.apply_pending_vehicle_bank_swap(audio);

    let engine_synced = sync_continuous_slot(
        audio,
        &mut bridge.engine_slot,
        cues.engine_active,
        cues.engine_gain,
        Some(cues.engine_pitch),
        report.player_pos,
        report.player_velocity,
    );
    let skid_synced = sync_continuous_slot(
        audio,
        &mut bridge.skid_slot,
        cues.skid_active,
        cues.skid_gain,
        Some(cues.skid_pitch),
        report.player_pos,
        report.player_velocity,
    );
    let horn_synced = sync_continuous_slot(
        audio,
        &mut bridge.horn_slot,
        cues.horn_active,
        cues.horn_gain,
        None,
        report.player_pos,
        report.player_velocity,
    );
    let gear_shift_synced = sync_oneshot_slot(
        audio,
        &mut bridge.gear_shift_slot,
        cues.gear_shift_triggered,
        cues.gear_shift_gain,
        None,
        report.player_pos,
    );
    let footstep_synced = {
        let surface_idx = bridge.footstep_surface.index();
        let variant_count = bridge.surface_footstep_slots[surface_idx].len();
        if surface_idx != FootstepSurface::AsphaltConcrete.index() && variant_count > 0 {
            let pick = (bridge.footstep_count as usize) % variant_count;
            let mut chosen = Some(bridge.surface_footstep_slots[surface_idx][pick].clone());
            sync_oneshot_slot(
                audio,
                &mut chosen,
                cues.footstep_triggered,
                cues.footstep_gain,
                Some(cues.footstep_pitch),
                report.player_pos,
            )
        } else if surface_idx == FootstepSurface::AsphaltConcrete.index() && variant_count > 0 {
            let total_variants = variant_count + usize::from(bridge.footstep_slot.is_some());
            let pick = (bridge.footstep_count as usize) % total_variants.max(1);
            if pick == 0 && bridge.footstep_slot.is_some() {
                sync_oneshot_slot(
                    audio,
                    &mut bridge.footstep_slot,
                    cues.footstep_triggered,
                    cues.footstep_gain,
                    Some(cues.footstep_pitch),
                    report.player_pos,
                )
            } else {
                let extra_idx = pick.saturating_sub(usize::from(bridge.footstep_slot.is_some()))
                    % variant_count;
                let mut chosen =
                    Some(bridge.surface_footstep_slots[surface_idx][extra_idx].clone());
                sync_oneshot_slot(
                    audio,
                    &mut chosen,
                    cues.footstep_triggered,
                    cues.footstep_gain,
                    Some(cues.footstep_pitch),
                    report.player_pos,
                )
            }
        } else {
            // Safe fallback to concrete `footstep_slot` when a surface pool is absent.
            sync_oneshot_slot(
                audio,
                &mut bridge.footstep_slot,
                cues.footstep_triggered,
                cues.footstep_gain,
                Some(cues.footstep_pitch),
                report.player_pos,
            )
        }
    };
    let puncture_pitch =
        (0.75 + (report.car_speed_mps.abs() / 25.0).clamp(0.0, 1.0) * 0.60).clamp(0.75, 1.45);
    let _ = sync_continuous_slot(
        audio,
        &mut bridge.tire_puncture_slot,
        bridge.driving_puncture_gain > 0.01,
        bridge.driving_puncture_gain,
        Some(puncture_pitch),
        report.player_pos,
        report.player_velocity,
    );
    let _ = sync_oneshot_slot(
        audio,
        &mut bridge.ignition_slot,
        bridge.ignition_triggered_this_frame,
        clamp01(report.master_volume) * clamp01(bridge.sfx_volume) * 0.85,
        None,
        report.player_pos,
    );
    let gunshot_pos = bridge
        .spatial_sources
        .gunshot_pos
        .unwrap_or(report.player_pos);
    let gunshot_family = WeaponSoundFamily::from_item_id(bridge.active_gunshot_item_id);
    let use_dedicated_weapon_slot = gunshot_family
        .pool_index()
        .is_some_and(|idx| bridge.weapon_gunshot_slots[idx].is_some());
    let gunshot_synced = if use_dedicated_weapon_slot {
        let slot = bridge
            .weapon_slot_mut(gunshot_family)
            .expect("pooled weapon family has slot");
        sync_oneshot_slot(
            audio,
            slot,
            cues.gunshot_triggered,
            cues.gunshot_gain,
            Some(cues.gunshot_pitch),
            gunshot_pos,
        )
    } else {
        sync_oneshot_slot(
            audio,
            &mut bridge.gunshot_slot,
            cues.gunshot_triggered,
            cues.gunshot_gain,
            Some(cues.gunshot_pitch),
            gunshot_pos,
        )
    };
    let car_door_synced = sync_oneshot_slot(
        audio,
        &mut bridge.car_door_slot,
        cues.car_door_triggered,
        cues.car_door_gain,
        None,
        report.player_pos,
    );
    let siren_pos = bridge
        .spatial_sources
        .siren_pos
        .unwrap_or(report.player_pos);
    let siren_synced = sync_continuous_slot(
        audio,
        &mut bridge.siren_slot,
        cues.siren_active,
        cues.siren_gain,
        None,
        siren_pos,
        report.player_velocity,
    );
    let glass_shatter_synced = sync_oneshot_slot(
        audio,
        &mut bridge.glass_shatter_slot,
        cues.glass_shatter_triggered,
        cues.glass_shatter_gain,
        None,
        report.player_pos,
    );
    let reload_synced = sync_oneshot_slot(
        audio,
        &mut bridge.reload_slot,
        cues.reload_triggered,
        cues.reload_gain,
        None,
        report.player_pos,
    );
    let car_crash_synced = sync_oneshot_slot(
        audio,
        &mut bridge.car_crash_slot,
        cues.car_crash_triggered,
        cues.car_crash_gain,
        None,
        report.player_pos,
    );
    let vehicle_explosion_pos = vehicle_explosion.filter(|&pos| {
        sync_oneshot_slot(
            audio,
            &mut bridge.vehicle_explosion_slot,
            true,
            clamp01(report.master_volume) * clamp01(bridge.sfx_volume),
            None,
            pos,
        )
    });

    Ok(AudioSyncReport {
        cues,
        listener_pos,
        listener_right,
        listener_sector,
        listener_updated: true,
        engine_synced,
        skid_synced,
        horn_synced,
        gear_shift_synced,
        footstep_synced,
        gunshot_synced,
        car_door_synced,
        siren_synced,
        glass_shatter_synced,
        reload_synced,
        car_crash_synced,
        vehicle_explosion_pos,
    })
}

/// Zero-leak teardown for [`GameplayAudioBridge`]:
/// - Silences any borrowed scene/car sound slots without double-releasing them.
/// - Stops and releases every bridge-owned `RuntimeAudio` sound slot.
/// - Clears the `RuntimeAudio` listener pose if set by the bridge.
/// - Resets `bridge` to its clean default state, preserving 0 leaks across all
///   44 `MissionOwnedCounts`.
pub fn release_gameplay_audio_bridge(
    session: &mut MissionLoadSession,
    bridge: &mut GameplayAudioBridge,
) -> Result<(), String> {
    let audio = session.audio();

    // 1. Silence borrowed slots cleanly (never release externally-owned sounds).
    for slot_opt in [
        &mut bridge.engine_slot,
        &mut bridge.skid_slot,
        &mut bridge.horn_slot,
        &mut bridge.gear_shift_slot,
        &mut bridge.footstep_slot,
        &mut bridge.gunshot_slot,
        &mut bridge.car_door_slot,
        &mut bridge.siren_slot,
        &mut bridge.glass_shatter_slot,
        &mut bridge.vehicle_explosion_slot,
        &mut bridge.reload_slot,
        &mut bridge.car_crash_slot,
        &mut bridge.tire_puncture_slot,
        &mut bridge.ignition_slot,
    ] {
        if let Some(bound) = slot_opt.take() {
            if !bound.owned && audio.owns(bound.handle) {
                let _ = audio.set_sound_playback(&bound.id, false, true);
            }
        }
    }
    for slot_opt in &mut bridge.weapon_gunshot_slots {
        if let Some(bound) = slot_opt.take() {
            if !bound.owned && audio.owns(bound.handle) {
                let _ = audio.set_sound_playback(&bound.id, false, true);
            }
        }
    }
    for surface_slots in &mut bridge.surface_footstep_slots {
        for bound in surface_slots.drain(..) {
            if !bound.owned && audio.owns(bound.handle) {
                let _ = audio.set_sound_playback(&bound.id, false, true);
            }
        }
    }

    // 2. Release every bridge-owned sound handle from `RuntimeAudio`.
    let mut remaining_owned = Vec::new();
    let mut first_error: Option<String> = None;
    for id in bridge.owned_sounds.drain(..) {
        let _ = audio.set_sound_playback(&id, false, false);
        match audio.release_sound(&id) {
            Ok(()) => {}
            Err(error) => {
                // Stale identity means another teardown already released it.
                if !error.0.contains("stale sound identity") {
                    if first_error.is_none() {
                        first_error = Some(format!("release_gameplay_audio_bridge sound: {error}"));
                    }
                    remaining_owned.push(id);
                }
            }
        }
    }
    bridge.owned_sounds = remaining_owned;

    // 3. Clear listener pose if the bridge set it, and drop buffered voice/music PCM.
    bridge.clear_voice();
    bridge.clear_music();
    if bridge.listener_set {
        audio
            .clear_listener()
            .map_err(|error| format!("release_gameplay_audio_bridge clear_listener: {error}"))?;
        bridge.listener_set = false;
    }

    if let Some(error) = first_error {
        return Err(error);
    }

    *bridge = GameplayAudioBridge::default();
    Ok(())
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::mission_load_session::MissionOwnedCounts;
    use crate::native_precision::Pc24PrecisionState;
    use crate::native_transform::SMatrix;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static FIXTURE_SEQ: AtomicU64 = AtomicU64::new(1);

    pub(crate) fn make_pcm16_wav(sample_rate: u32, samples: &[i16]) -> Vec<u8> {
        let data_bytes = (samples.len() * 2) as u32;
        let riff_size = 36 + data_bytes;
        let byte_rate = sample_rate * 2;
        let mut out = Vec::with_capacity((riff_size + 8) as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&riff_size.to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes()); // PCM
        out.extend_from_slice(&1u16.to_le_bytes()); // mono
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes()); // block align
        out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes.to_le_bytes());
        for &s in samples {
            out.extend_from_slice(&s.to_le_bytes());
        }
        out
    }

    fn make_sine_wav(sample_rate: u32, freq_hz: f32, duration_ms: u32) -> Vec<u8> {
        let count = ((sample_rate as u64 * u64::from(duration_ms)) / 1000).max(64) as usize;
        let mut samples = Vec::with_capacity(count);
        for i in 0..count {
            let t = (i as f32) / (sample_rate as f32);
            let s = ((TAU * freq_hz * t).sin() * 14_000.0) as i16;
            samples.push(s);
        }
        make_pcm16_wav(sample_rate, &samples)
    }

    struct TempAudioFixture(PathBuf);

    impl TempAudioFixture {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "lhr-veh-audio-{tag}-{}-{}",
                std::process::id(),
                FIXTURE_SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(path.join("Sounds")).unwrap();
            Self(path)
        }

        fn write(&self, rel: &str, bytes: &[u8]) {
            let full = self.0.join(rel);
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(full, bytes).unwrap();
        }
    }

    impl Drop for TempAudioFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn write_f32(buf: &mut [u8], offset: usize, val: f32) {
        buf[offset..offset + 4].copy_from_slice(&val.to_le_bytes());
    }

    fn write_i32(buf: &mut [u8], offset: usize, val: i32) {
        buf[offset..offset + 4].copy_from_slice(&val.to_le_bytes());
    }

    #[test]
    fn accelerates_through_gears_1_2_3_with_rev_match_smoothing() {
        let params = VehicleDriveParams::bolt_taxi_defaults();
        let mut state = VehicleDriveState::new(&params);
        assert_eq!(state.gear, 0);

        let mut seen_gears = Vec::new();
        let mut shift_count = 0usize;
        let mut max_speed = 0.0_f32;
        let mut min_clutch = 1.0_f32;

        // Full throttle for 16 seconds at 60 Hz.
        for _ in 0..(16 * 60) {
            let out = step_vehicle_drive(&mut state, &params, 1.0, 0.0, false, 0.0, 1.0 / 60.0);
            if seen_gears.last().copied() != Some(out.gear) {
                seen_gears.push(out.gear);
            }
            if out.just_shifted {
                shift_count += 1;
            }
            max_speed = max_speed.max(out.speed_mps);
            min_clutch = min_clutch.min(out.clutch_engagement);
            assert!(out.rpm >= params.idle_rpm - 1.0);
            assert!(out.rpm <= params.redline_rpm + 1.0);
            assert!((0.0..=1.0).contains(&out.rpm_norm));
        }

        assert_eq!(seen_gears, vec![1, 2, 3]);
        assert!(shift_count >= 3, "expected 0->1, 1->2, 2->3 shifts");
        assert!(
            min_clutch < 0.5,
            "clutch should dip during upshift transition, got {min_clutch}"
        );
        assert!(
            max_speed > 24.0 && max_speed <= params.max_forward_speed_mps + 0.01,
            "expected realistic 1930s top speed, got {max_speed} m/s"
        );
    }

    #[test]
    fn reverse_gear_engages_and_returns_to_first_gear() {
        let params = VehicleDriveParams::bolt_taxi_defaults();
        let mut state = VehicleDriveState::new(&params);

        // Hold brake/reverse from neutral -> engages reverse (-1) and accelerates backward.
        let mut last = VehicleDriveStepOutput::default();
        for _ in 0..180 {
            last = step_vehicle_drive(&mut state, &params, 0.0, 1.0, false, 0.0, 1.0 / 60.0);
        }
        assert_eq!(last.gear, -1);
        assert!(
            last.speed_mps < -4.0 && last.speed_mps >= -params.max_reverse_speed_mps - 0.01,
            "expected reverse speed, got {}",
            last.speed_mps
        );

        // Now press forward throttle -> brakes reverse speed down and shifts to gear 1.
        for _ in 0..180 {
            last = step_vehicle_drive(&mut state, &params, 1.0, 0.0, false, 0.0, 1.0 / 60.0);
        }
        assert!(last.gear >= 1, "expected forward gear, got {}", last.gear);
        assert!(last.speed_mps > 3.0, "expected positive forward speed");
    }

    #[test]
    fn braking_and_handbrake_deceleration_and_drift_yaw_boost() {
        let params = VehicleDriveParams::bolt_taxi_defaults();
        let mut state_brake = VehicleDriveState::new(&params);
        state_brake.gear = 2;
        state_brake.speed_mps = 18.0;
        state_brake.rpm = 3400.0;

        let mut state_handbrake = state_brake.clone();

        // Compare braking vs handbrake + cornering over 0.5 seconds.
        let mut max_skid_handbrake = 0.0_f32;
        let rear_spin_before = state_handbrake.rear_wheel_spin_rad;
        let front_spin_before = state_handbrake.wheel_spin_rad;

        // First measure yaw rate with and without handbrake at the same speed & steer.
        let mut state_normal_turn = state_brake.clone();
        let mut state_hb_turn = state_brake.clone();
        let mut normal_yaw = 0.0_f32;
        let mut hb_yaw = 0.0_f32;
        for _ in 0..10 {
            // Keep speeds comparable for a pure yaw-boost check.
            state_normal_turn.speed_mps = 14.0;
            state_hb_turn.speed_mps = 14.0;
            let n = step_vehicle_drive(
                &mut state_normal_turn,
                &params,
                0.2,
                0.0,
                false,
                1.0,
                1.0 / 60.0,
            );
            let h =
                step_vehicle_drive(&mut state_hb_turn, &params, 0.0, 0.0, true, 1.0, 1.0 / 60.0);
            normal_yaw = n.yaw_rate_rad_s;
            hb_yaw = h.yaw_rate_rad_s;
        }
        assert!(
            hb_yaw > normal_yaw * 1.15,
            "handbrake cornering should boost yaw rate: hb={hb_yaw} vs normal={normal_yaw}"
        );

        for _ in 0..30 {
            step_vehicle_drive(&mut state_brake, &params, 0.0, 1.0, false, 0.0, 1.0 / 60.0);
            let out_hb = step_vehicle_drive(
                &mut state_handbrake,
                &params,
                0.0,
                0.0,
                true,
                0.6,
                1.0 / 60.0,
            );
            max_skid_handbrake = max_skid_handbrake.max(out_hb.skid_intensity);
        }

        assert!(
            state_brake.speed_mps < 12.0,
            "service brake must decelerate strongly, got {}",
            state_brake.speed_mps
        );
        assert!(
            state_handbrake.speed_mps < state_brake.speed_mps,
            "handbrake must decelerate even faster than service brake"
        );
        assert!(
            max_skid_handbrake > SKID_AUDIO_THRESHOLD,
            "handbrake at speed should exceed skid audio threshold"
        );
        assert!(
            (state_handbrake.rear_wheel_spin_rad - rear_spin_before).abs() < 1e-6,
            "handbrake must lock rear wheel spin"
        );
        assert!(
            (state_handbrake.wheel_spin_rad - front_spin_before).abs() > 0.1,
            "front wheels should keep rolling during handbrake slide"
        );
    }

    #[test]
    fn suspension_squat_dive_and_roll_signs_and_bounds() {
        let params = VehicleDriveParams::bolt_taxi_defaults();
        let mut state = VehicleDriveState::new(&params);

        // 1. Hard acceleration -> squat (positive body_pitch_rad).
        let mut max_squat = 0.0_f32;
        for _ in 0..60 {
            let out = step_vehicle_drive(&mut state, &params, 1.0, 0.0, false, 0.0, 1.0 / 60.0);
            max_squat = max_squat.max(out.body_pitch_rad);
            assert!(out.body_pitch_rad.abs() <= params.max_pitch_rad + 1e-5);
        }
        assert!(
            max_squat > 0.01,
            "accelerating must produce positive squat pitch, got {max_squat}"
        );

        // 2. Hard braking -> nose dive (negative body_pitch_rad).
        state.speed_mps = 20.0;
        let mut min_dive = 0.0_f32;
        for _ in 0..45 {
            let out = step_vehicle_drive(&mut state, &params, 0.0, 1.0, false, 0.0, 1.0 / 60.0);
            min_dive = min_dive.min(out.body_pitch_rad);
            assert!(out.body_pitch_rad.abs() <= params.max_pitch_rad + 1e-5);
        }
        assert!(
            min_dive < -0.02,
            "hard braking must produce negative nose-dive pitch, got {min_dive}"
        );

        // 3. Right turn -> positive roll (lean outward left); left turn -> negative roll.
        state.speed_mps = 15.0;
        state.body_roll_rad = 0.0;
        state.body_roll_vel = 0.0;
        let mut right_turn_roll = 0.0_f32;
        for _ in 0..45 {
            state.speed_mps = 15.0;
            let out = step_vehicle_drive(&mut state, &params, 0.3, 0.0, false, 1.0, 1.0 / 60.0);
            right_turn_roll = out.body_roll_rad;
            assert!(out.body_roll_rad.abs() <= params.max_roll_rad + 1e-5);
        }
        assert!(
            right_turn_roll > 0.02,
            "right turn must lean outward left (+roll), got {right_turn_roll}"
        );

        let mut left_turn_roll = 0.0_f32;
        for _ in 0..75 {
            state.speed_mps = 15.0;
            let out = step_vehicle_drive(&mut state, &params, 0.3, 0.0, false, -1.0, 1.0 / 60.0);
            left_turn_roll = out.body_roll_rad;
            assert!(out.body_roll_rad.abs() <= params.max_roll_rad + 1e-5);
        }
        assert!(
            left_turn_roll < -0.02,
            "left turn must lean outward right (-roll), got {left_turn_roll}"
        );

        // 4. At rest, suspension settles back toward 0.
        state.speed_mps = 0.0;
        state.gear = 0;
        for _ in 0..180 {
            step_vehicle_drive(&mut state, &params, 0.0, 0.0, false, 0.0, 1.0 / 60.0);
        }
        assert!(state.body_pitch_rad.abs() < 1e-3);
        assert!(state.body_roll_rad.abs() < 1e-3);
    }

    #[test]
    fn wheel_spin_rate_and_rotation_quaternion_axes() {
        let params = VehicleDriveParams::bolt_taxi_defaults();
        let mut state = VehicleDriveState::new(&params);
        state.gear = 2;
        state.speed_mps = 10.0;
        state.wheel_spin_rad = 0.0;

        let dt = 0.05;
        let out = step_vehicle_drive(&mut state, &params, 0.3, 0.0, false, 0.0, dt);
        let expected_spin = (out.speed_mps * dt) / params.wheel_radius_m;
        assert!(
            (out.wheel_spin_rad - expected_spin).abs() < 1e-3,
            "wheel spin rate mismatch: got {}, expected {}",
            out.wheel_spin_rad,
            expected_spin
        );

        // Pure steer right (+0.4 rad): forward (+Z row 2) points right (+X > 0), up stays +Y.
        let mut mat_steer = SMatrix::identity();
        mat_steer.set_rot3(wheel_local_rotation_quat(0.4, 0.0));
        assert!(
            mat_steer.elements[8] > 0.35,
            "steered forward X should be positive"
        );
        assert!(
            (mat_steer.elements[5] - 1.0).abs() < 1e-4,
            "up Y should stay 1"
        );

        // Pure forward roll (+0.5 rad): top (+Y row 1) tilts forward (+Z > 0), axle stays +X.
        let mut mat_spin = SMatrix::identity();
        mat_spin.set_rot3(wheel_local_rotation_quat(0.0, 0.5));
        assert!(
            (mat_spin.elements[0] - 1.0).abs() < 1e-4,
            "axle X should stay 1"
        );
        assert!(
            mat_spin.elements[6] > 0.45,
            "top of rolling wheel should move forward (+Z)"
        );

        // Combined steer + roll: wheel axle stays horizontal (row 0 Y == 0).
        let mut mat_both = SMatrix::identity();
        mat_both.set_rot3(wheel_local_rotation_quat(0.35, 1.2));
        assert!(
            mat_both.elements[1].abs() < 1e-4,
            "steered+rolling axle must remain horizontal"
        );
    }

    #[test]
    fn extracts_valid_vehicle_owner_params_and_falls_back_on_garbage() {
        let mut raw = vec![0xaa; 0x2000];
        let mut owner = VehicleOwnerState::from_bytes(raw.clone());
        let _ = owner.construct(0x1000_0000);
        // Uninitialized floats filled with 0xaa should safely yield Bolt Taxi defaults.
        let defaults = VehicleDriveParams::bolt_taxi_defaults();
        let fallback = VehicleDriveParams::from_vehicle_owner(&owner);
        assert_eq!(fallback.mass_kg, defaults.mass_kg);
        assert_eq!(fallback.max_gear, defaults.max_gear);

        // Populate authentic 4-gear coupe parameters in raw `C_Vehicle` offsets.
        raw.fill(0);
        write_f32(&mut raw, VEH_OFF_MASS, 1450.0);
        write_f32(&mut raw, VEH_OFF_DRIVE_WHEEL_RADIUS, 0.39);
        write_f32(&mut raw, VEH_OFF_FRONT_AXLE_POS + 8, 1.55);
        write_f32(&mut raw, VEH_OFF_REAR_AXLE_POS + 8, -1.45);
        write_f32(&mut raw, VEH_OFF_MIN_ROTATIONS, 15.0); // 900 RPM
        write_f32(&mut raw, VEH_OFF_MAX_ROTATIONS, 90.0); // 5400 RPM
        write_i32(&mut raw, VEH_OFF_NUM_GEARS, 4);
        write_f32(&mut raw, VEH_OFF_REVERSE_GEAR_RATIO, 12.5);
        write_f32(&mut raw, VEH_OFF_GEAR_RATIOS + 4, 11.8);
        write_f32(&mut raw, VEH_OFF_GEAR_RATIOS + 8, 7.6);
        write_f32(&mut raw, VEH_OFF_GEAR_RATIOS + 12, 5.2);
        write_f32(&mut raw, VEH_OFF_GEAR_RATIOS + 16, 3.8);
        write_f32(&mut raw, VEH_OFF_MAX_SPEED, 44.0);
        write_f32(&mut raw, VEH_OFF_STEER_MAX_SLOW, 0.50);
        write_f32(&mut raw, VEH_OFF_STEER_MAX_FAST, 0.18);

        let extracted = VehicleDriveParams::from_vehicle_bytes(&raw);
        assert!((extracted.mass_kg - 1450.0).abs() < 1e-3);
        assert!((extracted.wheel_radius_m - 0.39).abs() < 1e-4);
        assert!((extracted.wheelbase_m - 3.0).abs() < 1e-3);
        assert!((extracted.idle_rpm - 900.0).abs() < 1e-2);
        assert!((extracted.redline_rpm - 5400.0).abs() < 1e-2);
        assert_eq!(extracted.max_gear, 4);
        assert!((extracted.gear_ratio(4) - 3.8).abs() < 1e-3);
        assert!((extracted.max_forward_speed_mps - 44.0).abs() < 1e-3);
        assert!((extracted.steer_max_slow_rad - 0.50).abs() < 1e-4);
        assert!((extracted.steer_max_fast_rad - 0.18).abs() < 1e-4);
    }

    #[test]
    fn tuned_gearbox_can_shift_past_the_constructor_speed() {
        let mut raw = vec![0; 0x2000];
        write_f32(&mut raw, VEH_OFF_MAX_SPEED, 35.0 / 3.6);
        write_f32(&mut raw, VEH_OFF_TOP_GEAR_SPEED, 46.0);
        let params = VehicleDriveParams::from_vehicle_bytes(&raw);
        assert_eq!(params.max_forward_speed_mps, 46.0);
        let mut drive = VehicleDriveState::default();
        for _ in 0..1200 {
            step_vehicle_drive(&mut drive, &params, 1.0, 0.0, false, 0.0, 0.016);
        }
        assert!(drive.gear > 1, "failed to upshift: {drive:?}");
        assert!(drive.speed_mps > 15.0 && drive.speed_mps <= 46.0);
        write_f32(&mut raw, VEH_OFF_TOP_GEAR_SPEED, f32::NAN);
        assert_eq!(
            VehicleDriveParams::from_vehicle_bytes(&raw).max_forward_speed_mps,
            35.0 / 3.6
        );
    }

    #[test]
    fn footstep_cadence_synchronizes_to_walk_and_sprint_distance() {
        let mut bridge = GameplayAudioBridge::default();
        let mut walk_steps = 0usize;
        let mut feet = Vec::new();

        // Walk 3.9 meters at 2.6 m/s (1.5 seconds -> 3.9 / 0.78 = 5 footsteps).
        let dt = 1.0 / 60.0;
        for _ in 0..90 {
            let cue = bridge.evaluate_cues(&AudioCueInput {
                dt_s: dt,
                in_car: false,
                on_foot_speed_mps: 2.6,
                ..AudioCueInput::default()
            });
            if cue.footstep_triggered {
                walk_steps += 1;
                feet.push(cue.footstep_left_foot);
                assert!(cue.footstep_gain > 0.3);
                assert!((0.85..=1.25).contains(&cue.footstep_pitch));
            }
        }
        assert!(
            (4..=5).contains(&walk_steps),
            "expected ~5 walk footsteps over 3.9m, got {walk_steps}"
        );
        // Verify strict left/right alternation.
        for pair in feet.windows(2) {
            assert_ne!(pair[0], pair[1], "footsteps must alternate left/right");
        }

        // Sprint at 5.2 m/s for 1.5 seconds (7.8 m / 1.12 m = ~7 footsteps, faster cadence than walk).
        let mut sprint_steps = 0usize;
        for _ in 0..90 {
            let cue = bridge.evaluate_cues(&AudioCueInput {
                dt_s: dt,
                in_car: false,
                on_foot_speed_mps: 5.2,
                ..AudioCueInput::default()
            });
            if cue.footstep_triggered {
                sprint_steps += 1;
            }
        }
        assert!(
            sprint_steps > walk_steps,
            "sprinting cadence ({sprint_steps}) should exceed walking cadence ({walk_steps})"
        );

        // Standing still or driving produces zero footsteps.
        let still = bridge.evaluate_cues(&AudioCueInput {
            dt_s: dt,
            in_car: false,
            on_foot_speed_mps: 0.0,
            ..AudioCueInput::default()
        });
        assert!(!still.footstep_triggered);
        assert_eq!(still.footstep_phase, 0.0);
    }

    #[test]
    fn audio_cues_modulate_engine_skid_horn_and_gear_shift() {
        let mut bridge = GameplayAudioBridge::default();

        // Idle vs redline full-load pitch and gain.
        let mut idle_cue = AudioCueSnapshot::default();
        for _ in 0..40 {
            idle_cue = bridge.evaluate_cues(&AudioCueInput {
                dt_s: 1.0 / 60.0,
                in_car: true,
                engine_running: true,
                car_gear: 1,
                car_rpm_norm: 0.0,
                engine_load: 0.0,
                ..AudioCueInput::default()
            });
        }
        let mut high_cue = AudioCueSnapshot::default();
        for _ in 0..40 {
            high_cue = bridge.evaluate_cues(&AudioCueInput {
                dt_s: 1.0 / 60.0,
                in_car: true,
                engine_running: true,
                car_gear: 2,
                car_rpm_norm: 0.92,
                engine_load: 1.0,
                skid_intensity: 0.85,
                horn_pressed: true,
                ..AudioCueInput::default()
            });
        }

        assert!(idle_cue.engine_active);
        assert!(high_cue.engine_active);
        assert!(
            high_cue.engine_pitch > idle_cue.engine_pitch + 0.8,
            "redline pitch ({}) should be much higher than idle ({})",
            high_cue.engine_pitch,
            idle_cue.engine_pitch
        );
        assert!(high_cue.engine_gain > idle_cue.engine_gain + 0.3);
        assert!(high_cue.skid_active && high_cue.skid_gain > 0.3);
        assert!(high_cue.horn_active && high_cue.horn_gain > 0.5);

        // Release horn -> horn_stopped edge fires.
        let released = bridge.evaluate_cues(&AudioCueInput {
            dt_s: 1.0 / 60.0,
            in_car: true,
            engine_running: true,
            car_gear: 2,
            horn_pressed: false,
            ..AudioCueInput::default()
        });
        assert!(!released.horn_active);
        assert!(released.horn_stopped);
    }

    #[test]
    fn sync_gameplay_audio_and_clean_release_preserve_zero_mission_owned_counts() {
        let fixture = TempAudioFixture::new("zero-leak");
        fixture.write("Sounds/engine_loop.wav", &make_sine_wav(22_050, 110.0, 250));
        fixture.write("Sounds/horn.wav", &make_sine_wav(22_050, 440.0, 200));
        fixture.write("Sounds/footstep.wav", &make_sine_wav(22_050, 220.0, 120));

        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let mut session = MissionLoadSession::new(
            lhr_assets::Installation::open(&fixture.0).unwrap(),
            Pc24PrecisionState::default(),
        )
        .unwrap();
        let mut bridge = GameplayAudioBridge::default();

        // Attach bridge-owned sounds from the installation.
        assert!(bridge
            .attach_owned_sound_from_installation(
                GameplayAudioSlot::Engine,
                session.audio(),
                &installation,
                "Sounds/engine_loop.wav",
            )
            .unwrap());
        assert!(bridge
            .attach_owned_sound_from_installation(
                GameplayAudioSlot::Horn,
                session.audio(),
                &installation,
                "Sounds/horn.wav",
            )
            .unwrap());
        assert!(bridge
            .attach_owned_sound_from_installation(
                GameplayAudioSlot::Footstep,
                session.audio(),
                &installation,
                "Sounds/footstep.wav",
            )
            .unwrap());
        // Missing optional file returns Ok(false) and leaks zero sounds.
        assert!(!bridge
            .attach_owned_sound_from_installation(
                GameplayAudioSlot::Skid,
                session.audio(),
                &installation,
                "Sounds/does_not_exist.wav",
            )
            .unwrap());
        assert_eq!(bridge.owned_sound_count(), 3);
        assert_eq!(session.audio().live_sound_count().unwrap(), 3);

        // Sync driving audio (engine + horn) and verify live PCM mixing produces output.
        let report = sync_gameplay_audio(
            &mut session,
            &mut bridge,
            &AudioCueInput {
                dt_s: 0.05,
                in_car: true,
                engine_running: true,
                car_speed_mps: 12.0,
                car_gear: 2,
                car_rpm_norm: 0.75,
                engine_load: 0.85,
                horn_pressed: true,
                player_pos: [0.0, 0.0, 0.0],
                camera_pos: [0.0, 2.0, -5.0],
                camera_target: [0.0, 1.0, 0.0],
                ..AudioCueInput::default()
            },
        )
        .unwrap();
        assert!(report.listener_updated);
        assert!(report.engine_synced);
        assert!(report.horn_synced);
        assert!(session.audio().listener_present().unwrap());

        let mut pcm = vec![0.0_f32; 512];
        session.audio().mix_stereo(22_050, &mut pcm).unwrap();
        let energy: f32 = pcm.iter().map(|s| s * s).sum();
        assert!(
            energy > 1e-4,
            "expected audible mixed engine/horn PCM, got {energy}"
        );

        // Sync on-foot walking to trigger footstep audio.
        let mut footstep_synced = false;
        for _ in 0..30 {
            let r = sync_gameplay_audio(
                &mut session,
                &mut bridge,
                &AudioCueInput {
                    dt_s: 1.0 / 30.0,
                    in_car: false,
                    on_foot_speed_mps: 2.6,
                    player_pos: [1.0, 0.0, 2.0],
                    camera_pos: [1.0, 1.8, -1.5],
                    camera_target: [1.0, 1.4, 2.0],
                    ..AudioCueInput::default()
                },
            )
            .unwrap();
            if r.footstep_synced {
                footstep_synced = true;
            }
        }
        assert!(
            footstep_synced,
            "expected on-foot footstep sound to trigger"
        );

        // Clean release must free all bridge-owned sounds and clear listener pose.
        release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
        assert_eq!(bridge.owned_sound_count(), 0);
        assert!(!bridge.has_slot(GameplayAudioSlot::Engine));

        let counts = session.owned_counts().unwrap();
        assert_eq!(counts.audio_sounds, 0);
        assert_eq!(counts.audio_voices, 0);
        assert_eq!(counts.audio_sources, 0);
        assert!(!counts.audio_listener_pose);
        assert_eq!(counts, MissionOwnedCounts::default());

        // Terminal session disposal must succeed with zero leaks across all 44 counts.
        session.discard_terminal().unwrap();
    }

    #[test]
    fn borrowed_session_sounds_are_silenced_without_double_release() {
        let fixture = TempAudioFixture::new("borrowed");
        fixture.write("Sounds/motor_taxi.wav", &make_sine_wav(22_050, 95.0, 200));

        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let mut session = MissionLoadSession::new(
            lhr_assets::Installation::open(&fixture.0).unwrap(),
            Pc24PrecisionState::default(),
        )
        .unwrap();

        // Pre-populate an externally-owned sound inside `session.audio()`.
        let external_handle = 0x0042_0001;
        session.audio().create_sound_at(external_handle).unwrap();
        let external_id = session
            .audio()
            .sound_id_from_handle(external_handle)
            .unwrap();
        assert_eq!(
            session
                .audio()
                .open_original_sound(external_handle, "Sounds/motor_taxi.wav", 0, &installation)
                .unwrap(),
            0
        );
        session
            .audio()
            .set_sound_kind(&external_id, SoundKind::Point)
            .unwrap();
        session
            .audio()
            .set_sound_range(&external_id, [4.0, 60.0, 0.3, 0.2])
            .unwrap();

        let mut bridge = GameplayAudioBridge::default();
        let report = sync_gameplay_audio(
            &mut session,
            &mut bridge,
            &AudioCueInput {
                dt_s: 0.05,
                in_car: true,
                engine_running: true,
                car_gear: 1,
                car_rpm_norm: 0.6,
                engine_load: 0.7,
                ..AudioCueInput::default()
            },
        )
        .unwrap();
        assert!(report.engine_synced);
        assert_eq!(bridge.owned_sound_count(), 0);
        assert!(session
            .audio()
            .sound_is_playing(&external_id, PlaybackQuery::Logical)
            .unwrap());

        // Releasing the bridge silences the borrowed sound without releasing it.
        release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
        assert!(session.audio().owns(external_handle));
        assert!(!session
            .audio()
            .sound_is_playing(&external_id, PlaybackQuery::Logical)
            .unwrap());

        // External owner still cleanly releases its own sound, leaving 0 leaks.
        session.audio().release_sound(&external_id).unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
        session.discard_terminal().unwrap();
    }

    #[test]
    fn downshifts_cleanly_while_coasting_and_chassis_pose_is_bounded() {
        let params = VehicleDriveParams::bolt_taxi_defaults();
        let mut state = VehicleDriveState::new(&params);
        state.gear = 3;
        state.target_gear = 3;
        state.speed_mps = 22.0;
        state.rpm = 3100.0;

        // Coast and gently brake until stopped: must downshift 3 -> 2 -> 1.
        let mut seen = vec![state.gear];
        for _ in 0..(8 * 60) {
            let out = step_vehicle_drive(&mut state, &params, 0.0, 0.25, false, 0.0, 1.0 / 60.0);
            if seen.last().copied() != Some(out.gear) {
                seen.push(out.gear);
            }
            if out.speed_mps <= 0.5 && out.gear == 1 {
                break;
            }
        }
        assert!(
            seen.contains(&3) && seen.contains(&2) && seen.contains(&1),
            "expected clean 3->2->1 downshift sequence, got {seen:?}"
        );

        let (dir, roll) = chassis_direction_and_roll(0.0, 0.1, 0.08, -0.10);
        assert!(dir[1] > 0.12 && dir[2] > 0.9);
        assert!((roll - (-0.10)).abs() < 1e-5);
    }

    #[test]
    fn music_mixing_applies_gain_wraps_around_and_clears() {
        let mut bridge = GameplayAudioBridge::default();
        bridge.set_volume_levels(1.0, 1.0);
        assert!(!bridge.has_music());

        // 2 stereo frames: (0.4, -0.4), (0.8, -0.2), plus an extra trailing odd sample
        // that `set_music_pcm` must drop cleanly.
        bridge.set_music_pcm(vec![0.4, -0.4, 0.8, -0.2, 0.99], 0.5);
        assert!(bridge.has_music());
        assert!((bridge.music_gain() - 0.5).abs() < 1e-6);

        // Mix 3 stereo frames (wraps around after frame 2) on top of existing engine audio.
        let mut out = vec![0.1, 0.1, -0.1, 0.0, 0.9, -0.9];
        let mixed = bridge.mix_music_into(&mut out);
        assert_eq!(mixed, 3);
        assert!((out[0] - 0.3).abs() < 1e-5); // 0.1 + 0.4 * 0.5
        assert!((out[1] - (-0.1)).abs() < 1e-5); // 0.1 + (-0.4) * 0.5
        assert!((out[2] - 0.3).abs() < 1e-5); // -0.1 + 0.8 * 0.5
        assert!((out[3] - (-0.1)).abs() < 1e-5); // 0.0 + (-0.2) * 0.5
        assert!((out[4] - 1.0).abs() < 1e-5); // 0.9 + 0.4 * 0.5 -> clamped to 1.0
        assert!((out[5] - (-1.0)).abs() < 1e-5); // -0.9 + (-0.4) * 0.5 -> clamped to -1.0

        bridge.clear_music();
        assert!(!bridge.has_music());
        let mut silent = vec![0.0_f32; 4];
        assert_eq!(bridge.mix_music_into(&mut silent), 0);
        assert_eq!(silent, vec![0.0_f32; 4]);
    }

    #[test]
    fn voice_oneshot_ducks_music_auto_finishes_and_clears() {
        let mut bridge = GameplayAudioBridge::default();
        bridge.set_volume_levels(1.0, 1.0);
        assert!(!bridge.has_voice());

        // Steady looping music (0.4, -0.4) at gain 1.0.
        bridge.set_music_pcm(vec![0.4, -0.4], 1.0);
        // Two-frame one-shot voice clip (plus trailing odd sample dropped cleanly).
        bridge.play_voice_pcm(vec![0.3, -0.2, 0.5, -0.1, 0.99], 1.0);
        assert!(bridge.has_voice());

        // Mix 3 stereo frames: frames 0..2 duck music to 0.45 + add voice; frame 2 resumes full music.
        let mut out = vec![0.0_f32; 6];
        let mixed = bridge.mix_music_into(&mut out);
        assert_eq!(mixed, 3);
        assert!(!bridge.has_voice(), "voice must auto-finish at end of PCM");

        // Frame 0: 0.4 * 0.45 + 0.3 = 0.48, -0.4 * 0.45 - 0.2 = -0.38
        assert!((out[0] - 0.48).abs() < 1e-5);
        assert!((out[1] - (-0.38)).abs() < 1e-5);
        // Frame 1: 0.4 * 0.45 + 0.5 = 0.68, -0.4 * 0.45 - 0.1 = -0.28
        assert!((out[2] - 0.68).abs() < 1e-5);
        assert!((out[3] - (-0.28)).abs() < 1e-5);
        // Frame 2: voice finished -> unducked music (0.4, -0.4)
        assert!((out[4] - 0.4).abs() < 1e-5);
        assert!((out[5] - (-0.4)).abs() < 1e-5);

        // Voice-only playback without music mixes exactly the voice length and stops.
        bridge.clear_music();
        bridge.play_voice_pcm(vec![0.25, -0.25], 1.5);
        assert!(bridge.has_voice());
        let mut voice_only = vec![0.1, -0.1, 0.2, -0.2];
        assert_eq!(bridge.mix_music_into(&mut voice_only), 1);
        assert!(!bridge.has_voice());
        assert!((voice_only[0] - 0.475).abs() < 1e-5); // 0.1 + 0.25 * 1.5
        assert!((voice_only[1] - (-0.475)).abs() < 1e-5);
        assert!((voice_only[2] - 0.2).abs() < 1e-5); // untouched
        assert!((voice_only[3] - (-0.2)).abs() < 1e-5);

        // Explicit clear_voice stops playback immediately.
        bridge.play_voice_pcm(vec![0.5, 0.5, 0.5, 0.5], 1.0);
        assert!(bridge.has_voice());
        bridge.clear_voice();
        assert!(!bridge.has_voice());
        let mut silent = vec![0.0_f32; 4];
        assert_eq!(bridge.mix_music_into(&mut silent), 0);
    }

    #[test]
    fn sfx_gunshot_car_door_and_siren_sync_and_release_cleanly() {
        let fixture = TempAudioFixture::new("sfx-clips");
        fixture.write("Sounds/colt_l.wav", &make_sine_wav(22_050, 320.0, 150));
        fixture.write("Sounds/t-door.wav", &make_sine_wav(22_050, 180.0, 150));
        fixture.write("Sounds/sirene1.wav", &make_sine_wav(22_050, 660.0, 200));

        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let mut session = MissionLoadSession::new(
            lhr_assets::Installation::open(&fixture.0).unwrap(),
            Pc24PrecisionState::default(),
        )
        .unwrap();
        let mut bridge = GameplayAudioBridge::default();

        assert_eq!(
            bridge.attach_default_sfx_from_installation(session.audio(), &installation),
            3
        );
        assert!(bridge.has_slot(GameplayAudioSlot::Gunshot));
        assert!(bridge.has_slot(GameplayAudioSlot::CarDoor));
        assert!(bridge.has_slot(GameplayAudioSlot::Siren));
        assert_eq!(bridge.owned_sound_count(), 3);

        // Trigger gunshot + car door one-shots and enable looping siren.
        bridge.trigger_gunshot();
        bridge.trigger_car_door();
        bridge.set_siren(true);
        assert!(bridge.siren_active());

        let report = sync_gameplay_audio(
            &mut session,
            &mut bridge,
            &AudioCueInput {
                dt_s: 0.05,
                player_pos: [0.0, 0.0, 0.0],
                camera_pos: [0.0, 1.8, -4.0],
                camera_target: [0.0, 1.0, 0.0],
                ..AudioCueInput::default()
            },
        )
        .unwrap();
        assert!(report.cues.gunshot_triggered);
        assert!(report.cues.car_door_triggered);
        assert!(report.cues.siren_active);
        assert!(report.gunshot_synced);
        assert!(report.car_door_synced);
        assert!(report.siren_synced);

        // Next sync consumes one-shots while siren stays active until disabled.
        let next =
            sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
        assert!(!next.cues.gunshot_triggered);
        assert!(!next.cues.car_door_triggered);
        assert!(next.cues.siren_active);

        let mut pcm = vec![0.0_f32; 512];
        session.audio().mix_stereo(22_050, &mut pcm).unwrap();
        let energy: f32 = pcm.iter().map(|s| s * s).sum();
        assert!(energy > 1e-4, "expected audible SFX PCM, got {energy}");

        bridge.set_siren(false);
        let stopped =
            sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
        assert!(!stopped.cues.siren_active);

        release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
        assert_eq!(bridge.owned_sound_count(), 0);
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
        session.discard_terminal().unwrap();
    }

    #[test]
    fn spatial_distance_gain_monotonicity_clamping_and_nan_inf_safety() {
        // Non-finite, negative, and invalid reference/max bounds safely return 0.0.
        assert_eq!(spatial_distance_gain(f32::NAN, 6.0, 48.0), 0.0);
        assert_eq!(spatial_distance_gain(f32::INFINITY, 6.0, 48.0), 0.0);
        assert_eq!(spatial_distance_gain(f32::NEG_INFINITY, 6.0, 48.0), 0.0);
        assert_eq!(spatial_distance_gain(-0.01, 6.0, 48.0), 0.0);
        assert_eq!(spatial_distance_gain(10.0, f32::NAN, 48.0), 0.0);
        assert_eq!(spatial_distance_gain(10.0, 6.0, f32::INFINITY), 0.0);
        assert_eq!(spatial_distance_gain(10.0, 0.0, 48.0), 0.0);
        assert_eq!(spatial_distance_gain(10.0, 6.0, 0.0), 0.0);

        // Inside ref_distance clamps to 1.0; at or beyond max_distance returns 0.0.
        assert_eq!(spatial_distance_gain(0.0, 6.0, 48.0), 1.0);
        assert_eq!(spatial_distance_gain(3.0, 6.0, 48.0), 1.0);
        assert_eq!(spatial_distance_gain(6.0, 6.0, 48.0), 1.0);
        assert_eq!(spatial_distance_gain(48.0, 6.0, 48.0), 0.0);
        assert_eq!(spatial_distance_gain(120.0, 6.0, 48.0), 0.0);

        // Strictly monotonic inverse-distance decay between ref_distance and max_distance.
        let distances = [6.0_f32, 9.0, 14.0, 22.0, 34.0, 47.5, 48.0];
        let gains: Vec<f32> = distances
            .iter()
            .map(|&d| spatial_distance_gain(d, 6.0, 48.0))
            .collect();
        for &g in &gains {
            assert!(g.is_finite() && (0.0..=1.0).contains(&g));
        }
        for pair in gains.windows(2) {
            assert!(
                pair[0] > pair[1],
                "expected strict monotonic decay, got {} -> {}",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn master_volume_levels_silence_at_zero_and_produce_audio_at_unity() {
        let mut bridge = GameplayAudioBridge::default();
        assert!((bridge.music_volume - 0.75).abs() < 1e-6);
        assert!((bridge.sfx_volume - 0.85).abs() < 1e-6);

        // Verify clamping and non-finite guarding.
        bridge.set_volume_levels(2.5, -1.0);
        assert_eq!(bridge.music_volume, 1.0);
        assert_eq!(bridge.sfx_volume, 0.0);
        bridge.set_volume_levels(f32::NAN, f32::INFINITY);
        assert_eq!(bridge.music_volume, 0.0);
        assert_eq!(bridge.sfx_volume, 0.0);

        // Load music, voiceover, and nearby spatial sources.
        bridge.set_music_pcm(vec![0.5, -0.5, 0.4, -0.4], 0.8);
        bridge.play_voice_pcm([0.3, -0.3].repeat(128), 0.9);
        bridge.set_spatial_distances(Some(8.0), Some(10.0), Some(7.0));
        bridge.trigger_gunshot();
        bridge.set_siren(true);

        // Muting both channels silences mixed output and SFX cue gains cleanly.
        bridge.set_volume_levels(0.0, 0.0);
        let muted_cues = bridge.evaluate_cues(&AudioCueInput {
            dt_s: 0.05,
            in_car: true,
            engine_running: true,
            car_rpm_norm: 0.7,
            engine_load: 0.8,
            horn_pressed: true,
            ..AudioCueInput::default()
        });
        assert_eq!(muted_cues.engine_gain, 0.0);
        assert_eq!(muted_cues.horn_gain, 0.0);
        assert_eq!(muted_cues.gunshot_gain, 0.0);
        assert_eq!(muted_cues.siren_gain, 0.0);

        let mut silent_buf = vec![0.0_f32; 512];
        assert_eq!(bridge.mix_music_into(&mut silent_buf), 0);
        let silent_energy: f32 = silent_buf.iter().map(|s| s * s).sum();
        assert_eq!(silent_energy, 0.0);

        // Restoring unity volume levels produces non-zero mixed audio and SFX gains.
        bridge.set_volume_levels(1.0, 1.0);
        bridge.trigger_gunshot();
        let loud_cues = bridge.evaluate_cues(&AudioCueInput {
            dt_s: 0.05,
            in_car: true,
            engine_running: true,
            car_rpm_norm: 0.7,
            engine_load: 0.8,
            horn_pressed: true,
            ..AudioCueInput::default()
        });
        assert!(loud_cues.engine_gain > 0.1);
        assert!(loud_cues.horn_gain > 0.5);
        assert!(loud_cues.gunshot_gain > 0.5);
        assert!(loud_cues.siren_gain > 0.5);

        let mut loud_buf = vec![0.0_f32; 512];
        assert!(bridge.mix_music_into(&mut loud_buf) > 0);
        let loud_energy: f32 = loud_buf.iter().map(|s| s * s).sum();
        assert!(
            loud_energy > 1.0,
            "expected substantial audio energy at unity volume, got {loud_energy}"
        );
    }

    #[test]
    fn spatial_ambient_energy_is_higher_when_traffic_and_tram_are_nearby() {
        let rms_energy = |traffic: Option<f32>, tram: Option<f32>, pursuer: Option<f32>| -> f32 {
            let mut bridge = GameplayAudioBridge::default();
            bridge.set_volume_levels(0.0, 1.0);
            bridge.set_spatial_distances(traffic, tram, pursuer);
            let mut pcm = vec![0.0_f32; 4096];
            bridge.mix_music_into(&mut pcm);
            pcm.iter().map(|s| s * s).sum::<f32>()
        };

        // Traffic: near (6m) > far (36m) > absent (None) == 0.
        let traffic_near = rms_energy(Some(6.0), None, None);
        let traffic_far = rms_energy(Some(36.0), None, None);
        let traffic_absent = rms_energy(None, None, None);
        assert_eq!(traffic_absent, 0.0);
        assert!(
            traffic_far > 0.0,
            "expected audible far traffic rumble, got {traffic_far}"
        );
        assert!(
            traffic_near > traffic_far * 4.0,
            "near traffic energy ({traffic_near}) should exceed far ({traffic_far})"
        );

        // Tram: near (8m) > far (45m) > out-of-range (80m) == 0.
        let tram_near = rms_energy(None, Some(8.0), None);
        let tram_far = rms_energy(None, Some(45.0), None);
        let tram_out = rms_energy(None, Some(80.0), None);
        assert_eq!(tram_out, 0.0);
        assert!(
            tram_far > 0.0,
            "expected audible far tram rumble, got {tram_far}"
        );
        assert!(
            tram_near > tram_far * 4.0,
            "near tram energy ({tram_near}) should exceed far ({tram_far})"
        );

        // Pursuer: near (5m) > far (32m) > absent == 0.
        let pursuer_near = rms_energy(None, None, Some(5.0));
        let pursuer_far = rms_energy(None, None, Some(32.0));
        assert!(
            pursuer_far > 0.0 && pursuer_near > pursuer_far * 4.0,
            "near pursuer energy ({pursuer_near}) should exceed far ({pursuer_far})"
        );
    }

    #[test]
    fn select_authentic_gameplay_sound_paths_rejects_cutscene_foley_and_prefers_loops() {
        // Cutscene foley (`01b_motoron.wav`, `014a_kroky1a.wav`, `8_horn1.wav`, etc.)
        // sorts alphabetically BEFORE authentic loops (`fordt_0.wav`, `horn1.wav`, etc.) —
        // authentic selection MUST reject cutscene foley in favor of real seamless loops.
        let fixture = TempAudioFixture::new("authentic-paths");
        let wav = make_sine_wav(22_050, 120.0, 100);
        for name in [
            "01b_motoron.wav",
            "014a_kroky1a.wav",
            "03c_opendoor.wav",
            "16c_pistenipneu.wav",
            "18_sirena.wav",
            "8_horn1.wav",
            "fordt_0.wav",
            "forda_0.wav",
            "pneu.wav",
            "pneu1.wav",
            "horn1.wav",
            "gear1.wav",
            "t-door.wav",
            "door01op.wav",
            "sirene1.wav",
            "colt_l.wav",
            "revolver_l.wav",
            "step_concrete.wav",
        ] {
            fixture.write(&format!("Sounds/{name}"), &wav);
        }

        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let selected = select_authentic_gameplay_sound_paths(&installation);
        assert_eq!(selected.engine.as_deref(), Some("sounds/fordt_0.wav"));
        assert_eq!(selected.skid.as_deref(), Some("sounds/pneu.wav"));
        assert_eq!(selected.horn.as_deref(), Some("sounds/horn1.wav"));
        assert_eq!(selected.gear_shift.as_deref(), Some("sounds/gear1.wav"));
        assert_eq!(selected.car_door.as_deref(), Some("sounds/t-door.wav"));
        assert_eq!(selected.siren.as_deref(), Some("sounds/sirene1.wav"));
        assert_eq!(selected.gunshot.as_deref(), Some("sounds/colt_l.wav"));
        assert_eq!(
            selected.footstep.as_deref(),
            Some("sounds/step_concrete.wav")
        );

        // When no `step*`/`walk*`/`krok*` exists, authentic `c_conc1_1.wav` beats `014a_kroky1a.wav`.
        let retail_like = select_authentic_gameplay_sound_paths_from_catalog(&[
            "sounds/01b_motoron.wav".into(),
            "sounds/014a_kroky1a.wav".into(),
            "sounds/introkrokykob.wav".into(),
            "sounds/c_conc1_1.wav".into(),
            "sounds/forda_0.wav".into(),
            "sounds/slip1.wav".into(),
            "sounds/horn2.wav".into(),
            "sounds/gear2.wav".into(),
            "sounds/door01op.wav".into(),
            "sounds/sirene2.wav".into(),
            "sounds/revolver_l.wav".into(),
        ]);
        assert_eq!(retail_like.engine.as_deref(), Some("sounds/forda_0.wav"));
        assert_eq!(retail_like.skid.as_deref(), Some("sounds/slip1.wav"));
        assert_eq!(retail_like.horn.as_deref(), Some("sounds/horn2.wav"));
        assert_eq!(retail_like.gear_shift.as_deref(), Some("sounds/gear2.wav"));
        assert_eq!(retail_like.car_door.as_deref(), Some("sounds/door01op.wav"));
        assert_eq!(retail_like.siren.as_deref(), Some("sounds/sirene2.wav"));
        assert_eq!(
            retail_like.gunshot.as_deref(),
            Some("sounds/revolver_l.wav")
        );
        assert_eq!(
            retail_like.footstep.as_deref(),
            Some("sounds/c_conc1_1.wav")
        );

        // Safe fallback when only cutscene footstep exists; empty catalog yields None.
        let fallback =
            select_authentic_gameplay_sound_paths_from_catalog(&["sounds/014a_kroky1a.wav".into()]);
        assert_eq!(
            fallback.footstep.as_deref(),
            Some("sounds/014a_kroky1a.wav")
        );
        assert_eq!(
            select_authentic_gameplay_sound_paths_from_catalog(&[]),
            GameplaySoundPaths::default()
        );
    }

    #[test]
    fn engine_rpm_and_four_gear_pitch_modulation_shifts_at_authentic_thresholds() {
        // Pure helper: check 1..=4 gear thresholds (22, 48, 78 km/h) and finite pitch bounds.
        for &(speed_kmh, expected_gear) in &[
            (0.0_f32, 1u8),
            (21.9, 1),
            (22.0, 2),
            (47.9, 2),
            (48.0, 3),
            (77.9, 3),
            (78.0, 4),
            (140.0, 4),
            (f32::NAN, 1),
            (f32::INFINITY, 1),
            (-15.0, 1),
        ] {
            let (gear, pitch) = compute_engine_gear_and_pitch(speed_kmh, 0.8);
            assert_eq!(gear, expected_gear, "wrong gear at {speed_kmh} km/h");
            assert!(
                pitch.is_finite() && (ENGINE_RPM_PITCH_MIN..=ENGINE_RPM_PITCH_MAX).contains(&pitch),
                "pitch {pitch} out of bounds at {speed_kmh} km/h"
            );
        }

        // Verify authentic RPM pitch rev-drop right across each upshift threshold.
        let (_, pre_1_2) = compute_engine_gear_and_pitch(21.5, 1.0);
        let (_, post_1_2) = compute_engine_gear_and_pitch(22.5, 1.0);
        assert!(
            pre_1_2 > post_1_2 + 0.3,
            "expected rev drop across 1->2 upshift: {pre_1_2} -> {post_1_2}"
        );
        let (_, pre_2_3) = compute_engine_gear_and_pitch(47.5, 1.0);
        let (_, post_2_3) = compute_engine_gear_and_pitch(48.5, 1.0);
        assert!(
            pre_2_3 > post_2_3 + 0.3,
            "expected rev drop across 2->3 upshift: {pre_2_3} -> {post_2_3}"
        );
        let (_, pre_3_4) = compute_engine_gear_and_pitch(77.5, 1.0);
        let (_, post_3_4) = compute_engine_gear_and_pitch(78.5, 1.0);
        assert!(
            pre_3_4 > post_3_4 + 0.3,
            "expected rev drop across 3->4 upshift: {pre_3_4} -> {post_3_4}"
        );

        // Live RuntimeAudio + GameplayAudioBridge sweep from 0 to 95 km/h:
        // verifies automatic 1->2->3->4 shifts, GearShift WAV trigger, smooth frequency update,
        // and zero-leak cleanup.
        let fixture = TempAudioFixture::new("rpm-four-gear");
        fixture.write("Sounds/fordt_0.wav", &make_sine_wav(22_050, 95.0, 200));
        fixture.write("Sounds/gear1.wav", &make_sine_wav(22_050, 260.0, 120));

        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let mut session = MissionLoadSession::new(
            lhr_assets::Installation::open(&fixture.0).unwrap(),
            Pc24PrecisionState::default(),
        )
        .unwrap();
        let mut bridge = GameplayAudioBridge::default();
        assert_eq!(
            bridge.attach_authentic_sounds_from_installation(session.audio(), &installation),
            2
        );

        let mut seen_gears = Vec::new();
        let mut shift_triggers = 0usize;
        let engine_handle = bridge.engine_slot.as_ref().unwrap().handle;
        for step in 0..=190 {
            let speed_kmh = (step as f32) * 0.5; // 0.0 -> 95.0 km/h over ~6.3 s
            let report = sync_gameplay_audio(
                &mut session,
                &mut bridge,
                &AudioCueInput {
                    dt_s: 1.0 / 30.0,
                    in_car: true,
                    engine_running: true,
                    car_speed_mps: speed_kmh / 3.6,
                    car_gear: 1,
                    car_rpm_norm: 0.4,
                    engine_load: 0.85,
                    ..AudioCueInput::default()
                },
            )
            .unwrap();
            let g = bridge.current_gear();
            if seen_gears.last().copied() != Some(g) {
                seen_gears.push(g);
            }
            if report.cues.gear_shift_triggered {
                assert!(report.gear_shift_synced);
                shift_triggers += 1;
            }
            let pitch = bridge.engine_rpm_pitch();
            assert!(
                pitch.is_finite() && (ENGINE_RPM_PITCH_MIN..=ENGINE_RPM_PITCH_MAX).contains(&pitch),
                "engine_rpm_pitch {pitch} out of bounds"
            );
            let live_freq = session.audio().sound(engine_handle).unwrap().frequency;
            assert!(
                (live_freq - pitch).abs() < 1e-4,
                "RuntimeAudio frequency ({live_freq}) should match engine_rpm_pitch ({pitch})"
            );
        }

        assert_eq!(seen_gears, vec![1, 2, 3, 4]);
        assert!(
            shift_triggers >= 3,
            "expected at least 3 upshift GearShift triggers (22/48/78 km/h), got {shift_triggers}"
        );

        release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
        session.discard_terminal().unwrap();
    }

    #[test]
    fn play_voice_track_decodes_pure_rust_wav_and_ducks_music() {
        let fixture = TempAudioFixture::new("voice-track");
        // Retail Mafia 1 Czech voice WAVs are 22,050 Hz mono 16-bit PCM.
        fixture.write("Sounds/02010010.wav", &make_sine_wav(22_050, 340.0, 120));
        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();

        let mut bridge = GameplayAudioBridge::default();
        bridge.set_volume_levels(1.0, 1.0);
        // Missing track returns false cleanly without touching state.
        assert!(!bridge.play_voice_track(&installation, "sounds/99999999.wav"));
        assert!(!bridge.has_voice());

        // Real PCM WAV decodes in pure Rust (no external ffmpeg) and queues into voice_pcm.
        bridge.set_music_pcm(vec![0.4, -0.4], 1.0);
        assert!(bridge.play_voice_track(&installation, "sounds/02010010.wav"));
        assert!(bridge.has_voice());

        // Mix 512 stereo frames: verify non-zero voice energy and automatic 0.45x music ducking.
        let mut mixed = vec![0.0_f32; 1024];
        let frames = bridge.mix_music_into(&mut mixed);
        assert_eq!(frames, 512);
        // Left channel mean should be centered near ducked music (+0.4 * 0.45 = +0.18),
        // not unducked (+0.40), confirming automatic 0.45x music ducking!
        let mean_l: f32 = mixed.iter().step_by(2).sum::<f32>() / 512.0;
        assert!(
            (mean_l - 0.18).abs() < 0.08,
            "expected music ducked near 0.18 (0.4 * 0.45), got mean_l={mean_l}"
        );
        let energy: f32 = mixed.iter().map(|s| s * s).sum();
        assert!(
            energy > 10.0,
            "expected substantial decoded voice + ducked music energy, got {energy}"
        );
    }

    #[test]
    fn vehicle_drive_and_audio_sanitize_nan_and_inverted_bounds() {
        let mut params = VehicleDriveParams {
            idle_rpm: 6000.0,
            redline_rpm: 1000.0,          // inverted!
            max_reverse_speed_mps: -5.0,  // inverted!
            max_forward_speed_mps: -10.0, // inverted!
            ..VehicleDriveParams::default()
        };
        let torque = params.compute_engine_torque_nm(f32::NAN, 1.0);
        assert!(torque.is_finite());

        let mut state = VehicleDriveState::default();
        let out = step_vehicle_drive(&mut state, &params, 1.0, 0.0, false, 0.0, 0.016);
        assert!(out.speed_mps.is_finite());
        assert!(out.rpm.is_finite());

        params.idle_rpm = f32::NAN;
        params.redline_rpm = f32::NAN;
        params.max_reverse_speed_mps = f32::NAN;
        params.max_forward_speed_mps = f32::NAN;
        assert!(params.compute_engine_torque_nm(2000.0, 0.5).is_finite());
        let mut nan_state = VehicleDriveState::new(&params);
        assert_eq!(nan_state.rpm, DEFAULT_IDLE_RPM);
        nan_state.rpm = f32::NAN;
        let out_zero_dt = step_vehicle_drive(&mut nan_state, &params, 1.0, 0.0, false, 0.0, 0.0);
        assert!(out_zero_dt.rpm.is_finite());
        assert!(out_zero_dt.rpm_norm.is_finite());
        nan_state.rpm = f32::NAN;
        let out_nan = step_vehicle_drive(&mut nan_state, &params, 1.0, 0.0, false, 0.0, 0.016);
        assert!(out_nan.speed_mps.is_finite());
        assert!(out_nan.rpm.is_finite());
        assert!(out_nan.rpm_norm.is_finite());

        // Non-finite PCM samples and audio cue speed never poison mix_music_into or evaluate_cues.
        let mut bridge = GameplayAudioBridge::default();
        bridge.set_volume_levels(1.0, 1.0);
        bridge.set_music_pcm(vec![f32::NAN, f32::INFINITY, 0.25, f32::NEG_INFINITY], 1.0);
        bridge.play_voice_pcm(vec![f32::NAN, 0.5, f32::INFINITY, -0.5], 1.0);
        let mut out_pcm = vec![f32::NAN, f32::INFINITY, 0.0, 0.0];
        let mixed = bridge.mix_music_into(&mut out_pcm);
        assert_eq!(mixed, 2);
        assert!(out_pcm.iter().all(|s| s.is_finite()));

        let cue_input = AudioCueInput {
            in_car: true,
            engine_running: true,
            handbrake: true,
            car_speed_mps: f32::NAN,
            ..AudioCueInput::default()
        };
        let cues = bridge.evaluate_cues(&cue_input);
        assert!(cues.skid_pitch.is_finite());
        assert!(cues.skid_gain.is_finite());
        assert!(cues.engine_pitch.is_finite());
    }

    #[test]
    fn glass_shatter_sound_selection_and_oneshot_trigger_work_with_zero_leaks() {
        // Reject cutscene foley (`02a_glass.wav`) in favor of clean A0.dta glass/sklo/window/okno WAVs.
        let selected = select_authentic_gameplay_sound_paths_from_catalog(&[
            "sounds/02a_glass.wav".into(),
            "sounds/glass_1.wav".into(),
            "sounds/okno_break.wav".into(),
        ]);
        assert_eq!(
            selected.glass_shatter.as_deref(),
            Some("sounds/glass_1.wav")
        );
        assert_eq!(
            selected.path_for(GameplayAudioSlot::GlassShatter),
            Some("sounds/glass_1.wav")
        );
        assert_eq!(selected.iter_slots().len(), 12);
        assert_eq!(selected.path_for(GameplayAudioSlot::VehicleExplosion), None);

        let czech_selected = select_authentic_gameplay_sound_paths_from_catalog(&[
            "sounds/01_sklo_cut.wav".into(),
            "sounds/rozbite_sklo.wav".into(),
        ]);
        assert_eq!(
            czech_selected.glass_shatter.as_deref(),
            Some("sounds/rozbite_sklo.wav")
        );

        let window_selected = select_authentic_gameplay_sound_paths_from_catalog(&[
            "sounds/car_window_hit.wav".into(),
        ]);
        assert_eq!(
            window_selected.glass_shatter.as_deref(),
            Some("sounds/car_window_hit.wav")
        );

        // Safe fallback when only cutscene glass WAV exists.
        let fallback =
            select_authentic_gameplay_sound_paths_from_catalog(&["sounds/02a_glass.wav".into()]);
        assert_eq!(
            fallback.glass_shatter.as_deref(),
            Some("sounds/02a_glass.wav")
        );

        // Attach GlassShatter WAV, trigger one-shot playback via sync_gameplay_audio, and release cleanly.
        let fixture = TempAudioFixture::new("glass-shatter-trigger");
        let wav = make_sine_wav(22_050, 1400.0, 100);
        fixture.write("Sounds/glass_1.wav", &wav);

        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let mut session = MissionLoadSession::new(
            lhr_assets::Installation::open(&fixture.0).unwrap(),
            Pc24PrecisionState::new(false),
        )
        .unwrap();
        let mut bridge = GameplayAudioBridge::default();
        let attached =
            bridge.attach_authentic_sounds_from_installation(session.audio(), &installation);
        assert_eq!(attached, 1);
        assert!(bridge.has_slot(GameplayAudioSlot::GlassShatter));

        // Idle frame: no glass shatter triggered.
        let report_idle =
            sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
        assert!(!report_idle.cues.glass_shatter_triggered);
        assert!(!report_idle.glass_shatter_synced);

        // Triggered frame: plays one-shot GlassShatter and clears pending flag on next frame.
        bridge.trigger_glass_shatter();
        let report_hit =
            sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
        assert!(report_hit.cues.glass_shatter_triggered);
        assert!(report_hit.cues.glass_shatter_gain > 0.5);
        assert!(report_hit.glass_shatter_synced);

        let report_after =
            sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
        assert!(!report_after.cues.glass_shatter_triggered);
        assert!(!report_after.glass_shatter_synced);

        release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
        assert_eq!(bridge.owned_sound_count(), 0);
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn stereo_pan_gains_left_center_right_max_distance_and_nan_safety() {
        let cam_pos = [0.0, 0.0, 0.0];
        let cam_right = [1.0, 0.0, 0.0];

        // Centered straight ahead (pan == 0.0) -> (atten, atten)
        let (cl, cr) = stereo_pan_gains([0.0, 0.0, 5.0], cam_pos, cam_right, 6.0, 48.0);
        assert!((cl - 1.0).abs() < 1e-5, "expected centered L=1.0, got {cl}");
        assert!((cr - 1.0).abs() < 1e-5, "expected centered R=1.0, got {cr}");

        // Centered at same position as listener -> (1.0, 1.0)
        let (sl, sr) = stereo_pan_gains(cam_pos, cam_pos, cam_right, 6.0, 48.0);
        assert!((sl - 1.0).abs() < 1e-5);
        assert!((sr - 1.0).abs() < 1e-5);

        // Hard left (-X) -> (atten * SQRT_2, 0.0)
        let (ll, lr) = stereo_pan_gains([-5.0, 0.0, 0.0], cam_pos, cam_right, 6.0, 48.0);
        assert!(
            (ll - SQRT_2).abs() < 1e-5,
            "expected hard-left L=SQRT_2, got {ll}"
        );
        assert_eq!(lr, 0.0, "expected hard-left R=0.0, got {lr}");

        // Hard right (+X) -> (0.0, atten * SQRT_2)
        let (rl, rr) = stereo_pan_gains([5.0, 0.0, 0.0], cam_pos, cam_right, 6.0, 48.0);
        assert_eq!(rl, 0.0, "expected hard-right L=0.0, got {rl}");
        assert!(
            (rr - SQRT_2).abs() < 1e-5,
            "expected hard-right R=SQRT_2, got {rr}"
        );

        // Unnormalized cam_right scales cleanly.
        let (rl2, rr2) = stereo_pan_gains([5.0, 0.0, 0.0], cam_pos, [5.0, 0.0, 0.0], 6.0, 48.0);
        assert_eq!(rl2, 0.0);
        assert!((rr2 - SQRT_2).abs() < 1e-5);

        // Beyond max distance -> (0.0, 0.0)
        assert_eq!(
            stereo_pan_gains([60.0, 0.0, 0.0], cam_pos, cam_right, 6.0, 48.0),
            (0.0, 0.0)
        );

        // NaN / Inf / degenerate safety -> (0.0, 0.0)
        assert_eq!(
            stereo_pan_gains([f32::NAN, 0.0, 0.0], cam_pos, cam_right, 6.0, 48.0),
            (0.0, 0.0)
        );
        assert_eq!(
            stereo_pan_gains(
                [5.0, 0.0, 0.0],
                [f32::INFINITY, 0.0, 0.0],
                cam_right,
                6.0,
                48.0
            ),
            (0.0, 0.0)
        );
        assert_eq!(
            stereo_pan_gains([5.0, 0.0, 0.0], cam_pos, [0.0, f32::NAN, 0.0], 6.0, 48.0),
            (0.0, 0.0)
        );
        // Zero right vector falls back to centered pan (atten, atten)
        let (zl, zr) = stereo_pan_gains([5.0, 0.0, 0.0], cam_pos, [0.0, 0.0, 0.0], 6.0, 48.0);
        assert!((zl - 1.0).abs() < 1e-5);
        assert!((zr - 1.0).abs() < 1e-5);
    }

    #[test]
    fn spatial_sources_pan_traffic_explosion_and_voice_and_keep_none_voice_centered() {
        let rms_lr = |buf: &[f32]| -> (f32, f32) {
            let mut sum_l = 0.0_f64;
            let mut sum_r = 0.0_f64;
            let frames = buf.len() / 2;
            for chunk in buf.as_chunks::<2>().0 {
                sum_l += f64::from(chunk[0]) * f64::from(chunk[0]);
                sum_r += f64::from(chunk[1]) * f64::from(chunk[1]);
            }
            (
                (sum_l / frames as f64).sqrt() as f32,
                (sum_r / frames as f64).sqrt() as f32,
            )
        };

        // 1. Traffic hard-left vs hard-right
        let mut bridge = GameplayAudioBridge::default();
        bridge.set_spatial_sources(SpatialAudioSources {
            listener_pos: [0.0, 0.0, 0.0],
            listener_right: [1.0, 0.0, 0.0],
            nearest_traffic_pos: Some([-5.0, 0.0, 0.0]),
            ..SpatialAudioSources::default()
        });
        let mut left_buf = vec![0.0_f32; 2048];
        assert_eq!(bridge.mix_music_into(&mut left_buf), 1024);
        let (ll, lr) = rms_lr(&left_buf);
        assert!(
            ll > 0.01 && lr < 1e-5,
            "expected hard-left traffic, got L={ll}, R={lr}"
        );

        // 2. Explosion boom hard-right
        let mut bridge_boom = GameplayAudioBridge::default();
        bridge_boom.set_spatial_sources(SpatialAudioSources {
            listener_pos: [0.0, 0.0, 0.0],
            listener_right: [1.0, 0.0, 0.0],
            ..SpatialAudioSources::default()
        });
        bridge_boom.trigger_explosion_boom(Some([10.0, 0.0, 0.0]));
        let mut boom_buf = vec![0.0_f32; 2048];
        assert_eq!(bridge_boom.mix_music_into(&mut boom_buf), 1024);
        let (bl, br) = rms_lr(&boom_buf);
        assert!(
            br > 0.05 && bl < 1e-5,
            "expected hard-right boom, got L={bl}, R={br}"
        );

        // 3. Voice with voice_pos == None stays centered; voice_pos on right pans right
        let mut bridge_voice = GameplayAudioBridge::default();
        bridge_voice.play_voice_pcm(vec![0.4, 0.4, 0.4, 0.4], 1.0);
        let mut centered_voice = vec![0.0_f32; 4];
        assert_eq!(bridge_voice.mix_music_into(&mut centered_voice), 2);
        assert!((centered_voice[0] - centered_voice[1]).abs() < 1e-6);
        assert!(centered_voice[0] > 0.3);

        bridge_voice.set_spatial_sources(SpatialAudioSources {
            listener_pos: [0.0, 0.0, 0.0],
            listener_right: [1.0, 0.0, 0.0],
            voice_pos: Some([3.0, 0.0, 0.0]),
            ..SpatialAudioSources::default()
        });
        bridge_voice.play_voice_pcm(vec![0.4, 0.4, 0.4, 0.4], 1.0);
        let mut right_voice = vec![0.0_f32; 4];
        assert_eq!(bridge_voice.mix_music_into(&mut right_voice), 2);
        assert_eq!(right_voice[0], 0.0);
        assert!(right_voice[1] > 0.4);
    }

    #[test]
    fn load_and_play_track_path_returns_false_for_missing_track_and_sync_uses_siren_gunshot_pos() {
        let fixture = TempAudioFixture::new("spatial-slots");
        fixture.write("Sounds/sirene1.wav", &make_sine_wav(22_050, 660.0, 200));
        fixture.write("Sounds/colt_l.wav", &make_sine_wav(22_050, 330.0, 120));

        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let mut session = MissionLoadSession::new(
            lhr_assets::Installation::open(&fixture.0).unwrap(),
            Pc24PrecisionState::default(),
        )
        .unwrap();
        let mut bridge = GameplayAudioBridge::default();

        assert!(!bridge
            .load_and_play_track_path(&installation, "sounds/music/city_music_01.ogg", 0.7, 5.0,)
            .unwrap());

        assert!(bridge
            .attach_owned_sound_from_installation(
                GameplayAudioSlot::Siren,
                session.audio(),
                &installation,
                SFX_SIREN_PATH,
            )
            .unwrap());
        assert!(bridge
            .attach_owned_sound_from_installation(
                GameplayAudioSlot::Gunshot,
                session.audio(),
                &installation,
                SFX_GUNSHOT_PATH,
            )
            .unwrap());

        bridge.set_spatial_sources(SpatialAudioSources {
            listener_pos: [0.0, 0.0, 0.0],
            listener_right: [1.0, 0.0, 0.0],
            siren_pos: Some([-12.0, 0.0, 0.0]),
            gunshot_pos: Some([15.0, 0.0, 0.0]),
            ..SpatialAudioSources::default()
        });
        bridge.set_siren(true);
        bridge.trigger_gunshot();

        let report = sync_gameplay_audio(
            &mut session,
            &mut bridge,
            &AudioCueInput {
                dt_s: 0.05,
                player_pos: [0.0, 0.0, 0.0],
                camera_pos: [0.0, 2.0, -5.0],
                camera_target: [0.0, 2.0, 0.0],
                ..AudioCueInput::default()
            },
        )
        .unwrap();
        assert!(report.siren_synced);
        assert!(report.gunshot_synced);

        release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn trigger_gunshot_for_item_differentiates_pitch_and_dedicated_weapon_samples() {
        // 1. Fallback pitch differentiation when only `colt_l.wav` is present.
        let fallback_fixture = TempAudioFixture::new("per-weapon-fallback");
        fallback_fixture.write("Sounds/colt_l.wav", &make_sine_wav(22_050, 320.0, 120));

        let installation = lhr_assets::Installation::open(&fallback_fixture.0).unwrap();
        let mut session = MissionLoadSession::new(
            lhr_assets::Installation::open(&fallback_fixture.0).unwrap(),
            Pc24PrecisionState::default(),
        )
        .unwrap();
        let mut bridge = GameplayAudioBridge::default();
        assert_eq!(
            bridge.attach_authentic_sounds_from_installation(session.audio(), &installation),
            1
        );
        assert!(bridge.has_slot(GameplayAudioSlot::Gunshot));
        assert!(!bridge.has_weapon_gunshot_slot(GAMEITEM_THOMPSON_1928));

        let expected_pitches = [
            (GAMEITEM_COLT_1911, 1.00_f32),
            (GAMEITEM_COLT_DETECTIVE, 1.06_f32),
            (GAMEITEM_THOMPSON_1928, 1.12_f32),
            (GAMEITEM_PUMP_SHOTGUN, 0.68_f32),
            (GAMEITEM_SAWED_OFF, 0.68_f32),
            (GAMEITEM_MOSIN_NAGANT, 0.78_f32),
            (GAMEITEM_SPRINGFIELD, 0.78_f32),
            (GAMEITEM_SW_MODEL_27, 0.85_f32),
            (GAMEITEM_BASEBALL_BAT, 1.25_f32),
            (999, 1.00_f32), // unknown item_id falls back cleanly without panicking
        ];
        for (item_id, expected_pitch) in expected_pitches {
            bridge.trigger_gunshot_for_item(item_id);
            let report =
                sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
            assert!(report.cues.gunshot_triggered);
            assert!(report.gunshot_synced);
            assert!(
                (report.cues.gunshot_pitch - expected_pitch).abs() < 1e-5,
                "item_id {item_id}: expected pitch {expected_pitch}, got {}",
                report.cues.gunshot_pitch
            );
            let gunshot_handle = bridge.gunshot_slot.as_ref().unwrap().handle;
            let live_freq = session.audio().sound(gunshot_handle).unwrap().frequency;
            assert!(
                (live_freq - expected_pitch).abs() < 1e-5,
                "item_id {item_id}: expected RuntimeAudio frequency {expected_pitch}, got {live_freq}"
            );
        }

        // Backwards-compatible `trigger_gunshot()` delegates to Colt 1911 (1.0x pitch).
        bridge.trigger_gunshot();
        let colt_report =
            sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
        assert!(colt_report.cues.gunshot_triggered);
        assert!((colt_report.cues.gunshot_pitch - 1.0).abs() < 1e-5);

        release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
        assert_eq!(bridge.owned_sound_count(), 0);
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );

        // 2. Dedicated retail WAV pool when per-weapon WAVs exist in the archive.
        let pool_fixture = TempAudioFixture::new("per-weapon-pool");
        pool_fixture.write("Sounds/colt_l.wav", &make_sine_wav(22_050, 320.0, 100));
        pool_fixture.write("Sounds/tommy_1.wav", &make_sine_wav(22_050, 440.0, 100));
        pool_fixture.write("Sounds/shotgun1.wav", &make_sine_wav(22_050, 160.0, 100));
        pool_fixture.write("Sounds/mosin.wav", &make_sine_wav(22_050, 220.0, 100));
        pool_fixture.write("Sounds/magnum.wav", &make_sine_wav(22_050, 260.0, 100));
        pool_fixture.write("Sounds/melee.wav", &make_sine_wav(22_050, 520.0, 100));

        let pool_inst = lhr_assets::Installation::open(&pool_fixture.0).unwrap();
        let mut pool_session = MissionLoadSession::new(
            lhr_assets::Installation::open(&pool_fixture.0).unwrap(),
            Pc24PrecisionState::default(),
        )
        .unwrap();
        let mut pool_bridge = GameplayAudioBridge::default();
        assert_eq!(
            pool_bridge.attach_authentic_sounds_from_installation(pool_session.audio(), &pool_inst),
            6
        );
        assert!(pool_bridge.has_weapon_gunshot_slot(GAMEITEM_THOMPSON_1928));
        assert!(pool_bridge.has_weapon_gunshot_slot(GAMEITEM_PUMP_SHOTGUN));
        assert!(pool_bridge.has_weapon_gunshot_slot(GAMEITEM_MOSIN_NAGANT));
        assert!(pool_bridge.has_weapon_gunshot_slot(GAMEITEM_SW_MODEL_27));
        assert!(pool_bridge.has_weapon_gunshot_slot(GAMEITEM_BASEBALL_BAT));

        for item_id in [
            GAMEITEM_COLT_1911,
            GAMEITEM_THOMPSON_1928,
            GAMEITEM_PUMP_SHOTGUN,
            GAMEITEM_MOSIN_NAGANT,
            GAMEITEM_SW_MODEL_27,
            GAMEITEM_BASEBALL_BAT,
        ] {
            pool_bridge.trigger_gunshot_for_item(item_id);
            let report = sync_gameplay_audio(
                &mut pool_session,
                &mut pool_bridge,
                &AudioCueInput::default(),
            )
            .unwrap();
            assert!(report.cues.gunshot_triggered);
            assert!(report.gunshot_synced);
            assert!(
                (report.cues.gunshot_pitch - 1.0).abs() < 1e-5,
                "dedicated WAV for item_id {item_id} should play at native 1.0 pitch"
            );
        }

        release_gameplay_audio_bridge(&mut pool_session, &mut pool_bridge).unwrap();
        assert_eq!(pool_bridge.owned_sound_count(), 0);
        assert_eq!(
            pool_session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn trigger_reload_and_car_crash_clamp_gain_and_release_cleanly() {
        let selected = select_authentic_gameplay_sound_paths_from_catalog(&[
            "sounds/c_reload.wav".into(),
            "sounds/c1_1.wav".into(),
            "sounds/c2_1.wav".into(),
        ]);
        assert_eq!(
            selected.path_for(GameplayAudioSlot::Reload),
            Some("sounds/c_reload.wav")
        );
        assert_eq!(
            selected.path_for(GameplayAudioSlot::CarCrash),
            Some("sounds/c1_1.wav")
        );

        let fallback_selected = select_authentic_gameplay_sound_paths_from_catalog(&[
            "sounds/colt_r.wav".into(),
            "sounds/crash1.wav".into(),
        ]);
        assert_eq!(
            fallback_selected.path_for(GameplayAudioSlot::Reload),
            Some("sounds/colt_r.wav")
        );
        assert_eq!(
            fallback_selected.path_for(GameplayAudioSlot::CarCrash),
            Some("sounds/crash1.wav")
        );

        let fixture = TempAudioFixture::new("reload-and-crash");
        fixture.write("Sounds/c_reload.wav", &make_sine_wav(22_050, 480.0, 120));
        fixture.write("Sounds/c1_1.wav", &make_sine_wav(22_050, 140.0, 180));

        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let mut session = MissionLoadSession::new(
            lhr_assets::Installation::open(&fixture.0).unwrap(),
            Pc24PrecisionState::default(),
        )
        .unwrap();
        let mut bridge = GameplayAudioBridge::default();
        bridge.set_volume_levels(0.75, 1.0);
        assert_eq!(
            bridge.attach_authentic_sounds_from_installation(session.audio(), &installation),
            2
        );
        assert!(bridge.has_slot(GameplayAudioSlot::Reload));
        assert!(bridge.has_slot(GameplayAudioSlot::CarCrash));

        // Idle frame: neither triggers.
        let idle =
            sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
        assert!(!idle.cues.reload_triggered);
        assert!(!idle.reload_synced);
        assert!(!idle.cues.car_crash_triggered);
        assert!(!idle.car_crash_synced);

        // Reload trigger fires once and clears.
        bridge.trigger_reload();
        let reload_rep =
            sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
        assert!(reload_rep.cues.reload_triggered);
        assert!(reload_rep.cues.reload_gain.is_finite() && reload_rep.cues.reload_gain > 0.5);
        assert!(reload_rep.reload_synced);

        let after_reload =
            sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
        assert!(!after_reload.cues.reload_triggered);
        assert!(!after_reload.reload_synced);

        // Car crash intensity clamping: low/NaN -> 0.2, mid -> 0.6, high/Inf -> 1.0.
        let cases = [
            (-5.0_f32, 0.2_f32),
            (0.05_f32, 0.2_f32),
            (f32::NAN, 0.2_f32),
            (0.6_f32, 0.6_f32),
            (3.5_f32, 1.0_f32),
            (f32::INFINITY, 0.2_f32),
        ];
        for (raw_intensity, expected_gain) in cases {
            bridge.trigger_car_crash(raw_intensity);
            let crash_rep =
                sync_gameplay_audio(&mut session, &mut bridge, &AudioCueInput::default()).unwrap();
            assert!(crash_rep.cues.car_crash_triggered);
            assert!(crash_rep.car_crash_synced);
            assert!(crash_rep.cues.car_crash_gain.is_finite());
            assert!(
                (crash_rep.cues.car_crash_gain - expected_gain).abs() < 1e-5,
                "raw intensity {raw_intensity}: expected gain {expected_gain}, got {}",
                crash_rep.cues.car_crash_gain
            );
        }

        release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
        assert_eq!(bridge.owned_sound_count(), 0);
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn manual_transmission_holds_selected_gear_and_shifts_on_delta() {
        let mut params = VehicleDriveParams::bolt_taxi_defaults();
        params.max_gear = 4;
        let mut state = VehicleDriveState::new(&params);
        let dt = 1.0 / 60.0;

        let default_input = VehicleDriveInput::default();
        assert!(!default_input.manual_transmission);
        assert_eq!(default_input.manual_shift_delta, 0);

        // 1. In Neutral (gear 0) with manual_transmission=true, pressing brake or throttle
        //    must NOT auto-shift into 1st or Reverse.
        for _ in 0..30 {
            let out = step_vehicle_drive_with_input(
                &mut state,
                &params,
                VehicleDriveInput {
                    throttle: 1.0,
                    manual_transmission: true,
                    ..VehicleDriveInput::default()
                },
                dt,
            );
            assert_eq!(out.gear, 0);
            assert!(!out.just_shifted);
            assert!(out.speed_mps.abs() < 1e-4);
        }
        assert!(state.rpm > params.idle_rpm + 500.0);

        for _ in 0..30 {
            let out = step_vehicle_drive_with_input(
                &mut state,
                &params,
                VehicleDriveInput {
                    brake: 1.0,
                    manual_transmission: true,
                    ..VehicleDriveInput::default()
                },
                dt,
            );
            assert_eq!(out.gear, 0);
            assert!(!out.just_shifted);
            assert!(
                out.speed_mps >= -1e-4,
                "manual neutral must not drive backward on brake"
            );
        }

        // 2. Shift up into 1st gear -> emits just_shifted=true.
        let shift_1 = step_vehicle_drive_with_input(
            &mut state,
            &params,
            VehicleDriveInput {
                throttle: 1.0,
                manual_transmission: true,
                manual_shift_delta: 1,
                ..VehicleDriveInput::default()
            },
            dt,
        );
        assert_eq!(shift_1.gear, 1);
        assert!(shift_1.just_shifted);

        // 3. Hold full throttle in 1st gear for 8 seconds -> must hold 1st (no auto-upshift),
        //    cap speed at 1st gear's speed band, and rev RPM up to redline.
        let gear1_cap_mps =
            (params.redline_rpm / 60.0) * params.wheel_circumference_m() / params.gear_ratio(1);
        let mut last = shift_1;
        for _ in 0..(8 * 60) {
            last = step_vehicle_drive_with_input(
                &mut state,
                &params,
                VehicleDriveInput {
                    throttle: 1.0,
                    manual_transmission: true,
                    ..VehicleDriveInput::default()
                },
                dt,
            );
            assert_eq!(last.gear, 1, "manual transmission must not auto-upshift");
            assert!(!last.just_shifted);
        }
        assert!(
            last.speed_mps > gear1_cap_mps * 0.90 && last.speed_mps <= gear1_cap_mps + 0.05,
            "1st gear speed should saturate near {gear1_cap_mps:.2} m/s, got {:.2}",
            last.speed_mps
        );
        assert!(
            last.rpm > params.redline_rpm * 0.92,
            "1st gear should rev near redline {}, got {}",
            params.redline_rpm,
            last.rpm
        );

        // 4. Manual upshift 1 -> 2 -> 3 -> 4 (and clamp at 4th).
        for expected_gear in 2..=4 {
            let shifted = step_vehicle_drive_with_input(
                &mut state,
                &params,
                VehicleDriveInput {
                    throttle: 1.0,
                    manual_transmission: true,
                    manual_shift_delta: 1,
                    ..VehicleDriveInput::default()
                },
                dt,
            );
            assert_eq!(shifted.gear, expected_gear);
            assert!(shifted.just_shifted);
        }
        let clamped_top = step_vehicle_drive_with_input(
            &mut state,
            &params,
            VehicleDriveInput {
                throttle: 1.0,
                manual_transmission: true,
                manual_shift_delta: 1,
                ..VehicleDriveInput::default()
            },
            dt,
        );
        assert_eq!(clamped_top.gear, 4);
        assert!(!clamped_top.just_shifted);

        // Speed climbs well past 1st gear's speed band in higher gear.
        let mut high_speed = clamped_top;
        for _ in 0..(4 * 60) {
            high_speed = step_vehicle_drive_with_input(
                &mut state,
                &params,
                VehicleDriveInput {
                    throttle: 1.0,
                    manual_transmission: true,
                    ..VehicleDriveInput::default()
                },
                dt,
            );
            assert_eq!(high_speed.gear, 4);
        }
        assert!(high_speed.speed_mps > gear1_cap_mps + 2.0);

        // 5. Brake to standstill in 4th -> must still hold 4th (no auto-downshift or auto-reverse).
        let mut stopped = high_speed;
        for _ in 0..(4 * 60) {
            stopped = step_vehicle_drive_with_input(
                &mut state,
                &params,
                VehicleDriveInput {
                    brake: 1.0,
                    manual_transmission: true,
                    ..VehicleDriveInput::default()
                },
                dt,
            );
            assert_eq!(stopped.gear, 4);
        }
        assert!(stopped.speed_mps.abs() < 0.05);

        // 6. Manual downshift 4 -> 3 -> 2 -> 1 -> 0 -> -1 (Reverse) and clamp at -1.
        for expected_gear in [3, 2, 1, 0, -1] {
            let shifted = step_vehicle_drive_with_input(
                &mut state,
                &params,
                VehicleDriveInput {
                    manual_transmission: true,
                    manual_shift_delta: -1,
                    ..VehicleDriveInput::default()
                },
                dt,
            );
            assert_eq!(shifted.gear, expected_gear);
            assert!(shifted.just_shifted);
        }
        let clamped_rev = step_vehicle_drive_with_input(
            &mut state,
            &params,
            VehicleDriveInput {
                manual_transmission: true,
                manual_shift_delta: -1,
                ..VehicleDriveInput::default()
            },
            dt,
        );
        assert_eq!(clamped_rev.gear, -1);
        assert!(!clamped_rev.just_shifted);

        // 7. In Reverse (-1), throttle drives backward.
        let mut rev = clamped_rev;
        for _ in 0..90 {
            rev = step_vehicle_drive_with_input(
                &mut state,
                &params,
                VehicleDriveInput {
                    throttle: 1.0,
                    manual_transmission: true,
                    ..VehicleDriveInput::default()
                },
                dt,
            );
            assert_eq!(rev.gear, -1);
        }
        assert!(
            rev.speed_mps < -2.0,
            "Reverse gear with throttle must drive backward, got {}",
            rev.speed_mps
        );
    }

    #[test]
    fn fuel_empty_stalls_engine_blocks_acceleration_and_preserves_coasting_and_braking() {
        let params = VehicleDriveParams::bolt_taxi_defaults();
        let mut state = VehicleDriveState::new(&params);
        let dt = 1.0 / 60.0;

        // Default input keeps fuel_empty = false.
        assert!(!VehicleDriveInput::default().fuel_empty);

        // 1. Stationary car with empty fuel must NOT accelerate under full forward throttle or reverse.
        for _ in 0..90 {
            let out = step_vehicle_drive_with_input(
                &mut state,
                &params,
                VehicleDriveInput {
                    throttle: 1.0,
                    fuel_empty: true,
                    ..VehicleDriveInput::default()
                },
                dt,
            );
            assert_eq!(out.speed_mps, 0.0, "empty fuel must not accelerate forward");
            assert_eq!(out.rpm, 0.0, "empty fuel must stall engine RPM to 0.0");
            assert_eq!(out.rpm_norm, 0.0);
            assert_eq!(out.engine_load, 0.0);
            assert_eq!(out.applied_throttle, 0.0);
        }
        for _ in 0..45 {
            let out = step_vehicle_drive_with_input(
                &mut state,
                &params,
                VehicleDriveInput {
                    brake: 1.0,
                    fuel_empty: true,
                    ..VehicleDriveInput::default()
                },
                dt,
            );
            assert_eq!(out.speed_mps, 0.0, "empty fuel must not drive in reverse");
            assert_eq!(out.rpm, 0.0);
        }

        // 2. Moving car that runs out of fuel coasts cleanly without accelerating, and brakes faster when braking.
        let mut coast_state = VehicleDriveState::new(&params);
        coast_state.speed_mps = 12.0;
        coast_state.gear = 2;
        let mut brake_state = coast_state.clone();

        for _ in 0..30 {
            let coast = step_vehicle_drive_with_input(
                &mut coast_state,
                &params,
                VehicleDriveInput {
                    throttle: 1.0,
                    fuel_empty: true,
                    ..VehicleDriveInput::default()
                },
                dt,
            );
            assert_eq!(coast.rpm, 0.0);
            assert_eq!(coast.applied_throttle, 0.0);

            let braked = step_vehicle_drive_with_input(
                &mut brake_state,
                &params,
                VehicleDriveInput {
                    brake: 1.0,
                    fuel_empty: true,
                    ..VehicleDriveInput::default()
                },
                dt,
            );
            assert_eq!(braked.rpm, 0.0);
        }
        assert!(
            coast_state.speed_mps < 12.0 && coast_state.speed_mps > 9.0,
            "coasting car should slow gently via drag, got {}",
            coast_state.speed_mps
        );
        assert!(
            brake_state.speed_mps < coast_state.speed_mps - 3.0,
            "service braking must remain effective with empty fuel (brake={}, coast={})",
            brake_state.speed_mps,
            coast_state.speed_mps
        );

        // 3. Once refueled (fuel_empty: false), engine restarts cleanly and accelerates under throttle.
        let mut refueled_out = VehicleDriveStepOutput::default();
        for _ in 0..90 {
            refueled_out = step_vehicle_drive_with_input(
                &mut state,
                &params,
                VehicleDriveInput {
                    throttle: 1.0,
                    fuel_empty: false,
                    ..VehicleDriveInput::default()
                },
                dt,
            );
        }
        assert!(
            refueled_out.speed_mps > 3.0,
            "refueled car must accelerate normally, got {}",
            refueled_out.speed_mps
        );
        assert!(refueled_out.rpm >= params.idle_rpm);
    }

    #[test]
    fn vehicle_sound_bank_resolution_dynamic_switch_and_driving_layers_are_leak_free() {
        assert_eq!(
            VehicleSoundClass::from_model_name("fordt_for.4ds"),
            VehicleSoundClass::BoltModelT
        );
        assert_eq!(
            VehicleSoundClass::from_model_name("bolt_ace"),
            VehicleSoundClass::BoltModelT
        );
        assert_eq!(
            VehicleSoundClass::from_model_name("taxi"),
            VehicleSoundClass::SchubertSix
        );
        assert_eq!(
            VehicleSoundClass::from_model_name("schubert_six"),
            VehicleSoundClass::SchubertSix
        );
        assert_eq!(
            VehicleSoundClass::from_model_name("lassiter_v16"),
            VehicleSoundClass::LassiterV16
        );
        assert_eq!(
            VehicleSoundClass::from_model_name("thor_810"),
            VehicleSoundClass::Thor810
        );
        assert_eq!(
            VehicleSoundClass::from_model_name("silver_fletcher"),
            VehicleSoundClass::SilverFletcher
        );
        assert_eq!(
            VehicleSoundClass::from_model_name("celeste_marque"),
            VehicleSoundClass::CelesteMarque
        );
        assert_eq!(
            VehicleSoundClass::from_model_name("brubaker"),
            VehicleSoundClass::RaceCar
        );
        assert_eq!(
            VehicleSoundClass::from_model_name("trautenberg"),
            VehicleSoundClass::RaceCar
        );
        assert_eq!(
            VehicleSoundClass::from_model_name("car00"),
            VehicleSoundClass::RaceCar
        );
        assert_eq!(
            VehicleSoundClass::from_model_name("boltc"),
            VehicleSoundClass::Truck
        );
        assert_eq!(
            VehicleSoundClass::from_model_name("truck"),
            VehicleSoundClass::Truck
        );
        assert_eq!(
            VehicleSoundClass::from_model_name("bus"),
            VehicleSoundClass::Bus
        );
        assert_eq!(
            VehicleSoundClass::from_model_name("police"),
            VehicleSoundClass::Police
        );

        let catalog: Vec<String> = [
            "sounds/fordt_0.wav",
            "sounds/fordt_x.wav",
            "sounds/fordt_on.wav",
            "sounds/cad_0.wav",
            "sounds/cad_2.wav",
            "sounds/cad_x.wav",
            "sounds/cad_on.wav",
            "sounds/truck_0.wav",
            "sounds/truck_r.wav",
            "sounds/revers1.wav",
            "sounds/air1.1.wav",
            "sounds/pneu.wav",
            "sounds/pneu_race.wav",
            "sounds/pneu_punc.wav",
        ]
        .into_iter()
        .map(String::from)
        .collect();

        let lassiter = resolve_vehicle_sound_bank_from_catalog("lassiter_v16", &catalog);
        assert_eq!(lassiter.class, VehicleSoundClass::LassiterV16);
        assert_eq!(lassiter.idle.as_deref(), Some("sounds/cad_0.wav"));
        assert_eq!(lassiter.accel.as_deref(), Some("sounds/cad_2.wav"));
        assert_eq!(lassiter.decel.as_deref(), Some("sounds/cad_x.wav"));
        assert_eq!(lassiter.reverse.as_deref(), Some("sounds/revers1.wav"));
        assert_eq!(lassiter.wind_road.as_deref(), Some("sounds/air1.1.wav"));
        assert_eq!(
            lassiter.tire_puncture.as_deref(),
            Some("sounds/pneu_punc.wav")
        );
        assert_eq!(lassiter.ignition.as_deref(), Some("sounds/cad_on.wav"));

        let truck = resolve_vehicle_sound_bank_from_catalog("boltc", &catalog);
        assert_eq!(truck.idle.as_deref(), Some("sounds/truck_0.wav"));
        assert_eq!(truck.reverse.as_deref(), Some("sounds/truck_r.wav"));

        // Missing model-specific WAV falls back safely to `fordt_0.wav`.
        let fallback = resolve_vehicle_sound_bank_from_catalog("celeste_marque", &catalog);
        assert_eq!(fallback.class, VehicleSoundClass::CelesteMarque);
        assert_eq!(fallback.idle.as_deref(), Some("sounds/fordt_0.wav"));

        // Dynamic `set_player_vehicle_model` swaps active `RuntimeAudio` engine WAV cleanly with 0 leaks.
        let fixture = TempAudioFixture::new("per-vehicle-bank");
        fixture.write("Sounds/fordt_0.wav", &make_sine_wav(22_050, 90.0, 120));
        fixture.write("Sounds/cad_0.wav", &make_sine_wav(22_050, 130.0, 120));
        fixture.write("Sounds/cad_x.wav", &make_sine_wav(22_050, 75.0, 120));
        fixture.write("Sounds/revers1.wav", &make_sine_wav(22_050, 520.0, 120));
        fixture.write("Sounds/air1.1.wav", &make_sine_wav(22_050, 310.0, 120));
        fixture.write("Sounds/pneu_punc.wav", &make_sine_wav(22_050, 60.0, 120));

        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let mut session = MissionLoadSession::new(
            lhr_assets::Installation::open(&fixture.0).unwrap(),
            Pc24PrecisionState::default(),
        )
        .unwrap();
        let mut bridge = GameplayAudioBridge::default();
        bridge.set_volume_levels(0.0, 1.0);
        assert!(
            bridge.attach_authentic_sounds_from_installation(session.audio(), &installation) >= 2
        );
        let initial_owned = bridge.owned_sound_count();
        let initial_handle = bridge.engine_slot.as_ref().unwrap().handle;
        assert_eq!(
            session
                .audio()
                .sound(initial_handle)
                .unwrap()
                .source
                .unwrap()
                .name,
            "sounds/fordt_0.wav"
        );

        bridge.set_player_vehicle_model("lassiter_v16");
        assert_eq!(
            bridge.player_vehicle_sound_class(),
            VehicleSoundClass::LassiterV16
        );
        let _ = sync_gameplay_audio(
            &mut session,
            &mut bridge,
            &AudioCueInput {
                dt_s: 0.1,
                in_car: true,
                engine_running: true,
                car_speed_mps: 20.0,
                car_gear: -1,
                engine_load: 0.05,
                ..AudioCueInput::default()
            },
        )
        .unwrap();
        // Swapped to Lassiter V16 (`cad_0.wav`) without leaking any owned sound handle!
        assert_eq!(bridge.owned_sound_count(), initial_owned);
        let swapped_handle = bridge.engine_slot.as_ref().unwrap().handle;
        assert_eq!(
            session
                .audio()
                .sound(swapped_handle)
                .unwrap()
                .source
                .unwrap()
                .name,
            "sounds/cad_0.wav"
        );
        // Wind/road, off-throttle decel, and reverse whine driving layers all mix cleanly.
        assert!(bridge.driving_wind_gain() > 0.0);
        assert!(bridge.driving_decel_gain() > 0.0);
        assert!(bridge.driving_reverse_gain() > 0.0);
        let mut driving_pcm = vec![0.0_f32; 512];
        assert_eq!(bridge.mix_music_into(&mut driving_pcm), 256);
        assert!(driving_pcm.iter().map(|s| s * s).sum::<f32>() > 1e-4);

        release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
        session.discard_terminal().unwrap();
    }

    #[test]
    fn footstep_surface_material_mapping_and_surface_wav_pools_work_with_fallback() {
        assert_eq!(FootstepSurface::default(), FootstepSurface::AsphaltConcrete);
        assert_eq!(
            FootstepSurface::from_material_name("asphalt_road"),
            FootstepSurface::AsphaltConcrete
        );
        assert_eq!(
            FootstepSurface::from_material_name("beton_chodnik"),
            FootstepSurface::AsphaltConcrete
        );
        assert_eq!(
            FootstepSurface::from_material_name("grass_park"),
            FootstepSurface::GrassDirt
        );
        assert_eq!(
            FootstepSurface::from_material_name("hlina_cesta"),
            FootstepSurface::GrassDirt
        );
        assert_eq!(
            FootstepSurface::from_material_name("trava01"),
            FootstepSurface::GrassDirt
        );
        assert_eq!(
            FootstepSurface::from_material_name("wood_plank"),
            FootstepSurface::Wood
        );
        assert_eq!(
            FootstepSurface::from_material_name("drevo_molo"),
            FootstepSurface::Wood
        );
        assert_eq!(
            FootstepSurface::from_material_name("metal_grate"),
            FootstepSurface::Metal
        );
        assert_eq!(
            FootstepSurface::from_material_name("plech_strecha"),
            FootstepSurface::Metal
        );
        assert_eq!(
            FootstepSurface::from_material_name("iron_bridge"),
            FootstepSurface::Metal
        );
        assert_eq!(
            FootstepSurface::from_material_name("water_puddle"),
            FootstepSurface::Water
        );
        assert_eq!(
            FootstepSurface::from_material_name("voda_reka"),
            FootstepSurface::Water
        );
        assert_eq!(
            FootstepSurface::from_material_name("unknown_xyz"),
            FootstepSurface::AsphaltConcrete
        );

        let fixture = TempAudioFixture::new("surface-footsteps");
        fixture.write("Sounds/c_conc1_1.wav", &make_sine_wav(22_050, 200.0, 80));
        fixture.write("Sounds/c_grass1.wav", &make_sine_wav(22_050, 260.0, 80));
        fixture.write("Sounds/c_wood1_1.wav", &make_sine_wav(22_050, 320.0, 80));
        fixture.write("Sounds/c_metal1_1.wav", &make_sine_wav(22_050, 540.0, 80));
        fixture.write("Sounds/c_voda1.wav", &make_sine_wav(22_050, 410.0, 80));

        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let mut session = MissionLoadSession::new(
            lhr_assets::Installation::open(&fixture.0).unwrap(),
            Pc24PrecisionState::default(),
        )
        .unwrap();
        let mut bridge = GameplayAudioBridge::default();
        assert_eq!(
            bridge.attach_authentic_sounds_from_installation(session.audio(), &installation),
            5
        );
        for surface in FootstepSurface::ALL {
            assert!(
                bridge.has_footstep_surface_slot(surface),
                "missing {surface:?}"
            );
            bridge.set_footstep_surface(surface);
            assert_eq!(bridge.footstep_surface(), surface);
            let mut triggered = false;
            for _ in 0..20 {
                let rep = sync_gameplay_audio(
                    &mut session,
                    &mut bridge,
                    &AudioCueInput {
                        dt_s: 0.05,
                        in_car: false,
                        on_foot_speed_mps: 3.0,
                        ..AudioCueInput::default()
                    },
                )
                .unwrap();
                if rep.footstep_synced {
                    triggered = true;
                    break;
                }
            }
            assert!(triggered, "footstep failed to sync for {surface:?}");
        }

        release_gameplay_audio_bridge(&mut session, &mut bridge).unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
        session.discard_terminal().unwrap();
    }

    #[test]
    fn ambient_wav_bank_replaces_procedural_synth_when_archive_wavs_exist() {
        let fixture = TempAudioFixture::new("ambient-wavs");
        // Distinct DC-biased / high-amplitude waveforms so we can verify real WAV playback.
        fixture.write(
            "Sounds/forda_npc.wav",
            &make_pcm16_wav(44_100, &[20_000; 256]),
        );
        fixture.write("Sounds/tram1.wav", &make_pcm16_wav(44_100, &[-20_000; 256]));
        fixture.write("Sounds/m_bell1.wav", &make_sine_wav(44_100, 880.0, 60));
        fixture.write(
            "Sounds/fordv8_npc.wav",
            &make_pcm16_wav(44_100, &[18_000; 256]),
        );
        fixture.write("Sounds/sirene1.wav", &make_sine_wav(44_100, 740.0, 60));
        fixture.write("Sounds/expl1.wav", &make_pcm16_wav(44_100, &[24_000; 128]));

        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let mut bridge = GameplayAudioBridge::default();
        bridge.set_volume_levels(0.0, 1.0);
        assert_eq!(
            bridge.load_ambient_wav_bank_from_installation(&installation),
            6
        );
        assert!(bridge.has_ambient_wav_traffic());
        assert!(bridge.has_ambient_wav_tram());
        assert!(bridge.has_ambient_wav_pursuer());
        assert!(bridge.has_ambient_wav_explosion());

        // Real traffic WAV is positive DC; verify hard-left panning uses it.
        bridge.set_spatial_sources(SpatialAudioSources {
            listener_pos: [0.0; 3],
            listener_right: [1.0, 0.0, 0.0],
            nearest_traffic_pos: Some([-4.0, 0.0, 0.0]),
            ..SpatialAudioSources::default()
        });
        let mut out = vec![0.0_f32; 64];
        assert_eq!(bridge.mix_music_into(&mut out), 32);
        assert!(
            out[0] > 0.15 && out[1] == 0.0,
            "expected real positive traffic WAV on L, got {:?}",
            &out[..4]
        );

        // Real explosion WAV plays one-shot and expires cleanly after its exact length.
        let mut expl_bridge = GameplayAudioBridge::default();
        expl_bridge.set_volume_levels(0.0, 1.0);
        expl_bridge.load_ambient_wav_bank_from_installation(&installation);
        expl_bridge.trigger_explosion_boom(None);
        let mut expl_out = vec![0.0_f32; 300];
        let mixed = expl_bridge.mix_music_into(&mut expl_out);
        assert_eq!(mixed, 128);
        assert!(
            expl_out[0] > 0.4,
            "expected real explosion WAV blast, got {}",
            expl_out[0]
        );
    }

    #[test]
    fn four_channel_spatial_voice_pool_pans_concurrencies_ducks_music_and_caps_at_four() {
        let mut bridge = GameplayAudioBridge::default();
        bridge.set_volume_levels(1.0, 1.0);
        bridge.set_listener_pose([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        bridge.set_music_pcm(vec![0.4, 0.4], 1.0);

        // Queue 2 concurrent spatial voices: hard-left (-3, 0, 0) + hard-right (+3, 0, 0)
        // plus a centered narration voice (`None`) and a distant front voice (0, 0, 12).
        bridge.play_spatial_voice(vec![0.3, 0.3, 0.3, 0.3], Some([-3.0, 0.0, 0.0]));
        bridge.play_spatial_voice(vec![0.2, 0.2, 0.2, 0.2], Some([3.0, 0.0, 0.0]));
        bridge.play_spatial_voice(vec![0.1, 0.1], None);
        bridge.play_spatial_voice(vec![0.2, 0.2, 0.2, 0.2], Some([0.0, 0.0, 12.0]));
        assert_eq!(bridge.active_voice_count(), MAX_SPATIAL_VOICE_CHANNELS);
        assert!(bridge.has_voice());

        // Adding a 5th voice evicts the oldest so pool stays capped at 4.
        let mut cap_bridge = bridge.clone();
        cap_bridge.play_spatial_voice(vec![0.05, 0.05], None);
        assert_eq!(cap_bridge.active_voice_count(), MAX_SPATIAL_VOICE_CHANNELS);

        // Mix 3 stereo frames on `bridge`:
        // Frame 0: all 4 voices active + music ducked to 0.45 (0.18).
        //   Left voice (0.3 * SQRT_2) goes only to L; Right voice (0.2 * SQRT_2) goes only to R -> L > R!
        // Frame 1: centered narration finished, left/right/front still active -> still ducked!
        // Frame 2: all voices finished -> music returns unducked (0.4, 0.4)!
        let mut out = vec![0.0_f32; 6];
        assert_eq!(bridge.mix_music_into(&mut out), 3);
        assert!(!bridge.has_voice());
        assert_eq!(bridge.active_voice_count(), 0);
        assert!(
            out[0] > out[1] + 0.10,
            "stronger left voice should exceed right voice on frame 0: L={}, R={}",
            out[0],
            out[1]
        );
        assert!(
            out[2] > out[3] + 0.10,
            "left voice should still exceed right voice on frame 1: L={}, R={}",
            out[2],
            out[3]
        );
        // Unducked music on frame 2 once all 4 spatial voices complete.
        assert!((out[4] - 0.4).abs() < 1e-5, "got {}", out[4]);
        assert!((out[5] - 0.4).abs() < 1e-5, "got {}", out[5]);
    }

    #[test]
    fn six_dof_uphill_slowdown_and_downhill_neutral_roll() {
        let params = VehicleDriveParams::bolt_taxi_defaults();
        let dt = 1.0 / 60.0;

        // 1. Uphill (`slope_sin = +0.22`) noticeably slows acceleration compared to flat road.
        let mut flat_state = VehicleDriveState::new(&params);
        let mut uphill_state = VehicleDriveState::new(&params);
        let full_throttle = VehicleDriveInput {
            throttle: 1.0,
            ..VehicleDriveInput::default()
        };
        let uphill_env = VehicleDrive6DofInput {
            slope_sin: 0.22,
            ..VehicleDrive6DofInput::default()
        };
        for _ in 0..(4 * 60) {
            step_vehicle_drive_6dof(
                &mut flat_state,
                &params,
                full_throttle,
                VehicleDrive6DofInput::default(),
                dt,
            );
            step_vehicle_drive_6dof(&mut uphill_state, &params, full_throttle, uphill_env, dt);
        }
        assert!(
            uphill_state.speed_mps < flat_state.speed_mps - 3.0,
            "steep uphill must slow car significantly: uphill={}, flat={}",
            uphill_state.speed_mps,
            flat_state.speed_mps
        );

        // 2. Neutral unbraked car on a downhill (`slope_sin = -0.20`) rolls forward smoothly.
        let mut neutral_downhill = VehicleDriveState::new(&params);
        assert_eq!(neutral_downhill.gear, 0);
        let coast_input = VehicleDriveInput::default();
        let downhill_env = VehicleDrive6DofInput {
            slope_sin: -0.20,
            ..VehicleDrive6DofInput::default()
        };
        for _ in 0..(2 * 60) {
            step_vehicle_drive_6dof(
                &mut neutral_downhill,
                &params,
                coast_input,
                downhill_env,
                dt,
            );
        }
        assert!(
            neutral_downhill.speed_mps > 2.5,
            "neutral unbraked car should roll forward downhill, got {}",
            neutral_downhill.speed_mps
        );

        // 3. Neutral unbraked car on an uphill (`slope_sin = +0.20`) rolls backward downhill.
        let mut neutral_uphill = VehicleDriveState::new(&params);
        for _ in 0..(2 * 60) {
            step_vehicle_drive_6dof(&mut neutral_uphill, &params, coast_input, uphill_env, dt);
        }
        assert!(
            neutral_uphill.speed_mps < -2.5,
            "neutral unbraked car on uphill should roll backward, got {}",
            neutral_uphill.speed_mps
        );

        // 4. Holding handbrake keeps a car parked stationary on a steep slope.
        let mut parked = VehicleDriveState::new(&params);
        let handbrake_input = VehicleDriveInput {
            handbrake: true,
            ..VehicleDriveInput::default()
        };
        for _ in 0..60 {
            step_vehicle_drive_6dof(&mut parked, &params, handbrake_input, downhill_env, dt);
        }
        assert!(
            parked.speed_mps.abs() < 0.05,
            "handbrake must hold car stationary on slope, got {}",
            parked.speed_mps
        );
    }

    #[test]
    fn six_dof_airborne_freefall_and_touchdown_landing_impact() {
        let params = VehicleDriveParams::bolt_taxi_defaults();
        let mut state = VehicleDriveState::new(&params);
        state.gear = 2;
        state.speed_mps = 16.0;
        state.current_y = 4.0; // 4.0 m crest/bridge drop above ground_y = 0.0

        let dt = 1.0 / 60.0;
        let input = VehicleDriveInput {
            throttle: 0.5,
            ..VehicleDriveInput::default()
        };
        let env = VehicleDrive6DofInput {
            ground_y: Some(0.0),
            ..VehicleDrive6DofInput::default()
        };

        let mut was_airborne = false;
        let mut airborne_frames = 0u32;
        let mut touchdown_impact = 0.0_f32;
        for _ in 0..120 {
            let out = step_vehicle_drive_6dof(&mut state, &params, input, env, dt);
            if out.airborne {
                was_airborne = true;
                airborne_frames += 1;
                assert_eq!(out.landing_impact_mps, 0.0);
                assert_eq!(
                    out.applied_throttle, 0.0,
                    "airborne car must not apply tire drive force"
                );
            } else if was_airborne && touchdown_impact == 0.0 {
                touchdown_impact = out.landing_impact_mps;
                assert!((out.current_y - 0.0).abs() < 1e-4);
                break;
            }
        }
        assert!(was_airborne, "car 4 m above ground_y must launch airborne");
        assert!(
            (45..=65).contains(&airborne_frames),
            "4 m drop under 9.81 m/s^2 takes ~0.90s (~54 frames), got {airborne_frames}"
        );
        // Expected impact velocity: sqrt(2 * 9.81 * 4.0) ≈ 8.86 m/s.
        assert!(
            touchdown_impact > 7.5 && touchdown_impact < 10.0,
            "expected ~8.86 m/s touchdown impact, got {touchdown_impact}"
        );

        // Next frame on the ground clears transient landing_impact_mps back to 0.0.
        let post = step_vehicle_drive_6dof(&mut state, &params, input, env, dt);
        assert!(!post.airborne);
        assert_eq!(post.landing_impact_mps, 0.0);
    }

    #[test]
    fn six_dof_lateral_drift_on_low_grip_and_handbrake_oversteer() {
        let params = VehicleDriveParams::bolt_taxi_defaults();
        let dt = 1.0 / 60.0;

        let mut dry_asphalt = VehicleDriveState::new(&params);
        dry_asphalt.gear = 2;
        dry_asphalt.speed_mps = 16.0;
        let mut wet_dirt = dry_asphalt.clone();
        let mut handbrake_drift = dry_asphalt.clone();

        let turn_input = VehicleDriveInput {
            throttle: 0.4,
            steer: 1.0,
            ..VehicleDriveInput::default()
        };
        let hb_input = VehicleDriveInput {
            throttle: 0.0,
            handbrake: true,
            steer: 1.0,
            ..VehicleDriveInput::default()
        };
        let dry_env = VehicleDrive6DofInput {
            surface_grip: SURFACE_GRIP_ASPHALT,
            ..VehicleDrive6DofInput::default()
        };
        let low_grip_env = VehicleDrive6DofInput {
            surface_grip: SURFACE_GRIP_DIRT * SURFACE_GRIP_WET_MULTIPLIER,
            ..VehicleDrive6DofInput::default()
        };

        let mut max_dry_slip = 0.0_f32;
        let mut max_low_grip_slip = 0.0_f32;
        let mut max_hb_slip = 0.0_f32;
        for _ in 0..30 {
            dry_asphalt.speed_mps = 16.0;
            wet_dirt.speed_mps = 16.0;
            handbrake_drift.speed_mps = 16.0;
            let o_dry = step_vehicle_drive_6dof(&mut dry_asphalt, &params, turn_input, dry_env, dt);
            let o_low =
                step_vehicle_drive_6dof(&mut wet_dirt, &params, turn_input, low_grip_env, dt);
            let o_hb =
                step_vehicle_drive_6dof(&mut handbrake_drift, &params, hb_input, dry_env, dt);
            max_dry_slip = max_dry_slip.max(o_dry.lateral_slip_mps.abs());
            max_low_grip_slip = max_low_grip_slip.max(o_low.lateral_slip_mps.abs());
            max_hb_slip = max_hb_slip.max(o_hb.lateral_slip_mps.abs());
        }

        assert!(
            max_low_grip_slip > max_dry_slip + 0.5,
            "wet dirt must drift noticeably more than dry asphalt: low={max_low_grip_slip}, dry={max_dry_slip}"
        );
        assert!(
            max_hb_slip > 1.5 && max_hb_slip > max_dry_slip + 0.8,
            "handbrake turn must produce strong lateral drift: hb={max_hb_slip}, dry={max_dry_slip}"
        );
        // World velocity at yaw = 0 combines forward (+Z) and lateral slip (+X) components.
        let world_vel = handbrake_drift.world_velocity_xz(0.0);
        assert!(world_vel[1] > 10.0 && world_vel[0].abs() > 1.0);
    }

    #[test]
    fn six_dof_extreme_lateral_impact_rollover_recovery_and_pit_yaw_spin() {
        let params = VehicleDriveParams::bolt_taxi_defaults();
        let dt = 1.0 / 60.0;

        // 1. PIT / T-bone yaw spin impulse spins the car and damps cleanly back toward zero.
        let mut pit_state = VehicleDriveState::new(&params);
        pit_state.gear = 2;
        pit_state.speed_mps = 14.0;
        let out_pit = step_vehicle_drive_6dof(
            &mut pit_state,
            &params,
            VehicleDriveInput::default(),
            VehicleDrive6DofInput {
                external_yaw_impulse: 4.5,
                ..VehicleDrive6DofInput::default()
            },
            dt,
        );
        assert!(
            out_pit.yaw_rate_rad_s > 3.5 && pit_state.yaw_vel_rps > 3.5,
            "PIT yaw impulse should impart spin rate, got {}",
            out_pit.yaw_rate_rad_s
        );
        assert!(
            !pit_state.flipped,
            "pure yaw spin impulse without extreme lateral shock should not flip car"
        );
        for _ in 0..120 {
            step_vehicle_drive_6dof(
                &mut pit_state,
                &params,
                VehicleDriveInput::default(),
                VehicleDrive6DofInput::default(),
                dt,
            );
        }
        assert!(
            pit_state.yaw_vel_rps.abs() < 0.05,
            "yaw spin velocity should damp out cleanly, got {}",
            pit_state.yaw_vel_rps
        );

        // 2. Extreme lateral T-bone impact triggers rollover beyond ±1.35 rad (`flipped = true`).
        let mut roll_state = VehicleDriveState::new(&params);
        roll_state.gear = 2;
        roll_state.speed_mps = 12.0;
        step_vehicle_drive_6dof(
            &mut roll_state,
            &params,
            VehicleDriveInput::default(),
            VehicleDrive6DofInput {
                external_vel_impulse_xz: [18.0, 0.0], // broadside hit along +right at yaw = 0
                heading_yaw_rad: 0.0,
                ..VehicleDrive6DofInput::default()
            },
            dt,
        );
        for _ in 0..60 {
            step_vehicle_drive_6dof(
                &mut roll_state,
                &params,
                VehicleDriveInput {
                    throttle: 1.0,
                    ..VehicleDriveInput::default()
                },
                VehicleDrive6DofInput::default(),
                dt,
            );
        }
        assert!(
            roll_state.flipped
                && roll_state.rollover_angle_rad.abs() >= ROLLOVER_FLIP_THRESHOLD_RAD,
            "extreme broadside shock must roll car beyond ±1.35 rad: flipped={}, angle={}",
            roll_state.flipped,
            roll_state.rollover_angle_rad
        );
        // While flipped, throttle cannot drive the vehicle forward.
        let flipped_out = step_vehicle_drive_6dof(
            &mut roll_state,
            &params,
            VehicleDriveInput {
                throttle: 1.0,
                ..VehicleDriveInput::default()
            },
            VehicleDrive6DofInput::default(),
            dt,
        );
        assert_eq!(flipped_out.applied_throttle, 0.0);

        // 3. `right_flipped_vehicle` restores upright state cleanly and resumes driving.
        roll_state.right_flipped_vehicle();
        assert!(!roll_state.flipped);
        assert_eq!(roll_state.rollover_angle_rad, 0.0);
        assert_eq!(roll_state.lateral_slip_mps, 0.0);
        assert_eq!(roll_state.yaw_vel_rps, 0.0);
        for _ in 0..60 {
            step_vehicle_drive_6dof(
                &mut roll_state,
                &params,
                VehicleDriveInput {
                    throttle: 1.0,
                    ..VehicleDriveInput::default()
                },
                VehicleDrive6DofInput::default(),
                dt,
            );
        }
        assert!(
            roll_state.speed_mps > 2.0,
            "righted vehicle must accelerate normally again, got {}",
            roll_state.speed_mps
        );
    }

    #[test]
    fn detach_slot_if_owned_silences_borrowed_playing_slot() {
        let audio = RuntimeAudio::default();
        audio.set_listener([0.0; 3], [0.0, 0.0, 1.0], None).unwrap();
        let borrowed_handle = 0x2000_u32;
        audio.create_sound_at(borrowed_handle).unwrap();
        let wav = make_pcm16_wav(22_050, &[12_000, -12_000, 12_000, -12_000]);
        assert!(audio
            .open_wav_bytes(borrowed_handle, "borrowed_engine.wav", &wav)
            .unwrap());
        let borrowed_id = audio.sound_id_from_handle(borrowed_handle).unwrap();
        audio
            .set_sound_kind(&borrowed_id, SoundKind::Ambient)
            .unwrap();
        audio.set_sound_looping(&borrowed_id, true).unwrap();
        audio.set_sound_playback(&borrowed_id, true, true).unwrap();
        assert!(audio
            .sound_is_playing(&borrowed_id, crate::runtime_audio::PlaybackQuery::Voice)
            .unwrap());

        let mut bridge = GameplayAudioBridge {
            engine_slot: Some(BoundSoundSlot {
                id: borrowed_id.clone(),
                handle: borrowed_handle,
                owned: false,
            }),
            ..GameplayAudioBridge::default()
        };

        bridge
            .detach_slot_if_owned(GameplayAudioSlot::Engine, &audio)
            .unwrap();
        assert!(bridge.engine_slot.is_none());
        assert!(audio.owns(borrowed_handle));
        assert!(!audio
            .sound_is_playing(&borrowed_id, crate::runtime_audio::PlaybackQuery::Voice)
            .unwrap());
    }
}
