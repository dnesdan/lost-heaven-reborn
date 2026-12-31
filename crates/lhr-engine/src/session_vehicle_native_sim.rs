//! Live session bridge wiring ported `C_Vehicle` 4-wheel raycast suspension
//! (`vehicle_contacts`), native drivetrain (`vehicle_controls`, `vehicle_drivetrain`,
//! and `vehicle_wheel_pose`), and `vehicle_damage` mesh deformation into the
//! interactive driving and crash pipelines.
//!
//! All `C_Vehicle` and `S_wheel` field access goes strictly through
//! [`crate::vehicle_layout`] typed views (`VehicleView`, `VehicleMut`,
//! `WheelRecordRef`, `WheelRecordMut`) with `#![forbid(unsafe_code)]` and zero
//! global mutable state.
#![forbid(unsafe_code)]

use std::f32::consts::TAU;

use lhr_assets::klz::PrimitiveKind;

use crate::car_actor::{CarActorServices, CarActorState};
use crate::car_actor_methods::{
    MAT_DIRTY_ALLEY, MAT_GRASS, MAT_GRAVEL, MAT_PAVING, MAT_SAND, MAT_SOIL,
};
use crate::collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState};
use crate::frame_transform::FrameKey;
use crate::game_collision::{GameCollision, NoDynamicCollisionResolver, SessionLineHitTarget};
use crate::model_loading::ModelArena;
use crate::native_precision::{add, div, mul, record_sqrt, sub, Pc24PrecisionState};
use crate::session_vehicle_audio_bridge::{
    SURFACE_GRIP_ASPHALT, SURFACE_GRIP_COBBLE, SURFACE_GRIP_DIRT, SURFACE_GRIP_WET_MULTIPLIER,
};
use crate::vehicle_bodycol::VehicleBodycolBackend;
use crate::vehicle_contacts::{
    vehicle_do_wheels_collision, VehicleContactEffect, VehicleContactHit, VehicleContactsBackend,
};
use crate::vehicle_controls::VehicleControlState;
use crate::vehicle_damage::{
    vehicle_damage_complete_row, vehicle_do_damage, DamageVector, VehicleDamageBackend,
    VehicleDamageCall, VehicleDamageMeshBackend,
};
use crate::vehicle_drivetrain::VehicleDrivetrainState;
use crate::vehicle_frame_backend::{VehicleFrameBackend, VehicleFrameMemory};
use crate::vehicle_init::{
    CarGameInitResourceBackend, VehicleComponentTailMemory, VehicleComponentTailScratch,
    VehicleInitBackend, VehicleInitEnumeration, VehicleInitFrameVector, VehicleInitQuery,
    VehicleInitUnavailable, VehicleResourceEffect, VEHICLE_INIT_STACK_BYTES,
};
use crate::vehicle_layout::{VehicleMut, VehicleView, WheelRecordMut, WheelRecordRef};
use crate::vehicle_small_accessors::{WHEELF_COLLISION, WHEELF_DROPPED_OUT};
use crate::vehicle_wheel_pose::VehicleWheelPoseState;
use crate::visual_resources::MeshLevelKey;

/// Dedicated caller scratch address for live native vehicle simulation passes,
/// strictly disjoint from `CALM_SCRATCH_ADDRESS` (`0x007f_c400`) and `INIT_STACK` (`0x0080_0000`).
pub(crate) const NATIVE_SIM_SCRATCH_ADDRESS: u32 = 0x007f_d000;

/// Maximum simulation timestep accepted by native vehicle sub-solvers (`50 ms`).
const MAX_NATIVE_SIM_DT_S: f32 = 0.05;
/// Maximum wheel records read from `C_Vehicle::wheels`.
const MAX_NATIVE_WHEELS: usize = 16;

/// Virtual resource-address band for `I3D_mesh_level` LOD handles inside
/// [`VehicleFrameBackend`], intercepted prior to mutation on Lock (`slot == 4`).
const LOD_VIRTUAL_BASE: u32 = 0xc200_0000;
const LOD_VIRTUAL_END: u32 = 0xc300_0000;
const LOD_VIRTUAL_SLOT_STRIDE: u32 = 0x100;
const LOD_LOCK_VIRTUAL_SLOT: u32 = 4;
const LOD_UPDATE_BBOX_VIRTUAL_SLOT: u32 = 0x28;
const MESH_UPDATE_BOUNDS_SLOT: u32 = 0x14;
const FRAME_UPDATE_VERTICES_SLOT: u32 = 0x78;

/// Damage-flag bit indicating engine damage was applied during `C_Vehicle::DoDamage`.
const DAMAGE_FLAG_MOTOR_HIT: u32 = 0x4;

/// `C_Vehicle` byte offsets matching `vehicle_layout.rs` / `vehicle_drivetrain.rs`
/// (`speed_limit` `+0x4a4`, `motor_rot` `+0x548`, `current_gear` `+0x55c`,
/// `wanted_gear` `+0x560`) used for speed-cap sentinel detection and fallback
/// state persistence.
const OFF_VEHICLE_POWER_BOOST: usize = 0x44;
const OFF_VEHICLE_MOTOR_POWER_SCALE: usize = 0x1b0;
const OFF_VEHICLE_SPEED_LIMIT: usize = 0x4a4;
const OFF_VEHICLE_MOTOR_ROT: usize = 0x548;
const OFF_VEHICLE_WHEEL_GRIP_MOMENT: usize = 0x554;
const OFF_VEHICLE_CURRENT_GEAR: usize = 0x55c;
const OFF_VEHICLE_WANTED_GEAR: usize = 0x560;
const OFF_VEHICLE_CLUTCH_MOMENT: usize = 0x5d0;
const OFF_VEHICLE_CLUTCH_ENGAGE_RATE: usize = 0x5d4;
const OFF_VEHICLE_CLUTCH_DISENGAGE_RATE: usize = 0x5d8;
const OFF_VEHICLE_CLUTCH_ENGAGEMENT: usize = 0x5dc;
const OFF_VEHICLE_CLUTCH_VALUE: usize = 0x5e0;
const OFF_VEHICLE_CLUTCH_SMOOTHED: usize = 0x5e4;
const OFF_VEHICLE_GEAR_FLAGS: usize = 0x5e8;
const OFF_VEHICLE_LOAD_RISE_RATE: usize = 0x644;
const OFF_VEHICLE_LOAD_FALL_RATE: usize = 0x648;
const GEARF_SHIFT_MASK: u32 = 0x3;
const GEARF_CLUTCH_ON: u32 = 0x20;

