//! 6-DOF vehicle drivetrain, suspension, tire traction, drift, rollover physics, and wheel-frame adapters.
#![forbid(unsafe_code)]

use crate::car_actor::CarActorState;
use crate::frame_lookup::MAX_LOOKUP_VISITS;
use crate::frame_transform::FrameKey;
use crate::mission_load_session::MissionLoadSession;
use crate::model_loading::ModelArena;
use crate::native_transform::SQuat;
use crate::script_scheduler::ActorReferenceId;
pub use crate::session_vehicle_native_sim::NativeDrivetrainStep;
use crate::vehicle_layout::VehicleView;
use crate::vehicle_owner::VehicleOwnerState;
use std::f32::consts::{PI, TAU};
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

/// Default 1930s Bolt Model T / Taxi idle RPM.
pub(super) const DEFAULT_IDLE_RPM: f32 = 750.0;

/// Default 1930s Bolt Model T / Taxi redline RPM.
const DEFAULT_REDLINE_RPM: f32 = 4600.0;

pub(super) fn flush_normal(value: f32) -> f32 {
    if !value.is_finite() || value.abs() < 1e-12 {
        0.0
    } else {
        value
    }
}

pub(super) fn clamp01(value: f32) -> f32 {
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

pub(super) fn move_toward(current: f32, target: f32, max_delta: f32) -> f32 {
    let diff = target - current;
    if diff.abs() <= max_delta {
        target
    } else {
        current + diff.signum() * max_delta
    }
}

pub(super) fn sanitize_direction(raw: [f32; 3]) -> [f32; 3] {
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

    /// Extract per-car setup parameters from a typed [`VehicleView`], falling
    /// back to [`Self::bolt_taxi_defaults`] for any field that is unset,
    /// uninitialized, or outside physical bounds.
    pub fn from_view(view: VehicleView<'_>) -> Self {
        let mut params = Self::bolt_taxi_defaults();
        Self::apply_vehicle_view(&mut params, view);
        params
    }

    /// Extract per-car setup parameters from a live [`CarActorState`] via
    /// [`CarActorState::vehicle_view`], falling back to [`Self::bolt_taxi_defaults`]
    /// for any field that is unset, uninitialized, or outside physical bounds.
    pub fn from_car_actor(car: &CarActorState) -> Self {
        Self::from_view(car.vehicle_view())
    }

    /// Extract per-car setup parameters from raw `C_Vehicle` storage bytes.
    pub fn from_vehicle_bytes(bytes: &[u8]) -> Self {
        Self::from_view(VehicleView::from_bytes(bytes))
    }

    /// Extract per-car setup parameters from a [`VehicleOwnerState`].
    pub fn from_vehicle_owner(owner: &VehicleOwnerState) -> Self {
        Self::from_vehicle_bytes(owner.as_bytes())
    }

    /// Look up `car_actor` inside `session` and extract its live per-car setup
    /// parameters via [`CarActorState::vehicle_view`], falling back cleanly to
    /// [`Self::bolt_taxi_defaults`].
    pub fn from_session_car(session: &MissionLoadSession, car_actor: ActorReferenceId) -> Self {
        if let Some(loader) = session.loader() {
            if let Ok(car) = loader.content.actors.world.car(car_actor) {
                return Self::from_view(car.vehicle_view());
            }
        }
        Self::bolt_taxi_defaults()
    }

    fn apply_vehicle_view(params: &mut Self, view: VehicleView<'_>) {
        let finite_vec3 = |v: [f32; 3]| v.iter().all(|c| c.is_finite());

        // Mass (kg): prefer live `mass`, fall back to `empty_mass`.
        let mass = view
            .mass()
            .filter(|&m| (300.0..=15_000.0).contains(&m))
            .or_else(|| {
                view.empty_mass()
                    .filter(|&m| (300.0..=15_000.0).contains(&m))
            });
        if let Some(m) = mass {
            params.mass_kg = m;
        }

        // Driven wheel radius (m): `drive_wheel_radius` or `circumference / TAU`.
        let wheel_radius = view
            .drive_wheel_radius()
            .filter(|&r| (0.15..=1.2).contains(&r))
            .or_else(|| {
                view.drive_wheel_circumference()
                    .map(|c| c / TAU)
                    .filter(|&r| (0.15..=1.2).contains(&r))
            });
        if let Some(r) = wheel_radius {
            params.wheel_radius_m = r;
        }

        // Wheelbase (m): axle-to-axle Z span if initialized, else 62% of body length.
        let mut wheelbase_found = false;
        if let (Some(front), Some(rear)) = (
            view.front_axle_pos().filter(|&v| finite_vec3(v)),
            view.rear_axle_pos().filter(|&v| finite_vec3(v)),
        ) {
            let span = (front[2] - rear[2]).abs();
            if (1.4..=6.5).contains(&span) {
                params.wheelbase_m = span;
                wheelbase_found = true;
            }
        }
        if !wheelbase_found {
            if let Some(size) = view.vehicle_size().filter(|&v| finite_vec3(v)) {
                let est = size[2].abs() * 0.62;
                if (1.4..=6.5).contains(&est) {
                    params.wheelbase_m = est;
                }
            }
        }

        // Idle & redline RPM (`C_Vehicle` stores revolutions per second).
        if let Some(min_rps) = view.min_rotations() {
            let idle_rpm = min_rps * 60.0;
            if (300.0..=2500.0).contains(&idle_rpm) {
                params.idle_rpm = idle_rpm;
            }
        }
        if let Some(max_rps) = view.max_rotations() {
            let redline_rpm = max_rps * 60.0;
            if redline_rpm > params.idle_rpm + 800.0 && redline_rpm <= 12_000.0 {
                params.redline_rpm = redline_rpm;
            }
        }

        // Torque curve RPM knots (ordered strictly within [idle..redline]).
        let rpm_span = (params.redline_rpm - params.idle_rpm).max(800.0);
        params.peak_start_rpm = view
            .peak_start_rot()
            .map(|r| r * 60.0)
            .filter(|&r| r > params.idle_rpm + 50.0 && r < params.redline_rpm - 200.0)
            .unwrap_or(params.idle_rpm + rpm_span * 0.27);
        params.peak_end_rpm = view
            .peak_end_rot()
            .map(|r| r * 60.0)
            .filter(|&r| r >= params.peak_start_rpm && r < params.redline_rpm - 100.0)
            .unwrap_or((params.peak_start_rpm + rpm_span * 0.34).min(params.redline_rpm - 150.0));
        params.power_rpm = view
            .power_rot()
            .map(|r| r * 60.0)
            .filter(|&r| r > params.peak_end_rpm && r < params.redline_rpm)
            .unwrap_or((params.peak_end_rpm + rpm_span * 0.20).min(params.redline_rpm - 50.0));

        // Torque curve magnitudes (N·m).
        if let Some(t) = view.moment_at_idle() {
            if (10.0..=2500.0).contains(&t) {
                params.torque_idle_nm = t;
            }
        }
        if let Some(t) = view.moment_peak() {
            if (20.0..=3000.0).contains(&t) {
                params.torque_peak_nm = t;
            }
        }
        if let Some(t) = view.moment_at_power() {
            if (15.0..=3000.0).contains(&t) {
                params.torque_power_nm = t;
            }
        }
        if let Some(t) = view.moment_at_max() {
            if (5.0..=2500.0).contains(&t) {
                params.torque_redline_nm = t;
            }
        }
        if let Some(b) = view.engine_braking() {
            if (5.0..=600.0).contains(&b) {
                params.engine_braking_nm = b;
            }
        }
        if let Some(inertia) = view.engine_inertia() {
            if (0.04..=4.0).contains(&inertia) {
                params.engine_inertia = inertia;
            }
        }

        // Gear count & gear ratios (`gear_ratios[1..=max_gear]`).
        if let Some(gears) = view.num_gears() {
            if (1..=MAX_FORWARD_GEARS as i32).contains(&gears) {
                params.max_gear = gears;
            }
        }
        if let Some(rev) = view.reverse_gear_ratio() {
            if (1.0..=45.0).contains(&rev) {
                params.reverse_gear_ratio = rev;
            }
        }

        let mut loaded_ratios = 0usize;
        for g in 1..=(params.max_gear as usize) {
            if let Some(ratio) = view.gear_ratio(g) {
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
            params.upshift_rpms[g - 1] = view
                .upshift_rot(g)
                .map(|r| r * 60.0)
                .filter(|&r| r > params.idle_rpm + 300.0 && r <= params.redline_rpm)
                .unwrap_or(default_up);
            params.downshift_rpms[g - 1] = if g == 1 {
                0.0
            } else {
                view.downshift_rot(g)
                    .map(|r| r * 60.0)
                    .filter(|&r| r >= params.idle_rpm && r < params.upshift_rpms[g - 1] - 250.0)
                    .unwrap_or(default_down)
            };
        }

        // Use the physical limit from wheel circumference, final gear and
        // engine rotations (mafia-re 2a0d9f5 game/vehicles/C_Vehicle.cpp:2892).
        // The separate max_speed field can still contain the constructor's
        // 35 km/h value after tuning. It is not a suitable drivetrain limiter.
        let top_speed = view
            .top_gear_speed()
            .filter(|&s| (6.0..=90.0).contains(&s))
            .or_else(|| view.max_speed().filter(|&s| (6.0..=90.0).contains(&s)));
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
        if let Some(cd) = view.drag_coef() {
            if (0.03..=1.5).contains(&cd) {
                params.drag_coef = cd;
            }
        }
        if let Some(area) = view.drag_area() {
            if (0.3..=8.0).contains(&area) {
                params.drag_area_m2 = area;
            }
        }

        // Brake & handbrake deceleration derived from force / mass.
        let brake_force = view
            .brake_force()
            .filter(|&f| (2000.0..=80_000.0).contains(&f))
            .or_else(|| {
                view.brake_force_max()
                    .filter(|&f| (2000.0..=80_000.0).contains(&f))
            });
        if let Some(f) = brake_force {
            params.brake_decel_mps2 = (f / params.mass_kg).clamp(8.0, 26.0);
        }
        if let Some(hf) = view.handbrake_force() {
            if (2000.0..=90_000.0).contains(&hf) {
                params.handbrake_decel_mps2 = (hf / params.mass_kg).clamp(10.0, 30.0);
            }
        }

        // Steering lock & turn-in speed.
        if let Some(slow) = view.steer_max_slow() {
            if (0.15..=0.90).contains(&slow) {
                params.steer_max_slow_rad = slow;
            }
        }
        if let Some(fast) = view.steer_max_fast() {
            if (0.06..=params.steer_max_slow_rad).contains(&fast) {
                params.steer_max_fast_rad = fast;
            }
        }
        if let Some(speed) = view.steer_speed_slow() {
            if (0.5..=12.0).contains(&speed) {
                params.steer_speed_rad_s = speed;
            }
        }
        if let Some(ret) = view.steer_back_speed_slow() {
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
    /// Optional native `C_Vehicle` drivetrain step evaluated via `VehicleDrivetrainState`
    /// (`compute_moment`, `motor_force`, `motor_rot`). When `None` (default), the built-in
    /// analytical drivetrain runs bit-identically for all existing tests and synthetic cars.
    pub native_drivetrain: Option<NativeDrivetrainStep>,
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
            native_drivetrain: None,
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

struct DrivetrainStep {
    next_speed: f32,
    long_accel_mps2: f32,
    active_brake_decel: f32,
    wheel_drive_force: f32,
    drive_sign: f32,
    engine_throttle: f32,
    just_shifted: bool,
}

struct TractionDriftStep {
    yaw_rate_rad_s: f32,
    lat_accel_mps2: f32,
}

/// Stage 0: apply external collision impulses and integrate vertical airborne
/// freefall / ground touchdown.
fn step_collision_and_airborne(
    state: &mut VehicleDriveState,
    env: &VehicleDrive6DofInput,
    ground_y: Option<f32>,
    dt: f32,
) {
    state.landing_impact_mps = 0.0;
    state.apply_external_impulse(
        env.external_vel_impulse_xz,
        env.external_yaw_impulse,
        env.heading_yaw_rad,
    );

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
}

/// Stage 1: manual or automatic gearbox shifting and clutch engagement smoothing.
#[allow(clippy::too_many_arguments)]
fn step_gearbox_and_clutch(
    state: &mut VehicleDriveState,
    params: &VehicleDriveParams,
    throttle: f32,
    brake: f32,
    handbrake: bool,
    manual_transmission: bool,
    manual_shift_delta: i32,
    fuel_empty: bool,
    prev_speed: f32,
    max_gear: i32,
    redline_rpm: f32,
    circumference: f32,
    dt: f32,
) -> bool {
    let mut just_shifted = false;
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
    just_shifted
}

/// Stages 1–4: gearbox/clutch, engine torque & RPM integration, and longitudinal
/// drive/slope/drag/braking speed integration.
#[allow(clippy::too_many_arguments)]
fn step_engine_and_drivetrain(
    state: &mut VehicleDriveState,
    params: &VehicleDriveParams,
    throttle: f32,
    brake: f32,
    handbrake: bool,
    manual_transmission: bool,
    manual_shift_delta: i32,
    fuel_empty: bool,
    slope_sin: f32,
    slope_cos: f32,
    surface_grip: f32,
    tires_on_ground: bool,
    native_drivetrain: Option<NativeDrivetrainStep>,
    idle_rpm: f32,
    redline_rpm: f32,
    max_gear: i32,
    mass: f32,
    wheel_radius: f32,
    circumference: f32,
    dt: f32,
) -> DrivetrainStep {
    state.shift_cooldown_s = (state.shift_cooldown_s - dt).max(0.0);
    let prev_speed = flush_normal(state.speed_mps);
    let valid_native = native_drivetrain.filter(|ndt| {
        ndt.drive_force_n.is_finite()
            && ndt.engine_rpm.is_finite()
            && ndt.clutch_engagement.is_finite()
            && ndt.engine_load.is_finite()
    });

    let (just_shifted, engine_throttle, service_brake, gear_ratio, raw_drive_force_override) =
        if let Some(ndt) = valid_native {
            let prev_gear = state.gear;
            state.gear = i32::from(ndt.gear).clamp(-1, max_gear);
            state.target_gear = state.gear;
            state.shift_timer_s = 0.0;
            state.reverse_hold_s = 0.0;
            state.clutch_engagement = ndt.clutch_engagement.clamp(0.0, 1.0);
            let just_shifted = state.gear != prev_gear;

            let (engine_throttle, service_brake) = if fuel_empty {
                let effective_brake = if manual_transmission {
                    brake
                } else if prev_speed < -0.05 {
                    throttle.max(brake)
                } else {
                    brake
                };
                (0.0, effective_brake)
            } else if manual_transmission {
                (throttle, brake)
            } else if state.gear < 0 {
                (brake, throttle)
            } else {
                (throttle, brake)
            };

            if fuel_empty || ndt.engine_rpm <= 0.0 {
                state.rpm = 0.0;
                state.engine_load = 0.0;
            } else {
                state.rpm = ndt.engine_rpm.clamp(idle_rpm, redline_rpm);
                state.engine_load = ndt.engine_load.clamp(0.0, 1.0);
            }
            let gear_ratio = params.gear_ratio(state.gear);
            let raw_force = if fuel_empty || ndt.engine_rpm <= 0.0 {
                0.0
            } else {
                ndt.drive_force_n
            };
            (
                just_shifted,
                engine_throttle,
                service_brake,
                gear_ratio,
                Some(raw_force),
            )
        } else {
            let just_shifted = step_gearbox_and_clutch(
                state,
                params,
                throttle,
                brake,
                handbrake,
                manual_transmission,
                manual_shift_delta,
                fuel_empty,
                prev_speed,
                max_gear,
                redline_rpm,
                circumference,
                dt,
            );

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
                ((prev_speed.abs() / circumference) * gear_ratio * 60.0)
                    .clamp(idle_rpm, redline_rpm)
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
                state.rpm =
                    (raw_next + (target_free - raw_next) * alpha).clamp(idle_rpm, redline_rpm);
            } else if state.shift_timer_s > 0.0 {
                // Clutch rev-match smoothing toward the destination gear's coupled RPM.
                let next_ratio = params.gear_ratio(state.target_gear);
                let match_rpm = ((prev_speed.abs() / circumference) * next_ratio * 60.0)
                    .clamp(idle_rpm, redline_rpm);
                let rev_match_alpha = (11.0 * dt).min(1.0);
                state.rpm = (state.rpm + (match_rpm - state.rpm) * rev_match_alpha)
                    .clamp(idle_rpm, redline_rpm);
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
                state.rpm =
                    (state.rpm + (target_rpm - state.rpm) * alpha).clamp(idle_rpm, redline_rpm);
            }

            let raw_force = (torque_nm * gear_ratio * state.clutch_engagement) / wheel_radius;
            (
                just_shifted,
                engine_throttle,
                service_brake,
                gear_ratio,
                Some(raw_force),
            )
        };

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
            let raw_force = raw_drive_force_override.unwrap_or(0.0);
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
    DrivetrainStep {
        next_speed,
        long_accel_mps2,
        active_brake_decel,
        wheel_drive_force,
        drive_sign,
        engine_throttle,
        just_shifted,
    }
}

/// Stage 5a: speed-sensitive front wheel steering angle update.
fn step_suspension_and_steering(
    state: &mut VehicleDriveState,
    params: &VehicleDriveParams,
    steer_input: f32,
    next_speed: f32,
    dt: f32,
) {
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
}

/// Stage 5b: handbrake drift, Ackermann & RWD oversteer yaw rate, counter-steer
/// self-alignment, and 2D lateral slip.
#[allow(clippy::too_many_arguments)]
fn step_tire_traction_and_drift(
    state: &mut VehicleDriveState,
    params: &VehicleDriveParams,
    next_speed: f32,
    wheelbase: f32,
    engine_throttle: f32,
    handbrake: bool,
    tires_on_ground: bool,
    surface_grip: f32,
    slope_cos: f32,
    dt: f32,
) -> TractionDriftStep {
    // Handbrake drift slip ramps up when handbrake is pulled while cornering at speed,
    // and decays smoothly on release so rear grip returns progressively without snapping.
    let drifting = tires_on_ground
        && handbrake
        && next_speed.abs() > 2.5
        && state.front_steer_rad.abs() > 0.02;
    let drift_target = if drifting {
        ((next_speed.abs() - 2.5) / 8.0).clamp(0.25, 1.0)
    } else {
        0.0
    };
    let drift_rate = if drifting { 5.5 } else { 4.2 };
    state.drift_slip = move_toward(state.drift_slip, drift_target, drift_rate * dt);

    let effective_hb_slip = if handbrake {
        state.drift_slip.max(0.65)
    } else {
        state.drift_slip
    };

    let yaw_boost = 1.0 + (params.handbrake_yaw_boost - 1.0).max(0.0) * state.drift_slip;
    let ackermann_yaw = if tires_on_ground {
        (next_speed / wheelbase) * state.front_steer_rad.tan() * yaw_boost
    } else {
        0.0
    };

    // 1930s RWD throttle-on oversteer factor on wet / cobblestone / dirt surfaces.
    let low_grip_factor = ((0.95 - surface_grip) / 0.55).clamp(0.0, 1.0);
    let rwd_throttle_load =
        if tires_on_ground && !handbrake && next_speed > 4.5 && engine_throttle > 0.15 {
            ((engine_throttle - 0.15) / 0.85).clamp(0.0, 1.0) * low_grip_factor
        } else {
            0.0
        };

    let base_lat_grip = 8.5 * surface_grip * slope_cos;
    let hb_grip_scale = 1.0 - 0.72 * effective_hb_slip;
    let power_grip_scale = 1.0 - 0.18 * rwd_throttle_load;
    let lat_grip_budget = base_lat_grip * hb_grip_scale * power_grip_scale;

    // Oversteer yaw kick when drifting under handbrake or pushing RWD throttle past
    // rear tire traction on wet/cobble/dirt surfaces.
    if drifting {
        let oversteer_kick =
            state.front_steer_rad.signum() * state.drift_slip * (1.2 / surface_grip.max(0.4)) * dt;
        state.yaw_vel_rps = flush_normal((state.yaw_vel_rps + oversteer_kick).clamp(-8.0, 8.0));
    } else if rwd_throttle_load > 0.0 && state.front_steer_rad.abs() > 0.05 {
        let preview_lat = (next_speed * ackermann_yaw).abs();
        if preview_lat > lat_grip_budget {
            let excess =
                ((preview_lat - lat_grip_budget) / lat_grip_budget.max(1.0)).clamp(0.0, 1.5);
            let rwd_kick = state.front_steer_rad.signum() * rwd_throttle_load * excess * 1.15 * dt;
            let next_yaw_vel = state.yaw_vel_rps + rwd_kick;
            // Smoothly cap RWD oversteer contribution so cars stay controllable and never spin out.
            if next_yaw_vel.abs() <= 2.4 || next_yaw_vel.abs() < state.yaw_vel_rps.abs() {
                state.yaw_vel_rps = flush_normal(next_yaw_vel.clamp(-8.0, 8.0));
            }
        }
    }

    // Counter-steering (steering opposite to residual yaw spin or into the tail swing)
    // and lifting throttle enhance tire self-aligning recovery without overshoot/oscillation.
    let counter_steer_yaw = state.front_steer_rad * state.yaw_vel_rps < -1e-4;
    let counter_steer_slip = state.front_steer_rad * state.lateral_slip_mps > 1e-4;
    let counter_steer_strength =
        if tires_on_ground && !handbrake && (counter_steer_yaw || counter_steer_slip) {
            (state.front_steer_rad.abs() / params.steer_max_slow_rad.max(0.15)).clamp(0.0, 1.0)
        } else {
            0.0
        };
    let throttle_lift_recovery = tires_on_ground && !handbrake && engine_throttle < 0.08;

    // Damp residual yaw spin velocity via tire self-aligning torque × surface_grip.
    let yaw_damp_rate = if state.airborne {
        0.35
    } else if state.flipped {
        4.5
    } else {
        let base_damp = (5.2 - 3.2 * effective_hb_slip) * surface_grip;
        let counter_boost = 1.0 + 0.75 * counter_steer_strength;
        let lift_boost = if throttle_lift_recovery { 1.22 } else { 1.0 };
        base_damp * counter_boost * lift_boost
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
    // tire cornering stiffness × `surface_grip` (blended smoothly by `effective_hb_slip`
    // and aided by counter-steering self-alignment) damps slip without oscillation.
    if !state.lateral_slip_mps.is_finite() {
        state.lateral_slip_mps = 0.0;
    }
    if tires_on_ground {
        let demanded_lat = (next_speed * yaw_rate_rad_s).clamp(-22.0, 22.0);
        let supported_lat = demanded_lat.clamp(-lat_grip_budget, lat_grip_budget);
        let slip_drive = -(demanded_lat - supported_lat);
        let base_stiffness = (7.8 - 5.7 * effective_hb_slip) * surface_grip;
        let cornering_stiffness = base_stiffness * (1.0 + 0.35 * counter_steer_strength);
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

    TractionDriftStep {
        yaw_rate_rad_s,
        lat_accel_mps2,
    }
}

/// Stage 6: spring-damper suspension body pitch (squat/dive), body roll (corner
/// lean), sideways trip excitation, and catastrophic rollover integration.
#[allow(clippy::too_many_arguments)]
fn step_body_pitch_roll_and_collision(
    state: &mut VehicleDriveState,
    params: &VehicleDriveParams,
    long_accel_mps2: f32,
    lat_accel_mps2: f32,
    tires_on_ground: bool,
    surface_grip: f32,
    dt: f32,
) {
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
    step_vehicle_drive_with_limit(state, params, input, env, dt_s, None)
}

pub(crate) fn step_vehicle_drive_with_limit(
    state: &mut VehicleDriveState,
    params: &VehicleDriveParams,
    input: VehicleDriveInput,
    env: VehicleDrive6DofInput,
    dt_s: f32,
    forward_limit: Option<f32>,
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

    step_collision_and_airborne(state, &env, ground_y, dt);
    let tires_on_ground = !state.airborne && !state.flipped;

    let drive = step_engine_and_drivetrain(
        state,
        params,
        throttle,
        brake,
        handbrake,
        manual_transmission,
        manual_shift_delta,
        fuel_empty,
        slope_sin,
        slope_cos,
        surface_grip,
        tires_on_ground,
        env.native_drivetrain,
        idle_rpm,
        redline_rpm,
        max_gear,
        mass,
        wheel_radius,
        circumference,
        dt,
    );

    step_suspension_and_steering(state, params, steer_input, drive.next_speed, dt);
    let applied_throttle = if tires_on_ground
        && !fuel_empty
        && drive.wheel_drive_force * drive.drive_sign > 0.0
        && forward_limit.is_none_or(|limit| drive.next_speed < limit)
    {
        drive.drive_sign * drive.engine_throttle
    } else {
        0.0
    };
    let traction = step_tire_traction_and_drift(
        state,
        params,
        drive.next_speed,
        wheelbase,
        applied_throttle.abs(),
        handbrake,
        tires_on_ground,
        surface_grip,
        slope_cos,
        dt,
    );

    step_body_pitch_roll_and_collision(
        state,
        params,
        drive.long_accel_mps2,
        traction.lat_accel_mps2,
        tires_on_ground,
        surface_grip,
        dt,
    );

    // 7. Per-wheel rolling rotation angles (`WHL0`/`WHR0`/`WHL1`/`WHR1`).
    let spin_delta = (drive.next_speed * dt) / wheel_radius;
    state.wheel_spin_rad = wrap_tau(state.wheel_spin_rad + spin_delta);
    // Handbrake locks the rear axle; front wheels keep rolling with ground speed.
    if !handbrake {
        state.rear_wheel_spin_rad = wrap_tau(state.rear_wheel_spin_rad + spin_delta);
    }

    // 8. Tire skid intensity (0..1) for audio & skid threshold cues.
    let speed_skid_scale = ((drive.next_speed.abs() - 1.5) / 4.0).clamp(0.0, 1.0);
    let handbrake_skid = if tires_on_ground && handbrake {
        0.95 * speed_skid_scale
    } else {
        0.0
    };
    let hard_brake_skid = if tires_on_ground && drive.active_brake_decel > 9.5 {
        ((drive.active_brake_decel - 9.5) / 8.0).clamp(0.0, 1.0) * speed_skid_scale
    } else {
        0.0
    };
    let corner_skid_thresh = 5.5 * surface_grip.clamp(0.55, 1.0);
    let corner_skid = if tires_on_ground && traction.lat_accel_mps2.abs() > corner_skid_thresh {
        ((traction.lat_accel_mps2.abs() - corner_skid_thresh) / 6.0).clamp(0.0, 1.0)
            * speed_skid_scale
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

    let rpm_norm = if fuel_empty || state.rpm <= 0.0 {
        0.0
    } else {
        clamp01((state.rpm - idle_rpm) / (redline_rpm - idle_rpm))
    };

    VehicleDriveStepOutput {
        speed_mps: state.speed_mps,
        applied_throttle,
        speed_kmh: flush_normal(state.speed_mps.abs() * 3.6),
        yaw_rate_rad_s: traction.yaw_rate_rad_s,
        gear: state.gear,
        rpm: flush_normal(state.rpm),
        rpm_norm: flush_normal(rpm_norm),
        engine_load: flush_normal(state.engine_load),
        clutch_engagement: flush_normal(state.clutch_engagement),
        just_shifted: drive.just_shifted,
        long_accel_mps2: flush_normal(drive.long_accel_mps2),
        lat_accel_mps2: traction.lat_accel_mps2,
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

#[cfg(test)]
mod drift_tests {
    use super::*;

    #[test]
    fn neutral_revving_does_not_drive_the_rear_tires() {
        let params = VehicleDriveParams::bolt_taxi_defaults();
        let corner = |throttle| {
            let mut state = VehicleDriveState::new(&params);
            state.speed_mps = 15.;
            state.front_steer_rad = 0.25;
            let out = step_vehicle_drive_6dof(
                &mut state,
                &params,
                VehicleDriveInput {
                    manual_transmission: true,
                    steer: 0.9,
                    throttle,
                    ..Default::default()
                },
                VehicleDrive6DofInput {
                    surface_grip: 0.5,
                    ..Default::default()
                },
                0.033,
            );
            assert_eq!(out.gear, 0);
            assert_eq!(out.applied_throttle, 0.);
            (out.lateral_slip_mps, out.yaw_rate_rad_s)
        };
        assert_eq!(corner(0.), corner(1.));
    }

    #[test]
    fn dry_asphalt_vs_wet_cobblestone_and_dirt_lateral_slip_progression() {
        let params = VehicleDriveParams::bolt_taxi_defaults();
        let dt = 1.0 / 60.0;
        let hard_corner = VehicleDriveInput {
            throttle: 0.85,
            steer: 0.85,
            ..VehicleDriveInput::default()
        };

        let grips = [
            SURFACE_GRIP_ASPHALT,
            SURFACE_GRIP_COBBLE,
            SURFACE_GRIP_COBBLE * SURFACE_GRIP_WET_MULTIPLIER,
            SURFACE_GRIP_DIRT * SURFACE_GRIP_WET_MULTIPLIER,
        ];
        let mut max_slips = [0.0_f32; 4];
        let mut max_yaws = [0.0_f32; 4];

        for (idx, &grip) in grips.iter().enumerate() {
            let mut state = VehicleDriveState::new(&params);
            state.gear = 2;
            state.speed_mps = 15.0;
            let env = VehicleDrive6DofInput {
                surface_grip: grip,
                ..VehicleDrive6DofInput::default()
            };
            for _ in 0..45 {
                state.speed_mps = 15.0;
                let out = step_vehicle_drive_6dof(&mut state, &params, hard_corner, env, dt);
                assert!(out.lateral_slip_mps.is_finite());
                assert!(out.yaw_rate_rad_s.is_finite());
                assert!(out.skid_intensity.is_finite());
                assert!(!out.flipped, "normal hard cornering must never flip car");
                max_slips[idx] = max_slips[idx].max(out.lateral_slip_mps.abs());
                max_yaws[idx] = max_yaws[idx].max(out.yaw_rate_rad_s.abs());
            }
        }

        // Strict monotonic increase in lateral drift slip as surface grip drops:
        // dry asphalt < dry cobble < wet cobble < wet dirt.
        assert!(
            max_slips[1] > max_slips[0] + 0.15,
            "dry cobble must slip more than dry asphalt: {:?}",
            max_slips
        );
        assert!(
            max_slips[2] > max_slips[1] + 0.35,
            "wet cobble must slip noticeably more than dry cobble: {:?}",
            max_slips
        );
        assert!(
            max_slips[3] > max_slips[2] + 0.5,
            "wet dirt must slip more than wet cobble: {:?}",
            max_slips
        );
        // Wet cobblestone RWD drift stays controllable and bounded (never spinning out wildly).
        assert!(
            max_yaws[2] < 4.5,
            "wet cobblestone cornering yaw rate must stay controllable: {}",
            max_yaws[2]
        );
    }

    #[test]
    fn handbrake_power_slide_recovers_smoothly_on_counter_steer_and_throttle_lift() {
        let params = VehicleDriveParams::bolt_taxi_defaults();
        let dt = 1.0 / 60.0;
        let wet_cobble = VehicleDrive6DofInput {
            surface_grip: SURFACE_GRIP_COBBLE * SURFACE_GRIP_WET_MULTIPLIER,
            ..VehicleDrive6DofInput::default()
        };

        // Initiate a right-hand handbrake power-slide on wet cobblestone.
        let mut init_state = VehicleDriveState::new(&params);
        init_state.gear = 2;
        init_state.speed_mps = 16.0;
        let hb_slide = VehicleDriveInput {
            throttle: 0.0,
            handbrake: true,
            steer: 1.0,
            ..VehicleDriveInput::default()
        };
        for _ in 0..24 {
            init_state.speed_mps = 16.0;
            step_vehicle_drive_6dof(&mut init_state, &params, hb_slide, wet_cobble, dt);
        }
        assert!(
            init_state.lateral_slip_mps < -1.5 && init_state.yaw_vel_rps > 0.35,
            "expected pronounced right-turn power slide: slip={}, yaw_vel={}",
            init_state.lateral_slip_mps,
            init_state.yaw_vel_rps
        );

        // Path A: Lift throttle & center steering -> smooth monotonic self-alignment with zero oscillation.
        let mut lift_state = init_state.clone();
        let lift_input = VehicleDriveInput::default();
        let mut prev_yaw = lift_state.yaw_vel_rps;
        let mut prev_slip = lift_state.lateral_slip_mps.abs();
        for _ in 0..90 {
            let out = step_vehicle_drive_6dof(&mut lift_state, &params, lift_input, wet_cobble, dt);
            assert!(out.yaw_rate_rad_s.is_finite() && out.lateral_slip_mps.is_finite());
            // Residual yaw spin must decay monotonically without sign-flipping.
            assert!(
                lift_state.yaw_vel_rps >= -1e-4 && lift_state.yaw_vel_rps <= prev_yaw + 1e-4,
                "lift-throttle yaw spin oscillated: prev={prev_yaw}, now={}",
                lift_state.yaw_vel_rps
            );
            prev_yaw = lift_state.yaw_vel_rps;
            prev_slip = prev_slip.min(lift_state.lateral_slip_mps.abs());
        }
        assert!(
            lift_state.yaw_vel_rps.abs() < 0.05 && lift_state.lateral_slip_mps.abs() < 0.15,
            "lifting throttle must cleanly recover slide: yaw_vel={}, slip={}",
            lift_state.yaw_vel_rps,
            lift_state.lateral_slip_mps
        );

        // Path B: Counter-steering left (`steer = -0.65`) recovers residual yaw spin faster than holding steer.
        let mut counter_state = init_state.clone();
        let mut hold_state = init_state;
        let counter_input = VehicleDriveInput {
            throttle: 0.25,
            steer: -0.65,
            ..VehicleDriveInput::default()
        };
        let hold_input = VehicleDriveInput {
            throttle: 0.25,
            steer: 0.65,
            ..VehicleDriveInput::default()
        };
        for _ in 0..18 {
            counter_state.speed_mps = 13.0;
            hold_state.speed_mps = 13.0;
            step_vehicle_drive_6dof(&mut counter_state, &params, counter_input, wet_cobble, dt);
            step_vehicle_drive_6dof(&mut hold_state, &params, hold_input, wet_cobble, dt);
        }
        assert!(
            counter_state.yaw_vel_rps.abs() < hold_state.yaw_vel_rps.abs(),
            "counter-steering must damp oversteer yaw faster than holding steer: counter={}, hold={}",
            counter_state.yaw_vel_rps,
            hold_state.yaw_vel_rps
        );

        // NaN / Inf resilience in 6-DOF inputs stays strictly finite.
        let mut nan_state = VehicleDriveState::new(&params);
        let nan_out = step_vehicle_drive_6dof(
            &mut nan_state,
            &params,
            VehicleDriveInput {
                throttle: f32::NAN,
                brake: f32::INFINITY,
                handbrake: true,
                steer: f32::NEG_INFINITY,
                ..VehicleDriveInput::default()
            },
            VehicleDrive6DofInput {
                slope_sin: f32::NAN,
                surface_grip: f32::INFINITY,
                ground_y: Some(f32::NAN),
                external_vel_impulse_xz: [f32::NAN, f32::INFINITY],
                external_yaw_impulse: f32::NEG_INFINITY,
                heading_yaw_rad: f32::NAN,
                native_drivetrain: None,
            },
            dt,
        );
        assert!(nan_out.speed_mps.is_finite());
        assert!(nan_out.yaw_rate_rad_s.is_finite());
        assert!(nan_out.lateral_slip_mps.is_finite());
        assert!(nan_out.skid_intensity.is_finite());
    }
}