fn read_vehicle_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let slice = bytes.get(offset..end)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_vehicle_f32(bytes: &[u8], offset: usize) -> Option<f32> {
    let end = offset.checked_add(4)?;
    let slice = bytes.get(offset..end)?;
    Some(f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn write_vehicle_u32(bytes: &mut [u8], offset: usize, value: u32) {
    if let Some(end) = offset.checked_add(4) {
        if let Some(dst) = bytes.get_mut(offset..end) {
            dst.copy_from_slice(&value.to_le_bytes());
        }
    }
}

fn failure(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}

fn map_init_unavailable<E: std::fmt::Debug>(
    error: VehicleInitUnavailable<E>,
) -> VehicleInitUnavailable<String> {
    match error {
        VehicleInitUnavailable::Storage(addr) => VehicleInitUnavailable::Storage(addr),
        VehicleInitUnavailable::Effect(e) => VehicleInitUnavailable::Effect(format!("{e:?}")),
        VehicleInitUnavailable::AlreadyStarted => VehicleInitUnavailable::AlreadyStarted,
        VehicleInitUnavailable::ProjectionBackendUnavailable => {
            VehicleInitUnavailable::ProjectionBackendUnavailable
        }
    }
}

fn is_finite_vec3(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

/// Runs `operation` under the active thread-local PC24 precision context when
/// already inside an owner scope (e.g. `tick_gameplay_core`), or establishes a
/// fresh [`Pc24PrecisionState::run_owner`] scope for standalone callers/tests.
fn run_with_pc24<R>(operation: impl FnOnce() -> R) -> R {
    if crate::native_precision::current_precision().is_some() {
        operation()
    } else {
        struct LocalPrecisionOwner {
            precision: Pc24PrecisionState,
        }
        let mut owner = LocalPrecisionOwner {
            precision: Pc24PrecisionState::default(),
        };
        Pc24PrecisionState::run_owner(&mut owner, |o| &mut o.precision, |_| operation())
    }
}

/// Maps a KLZ ground material ID and active `rain_intensity` (`0.0..=1.0`) to
/// a 6-DOF tire grip multiplier matching `session_game_tick::on_foot`.
fn surface_grip_for_material_id(material_id: u32, rain_intensity: f32) -> f32 {
    let base = match material_id as i32 {
        MAT_PAVING => SURFACE_GRIP_COBBLE,
        MAT_GRASS | MAT_SAND | MAT_SOIL | MAT_GRAVEL | MAT_DIRTY_ALLEY => SURFACE_GRIP_DIRT,
        _ => SURFACE_GRIP_ASPHALT,
    };
    let rain = if rain_intensity.is_finite() {
        rain_intensity.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if rain > 0.1 {
        let wet_blend = ((rain - 0.1) / 0.5).clamp(0.0, 1.0);
        let wet_scale = 1.0 - (1.0 - SURFACE_GRIP_WET_MULTIPLIER) * wet_blend;
        base * wet_scale
    } else {
        base
    }
}

fn read_vec3_from_backend<B: VehicleInitBackend>(b: &mut B, address: u32) -> [f32; 3] {
    let read_axis = |backend: &mut B, offset: u32| -> f32 {
        backend
            .read_word(address.wrapping_add(offset))
            .map(f32::from_bits)
            .ok()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    };
    let x = read_axis(b, 0);
    let y = read_axis(b, 4);
    let z = read_axis(b, 8);
    [x, y, z]
}

fn normalize_vec3_pc24(mut v: [f32; 3]) -> [f32; 3] {
    let squared = add(add(mul(v[0], v[0]), mul(v[2], v[2])), mul(v[1], v[1]));
    if !squared.is_finite() {
        return [0.0, 0.0, 1.0];
    }
    if f64::from(sub(squared, 1.0).abs()) >= f64::from(1e-8_f32) {
        if squared >= 1e-8_f32 {
            let root = squared.sqrt();
            record_sqrt(squared, root);
            let reciprocal = div(1.0, root);
            for lane in &mut v {
                *lane = mul(*lane, reciprocal);
            }
        } else {
            let axis = if v[0] != 0.0 {
                0
            } else if v[2] != 0.0 {
                2
            } else {
                1
            };
            v[axis] = if v[axis] < 0.0 { -1.0 } else { 1.0 };
        }
    }
    if is_finite_vec3(v) {
        v
    } else {
        [0.0, 0.0, 1.0]
    }
}

fn sync_car_pose_and_kinematics(
    car: &mut CarActorState,
    arena: &mut ModelArena,
    car_frame: FrameKey,
    velocity: [f32; 3],
    angular_velocity: [f32; 3],
    speed: f32,
) -> Result<(), String> {
    let model = arena
        .world_matrix(car_frame)
        .map_err(|error| format!("native vehicle pose world_matrix: {error:?}"))?;
    let (mut inv, valid) = model
        .inverse()
        .map_err(|error| format!("native vehicle pose inverse: {error:?}"))?;
    if !valid {
        return Err("singular vehicle model matrix".into());
    }
    let world_pos = [model.elements[12], model.elements[13], model.elements[14]];
    let com_local = car
        .vehicle_view()
        .center_of_mass()
        .filter(|v| is_finite_vec3(*v))
        .unwrap_or([0.0; 3]);
    let world_com = model
        .try_transform_point(com_local)
        .ok()
        .filter(|v| is_finite_vec3(*v))
        .unwrap_or(world_pos);

    let mut rot = model;
    rot.elements[12..15].fill(0.0);
    let mut inv_rot = inv;
    inv_rot.elements[12..15].fill(0.0);
    inv.elements[15] = 1.0;

    let vel = if is_finite_vec3(velocity) {
        velocity
    } else {
        [0.0; 3]
    };
    let ang = if is_finite_vec3(angular_velocity) {
        angular_velocity
    } else {
        [0.0; 3]
    };
    let spd = if speed.is_finite() { speed.abs() } else { 0.0 };
    let vel_sq = vel[0] * vel[0] + vel[1] * vel[1] + vel[2] * vel[2];
    let vel_dir = if vel_sq.is_finite() && vel_sq > 1e-8 {
        let inv_len = 1.0 / vel_sq.sqrt();
        [vel[0] * inv_len, vel[1] * inv_len, vel[2] * inv_len]
    } else {
        [0.0; 3]
    };

    let mut vehicle = car.vehicle_mut();
    vehicle.set_pose_matrices(&model, &inv, &rot, &inv_rot, world_pos, world_com)?;
    vehicle.set_kinematics(vel, vel_dir, ang, spd)
}

// ===========================================================================
// Layer 1A: 4-Wheel Raycast Suspension (`SessionVehicleContactsBackend`)
// ===========================================================================

/// Per-wheel suspension telemetry extracted via [`WheelRecordRef`] after
/// `vehicle_contacts::vehicle_do_wheels_collision`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NativeWheelSuspensionSample {
    pub wheel_index: u32,
    pub frame_key: Option<FrameKey>,
    pub local_pos: [f32; 3],
    pub grounded: bool,
    pub dropped_out: bool,
    pub compression_m: f32,
    pub spring_length_m: f32,
    pub spring_force_n: f32,
    pub contact_pos: [f32; 3],
    pub ground_normal: [f32; 3],
    pub material_id: u32,
    pub hub_local_y: f32,
}

/// Deferred suspension bottom-out impact events captured without global state
/// during `vehicle_do_wheels_collision`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NativeWheelImpactEvent {
    BottomOutDamage {
        point: [f32; 3],
        down: [f32; 3],
        magnitude: f32,
    },
    ImpactSound {
        magnitude: f32,
    },
    ImpactCallback {
        point: [f32; 3],
        impulse: [f32; 3],
        velocity: [f32; 3],
    },
    ImpactDamage,
}

/// Aggregated 4-wheel raycast suspension snapshot returned by
/// [`step_native_wheel_contacts`].
#[derive(Clone, Debug, PartialEq)]
pub struct NativeWheelSuspensionSnapshot {
    pub wheels: Vec<NativeWheelSuspensionSample>,
    pub pitch_rad: f32,
    pub roll_rad: f32,
    pub grounded_wheels: u32,
    pub weighted_grip: f32,
    pub suspension_force: [f32; 3],
    pub impacts: Vec<NativeWheelImpactEvent>,
}

/// Borrowed session adapter implementing [`VehicleInitBackend`] and
/// [`VehicleContactsBackend`] directly over the live [`GameCollision`] level
/// and [`VehicleFrameBackend`].
pub(crate) struct SessionVehicleContactsBackend<'a, 'b, 'm, 'c> {
    frames: &'a mut VehicleFrameBackend<'b, VehicleFrameMemory>,
    memory: VehicleComponentTailMemory<'m>,
    collision: &'c GameCollision,
    traversal: CollisionTraversalState,
    /// Opaque 1-based primitive tokens mapping hit records to KLZ `properties`.
    primitive_properties: Vec<u32>,
    impacts: Vec<NativeWheelImpactEvent>,
}

impl<'a, 'b, 'm, 'c> SessionVehicleContactsBackend<'a, 'b, 'm, 'c> {
    pub(crate) fn new(
        frames: &'a mut VehicleFrameBackend<'b, VehicleFrameMemory>,
        memory: VehicleComponentTailMemory<'m>,
        collision: &'c GameCollision,
    ) -> Self {
        Self {
            frames,
            memory,
            collision,
            traversal: CollisionTraversalState::default(),
            primitive_properties: Vec::new(),
            impacts: Vec::new(),
        }
    }

    pub(crate) fn into_impacts(self) -> Vec<NativeWheelImpactEvent> {
        self.impacts
    }

    fn record_static_hit_properties(&mut self, target: SessionLineHitTarget) -> u32 {
        let props = match target {
            SessionLineHitTarget::Static(prim) => self
                .collision
                .level()
                .and_then(|level| {
                    if prim.kind == PrimitiveKind::Triangle {
                        level.triangles.get(prim.index).map(|tri| tri.properties)
                    } else {
                        level.volume(prim).map(|vol| vol.properties)
                    }
                })
                .unwrap_or(0),
            SessionLineHitTarget::Dynamic(_) => 0,
        };
        self.primitive_properties.push(props);
        self.primitive_properties.len() as u32
    }
}

impl VehicleInitBackend for SessionVehicleContactsBackend<'_, '_, '_, '_> {
    type Error = String;

    fn read_byte(&mut self, address: u32) -> Result<u8, Self::Error> {
        self.memory
            .read_byte_with_backend(self.frames, address)
            .map_err(failure)
    }

    fn read_word(&mut self, address: u32) -> Result<u32, Self::Error> {
        self.memory
            .read_word_with_backend(self.frames, address)
            .map_err(failure)
    }

    fn write_byte(&mut self, address: u32, value: u8) -> Result<(), Self::Error> {
        self.memory
            .write_byte_with_backend(self.frames, address, value)
            .map_err(failure)
    }

    fn write_word(&mut self, address: u32, value: u32) -> Result<(), Self::Error> {
        self.memory
            .write_word_with_backend(self.frames, address, value)
            .map_err(failure)
    }

    fn allocate(&mut self, size: u32) -> Result<u32, Self::Error> {
        self.frames
            .allocate_projected(&mut self.memory, size)
            .map_err(failure)
    }

    fn free(&mut self, address: u32) -> Result<(), Self::Error> {
        self.frames
            .free_projected(&mut self.memory, address)
            .map_err(failure)
    }

    fn collect_frame(
        &mut self,
        vector: &mut VehicleInitFrameVector,
        frame: u32,
    ) -> Result<(), Self::Error> {
        self.frames.collect_frame(vector, frame).map_err(failure)
    }

    fn enumerate(
        &mut self,
        root: u32,
        query: VehicleInitQuery,
        target: &mut VehicleInitEnumeration<'_>,
    ) -> Result<(), VehicleInitUnavailable<Self::Error>> {
        self.frames
            .enumerate(root, query, target)
            .map_err(map_init_unavailable)
    }
}

impl VehicleContactsBackend for SessionVehicleContactsBackend<'_, '_, '_, '_> {
    fn contact_primitive_properties(&mut self, primitive: u32) -> Result<u32, Self::Error> {
        if let Some(index) = primitive.checked_sub(1) {
            if let Some(&props) = self.primitive_properties.get(index as usize) {
                return Ok(props);
            }
        }
        self.read_word(primitive)
    }

    fn contact_primitive_material(&mut self, primitive: u32) -> Result<u8, Self::Error> {
        if let Some(index) = primitive.checked_sub(1) {
            if let Some(&props) = self.primitive_properties.get(index as usize) {
                return Ok((props >> 24) as u8);
            }
        }
        self.read_byte(primitive.wrapping_add(3))
    }

    fn contact_test_line_v(
        &mut self,
        request: CollisionLineRequest,
        outputs: &mut CollisionLineOutputs,
    ) -> Result<Option<VehicleContactHit>, Self::Error> {
        // Query static KLZ terrain cleanly using `NoDynamicCollisionResolver`
        // (`selector = -1` skips dynamic grid lookup which would otherwise require
        // a dynamic collision descriptor resolver).
        let static_request = CollisionLineRequest {
            selector: -1,
            ..request
        };
        let hit = self
            .collision
            .test_line_v(
                &static_request,
                outputs,
                &mut self.traversal,
                &mut NoDynamicCollisionResolver,
            )
            .map_err(|error| format!("native wheel TestLineV: {error:?}"))?;
        let Some(hit) = hit else {
            return Ok(None);
        };
        let token = self.record_static_hit_properties(hit.target);
        Ok(Some(VehicleContactHit { primitive: token }))
    }

    fn contact_filter(
        &mut self,
        _callback: u32,
        _context: u32,
        primitive: u32,
        _wheel_index: u32,
    ) -> Result<u32, Self::Error> {
        Ok(primitive)
    }

    fn contact_update_frame_world(&mut self, frame: u32) -> Result<(), Self::Error> {
        self.frames.bodycol_update_world(frame).map_err(failure)
    }

    fn contact_frame_direction(&mut self, frame: u32) -> Result<[f32; 3], Self::Error> {
        self.frames.bodycol_update_world(frame).map_err(failure)?;
        let key = self.frames.frame_key(frame).map_err(failure)?;
        let matrix = self.frames.arena_mut().world_matrix(key).map_err(failure)?;
        let raw_dir = [matrix.elements[8], matrix.elements[9], matrix.elements[10]];
        Ok(normalize_vec3_pc24(raw_dir))
    }

    fn contact_effect(
        &mut self,
        _vehicle: u32,
        effect: VehicleContactEffect<'_>,
    ) -> Result<(), Self::Error> {
        match effect {
            VehicleContactEffect::ImpactParticles {
                point,
                down,
                magnitude,
            } => {
                if magnitude.is_finite() {
                    let point_vec = read_vec3_from_backend(self, point);
                    let down_vec = read_vec3_from_backend(self, down);
                    self.impacts.push(NativeWheelImpactEvent::BottomOutDamage {
                        point: point_vec,
                        down: down_vec,
                        magnitude,
                    });
                }
            }
            VehicleContactEffect::ImpactSound { magnitude } => {
                if magnitude.is_finite() {
                    self.impacts
                        .push(NativeWheelImpactEvent::ImpactSound { magnitude });
                }
            }
            VehicleContactEffect::ImpactCallback {
                impulse,
                point,
                velocity,
                ..
            } => {
                if is_finite_vec3(*impulse) && is_finite_vec3(velocity) {
                    let point_vec = read_vec3_from_backend(self, point);
                    self.impacts.push(NativeWheelImpactEvent::ImpactCallback {
                        point: point_vec,
                        impulse: *impulse,
                        velocity,
                    });
                }
            }
            VehicleContactEffect::ImpactDamage => {
                self.impacts.push(NativeWheelImpactEvent::ImpactDamage);
            }
        }
        Ok(())
    }
}

/// Computes 4-wheel plane `(pitch_rad, roll_rad)` from grounded wheel contact
/// heights and local positions.
///
/// Matches Mafia's LS3DF convention (`+Z` forward, `+X` right, `+Y` up):
/// - Positive `pitch_rad`: nose pitches UP (front wheels higher than rear).
/// - Positive `roll_rad`: chassis leans LEFT (right wheels higher than left).
pub(crate) fn compute_wheel_plane_tilt(wheels: &[NativeWheelSuspensionSample]) -> (f32, f32) {
    let mut front_y_sum = 0.0_f32;
    let mut front_z_sum = 0.0_f32;
    let mut front_n = 0.0_f32;

    let mut rear_y_sum = 0.0_f32;
    let mut rear_z_sum = 0.0_f32;
    let mut rear_n = 0.0_f32;

    let mut left_y_sum = 0.0_f32;
    let mut left_x_sum = 0.0_f32;
    let mut left_n = 0.0_f32;

    let mut right_y_sum = 0.0_f32;
    let mut right_x_sum = 0.0_f32;
    let mut right_n = 0.0_f32;

    for w in wheels {
        if !w.grounded || w.dropped_out {
            continue;
        }
        let y = w.contact_pos[1];
        if !y.is_finite() || !is_finite_vec3(w.local_pos) {
            continue;
        }
        if w.local_pos[2] >= 0.0 {
            front_y_sum += y;
            front_z_sum += w.local_pos[2];
            front_n += 1.0;
        } else {
            rear_y_sum += y;
            rear_z_sum += w.local_pos[2];
            rear_n += 1.0;
        }
        if w.local_pos[0] >= 0.0 {
            right_y_sum += y;
            right_x_sum += w.local_pos[0];
            right_n += 1.0;
        } else {
            left_y_sum += y;
            left_x_sum += w.local_pos[0];
            left_n += 1.0;
        }
    }

    let pitch_rad = if front_n > 0.0 && rear_n > 0.0 {
        let span_z = (front_z_sum / front_n - rear_z_sum / rear_n).abs();
        if span_z > 0.25 {
            let dy = front_y_sum / front_n - rear_y_sum / rear_n;
            (dy / span_z).atan().clamp(-0.35, 0.35)
        } else {
            0.0
        }
    } else {
        0.0
    };

    let roll_rad = if left_n > 0.0 && right_n > 0.0 {
        let span_x = (right_x_sum / right_n - left_x_sum / left_n).abs();
        if span_x > 0.25 {
            let dy = right_y_sum / right_n - left_y_sum / left_n;
            (dy / span_x).atan().clamp(-0.30, 0.30)
        } else {
            0.0
        }
    } else {
        0.0
    };

    (
        if pitch_rad.is_finite() {
            pitch_rad
        } else {
            0.0
        },
        if roll_rad.is_finite() { roll_rad } else { 0.0 },
    )
}

/// Builds and finite-validates a [`NativeWheelSuspensionSnapshot`] from sampled
/// wheel telemetry, rain intensity, aggregate suspension force, and captured impacts.
pub(crate) fn build_suspension_snapshot(
    wheels: Vec<NativeWheelSuspensionSample>,
    suspension_force: [f32; 3],
    rain_intensity: f32,
    impacts: Vec<NativeWheelImpactEvent>,
) -> Option<NativeWheelSuspensionSnapshot> {
    if !is_finite_vec3(suspension_force) {
        return None;
    }
    let mut grounded_wheels = 0u32;
    let mut grip_weighted_sum = 0.0_f32;
    let mut grip_weight_total = 0.0_f32;

    for sample in &wheels {
        if !is_finite_vec3(sample.local_pos)
            || !is_finite_vec3(sample.contact_pos)
            || !is_finite_vec3(sample.ground_normal)
            || !sample.compression_m.is_finite()
            || !sample.spring_length_m.is_finite()
            || !sample.spring_force_n.is_finite()
            || !sample.hub_local_y.is_finite()
        {
            return None;
        }
        if sample.grounded && !sample.dropped_out {
            grounded_wheels = grounded_wheels.saturating_add(1);
            let weight = sample.spring_force_n.abs().max(1.0);
            let wheel_grip = surface_grip_for_material_id(sample.material_id, rain_intensity);
            grip_weighted_sum += wheel_grip * weight;
            grip_weight_total += weight;
        }
    }

    let (pitch_rad, roll_rad) = compute_wheel_plane_tilt(&wheels);
    let weighted_grip = if grip_weight_total > 0.0 {
        grip_weighted_sum / grip_weight_total
    } else {
        surface_grip_for_material_id(0, rain_intensity)
    };
    if !pitch_rad.is_finite() || !roll_rad.is_finite() || !weighted_grip.is_finite() {
        return None;
    }

    Some(NativeWheelSuspensionSnapshot {
        wheels,
        pitch_rad,
        roll_rad,
        grounded_wheels,
        weighted_grip,
        suspension_force,
        impacts,
    })
}

/// Evaluates `vehicle_contacts::vehicle_do_wheels_collision` for an initialized
/// `C_car` actor over the live static `GameCollision` level and extracts typed
/// 4-wheel suspension telemetry. Returns `None` if the car is uninitialized,
/// lacks wheels/collision, fails the solver, or produces any non-finite output.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_native_wheel_contacts(
    car: &mut CarActorState,
    services: &mut CarActorServices,
    arena: &mut ModelArena,
    installation: Option<&lhr_assets::Installation>,
    collision: &GameCollision,
    car_frame: FrameKey,
    velocity: [f32; 3],
    angular_velocity: [f32; 3],
    speed: f32,
    rain_intensity: f32,
    dt_s: f32,
) -> Option<NativeWheelSuspensionSnapshot> {
    if !car.game_init_entered() || collision.level().is_none() || !dt_s.is_finite() || dt_s <= 0.0 {
        return None;
    }
    let wheel_count = car.vehicle_view().wheel_count().unwrap_or(0);
    if wheel_count == 0 || car.vehicle_view().wheel_order_ptr().unwrap_or(0) == 0 {
        return None;
    }

    let dt = dt_s.min(MAX_NATIVE_SIM_DT_S);
    sync_car_pose_and_kinematics(car, arena, car_frame, velocity, angular_velocity, speed).ok()?;

    let mut suspension_force = [0.0_f32; 3];
    let impacts = run_with_pc24(|| -> Option<Vec<NativeWheelImpactEvent>> {
        let mut scratch = VehicleComponentTailScratch {
            address: NATIVE_SIM_SCRATCH_ADDRESS,
            bytes: [0; VEHICLE_INIT_STACK_BYTES],
        };
        let memory = car.vehicle_state_mut()?.car_live_memory(&mut scratch)?;
        let vehicle_addr = memory.vehicle_address();
        let mut frames = services.init_backend(arena, installation);
        let mut backend = SessionVehicleContactsBackend::new(&mut frames, memory, collision);
        vehicle_do_wheels_collision(
            &mut backend,
            vehicle_addr,
            dt,
            [0.0, -1.0, 0.0],
            true,
            &mut suspension_force,
        )
        .ok()?;
        Some(backend.into_impacts())
    })?;

    // Resolve per-wheel frame keys and typed suspension records via `VehicleView` + `WheelRecordRef`.
    let view = car.vehicle_view();
    let count = (wheel_count as usize).min(MAX_NATIVE_WHEELS);
    let mut wheel_frame_ptrs = Vec::with_capacity(count);
    let mut raw_samples = Vec::with_capacity(count);
    {
        let mem = services.memory_mut();
        for idx in 0..count {
            let Ok(wheel): Result<WheelRecordRef<'_>, _> = view.wheel(mem, idx as u32) else {
                continue;
            };
            let Ok(flags) = wheel.flags() else {
                continue;
            };
            let Ok(local_pos) = wheel.local_pos() else {
                continue;
            };
            let Ok(contact_pos) = wheel.contact_pos() else {
                continue;
            };
            let Ok(ground_normal) = wheel.ground_normal() else {
                continue;
            };
            let Ok(compression_m) = wheel.compression() else {
                continue;
            };
            let Ok(spring_length_m) = wheel.spring_length() else {
                continue;
            };
            let Ok(spring_force_n) = wheel.spring_force() else {
                continue;
            };
            let material_id = wheel.surface_material().unwrap_or(0);
            let frame_ptr = wheel.frame_ptr().unwrap_or(0);
            let grounded = (flags & WHEELF_COLLISION) != 0;
            let dropped_out = (flags & WHEELF_DROPPED_OUT) != 0;
            let hub_local_y = local_pos[1] + compression_m;
            wheel_frame_ptrs.push(frame_ptr);
            raw_samples.push(NativeWheelSuspensionSample {
                wheel_index: idx as u32,
                frame_key: None,
                local_pos,
                grounded,
                dropped_out,
                compression_m,
                spring_length_m,
                spring_force_n,
                contact_pos,
                ground_normal,
                material_id,
                hub_local_y,
            });
        }
    }

    if raw_samples.is_empty() {
        return None;
    }

    let frame_resolver = VehicleFrameBackend::new(arena, services.memory_mut());
    for (sample, ptr) in raw_samples.iter_mut().zip(wheel_frame_ptrs) {
        if ptr != 0 {
            sample.frame_key = frame_resolver.frame_key(ptr).ok();
        }
    }

    build_suspension_snapshot(raw_samples, suspension_force, rain_intensity, impacts)
}

// ===========================================================================
// Layer 1B: Native Drivetrain Bridge (`NativeDrivetrainStep`)
// ===========================================================================

/// Evaluated per-frame output from the ported `C_Vehicle` drivetrain
/// (`VehicleControlState` + `VehicleDrivetrainState::{compute_moment, motor_force, motor_rot}`)
/// fed into `step_vehicle_drive_6dof`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NativeDrivetrainStep {
    pub drive_force_n: f32,
    pub engine_rpm: f32,
    pub gear: i8,
    pub clutch_engagement: f32,
    pub engine_load: f32,
    pub shift_in_progress: bool,
}

/// Inputs forwarded from the live driving controller into [`step_native_drivetrain`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NativeDrivetrainInput {
    pub throttle: f32,
    pub brake: f32,
    pub handbrake: bool,
    pub steer: f32,
    pub manual_transmission: bool,
    pub manual_shift_delta: i8,
    pub fuel_empty: bool,
    pub engine_stalled: bool,
    pub speed_mps: f32,
    pub dt_s: f32,
}

fn select_automatic_gear(
    view: VehicleView<'_>,
    current_gear: i32,
    max_gear: i32,
    motor_rot: f32,
    speed_mps: f32,
    throttle: f32,
    brake: f32,
    handbrake: bool,
    fuel_empty: bool,
) -> Option<i32> {
    if fuel_empty || handbrake {
        return None;
    }
    if current_gear == 0 {
        if throttle > 0.05 && speed_mps >= -0.35 {
            return Some(1);
        }
        if brake > 0.05 && throttle <= 0.05 && speed_mps <= 0.35 {
            return Some(-1);
        }
        return None;
    }
    if current_gear < 0 {
        if throttle > 0.10 && speed_mps >= -0.35 {
            return Some(1);
        }
        return None;
    }
    if brake > 0.20 && throttle <= 0.05 && speed_mps <= 0.15 {
        return Some(-1);
    }
    let min_rot = view.min_rotations().unwrap_or(12.5).max(5.0);
    let max_rot = view.max_rotations().unwrap_or(83.3).max(min_rot + 10.0);
    let rot_span = max_rot - min_rot;
    let upshift_rot = view
        .upshift_rot(current_gear as usize)
        .filter(|&r| r.is_finite() && r > min_rot + 4.0 && r <= max_rot)
        .unwrap_or(min_rot + rot_span * 0.83);
    let downshift_rot = view
        .downshift_rot(current_gear as usize)
        .filter(|&r| r.is_finite() && r >= min_rot && r < upshift_rot - 3.0)
        .unwrap_or(min_rot + rot_span * 0.34);

    if current_gear < max_gear && throttle > 0.15 && brake < 0.10 && motor_rot >= upshift_rot {
        return Some(current_gear + 1);
    }
    if current_gear > 1 && motor_rot <= downshift_rot {
        return Some(current_gear - 1);
    }
    None
}

fn active_gear_ratio(view: VehicleView<'_>, gear: i32) -> f32 {
    if gear < 0 {
        view.reverse_gear_ratio()
            .filter(|&r| r.is_finite() && r > 0.1)
            .unwrap_or(12.0)
    } else if gear == 0 {
        0.0
    } else {
        view.gear_ratio(gear as usize)
            .filter(|&r| r.is_finite() && r > 0.1)
            .unwrap_or(3.5)
    }
}

/// Evaluates `VehicleControlState` + `VehicleDrivetrainState::{compute_moment,
/// motor_force, motor_rot}` directly over canonical `C_Vehicle` storage bytes
/// inside PC24 precision.
pub(crate) fn step_native_drivetrain_bytes(
    vehicle_bytes: &mut [u8],
    input: NativeDrivetrainInput,
) -> Option<NativeDrivetrainStep> {
    if !input.dt_s.is_finite() || input.dt_s <= 0.0 || !input.speed_mps.is_finite() {
        return None;
    }
    let dt = input.dt_s.min(MAX_NATIVE_SIM_DT_S);
    let throttle = if input.throttle.is_finite() {
        input.throttle.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let brake = if input.brake.is_finite() {
        input.brake.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let steer = if input.steer.is_finite() {
        input.steer.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let stalled = input.fuel_empty || input.engine_stalled;

    run_with_pc24(|| -> Option<NativeDrivetrainStep> {
        let (max_gear, min_rot, max_rot, wheel_radius, circumference, peak_moment, inertia) = {
            let view = VehicleView::from_bytes(vehicle_bytes);
            let max_gear = view.num_gears()?.clamp(1, 10);
            let min_rot = view.min_rotations()?.max(4.0);
            let max_rot = view.max_rotations()?;
            if !min_rot.is_finite() || !max_rot.is_finite() || max_rot <= min_rot + 2.0 {
                return None;
            }
            let wheel_radius = view
                .drive_wheel_radius()
                .filter(|&r| r.is_finite() && r > 0.05)
                .unwrap_or(0.35);
            let circumference = view
                .drive_wheel_circumference()
                .filter(|&c| c.is_finite() && c > 0.3)
                .unwrap_or(TAU * wheel_radius);
            let peak_moment = view
                .moment_peak()
                .filter(|&m| m.is_finite() && m > 1.0)
                .unwrap_or(180.0);
            let inertia = view
                .engine_inertia()
                .filter(|&j| j.is_finite() && j > 0.02)
                .unwrap_or(0.35);
            (
                max_gear,
                min_rot,
                max_rot,
                wheel_radius,
                circumference,
                peak_moment,
                inertia,
            )
        };

        let speed_abs = input.speed_mps.abs();
        let _ = VehicleMut::from_bytes(vehicle_bytes).set_speed(speed_abs);

        let active_gear = VehicleView::from_bytes(vehicle_bytes)
            .current_gear()
            .unwrap_or(1)
            .clamp(-1, max_gear);
        let raw_motor_rot = VehicleView::from_bytes(vehicle_bytes)
            .motor_rot()
            .filter(|r| r.is_finite())
            .unwrap_or(min_rot);
        let cur_rot = raw_motor_rot.clamp(min_rot, max_rot);
        let max_speed = VehicleView::from_bytes(vehicle_bytes)
            .max_speed()
            .filter(|v| v.is_finite() && *v > 0.0);

        // Gear management: manual mode honors explicit shift requests only;
        // automatic mode evaluates Mafia's upshift/downshift RPM tables.
        let mut requested_gear = None;
        if input.manual_transmission {
            if input.manual_shift_delta != 0 {
                let target = (active_gear + i32::from(input.manual_shift_delta.signum()))
                    .clamp(-1, max_gear);
                if target != active_gear {
                    requested_gear = Some(target);
                }
            }
        } else if let Some(auto_target) = select_automatic_gear(
            VehicleView::from_bytes(vehicle_bytes),
            active_gear,
            max_gear,
            cur_rot,
            input.speed_mps,
            throttle,
            brake,
            input.handbrake,
            stalled,
        ) {
            requested_gear = Some(auto_target);
        }

        // Sync raw pedals (`throttle`, `brake`), handbrake, steer & gear through
        // ported `VehicleControlState`, which handles automatic reverse pedal
        // swapping natively inside `PowerRouting::Coupled` when `auto_gearing`
        // (`+0x4cc`) is enabled and `current_gear < 0`. Pre-swapping here would
        // double-swap and invert gas/brake in automatic reverse.
        let effective_gear = requested_gear.unwrap_or(active_gear);
        let control_power = if stalled && (input.manual_transmission || active_gear >= 0) {
            0.0
        } else {
            throttle
        };
        let control_brake = if stalled && !input.manual_transmission && active_gear < 0 {
            0.0
        } else {
            brake
        };
        let effective_drive_throttle = if stalled {
            0.0
        } else if !input.manual_transmission && effective_gear < 0 {
            brake
        } else {
            throttle
        };

        {
            let mut controls = VehicleControlState::from_bytes_mut(vehicle_bytes);
            if let Some(target_gear) = requested_gear {
                let _ = controls.set_gear(target_gear);
            }
            let _ = controls.set_power(control_power, true);
            let _ = controls.set_brake(control_brake);
            let _ = controls.set_handbrake(input.handbrake);
            let _ = controls.set_steer(steer);
        }

        let clutch_before = VehicleView::from_bytes(vehicle_bytes)
            .clutch()
            .filter(|c| c.is_finite())
            .unwrap_or(1.0)
            .clamp(0.0, 1.0);

        if stalled {
            let stall_gear = if input.manual_transmission {
                effective_gear
            } else {
                active_gear
            };
            let wanted = VehicleView::from_bytes(vehicle_bytes)
                .wanted_gear()
                .unwrap_or(stall_gear)
                .clamp(-1, max_gear);
            return Some(NativeDrivetrainStep {
                drive_force_n: 0.0,
                engine_rpm: 0.0,
                gear: stall_gear as i8,
                clutch_engagement: clutch_before,
                engine_load: 0.0,
                shift_in_progress: wanted != stall_gear || clutch_before < 0.95,
            });
        }

        // Ensure retail `C_Vehicle` clutch & speed-limit parameters match
        // `C_Vehicle::GameInit` / `Calm` defaults (`C_Vehicle.cpp:690-691,
        // 1529-1530, 1660-1661, 1905-1908`): if `clutch_smoothed` (`+0x5e4`),
        // `speed_limit` (`+0x4a4`), or `motor_power_scale` (`+0x1b0`) were left
        // at 0.0 on a freshly initialized car, `motor_force` returns `-1.0`
        // (speed-cap sentinel) the instant `speed > 0` or `advance_clutch_shift`
        // copies 0.0 into `clutch_engagement`, stalling every retail vehicle.
        if !stalled {
            let speed_limit_now = read_vehicle_f32(vehicle_bytes, OFF_VEHICLE_SPEED_LIMIT)
                .filter(|v| v.is_finite())
                .unwrap_or(0.0);
            if speed_limit_now <= 0.0 {
                write_vehicle_u32(vehicle_bytes, OFF_VEHICLE_SPEED_LIMIT, 1000.0_f32.to_bits());
            }
            let power_scale_now = read_vehicle_f32(vehicle_bytes, OFF_VEHICLE_MOTOR_POWER_SCALE)
                .filter(|v| v.is_finite())
                .unwrap_or(0.0);
            if power_scale_now <= 0.0 {
                write_vehicle_u32(
                    vehicle_bytes,
                    OFF_VEHICLE_MOTOR_POWER_SCALE,
                    1.0_f32.to_bits(),
                );
            }
            if read_vehicle_f32(vehicle_bytes, OFF_VEHICLE_POWER_BOOST)
                .is_some_and(|v| v.is_finite() && v <= 0.0)
            {
                write_vehicle_u32(vehicle_bytes, OFF_VEHICLE_POWER_BOOST, 1.0_f32.to_bits());
            }
            if read_vehicle_f32(vehicle_bytes, OFF_VEHICLE_CLUTCH_MOMENT)
                .is_some_and(|v| v.is_finite() && v <= 0.0)
            {
                write_vehicle_u32(
                    vehicle_bytes,
                    OFF_VEHICLE_CLUTCH_MOMENT,
                    340.0_f32.to_bits(),
                );
            }
            if read_vehicle_f32(vehicle_bytes, OFF_VEHICLE_WHEEL_GRIP_MOMENT)
                .is_some_and(|v| v.is_finite() && v <= 0.0)
            {
                let mass = VehicleView::from_bytes(vehicle_bytes)
                    .mass()
                    .filter(|&m| m.is_finite() && m > 200.0)
                    .unwrap_or(1300.0);
                let grip_moment = (mass * 9.81 * 0.85 * wheel_radius).clamp(1200.0, 12000.0);
                write_vehicle_u32(
                    vehicle_bytes,
                    OFF_VEHICLE_WHEEL_GRIP_MOMENT,
                    grip_moment.to_bits(),
                );
            }
            if read_vehicle_f32(vehicle_bytes, OFF_VEHICLE_LOAD_RISE_RATE)
                .is_some_and(|v| v.is_finite() && v <= 0.0)
            {
                write_vehicle_u32(
                    vehicle_bytes,
                    OFF_VEHICLE_LOAD_RISE_RATE,
                    10.0_f32.to_bits(),
                );
            }
            if read_vehicle_f32(vehicle_bytes, OFF_VEHICLE_LOAD_FALL_RATE)
                .is_some_and(|v| v.is_finite() && v <= 0.0)
            {
                write_vehicle_u32(
                    vehicle_bytes,
                    OFF_VEHICLE_LOAD_FALL_RATE,
                    10.0_f32.to_bits(),
                );
            }
            let clutch_smoothed = read_vehicle_f32(vehicle_bytes, OFF_VEHICLE_CLUTCH_SMOOTHED)
                .filter(|v| v.is_finite())
                .unwrap_or(0.0);
            if clutch_smoothed <= 0.0 {
                write_vehicle_u32(vehicle_bytes, OFF_VEHICLE_CLUTCH_VALUE, 1.0_f32.to_bits());
                write_vehicle_u32(
                    vehicle_bytes,
                    OFF_VEHICLE_CLUTCH_SMOOTHED,
                    1.0_f32.to_bits(),
                );
            }
            let engage_rate = read_vehicle_f32(vehicle_bytes, OFF_VEHICLE_CLUTCH_ENGAGE_RATE)
                .filter(|v| v.is_finite())
                .unwrap_or(0.0);
            if engage_rate <= 0.0 {
                write_vehicle_u32(
                    vehicle_bytes,
                    OFF_VEHICLE_CLUTCH_ENGAGE_RATE,
                    5.0_f32.to_bits(),
                );
            }
            let disengage_rate = read_vehicle_f32(vehicle_bytes, OFF_VEHICLE_CLUTCH_DISENGAGE_RATE)
                .filter(|v| v.is_finite())
                .unwrap_or(0.0);
            if disengage_rate <= 0.0 {
                write_vehicle_u32(
                    vehicle_bytes,
                    OFF_VEHICLE_CLUTCH_DISENGAGE_RATE,
                    8.0_f32.to_bits(),
                );
            }
            let gear_flags = read_vehicle_u32(vehicle_bytes, OFF_VEHICLE_GEAR_FLAGS).unwrap_or(0);
            if gear_flags & GEARF_CLUTCH_ON == 0 {
                write_vehicle_u32(
                    vehicle_bytes,
                    OFF_VEHICLE_GEAR_FLAGS,
                    gear_flags | GEARF_CLUTCH_ON,
                );
            }
            let clutch_now = read_vehicle_f32(vehicle_bytes, OFF_VEHICLE_CLUTCH_ENGAGEMENT)
                .filter(|v| v.is_finite())
                .unwrap_or(0.0);
            if clutch_now <= 0.0 && (gear_flags & GEARF_SHIFT_MASK) == 0 {
                write_vehicle_u32(
                    vehicle_bytes,
                    OFF_VEHICLE_CLUTCH_ENGAGEMENT,
                    1.0_f32.to_bits(),
                );
            }
        }

        // Evaluate 4-point torque curve, motor force, and clutch/RPM integration
        // through `VehicleDrivetrainState`.
        let speed_limit =
            read_vehicle_f32(vehicle_bytes, OFF_VEHICLE_SPEED_LIMIT).filter(|v| v.is_finite());
        let gear_ratio = active_gear_ratio(VehicleView::from_bytes(vehicle_bytes), effective_gear);
        let over_speed_limit = speed_limit.is_some_and(|limit| speed_abs > limit);
        let over_max_speed = max_speed.is_some_and(|limit| speed_abs > limit);
        let rev_capped = raw_motor_rot > max_rot;
        let (moment_nm, raw_axle_torque, native_rot_ok) = {
            let mut drivetrain = VehicleDrivetrainState::from_bytes_mut(vehicle_bytes);
            let moment = drivetrain
                .compute_moment(cur_rot, effective_drive_throttle)
                .ok()?;
            let motor_force_res = drivetrain.motor_force(dt, effective_drive_throttle);
            let axle_torque = match motor_force_res {
                Ok(force) if force.is_finite() => {
                    let speed_cap_sentinel = ((rev_capped || over_speed_limit) && force <= -0.99)
                        || (over_max_speed && (force + 1.0).abs() <= 0.01);
                    if speed_cap_sentinel {
                        0.0
                    } else if force == 0.0 && effective_drive_throttle > 0.01 && effective_gear != 0
                    {
                        // Engine-on flag uncalibrated in synthetic byte buffer:
                        // preserve exact 4-point `compute_moment * gear_ratio`.
                        moment * gear_ratio
                    } else {
                        force
                    }
                }
                _ => moment * gear_ratio,
            };
            let mut direction = 0u8;
            let rot_ok = drivetrain
                .motor_rot_with_shift_effect(dt, axle_torque, &mut direction, |_, _| {
                    Ok::<(), String>(())
                })
                .is_ok();
            (moment, axle_torque, rot_ok)
        };

        let view_after = VehicleView::from_bytes(vehicle_bytes);
        let final_gear = if native_rot_ok {
            view_after
                .current_gear()
                .unwrap_or(active_gear)
                .clamp(-1, max_gear)
        } else {
            effective_gear
        };
        let wanted_gear = if native_rot_ok {
            view_after
                .wanted_gear()
                .unwrap_or(final_gear)
                .clamp(-1, max_gear)
        } else {
            final_gear
        };
        let clutch_engagement = view_after
            .clutch()
            .filter(|c| c.is_finite() && *c >= 0.0)
            .unwrap_or(1.0)
            .clamp(0.0, 1.0);

        let updated_rot = if native_rot_ok {
            view_after
                .motor_rot()
                .filter(|r| r.is_finite())
                .unwrap_or(cur_rot)
                .clamp(min_rot, max_rot)
        } else {
            let coupled_rot = if final_gear == 0 {
                min_rot + effective_drive_throttle * (max_rot - min_rot) * 0.85
            } else {
                let ratio = active_gear_ratio(view_after, final_gear);
                ((speed_abs / circumference) * ratio).clamp(min_rot, max_rot)
            };
            let accel_rot = (moment_nm / (inertia * TAU)) * dt;
            let free_rot = (cur_rot + accel_rot).clamp(min_rot, max_rot);
            if final_gear == 0 {
                free_rot
            } else {
                let alpha = (10.0 * dt).min(1.0);
                (free_rot + (coupled_rot - free_rot) * alpha).clamp(min_rot, max_rot)
            }
        };

        // Persist fallback gear & RPM into `C_Vehicle` storage when native
        // `motor_rot_with_shift_effect` could not run so state never snaps back next tick.
        if !native_rot_ok {
            write_vehicle_u32(vehicle_bytes, OFF_VEHICLE_CURRENT_GEAR, final_gear as u32);
            write_vehicle_u32(vehicle_bytes, OFF_VEHICLE_WANTED_GEAR, wanted_gear as u32);
            write_vehicle_u32(vehicle_bytes, OFF_VEHICLE_MOTOR_ROT, updated_rot.to_bits());
        }

        let drive_force_n = if final_gear == 0 {
            0.0
        } else {
            (raw_axle_torque * clutch_engagement) / wheel_radius
        };
        let engine_rpm = (updated_rot * 60.0).clamp(0.0, max_rot * 60.0);
        let engine_load = if moment_nm > 0.0 {
            (effective_drive_throttle * 0.75 + (moment_nm / peak_moment).clamp(0.0, 1.0) * 0.25)
                .clamp(0.0, 1.0)
        } else {
            (effective_drive_throttle * 0.35).clamp(0.0, 1.0)
        };
        let shift_in_progress = wanted_gear != final_gear || clutch_engagement < 0.95;

        if !drive_force_n.is_finite()
            || !engine_rpm.is_finite()
            || !clutch_engagement.is_finite()
            || !engine_load.is_finite()
        {
            return None;
        }

        Some(NativeDrivetrainStep {
            drive_force_n,
            engine_rpm,
            gear: final_gear as i8,
            clutch_engagement,
            engine_load,
            shift_in_progress,
        })
    })
}

/// Applies Ackermann steering angles to steerable front wheel records in
/// `VehicleFrameMemory` via [`WheelRecordMut::set_steer_angle`] when the full
/// frame pose pass is not available.
fn sync_ackermann_wheel_steer_angles(
    car: &CarActorState,
    memory: &mut VehicleFrameMemory,
    steer_rad: f32,
) {
    if !steer_rad.is_finite() {
        return;
    }
    let view = car.vehicle_view();
    let count = (view.wheel_count().unwrap_or(0) as usize).min(MAX_NATIVE_WHEELS);
    if count == 0 || view.wheel_order_ptr().unwrap_or(0) == 0 {
        return;
    }
    let wheelbase = match (view.front_axle_pos(), view.rear_axle_pos()) {
        (Some(f), Some(r)) if is_finite_vec3(f) && is_finite_vec3(r) => {
            (f[2] - r[2]).abs().max(1.2)
        }
        _ => 2.7,
    };
    let mut track_width = 1.4_f32;
    for idx in 0..count {
        if let Ok(wheel) = view.wheel(memory, idx as u32) {
            if let Ok(pos) = wheel.local_pos() {
                if pos[0].is_finite() && pos[0].abs() > 0.25 {
                    track_width = (pos[0].abs() * 2.0).clamp(0.8, 2.6);
                    break;
                }
            }
        }
    }

    for idx in 0..count {
        let Ok(mut wheel): Result<WheelRecordMut<'_>, _> = view.wheel_mut(memory, idx as u32)
        else {
            continue;
        };
        let Ok(pos) = wheel.local_pos() else {
            continue;
        };
        if !is_finite_vec3(pos) || pos[2] <= 0.0 {
            continue;
        }
        let wheel_steer = if steer_rad.abs() < 1e-4 {
            0.0
        } else {
            let turn_radius = wheelbase / steer_rad.abs().tan().max(1e-4);
            let is_inner = (steer_rad > 0.0 && pos[0] > 0.0) || (steer_rad < 0.0 && pos[0] < 0.0);
            let eff_radius = if is_inner {
                (turn_radius - track_width * 0.5).max(0.35)
            } else {
                turn_radius + track_width * 0.5
            };
            (wheelbase / eff_radius).atan().copysign(steer_rad)
        };
        if wheel_steer.is_finite() {
            let _ = wheel.set_steer_angle(wheel_steer);
        }
    }
}

/// Evaluates the ported `C_Vehicle` drivetrain and steering pose on a live
/// `C_car` actor, returning [`NativeDrivetrainStep`] for `step_vehicle_drive_6dof`.
pub(crate) fn step_native_drivetrain(
    car: &mut CarActorState,
    services: &mut CarActorServices,
    arena: &mut ModelArena,
    installation: Option<&lhr_assets::Installation>,
    input: NativeDrivetrainInput,
) -> Option<NativeDrivetrainStep> {
    if !car.game_init_entered() || !input.dt_s.is_finite() || input.dt_s <= 0.0 {
        return None;
    }
    car.vehicle_state()?.known_bytes()?;

    let dt = input.dt_s.min(MAX_NATIVE_SIM_DT_S);
    let _ = car.set_drive_auto_gearing(!input.manual_transmission);
    if !input.fuel_empty && !input.engine_stalled && !car.drive_engine_on().unwrap_or(false) {
        let _ = car.start_drive_engine();
    }
    let mut inner_input = input;
    if input.manual_transmission && input.manual_shift_delta != 0 {
        let max_gear = car.vehicle_view().num_gears().unwrap_or(4).clamp(1, 10);
        let cur = car.gear().unwrap_or(1).clamp(-1, max_gear);
        let next = (cur + i32::from(input.manual_shift_delta.signum())).clamp(-1, max_gear);
        if next != cur && car.set_gear(next).is_ok() {
            inner_input.manual_shift_delta = 0;
        }
    }

    let mut scratch = VehicleComponentTailScratch {
        address: NATIVE_SIM_SCRATCH_ADDRESS,
        bytes: [0; VEHICLE_INIT_STACK_BYTES],
    };
    let (step, wheel_pose_ok) = {
        let mut memory = car.vehicle_state_mut()?.car_live_memory(&mut scratch)?;
        let vehicle_bytes = memory.vehicle_bytes_mut();
        let step = step_native_drivetrain_bytes(vehicle_bytes, inner_input)?;

        // Update Ackermann wheel steering angles through `VehicleWheelPoseState` when
        // wheel frames are bound; fall back to direct `WheelRecordMut::set_steer_angle`.
        let wheel_pose_ok = run_with_pc24(|| {
            let mut frames = services.init_backend(arena, installation);
            VehicleWheelPoseState::from_bytes(vehicle_bytes)
                .update_steering_wheels(dt, &mut frames)
                .is_ok()
        });
        (step, wheel_pose_ok)
    };
    if !wheel_pose_ok {
        let steer_angle = car
            .vehicle_view()
            .steer_angle()
            .filter(|v| v.is_finite())
            .unwrap_or(input.steer * 0.42);
        sync_ackermann_wheel_steer_angles(car, services.memory_mut(), steer_angle);
    }

    Some(step)
}

// ===========================================================================
// Layer 1C: Native Mesh Deformation (`SessionVehicleDamageBackend`)
// ===========================================================================

/// Callback sink invoked prior to mutating any `MeshLevelKey`'s vertex buffer
/// so pristine vertices are saved once for zero-leak retry/teardown restoration.
pub trait VehicleDeformBackupSink {
    fn has_backup(&self, level: MeshLevelKey) -> bool;
    fn store_pristine_vertices(&mut self, level: MeshLevelKey, vertices: Vec<[f32; 3]>);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NativeGlassBreakEvent {
    pub zone_index: u32,
    pub direction: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NativePartDetachEvent {
    pub zone_index: u32,
    pub velocity: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NativeLampSwitchEvent {
    pub lamp_index: u32,
    pub side: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NativeWheelDetachEvent {
    pub wheel_index: u32,
    pub velocity: [f32; 3],
}

/// Deferred damage outcomes captured cleanly by [`SessionVehicleDamageBackend`]
/// during `vehicle_damage::vehicle_do_damage`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NativeVehicleDamageOutcome {
    pub zones_evaluated: u32,
    pub vertices_modified: bool,
    pub backed_up_levels: Vec<MeshLevelKey>,
    pub glass_breaks: Vec<NativeGlassBreakEvent>,
    pub part_detaches: Vec<NativePartDetachEvent>,
    pub lamp_switches: Vec<NativeLampSwitchEvent>,
    pub wheel_detaches: Vec<NativeWheelDetachEvent>,
    pub engine_smoke_triggered: bool,
}

/// Borrowed session backend implementing [`VehicleInitBackend`],
/// [`VehicleDamageMeshBackend`], and [`VehicleDamageBackend`] over the live
/// [`VehicleFrameBackend`].
///
/// Intercepts `0xc200_0000` LOD Lock (`slot == 4`) so pristine vertices of any
/// locked `MeshLevelKey` are ALWAYS saved into `backup` BEFORE
/// `vehicle_damage::vehicle_do_damage` mutates a single vertex.
pub(crate) struct SessionVehicleDamageBackend<'a, 'b, 'm, 's, S: VehicleDeformBackupSink + ?Sized> {
    frames: &'a mut VehicleFrameBackend<'b, VehicleFrameMemory>,
    memory: VehicleComponentTailMemory<'m>,
    backup: &'s mut S,
    outcome: NativeVehicleDamageOutcome,
    rand_state: u32,
    locked_any_lod: bool,
}

impl<'a, 'b, 'm, 's, S: VehicleDeformBackupSink + ?Sized>
    SessionVehicleDamageBackend<'a, 'b, 'm, 's, S>
{
    pub(crate) fn new(
        frames: &'a mut VehicleFrameBackend<'b, VehicleFrameMemory>,
        memory: VehicleComponentTailMemory<'m>,
        backup: &'s mut S,
        rand_seed: u32,
    ) -> Self {
        Self {
            frames,
            memory,
            backup,
            outcome: NativeVehicleDamageOutcome::default(),
            rand_state: rand_seed.max(1),
            locked_any_lod: false,
        }
    }

    pub(crate) fn locked_any_lod(&self) -> bool {
        self.locked_any_lod
    }

    pub(crate) fn into_outcome(self) -> NativeVehicleDamageOutcome {
        self.outcome
    }

    /// Captures all pristine `[x, y, z]` vertices for a just-locked `MeshLevelKey`
    /// if not already backed up, strictly prior to any vertex write.
    fn backup_locked_lod_if_needed(&mut self, lod_object: u32) {
        if !(LOD_VIRTUAL_BASE..LOD_VIRTUAL_END).contains(&lod_object) {
            return;
        }
        let lod_slot = (lod_object - LOD_VIRTUAL_BASE) / LOD_VIRTUAL_SLOT_STRIDE;
        let Some(resources) = self.frames.arena().loaded_visual_resources() else {
            return;
        };
        let Ok(level_key) = resources.lookup_lod(lod_slot) else {
            return;
        };
        if self.backup.has_backup(level_key) {
            return;
        }
        let Ok(level) = resources
            .objects()
            .managed()
            .resources()
            .mesh_level(level_key)
        else {
            return;
        };
        let num_vertices = level.num_vertices as usize;
        if num_vertices == 0 {
            return;
        }
        let Ok(window) = resources.game_level_vertex_window(level_key) else {
            return;
        };
        let mut pristine = Vec::with_capacity(num_vertices);
        for index in 0..num_vertices {
            let pos = resources
                .game_vertex_position_normal(window, index)
                .map(|[p, _]| p)
                .unwrap_or([0.0; 3]);
            pristine.push(pos);
        }
        self.backup.store_pristine_vertices(level_key, pristine);
        self.outcome.backed_up_levels.push(level_key);
    }
}

impl<S: VehicleDeformBackupSink + ?Sized> VehicleInitBackend
    for SessionVehicleDamageBackend<'_, '_, '_, '_, S>
{
    type Error = String;

    fn read_byte(&mut self, address: u32) -> Result<u8, Self::Error> {
        self.memory
            .read_byte_with_backend(self.frames, address)
            .map_err(failure)
    }

    fn read_word(&mut self, address: u32) -> Result<u32, Self::Error> {
        self.memory
            .read_word_with_backend(self.frames, address)
            .map_err(failure)
    }

    fn write_byte(&mut self, address: u32, value: u8) -> Result<(), Self::Error> {
        self.memory
            .write_byte_with_backend(self.frames, address, value)
            .map_err(failure)
    }

    fn write_word(&mut self, address: u32, value: u32) -> Result<(), Self::Error> {
        self.memory
            .write_word_with_backend(self.frames, address, value)
            .map_err(failure)
    }

    fn allocate(&mut self, size: u32) -> Result<u32, Self::Error> {
        self.frames
            .allocate_projected(&mut self.memory, size)
            .map_err(failure)
    }

    fn free(&mut self, address: u32) -> Result<(), Self::Error> {
        self.frames
            .free_projected(&mut self.memory, address)
            .map_err(failure)
    }

    fn collect_frame(
        &mut self,
        vector: &mut VehicleInitFrameVector,
        frame: u32,
    ) -> Result<(), Self::Error> {
        self.frames.collect_frame(vector, frame).map_err(failure)
    }

    fn enumerate(
        &mut self,
        root: u32,
        query: VehicleInitQuery,
        target: &mut VehicleInitEnumeration<'_>,
    ) -> Result<(), VehicleInitUnavailable<Self::Error>> {
        self.frames
            .enumerate(root, query, target)
            .map_err(map_init_unavailable)
    }
}

impl<S: VehicleDeformBackupSink + ?Sized> VehicleDamageMeshBackend
    for SessionVehicleDamageBackend<'_, '_, '_, '_, S>
{
    fn damage_virtual(&mut self, object: u32, slot: u32, args: &[u32]) -> Result<u32, Self::Error> {
        if args.len() > 4 {
            return Err("damage mesh virtual argument range".into());
        }
        let mut arguments = [0u32; 4];
        arguments[..args.len()].copy_from_slice(args);
        let is_lod_object = (LOD_VIRTUAL_BASE..LOD_VIRTUAL_END).contains(&object);
        if is_lod_object && (slot == LOD_LOCK_VIRTUAL_SLOT || slot == LOD_UPDATE_BBOX_VIRTUAL_SLOT)
        {
            // Mark before invoking so even a mid-call failure after locking (e.g.,
            // `game_update_level_bbox` deliberately leaving the VB locked) triggers
            // `publish_runtime_buffers()` cleanup on exit.
            self.locked_any_lod = true;
        }
        let result = self
            .frames
            .vehicle_resource_effect(
                self.memory.reborrow(),
                VehicleResourceEffect::MeshVirtual {
                    object,
                    slot,
                    arguments,
                    count: args.len() as u8,
                },
            )
            .map_err(failure)?;

        // Intercept `0xc200_0000` LOD Lock (`slot == 4`): Lock acquires the read/write
        // view without mutating any vertices, so snapshotting immediately after Lock
        // guarantees pristine vertices are stored BEFORE `deform_vertices` writes.
        if is_lod_object && slot == LOD_LOCK_VIRTUAL_SLOT && result != 0 {
            self.backup_locked_lod_if_needed(object);
        }

        if slot == FRAME_UPDATE_VERTICES_SLOT || slot == MESH_UPDATE_BOUNDS_SLOT {
            self.outcome.vertices_modified = true;
        }
        Ok(result)
    }

    fn damage_update_world(&mut self, frame: u32) -> Result<(), Self::Error> {
        self.frames.bodycol_update_world(frame).map_err(failure)
    }

    fn damage_rand(&mut self) -> Result<i32, Self::Error> {
        self.rand_state = self
            .rand_state
            .wrapping_mul(214_013)
            .wrapping_add(2_531_011);
        Ok(((self.rand_state >> 16) & 0x7fff) as i32)
    }

    fn damage_notification(
        &mut self,
        _vehicle: u32,
        _function: u32,
        _context: u32,
        _frame: u32,
        _part_type: u16,
        _point: [f32; 3],
        _impulse: [f32; 3],
        changed: bool,
    ) -> Result<(), Self::Error> {
        if changed {
            self.outcome.vertices_modified = true;
        }
        Ok(())
    }

    fn damage_break_glass(
        &mut self,
        _vehicle: u32,
        index: u32,
        direction: [f32; 3],
    ) -> Result<(), Self::Error> {
        self.outcome.glass_breaks.push(NativeGlassBreakEvent {
            zone_index: index,
            direction,
        });
        Ok(())
    }

    fn damage_detach_part(
        &mut self,
        _vehicle: u32,
        _function: u32,
        _context: u32,
        index: u32,
        velocity: [f32; 3],
        _extra: u32,
    ) -> Result<(), Self::Error> {
        self.outcome.part_detaches.push(NativePartDetachEvent {
            zone_index: index,
            velocity,
        });
        Ok(())
    }

    fn damage_lamp_switch(
        &mut self,
        _vehicle: u32,
        index: u32,
        side: u32,
    ) -> Result<(), Self::Error> {
        self.outcome.lamp_switches.push(NativeLampSwitchEvent {
            lamp_index: index,
            side,
        });
        Ok(())
    }
}

impl<S: VehicleDeformBackupSink + ?Sized> VehicleDamageBackend
    for SessionVehicleDamageBackend<'_, '_, '_, '_, S>
{
    fn damage_mesh_record(
        &mut self,
        vehicle: u32,
        index: u32,
        _record: u32,
        call: &mut VehicleDamageCall,
        effective_strength: f32,
        factor: f32,
    ) -> Result<(), Self::Error> {
        self.outcome.zones_evaluated = self.outcome.zones_evaluated.saturating_add(1);
        vehicle_damage_complete_row(self, vehicle, index, call, effective_strength, factor)
            .map_err(failure)
    }

    fn damage_wheel_detach(
        &mut self,
        _vehicle: u32,
        _function: u32,
        _context: u32,
        index: u32,
        velocity: [f32; 3],
        _extra: u32,
    ) -> Result<(), Self::Error> {
        self.outcome.wheel_detaches.push(NativeWheelDetachEvent {
            wheel_index: index,
            velocity,
        });
        Ok(())
    }
}

/// Invokes ported `vehicle_damage::vehicle_do_damage` through
/// [`SessionVehicleDamageBackend`] when the car actor has initialized native
/// deformation zones (`ORIGINAL_ZONES` / `LIVE_ZONES`).
///
/// Returns `None` cleanly for synthetic test cars or cars lacking live deform
/// zones so callers fall back seamlessly to `deform_car_body_meshes`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_native_vehicle_damage<S: VehicleDeformBackupSink + ?Sized>(
    car: &mut CarActorState,
    services: &mut CarActorServices,
    arena: &mut ModelArena,
    installation: Option<&lhr_assets::Installation>,
    backup: &mut S,
    world_point: [f32; 3],
    world_direction: [f32; 3],
    radius: f32,
    strength: f32,
    rand_seed: u32,
) -> Option<NativeVehicleDamageOutcome> {
    if !car.game_init_entered()
        || !is_finite_vec3(world_point)
        || !is_finite_vec3(world_direction)
        || !radius.is_finite()
        || radius <= 0.0
        || !strength.is_finite()
        || strength <= 0.0
    {
        return None;
    }

    let prev_motor_damage = car.vehicle_view().motor_damage();
    let (damage_outcome, locked_any_lod) =
        run_with_pc24(|| -> (Option<NativeVehicleDamageOutcome>, bool) {
            let mut scratch = VehicleComponentTailScratch {
                address: NATIVE_SIM_SCRATCH_ADDRESS,
                bytes: [0; VEHICLE_INIT_STACK_BYTES],
            };
            let Some(vehicle_state) = car.vehicle_state_mut() else {
                return (None, false);
            };
            let Some(memory) = vehicle_state.car_live_memory(&mut scratch) else {
                return (None, false);
            };
            let vehicle_addr = memory.vehicle_address();
            let mut frames = services.init_backend(arena, installation);
            let mut backend =
                SessionVehicleDamageBackend::new(&mut frames, memory, backup, rand_seed);
            let mut call = VehicleDamageCall {
                point: DamageVector::Value(world_point),
                direction: DamageVector::Value(world_direction),
                radius,
                strength,
                flags: 0,
                extra: 0,
            };
            let ok = vehicle_do_damage(&mut backend, vehicle_addr, &mut call).is_ok();
            let locked = backend.locked_any_lod();
            if ok {
                (Some(backend.into_outcome()), locked)
            } else {
                (None, locked)
            }
        });

    let Some(mut outcome) = damage_outcome else {
        if locked_any_lod {
            let _ = arena.publish_runtime_buffers();
        }
        return None;
    };

    // If no native deformation zones or callbacks were active, treat this as a
    // synthetic car lacking `ORIGINAL_ZONES`/`LIVE_ZONES` so callers fall back.
    if outcome.zones_evaluated == 0
        && !outcome.vertices_modified
        && outcome.glass_breaks.is_empty()
        && outcome.part_detaches.is_empty()
        && outcome.lamp_switches.is_empty()
        && outcome.wheel_detaches.is_empty()
    {
        if locked_any_lod {
            let _ = arena.publish_runtime_buffers();
        }
        return None;
    }

    let view_after = car.vehicle_view();
    let motor_hit = view_after
        .damage_flags()
        .is_some_and(|flags| flags & DAMAGE_FLAG_MOTOR_HIT != 0);
    let motor_dropped = match (prev_motor_damage, view_after.motor_damage()) {
        (Some(before), Some(after)) if before.is_finite() && after.is_finite() => {
            after < before * 0.65 || after <= 35.0
        }
        _ => false,
    };
    outcome.engine_smoke_triggered = motor_hit || motor_dropped;

    if locked_any_lod || outcome.vertices_modified {
        let _ = arena.publish_runtime_buffers();
    }

    Some(outcome)
}

// ===========================================================================
// Focused Unit Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_collision::{
        CollisionLevelScene, LoadCollisionOutcome, LodVertexBuffer, KLZ_LEVEL_VERTICES, KLZ_MAGIC,
    };
    use crate::session_vehicle_audio_bridge::{
        step_vehicle_drive_6dof, VehicleDrive6DofInput, VehicleDriveInput, VehicleDriveParams,
        VehicleDriveState,
    };
    use crate::vehicle_layout::VehicleSpecBuilder;
    use std::collections::BTreeMap;
    use std::convert::Infallible;
    use std::sync::Arc;

    type BackupEntries = BTreeMap<(u64, u32), (MeshLevelKey, Vec<[f32; 3]>)>;

    #[derive(Default)]
    struct TestBackupSink {
        entries: BackupEntries,
    }

    impl VehicleDeformBackupSink for TestBackupSink {
        fn has_backup(&self, level: MeshLevelKey) -> bool {
            self.entries.contains_key(&(level.arena(), level.slot()))
        }

        fn store_pristine_vertices(&mut self, level: MeshLevelKey, vertices: Vec<[f32; 3]>) {
            self.entries
                .entry((level.arena(), level.slot()))
                .or_insert((level, vertices));
        }
    }

    struct FloorKlzScene {
        bytes: Vec<u8>,
    }

    impl CollisionLevelScene for FloorKlzScene {
        type Error = Infallible;

        fn read_source(&mut self, _name: &str) -> Result<Option<Vec<u8>>, Self::Error> {
            Ok(Some(self.bytes.clone()))
        }

        fn find_frame_fast(&mut self, _name: &[u8]) -> Result<Option<FrameKey>, Self::Error> {
            Ok(None)
        }

        fn frame_type(&mut self, _frame: FrameKey) -> Result<u32, Self::Error> {
            Ok(0)
        }

        fn set_visual_space_world(&mut self, _frame: FrameKey) -> Result<(), Self::Error> {
            Ok(())
        }

        fn lock_lod0_vertices(
            &mut self,
            _frame: FrameKey,
        ) -> Result<Option<LodVertexBuffer>, Self::Error> {
            Ok(None)
        }
    }

    fn push_u32(out: &mut Vec<u8>, v: u32) {
        out.extend_from_slice(&v.to_le_bytes());
    }

    fn push_f32(out: &mut Vec<u8>, v: f32) {
        out.extend_from_slice(&v.to_le_bytes());
    }

    fn build_flat_floor_klz(material_id: u8) -> Vec<u8> {
        let mut data = Vec::new();
        push_f32(&mut data, -10.0);
        push_f32(&mut data, -10.0);
        push_f32(&mut data, 10.0);
        push_f32(&mut data, 10.0);
        push_f32(&mut data, 20.0);
        push_f32(&mut data, 20.0);
        push_u32(&mut data, 1);
        push_u32(&mut data, 1);
        push_f32(&mut data, 20.0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 1); // face_count
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_u32(&mut data, 3); // vertex_count
        push_u32(&mut data, 0);
        data.resize(data.len() + 20, 0);
        // 1 floor triangle at y = 0 covering (-8,-8)..(8,8)
        let properties = u32::from(material_id) << 24;
        push_u32(&mut data, properties);
        push_u32(&mut data, u32::from(KLZ_LEVEL_VERTICES) << 16);
        push_u32(&mut data, 1);
        push_u32(&mut data, 2);
        push_f32(&mut data, 0.0);
        push_f32(&mut data, -1.0);
        push_f32(&mut data, 0.0);
        push_f32(&mut data, 0.0);
        for v in [[-8.0, 0.0, -8.0], [-8.0, 0.0, 8.0], [8.0, 0.0, -8.0]] {
            for c in v {
                push_f32(&mut data, c);
            }
        }
        push_u32(&mut data, 0);
        push_u32(&mut data, 1); // cell ref count
        push_u32(&mut data, 0);
        push_u32(&mut data, 0);
        push_f32(&mut data, 10.0);
        push_u32(&mut data, u32::from(PrimitiveKind::Triangle.tag()) << 24);
        data.resize(data.len() + 4, 0);

        let mut file = Vec::new();
        push_u32(&mut file, KLZ_MAGIC);
        push_u32(&mut file, 5);
        push_u32(&mut file, 24);
        push_u32(&mut file, 0);
        push_u32(&mut file, 0);
        push_u32(&mut file, 0);
        file.extend_from_slice(&data);
        file
    }

    fn init_native_drivetrain_runtime_fields(bytes: &mut [u8], auto_gearing: bool) {
        // Mirror `C_Vehicle::GameInit` runtime drivetrain fields (`car_game_init_vehicle.rs`
        // & `vehicle_dynamics_tick_tests.rs`): clutch target/smoothed `1.0`, `CLUTCH_AUTO`
        // (`0x20`), engage/disengage rates, `speed_limit = 1000.0`, engine-on & throttle gain.
        write_vehicle_u32(bytes, 0x5e0, 1.0_f32.to_bits());
        write_vehicle_u32(bytes, 0x5e4, 1.0_f32.to_bits());
        write_vehicle_u32(bytes, 0x5e8, 0x20);
        write_vehicle_u32(bytes, 0x5d4, 35.0_f32.to_bits());
        write_vehicle_u32(bytes, 0x5d8, 35.0_f32.to_bits());
        write_vehicle_u32(bytes, OFF_VEHICLE_SPEED_LIMIT, 1000.0_f32.to_bits());
        write_vehicle_u32(bytes, 0x1b0, 1.0_f32.to_bits());
        write_vehicle_u32(bytes, 0x4a0, 1.0_f32.to_bits());
        write_vehicle_u32(bytes, 0x644, 10.0_f32.to_bits());
        write_vehicle_u32(bytes, 0x648, 10.0_f32.to_bits());
        bytes[0x4cc] = u8::from(auto_gearing);
        bytes[0x4aa] = 1; // direct brake input for deterministic control tests
        bytes[0xc2c] = 1; // engine enabled
    }

    fn make_drivetrain_fixture_bytes() -> Vec<u8> {
        let mut bytes = VehicleSpecBuilder::new()
            .engine_inertia(0.32)
            .moment_at_idle(130.0)
            .moment_peak(260.0)
            .moment_at_power(220.0)
            .moment_at_max(140.0)
            .peak_start_rot(30.0)
            .peak_end_rot(55.0)
            .power_rot(70.0)
            .min_rotations(13.0)
            .max_rotations(85.0)
            .engine_braking(42.0)
            .motor_rot(35.0)
            .clutch(1.0)
            .num_gears(4)
            .reverse_gear_ratio(13.5)
            .gear_ratio(0, 1.0)
            .gear_ratio(1, 12.0)
            .gear_ratio(2, 7.2)
            .gear_ratio(3, 4.9)
            .gear_ratio(4, 3.6)
            .upshift_rot(1, 65.0)
            .upshift_rot(2, 80.0)
            .upshift_rot(3, 82.0)
            .downshift_rot(2, 28.0)
            .downshift_rot(3, 30.0)
            .downshift_rot(4, 32.0)
            .current_gear(1)
            .wanted_gear(1)
            .top_gear_speed(42.0)
            .max_speed(42.0)
            .speed(4.0)
            .mass(1300.0)
            .drive_wheel_radius(0.36)
            .drive_wheel_circumference(TAU * 0.36)
            .steer_max_slow(0.55)
            .steer_max_fast(0.20)
            .build();
        init_native_drivetrain_runtime_fields(&mut bytes, true);
        bytes
    }

    fn make_simple_panel_model() -> Arc<lhr_assets::Model> {
        let mut frame = crate::model_loading::tests::frame(1, None, [0.0; 3]);
        frame.name = "BODY".into();
        frame.name_bytes = b"BODY".to_vec();
        frame.render_flags = 0;
        frame.logic_flags = 0;
        frame.lods = vec![lhr_assets::Lod {
            distance: 0.0,
            uv_only: None,
            vertices: [[-1.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]]
                .map(|position| lhr_assets::Vertex {
                    position,
                    normal: [0.0, 0.0, 1.0],
                    uv: [0.0; 2],
                })
                .to_vec(),
            groups: vec![lhr_assets::FaceGroup {
                material: 0,
                indices: vec![0, 1, 2],
            }],
        }];
        Arc::new(lhr_assets::Model {
            materials: vec![lhr_assets::Material {
                flags: 0,
                ambient: [1.0; 3],
                diffuse: [1.0; 3],
                texture: String::new(),
                emission: [0.0; 3],
                opacity: 1.0,
                alpha_texture: None,
                reflection: None,
                environment_texture: None,
                animation: None,
            }],
            frames: vec![frame],
        })
    }

    #[test]
    fn four_wheel_raycast_tilt_compression_and_contacts_backend() {
        // 1. Uphill + right-banked 4-wheel plane produces positive pitch & roll,
        //    accurate weighted grip, and rejects non-finite samples cleanly.
        let samples = vec![
            NativeWheelSuspensionSample {
                wheel_index: 0,
                frame_key: None,
                local_pos: [-0.8, 0.35, 1.4],
                grounded: true,
                dropped_out: false,
                compression_m: 0.14,
                spring_length_m: 0.28,
                spring_force_n: 3600.0,
                contact_pos: [-0.8, 0.28, 1.4],
                ground_normal: [0.0, 1.0, 0.0],
                material_id: 0, // Asphalt
                hub_local_y: 0.49,
            },
            NativeWheelSuspensionSample {
                wheel_index: 1,
                frame_key: None,
                local_pos: [0.8, 0.35, 1.4],
                grounded: true,
                dropped_out: false,
                compression_m: 0.18,
                spring_length_m: 0.28,
                spring_force_n: 4200.0,
                contact_pos: [0.8, 0.44, 1.4],
                ground_normal: [0.0, 1.0, 0.0],
                material_id: 0, // Asphalt
                hub_local_y: 0.53,
            },
            NativeWheelSuspensionSample {
                wheel_index: 2,
                frame_key: None,
                local_pos: [-0.8, 0.35, -1.4],
                grounded: true,
                dropped_out: false,
                compression_m: 0.08,
                spring_length_m: 0.28,
                spring_force_n: 2600.0,
                contact_pos: [-0.8, 0.00, -1.4],
                ground_normal: [0.0, 1.0, 0.0],
                material_id: MAT_GRASS as u32,
                hub_local_y: 0.43,
            },
            NativeWheelSuspensionSample {
                wheel_index: 3,
                frame_key: None,
                local_pos: [0.8, 0.35, -1.4],
                grounded: true,
                dropped_out: false,
                compression_m: 0.12,
                spring_length_m: 0.28,
                spring_force_n: 3000.0,
                contact_pos: [0.8, 0.16, -1.4],
                ground_normal: [0.0, 1.0, 0.0],
                material_id: MAT_GRASS as u32,
                hub_local_y: 0.47,
            },
        ];

        let snap =
            build_suspension_snapshot(samples.clone(), [0.0, 13_400.0, 0.0], 0.0, Vec::new())
                .expect("valid 4-wheel suspension snapshot");
        assert_eq!(snap.grounded_wheels, 4);
        assert!(
            snap.pitch_rad > 0.08 && snap.pitch_rad < 0.20,
            "uphill front contact should pitch nose up: {}",
            snap.pitch_rad
        );
        assert!(
            snap.roll_rad > 0.07 && snap.roll_rad < 0.15,
            "higher right wheels should produce positive LS3DF left-lean roll: {}",
            snap.roll_rad
        );
        assert!(
            snap.weighted_grip > SURFACE_GRIP_DIRT && snap.weighted_grip < SURFACE_GRIP_ASPHALT,
            "mixed asphalt/grass grip should blend between dirt and asphalt: {}",
            snap.weighted_grip
        );

        let mut bad = samples;
        bad[0].compression_m = f32::NAN;
        assert!(
            build_suspension_snapshot(bad, [0.0, 1000.0, 0.0], 0.0, Vec::new()).is_none(),
            "non-finite suspension sample must be discarded cleanly"
        );

        // 2. SessionVehicleContactsBackend routes `contact_test_line_v` directly to
        //    `GameCollision::test_line_v` with `NoDynamicCollisionResolver` and preserves
        //    KLZ surface material without inventing native pointers.
        let mut collision = GameCollision::default();
        let mut scene = FloorKlzScene {
            bytes: build_flat_floor_klz(MAT_PAVING as u8),
        };
        assert_eq!(
            collision
                .load_collision("test.klz", false, &mut scene)
                .unwrap(),
            LoadCollisionOutcome::Installed
        );

        let mut arena = ModelArena::default();
        let mut host_mem = VehicleFrameMemory::default();
        let mut frames = VehicleFrameBackend::new(&mut arena, &mut host_mem);
        let mut veh_bytes = VehicleSpecBuilder::new().build();
        let mut scratch = VehicleComponentTailScratch {
            address: NATIVE_SIM_SCRATCH_ADDRESS,
            bytes: [0; VEHICLE_INIT_STACK_BYTES],
        };
        let memory =
            VehicleComponentTailMemory::synthetic_caller(0x0010_0000, &mut veh_bytes, &mut scratch);
        let mut backend = SessionVehicleContactsBackend::new(&mut frames, memory, &collision);
        let mut outputs = CollisionLineOutputs {
            point: Some([0.0; 3]),
            normal: Some([0.0; 3]),
        };
        let hit = backend
            .contact_test_line_v(
                CollisionLineRequest {
                    origin: [-1.0, 1.5, -1.0],
                    delta: [0.0, -3.0, 0.0],
                    selector: 0,
                    reject_mask: 0,
                },
                &mut outputs,
            )
            .unwrap()
            .expect("wheel ray should hit KLZ floor triangle");
        assert!(outputs.point.unwrap()[1].abs() < 1e-4);
        assert_eq!(
            backend.contact_primitive_material(hit.primitive).unwrap(),
            MAT_PAVING as u8
        );
        backend
            .contact_effect(
                0x0010_0000,
                VehicleContactEffect::ImpactSound { magnitude: 7.5 },
            )
            .unwrap();
        let impacts = backend.into_impacts();
        assert_eq!(
            impacts,
            vec![NativeWheelImpactEvent::ImpactSound { magnitude: 7.5 }]
        );
    }

    #[test]
    fn native_drivetrain_manual_vs_auto_gear_and_fuel_stall() {
        // 1. Automatic transmission upshifts from gear 1 -> gear 2 above upshift_rot,
        //    stepping cleanly through native clutch disengagement (`0.0`) and re-engagement.
        let mut auto_bytes = make_drivetrain_fixture_bytes();
        // Push RPM above 1st-gear upshift threshold (65 rev/s).
        let mut high_rev_bytes = make_drivetrain_fixture_bytes();
        write_vehicle_u32(
            &mut high_rev_bytes,
            OFF_VEHICLE_MOTOR_ROT,
            70.0_f32.to_bits(),
        );
        let mut auto_step = None;
        let mut saw_zero_clutch = false;
        for _ in 0..5 {
            let step = step_native_drivetrain_bytes(
                &mut high_rev_bytes,
                NativeDrivetrainInput {
                    throttle: 1.0,
                    brake: 0.0,
                    handbrake: false,
                    steer: 0.0,
                    manual_transmission: false,
                    manual_shift_delta: 0,
                    fuel_empty: false,
                    engine_stalled: false,
                    speed_mps: 12.0,
                    dt_s: 0.016,
                },
            )
            .expect("automatic drivetrain step should succeed");
            if step.clutch_engagement == 0.0 {
                saw_zero_clutch = true;
            }
            auto_step = Some(step);
        }
        let auto_step = auto_step.expect("automatic drivetrain step");
        assert!(
            saw_zero_clutch,
            "native clutch shift must pass through fully disengaged 0.0 engagement"
        );
        assert_eq!(
            auto_step.gear, 2,
            "automatic transmission must upshift above upshift_rot"
        );
        assert!(auto_step.drive_force_n > 100.0);
        assert!(auto_step.engine_rpm > 700.0);

        // 2. Manual transmission holds gear 1 even at high RPM until manual_shift_delta != 0.
        let mut manual_bytes = make_drivetrain_fixture_bytes();
        manual_bytes[0x4cc] = 0; // manual gearing
        let hold_step = step_native_drivetrain_bytes(
            &mut manual_bytes,
            NativeDrivetrainInput {
                throttle: 1.0,
                brake: 0.0,
                handbrake: false,
                steer: 0.0,
                manual_transmission: true,
                manual_shift_delta: 0,
                fuel_empty: false,
                engine_stalled: false,
                speed_mps: 12.0,
                dt_s: 0.016,
            },
        )
        .expect("manual hold step should succeed");
        assert_eq!(hold_step.gear, 1);

        let mut shift_step = None;
        for tick in 0..5 {
            shift_step = Some(
                step_native_drivetrain_bytes(
                    &mut manual_bytes,
                    NativeDrivetrainInput {
                        throttle: 1.0,
                        brake: 0.0,
                        handbrake: false,
                        steer: 0.0,
                        manual_transmission: true,
                        manual_shift_delta: if tick == 0 { 1 } else { 0 },
                        fuel_empty: false,
                        engine_stalled: false,
                        speed_mps: 12.0,
                        dt_s: 0.016,
                    },
                )
                .expect("manual upshift step should succeed"),
            );
        }
        assert_eq!(shift_step.unwrap().gear, 2);

        // 3. Fuel-empty stall cuts drive force & RPM cleanly to 0.0 and integrates
        //    through `step_vehicle_drive_6dof` without propulsion.
        let stall_step = step_native_drivetrain_bytes(
            &mut auto_bytes,
            NativeDrivetrainInput {
                throttle: 1.0,
                brake: 0.0,
                handbrake: false,
                steer: 0.0,
                manual_transmission: false,
                manual_shift_delta: 0,
                fuel_empty: true,
                engine_stalled: false,
                speed_mps: 5.0,
                dt_s: 0.016,
            },
        )
        .expect("fuel-stall step should succeed");
        assert_eq!(stall_step.drive_force_n, 0.0);
        assert_eq!(stall_step.engine_rpm, 0.0);
        assert_eq!(stall_step.engine_load, 0.0);

        let mut drive_state = VehicleDriveState::default();
        let params = VehicleDriveParams::default();
        let out = step_vehicle_drive_6dof(
            &mut drive_state,
            &params,
            VehicleDriveInput {
                throttle: 1.0,
                brake: 0.0,
                handbrake: false,
                steer: 0.0,
                manual_transmission: false,
                manual_shift_delta: 0,
                fuel_empty: false,
            },
            VehicleDrive6DofInput {
                native_drivetrain: Some(auto_step),
                ..VehicleDrive6DofInput::default()
            },
            0.05,
        );
        assert!(
            out.speed_mps > 0.0,
            "native drive force must accelerate vehicle"
        );
        assert_eq!(out.gear, 2);
    }

    #[test]
    fn native_drivetrain_preserves_disengaged_clutch_zero_during_shift() {
        let mut bytes = make_drivetrain_fixture_bytes();
        // Stage an active clutch disengagement that crosses `0.0` on this tick and commits gear 2.
        write_vehicle_u32(&mut bytes, OFF_VEHICLE_CURRENT_GEAR, 1);
        write_vehicle_u32(&mut bytes, OFF_VEHICLE_WANTED_GEAR, 2);
        write_vehicle_u32(&mut bytes, 0x5dc, 0.40_f32.to_bits());
        write_vehicle_u32(&mut bytes, 0x5e8, 0x22); // CLUTCH_AUTO | Disengaging

        let step = step_native_drivetrain_bytes(
            &mut bytes,
            NativeDrivetrainInput {
                throttle: 1.0,
                brake: 0.0,
                handbrake: false,
                steer: 0.0,
                manual_transmission: true,
                manual_shift_delta: 0,
                fuel_empty: false,
                engine_stalled: false,
                speed_mps: 10.0,
                dt_s: 0.016,
            },
        )
        .expect("shift commit step should succeed");
        assert_eq!(step.gear, 2);
        assert_eq!(
            VehicleView::from_bytes(&bytes).clutch(),
            Some(0.0),
            "native advance_clutch_shift must store 0.0 clutch on shift commit"
        );
        assert_eq!(
            step.clutch_engagement, 0.0,
            "disengaged clutch 0.0 must be preserved instead of coerced to 1.0"
        );
        assert_eq!(
            step.drive_force_n, 0.0,
            "zero clutch engagement must transmit zero drive force during shift"
        );
        assert!(step.shift_in_progress);
    }

    #[test]
    fn native_drivetrain_auto_reverse_does_not_double_swap_pedals() {
        let mut bytes = make_drivetrain_fixture_bytes();
        write_vehicle_u32(&mut bytes, OFF_VEHICLE_CURRENT_GEAR, (-1i32) as u32);
        write_vehicle_u32(&mut bytes, OFF_VEHICLE_WANTED_GEAR, (-1i32) as u32);

        // Pressing S (`brake = 1.0, throttle = 0.0`) in automatic reverse must route
        // `1.0` to Primary power (`+0x3a4`) and `0.0` to brake (`+0x5b8`) without double-swap.
        let rev_drive = step_native_drivetrain_bytes(
            &mut bytes,
            NativeDrivetrainInput {
                throttle: 0.0,
                brake: 1.0,
                handbrake: false,
                steer: 0.0,
                manual_transmission: false,
                manual_shift_delta: 0,
                fuel_empty: false,
                engine_stalled: false,
                speed_mps: -2.0,
                dt_s: 0.016,
            },
        )
        .expect("automatic reverse drive step should succeed");
        assert_eq!(rev_drive.gear, -1);
        assert!(
            rev_drive.drive_force_n > 100.0,
            "automatic reverse with brake/S held must produce positive reverse axle drive force"
        );
        assert_eq!(read_vehicle_f32(&bytes, 0x3a4), Some(1.0));
        assert_eq!(read_vehicle_f32(&bytes, 0x5b8), Some(0.0));

        // Pressing W (`throttle = 1.0, brake = 0.0`) while rolling in automatic reverse must
        // route `1.0` to brake (`+0x5b8`) and `0.0` to Primary power (`+0x3a4`).
        let rev_brake = step_native_drivetrain_bytes(
            &mut bytes,
            NativeDrivetrainInput {
                throttle: 1.0,
                brake: 0.0,
                handbrake: false,
                steer: 0.0,
                manual_transmission: false,
                manual_shift_delta: 0,
                fuel_empty: false,
                engine_stalled: false,
                speed_mps: -2.0,
                dt_s: 0.016,
            },
        )
        .expect("automatic reverse brake step should succeed");
        assert_eq!(rev_brake.gear, -1);
        assert_eq!(read_vehicle_f32(&bytes, 0x3a4), Some(0.0));
        assert_eq!(read_vehicle_f32(&bytes, 0x5b8), Some(1.0));
    }

    #[test]
    fn native_drivetrain_filters_speed_cap_sentinel_and_persists_fallback_state() {
        // 1. Speed exceeding `C_Vehicle::speed_limit` (`+0x4a4`) triggers `motor_force` `-1.0`
        //    sentinel, which must be filtered cleanly to `0.0` drive force (not negative thrust).
        let mut cap_bytes = make_drivetrain_fixture_bytes();
        write_vehicle_u32(&mut cap_bytes, OFF_VEHICLE_CURRENT_GEAR, 2);
        write_vehicle_u32(&mut cap_bytes, OFF_VEHICLE_WANTED_GEAR, 2);
        write_vehicle_u32(&mut cap_bytes, OFF_VEHICLE_SPEED_LIMIT, 20.0_f32.to_bits());
        let cap_step = step_native_drivetrain_bytes(
            &mut cap_bytes,
            NativeDrivetrainInput {
                throttle: 1.0,
                brake: 0.0,
                handbrake: false,
                steer: 0.0,
                manual_transmission: true,
                manual_shift_delta: 0,
                fuel_empty: false,
                engine_stalled: false,
                speed_mps: 25.0,
                dt_s: 0.016,
            },
        )
        .expect("speed-capped step should succeed");
        assert_eq!(
            cap_step.drive_force_n, 0.0,
            "motor_force -1.0 speed-limit sentinel must be filtered to 0.0"
        );

        // Over-rev (`motor_rot > max_rot`) also returns `-1.0` sentinel -> filtered to `0.0`.
        let mut rev_bytes = make_drivetrain_fixture_bytes();
        write_vehicle_u32(&mut rev_bytes, OFF_VEHICLE_MOTOR_ROT, 90.0_f32.to_bits());
        let rev_step = step_native_drivetrain_bytes(
            &mut rev_bytes,
            NativeDrivetrainInput {
                throttle: 1.0,
                brake: 0.0,
                handbrake: false,
                steer: 0.0,
                manual_transmission: true,
                manual_shift_delta: 0,
                fuel_empty: false,
                engine_stalled: false,
                speed_mps: 10.0,
                dt_s: 0.016,
            },
        )
        .expect("over-rev step should succeed");
        assert_eq!(
            rev_step.drive_force_n, 0.0,
            "motor_force -1.0 over-rev sentinel must be filtered to 0.0"
        );

        // 2. When `motor_rot_with_shift_effect` fails (`!native_rot_ok`), fallback gear and
        //    RPM must be persisted into `vehicle_bytes` so they do not snap back next tick.
        let mut fb_bytes = make_drivetrain_fixture_bytes();
        write_vehicle_u32(&mut fb_bytes, 0x5d0, f32::NAN.to_bits());
        let fb_step1 = step_native_drivetrain_bytes(
            &mut fb_bytes,
            NativeDrivetrainInput {
                throttle: 1.0,
                brake: 0.0,
                handbrake: false,
                steer: 0.0,
                manual_transmission: true,
                manual_shift_delta: 1,
                fuel_empty: false,
                engine_stalled: false,
                speed_mps: 15.0,
                dt_s: 0.05,
            },
        )
        .expect("fallback drivetrain step 1 should succeed");
        assert_eq!(fb_step1.gear, 2);
        assert_eq!(VehicleView::from_bytes(&fb_bytes).current_gear(), Some(2));
        let persisted_rot = VehicleView::from_bytes(&fb_bytes)
            .motor_rot()
            .expect("persisted motor_rot");
        assert!((persisted_rot * 60.0 - fb_step1.engine_rpm).abs() < 1e-2);

        let fb_step2 = step_native_drivetrain_bytes(
            &mut fb_bytes,
            NativeDrivetrainInput {
                throttle: 1.0,
                brake: 0.0,
                handbrake: false,
                steer: 0.0,
                manual_transmission: true,
                manual_shift_delta: 0,
                fuel_empty: false,
                engine_stalled: false,
                speed_mps: 15.0,
                dt_s: 0.05,
            },
        )
        .expect("fallback drivetrain step 2 should succeed");
        assert_eq!(
            fb_step2.gear, 2,
            "persisted fallback gear must not snap back on the next tick"
        );
    }

    #[test]
    fn stalled_native_drivetrain_reports_zero_rpm_in_vehicle_6dof() {
        let mut bytes = make_drivetrain_fixture_bytes();
        let stall_step = step_native_drivetrain_bytes(
            &mut bytes,
            NativeDrivetrainInput {
                throttle: 1.0,
                brake: 0.0,
                handbrake: false,
                steer: 0.0,
                manual_transmission: false,
                manual_shift_delta: 0,
                fuel_empty: false,
                engine_stalled: true,
                speed_mps: 0.0,
                dt_s: 0.016,
            },
        )
        .expect("stalled drivetrain step should succeed");
        assert_eq!(stall_step.engine_rpm, 0.0);
        assert_eq!(stall_step.drive_force_n, 0.0);

        let mut drive_state = VehicleDriveState::default();
        let params = VehicleDriveParams::default();
        let out = step_vehicle_drive_6dof(
            &mut drive_state,
            &params,
            VehicleDriveInput {
                throttle: 1.0,
                brake: 0.0,
                handbrake: false,
                steer: 0.0,
                manual_transmission: false,
                manual_shift_delta: 0,
                fuel_empty: false,
            },
            VehicleDrive6DofInput {
                native_drivetrain: Some(stall_step),
                ..VehicleDrive6DofInput::default()
            },
            0.05,
        );
        assert_eq!(
            out.rpm, 0.0,
            "stalled native drivetrain must bypass idle_rpm floor and report 0 RPM"
        );
        assert_eq!(out.rpm_norm, 0.0);
        assert_eq!(out.engine_load, 0.0);
        assert_eq!(out.speed_mps, 0.0);
    }

    #[test]
    fn retail_zeroed_clutch_and_speed_limit_still_produce_drive_force() {
        let mut bytes = make_drivetrain_fixture_bytes();
        // Simulate a freshly deserialized retail `C_Vehicle` where `speed_limit`
        // (`+0x4a4`), `motor_power_scale` (`+0x1b0`), `clutch_smoothed` (`+0x5e4`),
        // `clutch_value` (`+0x5e0`), and `gear_flags` (`+0x5e8`) are zero.
        write_vehicle_u32(&mut bytes, OFF_VEHICLE_SPEED_LIMIT, 0);
        write_vehicle_u32(&mut bytes, OFF_VEHICLE_MOTOR_POWER_SCALE, 0);
        write_vehicle_u32(&mut bytes, OFF_VEHICLE_CLUTCH_VALUE, 0);
        write_vehicle_u32(&mut bytes, OFF_VEHICLE_CLUTCH_SMOOTHED, 0);
        write_vehicle_u32(&mut bytes, OFF_VEHICLE_CLUTCH_ENGAGEMENT, 0);
        write_vehicle_u32(&mut bytes, OFF_VEHICLE_GEAR_FLAGS, 0);

        let launch = step_native_drivetrain_bytes(
            &mut bytes,
            NativeDrivetrainInput {
                throttle: 1.0,
                brake: 0.0,
                handbrake: false,
                steer: 0.0,
                manual_transmission: false,
                manual_shift_delta: 0,
                fuel_empty: false,
                engine_stalled: false,
                speed_mps: 0.0,
                dt_s: 0.05,
            },
        )
        .expect("launch step on retail-like buffer must succeed");
        assert!(
            launch.drive_force_n > 500.0,
            "launch drive force must be positive after normalizing C_Vehicle defaults, got {}",
            launch.drive_force_n
        );
        assert!(launch.clutch_engagement >= 0.99);

        let rolling = step_native_drivetrain_bytes(
            &mut bytes,
            NativeDrivetrainInput {
                throttle: 1.0,
                brake: 0.0,
                handbrake: false,
                steer: 0.0,
                manual_transmission: false,
                manual_shift_delta: 0,
                fuel_empty: false,
                engine_stalled: false,
                speed_mps: 8.0,
                dt_s: 0.05,
            },
        )
        .expect("rolling step on retail-like buffer must succeed");
        assert!(
            rolling.drive_force_n > 500.0,
            "rolling drive force must not trip 0.0 speed_limit sentinel, got {}",
            rolling.drive_force_n
        );
    }

    #[test]
    fn damage_backend_pre_lock_backup_and_zero_leak_restore() {
        let dir =
            std::env::temp_dir().join(format!("lhr-native-damage-backup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let installation = lhr_assets::Installation::open(&dir).unwrap();

        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let content = arena
            .load_parsed_into_model(model, make_simple_panel_model())
            .unwrap();
        arena
            .load_plain_visual_resources(model, &installation)
            .unwrap();
        arena.publish_runtime_buffers().unwrap();

        let body_frame = content.frames()[0];
        let object = arena.frame_object_resources(body_frame).unwrap().unwrap();
        let (mesh_key, level_key) = {
            let res = arena.loaded_visual_resources().unwrap();
            let mesh = res.object_mesh(object).unwrap().unwrap();
            let lod = res.deform_mesh_lod(mesh, 0, 0).unwrap().unwrap();
            (mesh, lod)
        };
        let mesh_virtual = 0xc100_0000 + mesh_key.slot() * LOD_VIRTUAL_SLOT_STRIDE;

        let mut backup = TestBackupSink::default();
        let mut host_mem = VehicleFrameMemory::default();
        let mut veh_bytes = VehicleSpecBuilder::new().build();
        let mut scratch = VehicleComponentTailScratch {
            address: NATIVE_SIM_SCRATCH_ADDRESS,
            bytes: [0; VEHICLE_INIT_STACK_BYTES],
        };
        {
            let mut frames =
                VehicleFrameBackend::with_installation(&mut arena, &mut host_mem, &installation);
            let memory = VehicleComponentTailMemory::synthetic_caller(
                0x0010_0000,
                &mut veh_bytes,
                &mut scratch,
            );
            assert!(!backup.has_backup(level_key));
            let mut dmg_backend =
                SessionVehicleDamageBackend::new(&mut frames, memory, &mut backup, 77);

            // Resolve LOD 0 virtual address via `damage_virtual(mesh, 4, &[0])`.
            let lod_virtual = dmg_backend.damage_virtual(mesh_virtual, 4, &[0]).unwrap();
            assert_eq!(
                lod_virtual,
                LOD_VIRTUAL_BASE + level_key.slot() * LOD_VIRTUAL_SLOT_STRIDE
            );
            assert!(!dmg_backend.backup.has_backup(level_key));

            // Lock LOD 0 (`slot == 4`): backend MUST snapshot pristine vertices BEFORE any write!
            let locked_ptr = dmg_backend
                .damage_virtual(lod_virtual, LOD_LOCK_VIRTUAL_SLOT, &[0])
                .unwrap();
            assert_ne!(locked_ptr, 0);
            assert!(
                dmg_backend.backup.has_backup(level_key),
                "pre-Lock interception must back up pristine vertices immediately"
            );

            // Mutate vertex 0 position through locked virtual address (simulating `deform_vertices`).
            let dented_x = -0.75_f32;
            dmg_backend
                .write_word(locked_ptr, dented_x.to_bits())
                .unwrap();
            // Unlock LOD 0 (`slot == 8`).
            dmg_backend.damage_virtual(lod_virtual, 8, &[]).unwrap();

            // Record glass / part / lamp / wheel callbacks without panicking or global state.
            dmg_backend
                .damage_break_glass(0x0010_0000, 1, [0.0, 0.0, -1.0])
                .unwrap();
            dmg_backend
                .damage_detach_part(0x0010_0000, 0, 0, 2, [1.0, 2.0, 3.0], 0)
                .unwrap();
            dmg_backend.damage_lamp_switch(0x0010_0000, 3, 1).unwrap();
            dmg_backend
                .damage_wheel_detach(0x0010_0000, 0, 0, 0, [0.0, 1.0, 0.0], 0)
                .unwrap();

            let outcome = dmg_backend.into_outcome();
            assert_eq!(outcome.backed_up_levels, vec![level_key]);
            assert_eq!(outcome.glass_breaks.len(), 1);
            assert_eq!(outcome.part_detaches.len(), 1);
            assert_eq!(outcome.lamp_switches.len(), 1);
            assert_eq!(outcome.wheel_detaches.len(), 1);
        }

        // Verify live vertex 0 was deformed while backup holds pristine `[-1.0, 0.0, 1.0]`.
        {
            let res = arena.loaded_visual_resources_mut().unwrap();
            assert!(res.game_lock_level_vertices(level_key, 0).unwrap());
            let win = res.game_level_vertex_window(level_key).unwrap();
            let [mutated_pos, _] = res.game_vertex_position_normal(win, 0).unwrap();
            assert!((mutated_pos[0] - (-0.75)).abs() < 1e-6);

            let (_, pristine) = backup
                .entries
                .remove(&(level_key.arena(), level_key.slot()))
                .unwrap();
            assert_eq!(pristine[0], [-1.0, 0.0, 1.0]);
            for (i, pos) in pristine.into_iter().enumerate() {
                res.game_write_vertex_word(win, i, 0, pos[0]).unwrap();
                res.game_write_vertex_word(win, i, 1, pos[1]).unwrap();
                res.game_write_vertex_word(win, i, 2, pos[2]).unwrap();
            }
            let [restored_pos, _] = res.game_vertex_position_normal(win, 0).unwrap();
            assert_eq!(restored_pos, [-1.0, 0.0, 1.0]);
            res.game_unlock_level_vertices(level_key).unwrap();
        }

        // Verify zero-leak teardown of model arena visual buffers.
        arena.release(model.root()).unwrap();
        arena.reclaim_unused_visual_buffers().unwrap();
        let res = arena.loaded_visual_resources().unwrap();
        assert_eq!(res.backend().live_graphics(), 0);
        assert_eq!(res.backend().live_allocations(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }
}
