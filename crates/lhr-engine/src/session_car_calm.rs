//! Session-level `C_Vehicle::CalmVehicle(uint time)` (`0x4ce960..0x4ceb25`)
//! bridging [`crate::car_actor::calm::VehicleCalmBackend`] to the live
//! [`MissionLoadSession`] (`CarActorState`, `ModelArena`, and `GameCollision`
//! static terrain wheel-ray tests via `test_line_v`).
//!
//! Verified against pinned PC `Game.exe`
//! (`08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`, base
//! `0x400000`) and corroborated by `mafia-re` (`c894500`,
//! `game/vehicles/C_Vehicle.cpp:5086-5113` and `C_Vehicle_kernel.cpp:1725-1850`).
#![forbid(unsafe_code)]

use super::MissionLoadSession;
use crate::actor_world::{ActorVtable, ActorWorld};
use crate::car_actor::calm::{calm_vehicle, CalmVehicleReport, VehicleCalmBackend, VEHF_AT_REST};
use crate::car_actor::CarActorState;
use crate::collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState};
use crate::frame_transform::FrameKey;
use crate::game_collision::{GameCollision, NoDynamicCollisionResolver};
use crate::model_loading::ModelArena;
use crate::native_transform::{SMatrix, SQuat};
use crate::scene_ownership::SceneKey;
use crate::script_scheduler::ActorReferenceId;
use crate::vehicle_frame_backend::VehicleFrameMemory;
use crate::vehicle_init::{
    VehicleComponentTailScratch, VehicleInitBackend, VEHICLE_INIT_STACK_BYTES,
};

/// Host safety cap passed to [`calm_vehicle`] so deterministic runs and large
/// `time_ms` budgets finish rapidly and never hang.
const CALM_VEHICLE_MAX_TICKS: u32 = 64;
/// Scratch address for projected `VehicleComponentTailMemory` borrows.
const CALM_SCRATCH_ADDRESS: u32 = 0x007f_c400;
/// Substeps per `83 ms` settling tick for stiff-suspension numerical stability.
const CALM_SUBSTEPS: u32 = 4;
/// Standard gravity acceleration (m/s^2).
const GRAVITY_MPS2: f32 = 9.81;
/// Maximum number of wheel probes read from `C_Vehicle::wheels`.
const MAX_WHEEL_PROBES: usize = 16;

// Vehicle-relative offsets (relative to `vehicle = car + 0x70`).
const VEH_OFF_VEHICLE_FLAGS: u32 = 0x1a4;
const VEH_OFF_MODEL_POS: u32 = 0x320;
const VEH_OFF_VELOCITY_DIR: u32 = 0x358;
const VEH_OFF_WORLD_POS: u32 = 0x398;
const VEH_OFF_CENTER_OF_MASS: u32 = 0x3f8;
const VEH_OFF_ANGULAR_VELOCITY: u32 = 0x420;
const VEH_OFF_NUM_WHEELS: u32 = 0x4c4;
const VEH_OFF_SPEED: u32 = 0x59c;
const VEH_OFF_MASS: u32 = 0x5f4;
const VEH_OFF_WHEELS_PTR: u32 = 0xc38;
const VEH_OFF_MODEL_DIR: u32 = 0xc3c;
const VEH_OFF_MODEL_RIGHT: u32 = 0xc48;
const VEH_OFF_MODEL_UP: u32 = 0xc54;
const VEH_OFF_WAKE_REQUEST: u32 = 0xc60;
const VEH_OFF_MODEL_MATRIX: u32 = 0xce8;
const VEH_OFF_INV_MODEL_MATRIX: u32 = 0xd28;
const VEH_OFF_MODEL_ROT_MATRIX: u32 = 0xd68;
const VEH_OFF_INV_MODEL_ROT_MATRIX: u32 = 0xda8;
const VEH_OFF_VELOCITY: u32 = 0x1f90;

// `S_wheel` field offsets in `CarActorServices::memory`.
const WHEEL_OFF_CAM_OFFSET: u32 = 0x0c;
const WHEEL_OFF_POS: u32 = 0x10;
const WHEEL_OFF_CONTACT_POS: u32 = 0x28;
const WHEEL_OFF_GROUND_NORMAL: u32 = 0x40;
const WHEEL_OFF_SPRING_STIFFNESS: u32 = 0x88;
const WHEEL_OFF_SPRING_LENGTH: u32 = 0x8c;
const WHEEL_OFF_SPRING_FORCE: u32 = 0x90;
const WHEEL_OFF_COMPRESSION: u32 = 0x94;
const WHEEL_OFF_DAMPING_EXTEND: u32 = 0x98;
const WHEEL_OFF_DAMPING_COMPRESS: u32 = 0x9c;
const WHEEL_OFF_RADIUS: u32 = 0x10c;
const WHEEL_OFF_FLAGS: u32 = 0x120;

const WHEELF_COLLISION: u32 = 0x8;
const WHEELF_DROPPED_OUT: u32 = 0x4000_0000;

#[derive(Clone, Copy, Debug)]
struct CalmWheelProbe {
    /// Address of `S_wheel` in `CarActorServices::memory`, or `None` for
    /// synthesized fallback probes when a car was constructed without `WH*` frames.
    memory_addr: Option<u32>,
    cam_offset: f32,
    pos: [f32; 3],
    radius: f32,
    spring_length: f32,
    spring_stiffness: f32,
    damping_extend: f32,
    damping_compress: f32,
    compression: f32,
    spring_force: f32,
    contact_pos: [f32; 3],
    ground_normal: [f32; 3],
    grounded: bool,
}

fn vec_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn vec_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn vec_scale(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn vec_dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn vec_cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn vec_len_sq(v: [f32; 3]) -> f32 {
    vec_dot(v, v)
}

fn vec_len(v: [f32; 3]) -> f32 {
    let sq = vec_len_sq(v);
    if sq > 0.0 && sq.is_finite() {
        sq.sqrt()
    } else {
        0.0
    }
}

fn vec_normalize(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let len = vec_len(v);
    if len > 1.0e-6 {
        vec_scale(v, 1.0 / len)
    } else {
        fallback
    }
}

fn transform_point_basis(
    pos: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
    dir: [f32; 3],
    local: [f32; 3],
) -> [f32; 3] {
    [
        pos[0] + right[0] * local[0] + up[0] * local[1] + dir[0] * local[2],
        pos[1] + right[1] * local[0] + up[1] * local[1] + dir[1] * local[2],
        pos[2] + right[2] * local[0] + up[2] * local[1] + dir[2] * local[2],
    ]
}

fn rotate_vec_axis_angle(v: [f32; 3], axis: [f32; 3], angle: f32) -> [f32; 3] {
    let (s, c) = angle.sin_cos();
    let k_cross_v = vec_cross(axis, v);
    let k_dot_v = vec_dot(axis, v);
    [
        v[0] * c + k_cross_v[0] * s + axis[0] * k_dot_v * (1.0 - c),
        v[1] * c + k_cross_v[1] * s + axis[1] * k_dot_v * (1.0 - c),
        v[2] * c + k_cross_v[2] * s + axis[2] * k_dot_v * (1.0 - c),
    ]
}

fn read_vehicle_word(car: &CarActorState, offset: u32) -> Option<u32> {
    let bytes = car.known_vehicle_range(offset as usize, 4)?;
    Some(u32::from_le_bytes(bytes.try_into().unwrap()))
}

fn read_vehicle_f32(car: &CarActorState, offset: u32) -> Option<f32> {
    read_vehicle_word(car, offset).map(f32::from_bits)
}

fn read_vehicle_vec3(car: &CarActorState, offset: u32) -> Option<[f32; 3]> {
    let bytes = car.known_vehicle_range(offset as usize, 12)?;
    Some([
        f32::from_le_bytes(bytes[0..4].try_into().unwrap()),
        f32::from_le_bytes(bytes[4..8].try_into().unwrap()),
        f32::from_le_bytes(bytes[8..12].try_into().unwrap()),
    ])
}

fn write_vehicle_words(car: &mut CarActorState, offset: u32, words: &[u32]) {
    let Some(vehicle) = car.vehicle_state_mut() else {
        return;
    };
    let mut scratch = VehicleComponentTailScratch {
        address: CALM_SCRATCH_ADDRESS,
        bytes: [0; VEHICLE_INIT_STACK_BYTES],
    };
    let Some(mut memory) = vehicle.car_live_memory(&mut scratch) else {
        return;
    };
    let base = memory.vehicle_address().wrapping_add(offset);
    for (index, &word) in words.iter().enumerate() {
        let _ = memory.write_word(base.wrapping_add((index as u32).wrapping_mul(4)), word);
    }
}

fn write_vehicle_byte(car: &mut CarActorState, offset: u32, value: u8) {
    let Some(vehicle) = car.vehicle_state_mut() else {
        return;
    };
    let mut scratch = VehicleComponentTailScratch {
        address: CALM_SCRATCH_ADDRESS,
        bytes: [0; VEHICLE_INIT_STACK_BYTES],
    };
    let Some(mut memory) = vehicle.car_live_memory(&mut scratch) else {
        return;
    };
    let address = memory.vehicle_address().wrapping_add(offset);
    let _ = memory.write_byte(address, value);
}

fn write_vehicle_vec3(car: &mut CarActorState, offset: u32, v: [f32; 3]) {
    let words = v.map(f32::to_bits);
    write_vehicle_words(car, offset, &words);
}

fn write_vehicle_matrix(car: &mut CarActorState, offset: u32, m: &SMatrix) {
    let words = m.elements.map(f32::to_bits);
    write_vehicle_words(car, offset, &words);
}

fn read_memory_f32(memory: &mut VehicleFrameMemory, addr: u32) -> Option<f32> {
    VehicleInitBackend::read_word(memory, addr)
        .ok()
        .map(f32::from_bits)
}

fn read_memory_vec3(memory: &mut VehicleFrameMemory, addr: u32) -> Option<[f32; 3]> {
    Some([
        read_memory_f32(memory, addr)?,
        read_memory_f32(memory, addr.wrapping_add(4))?,
        read_memory_f32(memory, addr.wrapping_add(8))?,
    ])
}

fn collect_wheel_probes(
    car: &CarActorState,
    memory: &mut VehicleFrameMemory,
) -> Vec<CalmWheelProbe> {
    let mut probes = Vec::new();
    let num_wheels = read_vehicle_word(car, VEH_OFF_NUM_WHEELS)
        .map_or(0, |w| (w as i32).clamp(0, MAX_WHEEL_PROBES as i32) as usize);
    let wheels_ptr = read_vehicle_word(car, VEH_OFF_WHEELS_PTR).unwrap_or(0);

    if num_wheels > 0 && wheels_ptr != 0 {
        for index in 0..num_wheels {
            let Ok(wheel_addr) =
                VehicleInitBackend::read_word(memory, wheels_ptr.wrapping_add((index as u32) * 4))
            else {
                break;
            };
            if wheel_addr == 0 {
                continue;
            }
            let Ok(flags) =
                VehicleInitBackend::read_word(memory, wheel_addr.wrapping_add(WHEEL_OFF_FLAGS))
            else {
                continue;
            };
            if flags & WHEELF_DROPPED_OUT != 0 {
                continue;
            }
            let Some(pos) = read_memory_vec3(memory, wheel_addr.wrapping_add(WHEEL_OFF_POS)) else {
                continue;
            };
            if !pos.iter().all(|v| v.is_finite()) {
                continue;
            }
            let cam_offset = read_memory_f32(memory, wheel_addr.wrapping_add(WHEEL_OFF_CAM_OFFSET))
                .filter(|v| v.is_finite())
                .unwrap_or(0.0);
            let radius = read_memory_f32(memory, wheel_addr.wrapping_add(WHEEL_OFF_RADIUS))
                .filter(|v| v.is_finite() && *v > 0.01)
                .unwrap_or(0.35);
            let spring_length =
                read_memory_f32(memory, wheel_addr.wrapping_add(WHEEL_OFF_SPRING_LENGTH))
                    .filter(|v| v.is_finite() && *v > 0.01)
                    .unwrap_or(0.25);
            let spring_stiffness =
                read_memory_f32(memory, wheel_addr.wrapping_add(WHEEL_OFF_SPRING_STIFFNESS))
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(0.0);
            let damping_extend =
                read_memory_f32(memory, wheel_addr.wrapping_add(WHEEL_OFF_DAMPING_EXTEND))
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .unwrap_or(0.0);
            let damping_compress =
                read_memory_f32(memory, wheel_addr.wrapping_add(WHEEL_OFF_DAMPING_COMPRESS))
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .unwrap_or(0.0);
            probes.push(CalmWheelProbe {
                memory_addr: Some(wheel_addr),
                cam_offset,
                pos,
                radius,
                spring_length,
                spring_stiffness,
                damping_extend,
                damping_compress,
                compression: 0.0,
                spring_force: 0.0,
                contact_pos: [0.0; 3],
                ground_normal: [0.0, 1.0, 0.0],
                grounded: false,
            });
        }
    }

    if !probes.is_empty() {
        return probes;
    }

    // Fallback 4-wheel support probes synthesized from vehicle dimensions when
    // canonical `WH*` records are absent (e.g., synthetic test cars).
    let (half_x, hub_y, front_z, rear_z) = if let (Some(size), Some(pivot)) =
        (car.vehicle_size(false), car.pivot_pos(false))
    {
        if size.iter().all(|v| v.is_finite() && *v > 0.1) && pivot.iter().all(|v| v.is_finite()) {
            let hx = (size[0] * 0.42).max(0.4);
            let hy = (0.35 - pivot[1]).clamp(-0.5, 0.8);
            let fz = (size[2] - pivot[2]) * 0.7;
            let rz = (-pivot[2]) * 0.7;
            (hx, hy, fz, rz)
        } else {
            (0.75, 0.35, 1.35, -1.35)
        }
    } else {
        (0.75, 0.35, 1.35, -1.35)
    };

    for [x, z] in [
        [-half_x, front_z],
        [half_x, front_z],
        [-half_x, rear_z],
        [half_x, rear_z],
    ] {
        probes.push(CalmWheelProbe {
            memory_addr: None,
            cam_offset: 0.0,
            pos: [x, hub_y, z],
            radius: 0.35,
            spring_length: 0.25,
            spring_stiffness: 0.0,
            damping_extend: 0.0,
            damping_compress: 0.0,
            compression: 0.0,
            spring_force: 0.0,
            contact_pos: [0.0; 3],
            ground_normal: [0.0, 1.0, 0.0],
            grounded: false,
        });
    }
    probes
}

struct SessionVehicleCalmBackend<'a> {
    car: &'a mut CarActorState,
    services_memory: &'a mut VehicleFrameMemory,
    arena: &'a mut ModelArena,
    collision: &'a GameCollision,
    scene: Option<SceneKey>,
    actor_frame: Option<FrameKey>,
    wheels: Vec<CalmWheelProbe>,
    mass: f32,
    center_of_mass: [f32; 3],
    detail_flags: u32,
    vehicle_flags: u32,
    velocity: [f32; 3],
    angular_velocity: [f32; 3],
    speed: f32,
    pos: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
    dir: [f32; 3],
    elapsed_ms: u32,
    ticks_executed: u32,
    calm_streak: u32,
    traversal: CollisionTraversalState,
}

impl SessionVehicleCalmBackend<'_> {
    fn sync_frame_to_arena(&mut self) -> Result<(), String> {
        let Some(frame) = self.actor_frame else {
            return Ok(());
        };
        let parent_inv = match self
            .arena
            .links(frame)
            .map_err(|error| format!("CalmVehicle frame->GetParent: {error:?}"))?
            .parent
        {
            Some(parent) => {
                let pm = self
                    .arena
                    .world_matrix(parent)
                    .map_err(|error| format!("CalmVehicle parent GetMatrix: {error:?}"))?;
                pm.inverse().ok().map(|(inv, _)| inv)
            }
            None => None,
        };

        let local_pos = match parent_inv {
            Some(inv) if inv.is_verified_input() => inv.transform_point(self.pos),
            _ => self.pos,
        };
        self.arena
            .set_frame_position(frame, local_pos)
            .map_err(|error| format!("CalmVehicle frame->SetPos: {error:?}"))?;

        let mut rot_mat = SMatrix::identity();
        if rot_mat.set_dir(self.dir, self.up).is_ok() {
            let local_rot_mat = match parent_inv {
                Some(mut inv) => {
                    inv.elements[12] = 0.0;
                    inv.elements[13] = 0.0;
                    inv.elements[14] = 0.0;
                    rot_mat.mul_affine(&inv)
                }
                None => rot_mat,
            };
            if let Ok(quat) = SQuat::try_make_from_matrix(&local_rot_mat) {
                self.arena
                    .graph
                    .assign_rotation(frame, quat)
                    .map_err(|error| format!("CalmVehicle frame->SetRot: {error:?}"))?;
            }
        }
        self.arena
            .update_frame(frame)
            .map_err(|error| format!("CalmVehicle frame->Update: {error:?}"))
    }

    fn sync_wheels_to_memory(&mut self) {
        for wheel in &self.wheels {
            let Some(addr) = wheel.memory_addr else {
                continue;
            };
            let _ = VehicleInitBackend::write_word(
                self.services_memory,
                addr.wrapping_add(WHEEL_OFF_COMPRESSION),
                wheel.compression.to_bits(),
            );
            let _ = VehicleInitBackend::write_word(
                self.services_memory,
                addr.wrapping_add(WHEEL_OFF_SPRING_FORCE),
                wheel.spring_force.to_bits(),
            );
            for (axis, value) in wheel.contact_pos.iter().enumerate() {
                let _ = VehicleInitBackend::write_word(
                    self.services_memory,
                    addr.wrapping_add(WHEEL_OFF_CONTACT_POS)
                        .wrapping_add((axis as u32) * 4),
                    value.to_bits(),
                );
            }
            for (axis, value) in wheel.ground_normal.iter().enumerate() {
                let _ = VehicleInitBackend::write_word(
                    self.services_memory,
                    addr.wrapping_add(WHEEL_OFF_GROUND_NORMAL)
                        .wrapping_add((axis as u32) * 4),
                    value.to_bits(),
                );
            }
            if let Ok(flags) = VehicleInitBackend::read_word(
                self.services_memory,
                addr.wrapping_add(WHEEL_OFF_FLAGS),
            ) {
                let updated = if wheel.grounded {
                    flags | WHEELF_COLLISION
                } else {
                    flags & !WHEELF_COLLISION
                };
                let _ = VehicleInitBackend::write_word(
                    self.services_memory,
                    addr.wrapping_add(WHEEL_OFF_FLAGS),
                    updated,
                );
            }
        }
    }

    fn has_ground_below(&mut self) -> Result<bool, String> {
        let request = CollisionLineRequest {
            origin: [self.pos[0], self.pos[1] + 1.0, self.pos[2]],
            delta: [0.0, -5.0, 0.0],
            selector: -1,
            reject_mask: 0,
        };
        let mut outputs = CollisionLineOutputs::default();
        let hit = self
            .collision
            .test_line_v(
                &request,
                &mut outputs,
                &mut self.traversal,
                &mut NoDynamicCollisionResolver,
            )
            .map_err(|error| format!("CalmVehicle ground probe: {error:?}"))?;
        Ok(hit.is_some())
    }
}

impl VehicleCalmBackend for SessionVehicleCalmBackend<'_> {
    fn detail_flags(&self) -> u32 {
        self.detail_flags
    }

    fn set_detail_flags(&mut self, flags: u32) {
        self.detail_flags = flags;
        let _ = self.car.set_detail_flags(flags);
    }

    fn vehicle_flags(&self) -> u32 {
        self.vehicle_flags
    }

    fn set_vehicle_flags(&mut self, flags: u32) {
        self.vehicle_flags = flags;
        write_vehicle_words(self.car, VEH_OFF_VEHICLE_FLAGS, &[flags]);
    }

    fn set_wake_request(&mut self, on: bool) {
        write_vehicle_byte(self.car, VEH_OFF_WAKE_REQUEST, u8::from(on));
    }

    fn velocity(&self) -> [f32; 3] {
        self.velocity
    }

    fn set_velocity_raw(&mut self, velocity: [f32; 3]) {
        self.velocity = velocity;
        write_vehicle_vec3(self.car, VEH_OFF_VELOCITY, velocity);
    }

    fn set_angular_velocity(&mut self, angular_velocity: [f32; 3]) {
        self.angular_velocity = angular_velocity;
        write_vehicle_vec3(self.car, VEH_OFF_ANGULAR_VELOCITY, angular_velocity);
    }

    fn set_velocity_with_speed(&mut self, velocity: [f32; 3]) {
        self.velocity = velocity;
        let speed = vec_len(velocity);
        self.speed = speed;
        let dir = vec_normalize(velocity, [0.0; 3]);
        write_vehicle_vec3(self.car, VEH_OFF_VELOCITY, velocity);
        write_vehicle_vec3(self.car, VEH_OFF_VELOCITY_DIR, dir);
        write_vehicle_words(self.car, VEH_OFF_SPEED, &[speed.to_bits()]);
        self.car.set_script_speed_mps(speed);
    }

    fn set_speed(&mut self, speed: f32) {
        self.speed = speed;
        write_vehicle_words(self.car, VEH_OFF_SPEED, &[speed.to_bits()]);
        self.car.set_script_speed_mps(speed);
    }

    fn tick(&mut self, dt_ms: u32) -> Result<(), String> {
        // Advance deterministic monotonic host clock by 1ms per settling tick so
        // `CalmVehicle(20)` executes up to 20 physics ticks of `dt_ms` (83ms)
        // and never depends on wall-clock jitter.
        self.elapsed_ms = self.elapsed_ms.wrapping_add(1);

        if self.actor_frame.is_none() || self.collision.level().is_none() {
            self.velocity = [0.0; 3];
            self.angular_velocity = [0.0; 3];
            self.speed = 0.0;
            self.set_vehicle_flags(self.vehicle_flags | VEHF_AT_REST);
            self.ticks_executed = self.ticks_executed.wrapping_add(1);
            return Ok(());
        }

        // Before dropping a car under gravity on tick 0, verify there is static
        // terrain underneath it so cars outside KLZ geometry never fall forever.
        if self.ticks_executed == 0 && !self.has_ground_below()? {
            self.velocity = [0.0; 3];
            self.angular_velocity = [0.0; 3];
            self.speed = 0.0;
            self.set_vehicle_flags(self.vehicle_flags | VEHF_AT_REST);
            self.ticks_executed = self.ticks_executed.wrapping_add(1);
            return Ok(());
        }

        let dt = (dt_ms.max(1) as f32) * 0.001_f32;
        let sub_dt = dt / (CALM_SUBSTEPS as f32);
        let wheel_count = self.wheels.len().max(1) as f32;
        let inertia = [
            (self.mass * 1.6).max(100.0),
            (self.mass * 2.0).max(100.0),
            (self.mass * 0.7).max(60.0),
        ];

        let mut last_grounded_count = 0usize;
        let mut last_max_penetration = 0.0_f32;

        for _ in 0..CALM_SUBSTEPS {
            let down = vec_scale(self.up, -1.0);
            let world_com =
                transform_point_basis(self.pos, self.right, self.up, self.dir, self.center_of_mass);
            let mut force_sum = [0.0, -self.mass * GRAVITY_MPS2, 0.0];
            let mut torque_sum = [0.0; 3];
            let mut grounded_count = 0usize;
            let mut max_penetration = 0.0_f32;
            let mut penetration_normal = [0.0, 1.0, 0.0];

            for wheel in &mut self.wheels {
                let hub_local = [wheel.pos[0] + wheel.cam_offset, wheel.pos[1], wheel.pos[2]];
                let origin =
                    transform_point_basis(self.pos, self.right, self.up, self.dir, hub_local);
                let ray_len = (wheel.radius + wheel.spring_length).max(0.1);
                let request = CollisionLineRequest {
                    origin,
                    delta: vec_scale(down, ray_len),
                    selector: -1,
                    reject_mask: 0,
                };
                let mut outputs = CollisionLineOutputs::default();
                let hit = self
                    .collision
                    .test_line_v(
                        &request,
                        &mut outputs,
                        &mut self.traversal,
                        &mut NoDynamicCollisionResolver,
                    )
                    .map_err(|error| format!("CalmVehicle wheel ray TestLineV: {error:?}"))?;

                if let Some(hit) = hit {
                    let contact_dist = (hit.fraction * ray_len).clamp(0.0, ray_len);
                    let compression = (ray_len - contact_dist).clamp(0.0, wheel.spring_length);
                    let normal = outputs
                        .normal
                        .filter(|n| vec_len_sq(*n) > 1.0e-6)
                        .map_or([0.0, 1.0, 0.0], |n| vec_normalize(n, [0.0, 1.0, 0.0]));
                    let penetration = (wheel.radius - contact_dist).max(0.0);
                    if penetration > max_penetration {
                        max_penetration = penetration;
                        penetration_normal = normal;
                    }

                    let r_arm = vec_sub(origin, world_com);
                    let v_hub = vec_add(self.velocity, vec_cross(self.angular_velocity, r_arm));
                    let v_n = vec_dot(v_hub, normal);

                    let k = if wheel.spring_stiffness > 0.0 {
                        wheel.spring_stiffness
                    } else {
                        (self.mass * GRAVITY_MPS2)
                            / (wheel_count * (0.4 * wheel.spring_length.max(0.05)))
                    };
                    let crit_damp = 2.0 * (k * (self.mass / wheel_count)).sqrt() * 0.9;
                    let raw_damp = if v_n < 0.0 {
                        wheel.damping_compress
                    } else {
                        wheel.damping_extend
                    };
                    let c = raw_damp.max(crit_damp);
                    let f_spring = (k * compression - c * v_n).clamp(0.0, self.mass * 40.0);
                    let f_vec = vec_scale(normal, f_spring);
                    force_sum = vec_add(force_sum, f_vec);
                    torque_sum = vec_add(torque_sum, vec_cross(r_arm, f_vec));

                    wheel.compression = compression;
                    wheel.spring_force = f_spring;
                    wheel.contact_pos = vec_add(origin, vec_scale(down, contact_dist));
                    wheel.ground_normal = normal;
                    wheel.grounded = true;
                    grounded_count += 1;
                } else {
                    wheel.compression = 0.0;
                    wheel.spring_force = 0.0;
                    wheel.grounded = false;
                }
            }

            // Linear & angular integration.
            self.velocity = vec_add(self.velocity, vec_scale(force_sum, sub_dt / self.mass));
            let ang_acc = [
                torque_sum[0] / inertia[0],
                torque_sum[1] / inertia[1],
                torque_sum[2] / inertia[2],
            ];
            self.angular_velocity = vec_add(self.angular_velocity, vec_scale(ang_acc, sub_dt));

            if grounded_count > 0 {
                // Parked-car contact friction damps horizontal sliding and pitch/roll oscillation.
                self.velocity[0] *= 0.45;
                self.velocity[2] *= 0.45;
                self.angular_velocity = vec_scale(self.angular_velocity, 0.55);

                if max_penetration > 0.0 {
                    let lift = max_penetration.min(0.25);
                    self.pos = vec_add(self.pos, vec_scale(penetration_normal, lift));
                    let vn = vec_dot(self.velocity, penetration_normal);
                    if vn < 0.0 {
                        self.velocity = vec_sub(self.velocity, vec_scale(penetration_normal, vn));
                    }
                }
            }

            self.pos = vec_add(self.pos, vec_scale(self.velocity, sub_dt));

            let ang_delta = vec_scale(self.angular_velocity, sub_dt);
            let ang_mag = vec_len(ang_delta);
            if ang_mag > 1.0e-6 {
                let axis = vec_scale(ang_delta, 1.0 / ang_mag);
                let clamped = ang_mag.min(0.15);
                let new_up = rotate_vec_axis_angle(self.up, axis, clamped);
                let new_dir = rotate_vec_axis_angle(self.dir, axis, clamped);
                self.dir = vec_normalize(new_dir, self.dir);
                self.right = vec_normalize(vec_cross(new_up, self.dir), self.right);
                self.up = vec_normalize(vec_cross(self.dir, self.right), self.up);
            }

            last_grounded_count = grounded_count;
            last_max_penetration = max_penetration;
        }

        self.speed = vec_len(self.velocity);
        write_vehicle_vec3(self.car, VEH_OFF_VELOCITY, self.velocity);
        write_vehicle_vec3(self.car, VEH_OFF_ANGULAR_VELOCITY, self.angular_velocity);
        write_vehicle_words(self.car, VEH_OFF_SPEED, &[self.speed.to_bits()]);
        self.car.set_script_speed_mps(self.speed);
        self.sync_wheels_to_memory();
        self.sync_frame_to_arena()?;

        let ang_speed = vec_len(self.angular_velocity);
        if last_grounded_count > 0
            && self.speed < 0.08
            && ang_speed < 0.05
            && last_max_penetration < 0.005
        {
            self.calm_streak = self.calm_streak.wrapping_add(1);
            if self.calm_streak >= 2 {
                self.set_vehicle_flags(self.vehicle_flags | VEHF_AT_REST);
            }
        } else {
            self.calm_streak = 0;
        }

        self.ticks_executed = self.ticks_executed.wrapping_add(1);
        Ok(())
    }

    fn update(&mut self, _dt_ms: u32) -> Result<(), String> {
        let Some(frame) = self.actor_frame else {
            return Ok(());
        };
        self.arena
            .update_frame(frame)
            .map_err(|error| format!("CalmVehicle Update frame->Update: {error:?}"))?;
        let world_pos = self
            .arena
            .frame_world_position(frame)
            .map_err(|error| format!("CalmVehicle Update GetWorldPos: {error:?}"))?;
        if let Some(scene) = self.scene {
            let raised = [world_pos[0], world_pos[1] + 1.0, world_pos[2]];
            self.arena
                .set_frame_sector_pos(scene, frame, raised)
                .map_err(|error| format!("CalmVehicle Update SetFrameSectorPos: {error:?}"))?;
        }
        let matrix = self
            .arena
            .world_matrix(frame)
            .map_err(|error| format!("CalmVehicle Update GetMatrix: {error:?}"))?;
        let inv = matrix
            .inverse()
            .map_or_else(|_| SMatrix::identity(), |(m, _)| m);
        let mut rot = matrix;
        rot.elements[12] = 0.0;
        rot.elements[13] = 0.0;
        rot.elements[14] = 0.0;
        let mut inv_rot = inv;
        inv_rot.elements[12] = 0.0;
        inv_rot.elements[13] = 0.0;
        inv_rot.elements[14] = 0.0;

        write_vehicle_matrix(self.car, VEH_OFF_MODEL_MATRIX, &matrix);
        write_vehicle_matrix(self.car, VEH_OFF_INV_MODEL_MATRIX, &inv);
        write_vehicle_matrix(self.car, VEH_OFF_MODEL_ROT_MATRIX, &rot);
        write_vehicle_matrix(self.car, VEH_OFF_INV_MODEL_ROT_MATRIX, &inv_rot);
        write_vehicle_vec3(
            self.car,
            VEH_OFF_MODEL_RIGHT,
            [matrix.elements[0], matrix.elements[1], matrix.elements[2]],
        );
        write_vehicle_vec3(
            self.car,
            VEH_OFF_MODEL_UP,
            [matrix.elements[4], matrix.elements[5], matrix.elements[6]],
        );
        write_vehicle_vec3(
            self.car,
            VEH_OFF_MODEL_DIR,
            [matrix.elements[8], matrix.elements[9], matrix.elements[10]],
        );
        write_vehicle_vec3(self.car, VEH_OFF_MODEL_POS, world_pos);
        let world_com =
            if self.center_of_mass.iter().all(|v| v.is_finite()) && matrix.is_verified_input() {
                matrix.transform_point(self.center_of_mass)
            } else {
                world_pos
            };
        write_vehicle_vec3(self.car, VEH_OFF_WORLD_POS, world_com);
        Ok(())
    }

    fn now_ms(&mut self) -> u32 {
        self.elapsed_ms
    }
}

impl MissionLoadSession {
    /// GAME `0x4ce960..0x4ceb25` `C_Vehicle::CalmVehicle(uint time)` over this
    /// session's live `CarActorState`, `ModelArena`, and `GameCollision`
    /// terrain level.
    ///
    /// Runs [`crate::car_actor::calm::calm_vehicle`] with `max_ticks = Some(64)`
    /// over a deterministic monotonic step clock, performing wheel-ray
    /// suspension settling against `self.collision` (`test_line_v`), updating
    /// the car's frame pose in `self.arena`, restoring `detail_flags` and
    /// `vehicle_flags`, running `Update(83)`, zeroing angular/linear velocity
    /// and speed, and recording the resulting [`CalmVehicleReport`] in
    /// `car.session_handles_mut().calm_report`.
    pub fn calm_vehicle_in_session(
        &mut self,
        actor: ActorReferenceId,
        time_ms: u32,
    ) -> Result<CalmVehicleReport, String> {
        let scene = self.scene().ok().flatten();
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("C_Vehicle::CalmVehicle: no loaded mission actors")?
            .content
            .actors
            .world;
        Self::calm_vehicle_in_world(
            world,
            &mut self.arena,
            &self.collision,
            scene,
            actor,
            time_ms,
        )
    }

    /// The script VM already holds the mission's actor and frame borrows.
    /// Reuse GameInit's settling backend on those same live owners.
    pub(super) fn calm_vehicle_in_world(
        world: &mut ActorWorld,
        arena: &mut ModelArena,
        collision: &GameCollision,
        scene: Option<SceneKey>,
        actor: ActorReferenceId,
        time_ms: u32,
    ) -> Result<CalmVehicleReport, String> {
        let actor_frame = {
            let state = world
                .state(actor)
                .map_err(|error| format!("C_Vehicle::CalmVehicle actor: {error:?}"))?;
            if !matches!(state.vtable, ActorVtable::Car | ActorVtable::CarEx) {
                return Err(format!(
                    "C_Vehicle::CalmVehicle: actor {actor:?} is not C_car / C_car_ex"
                ));
            }
            world
                .car(actor)
                .map_err(|error| format!("C_Vehicle::CalmVehicle car: {error:?}"))?;
            match state.frame {
                Some(frame_ref) => {
                    let key = FrameKey(frame_ref.identity());
                    if arena.lookup_reference(key) != frame_ref || arena.frame(key).is_err() {
                        return Err(format!(
                            "C_Vehicle::CalmVehicle: frame {frame_ref:?} is not live"
                        ));
                    }
                    Some(key)
                }
                None => None,
            }
        };

        let (pos, right, up, dir) = if let Some(frame) = actor_frame {
            arena
                .update_frame(frame)
                .map_err(|error| format!("C_Vehicle::CalmVehicle frame->Update: {error:?}"))?;
            let mat = arena
                .world_matrix(frame)
                .map_err(|error| format!("C_Vehicle::CalmVehicle frame->GetMatrix: {error:?}"))?;
            let r = vec_normalize(
                [mat.elements[0], mat.elements[1], mat.elements[2]],
                [1.0, 0.0, 0.0],
            );
            let u = vec_normalize(
                [mat.elements[4], mat.elements[5], mat.elements[6]],
                [0.0, 1.0, 0.0],
            );
            let d = vec_normalize(
                [mat.elements[8], mat.elements[9], mat.elements[10]],
                [0.0, 0.0, 1.0],
            );
            let p = [mat.elements[12], mat.elements[13], mat.elements[14]];
            (p, r, u, d)
        } else {
            ([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0])
        };

        let (car, services) = world
            .car_and_services_mut(actor)
            .map_err(|error| format!("C_Vehicle::CalmVehicle: {error:?}"))?;
        let services_memory = services.memory_mut();
        let wheels = collect_wheel_probes(car, services_memory);

        let mass = read_vehicle_f32(car, VEH_OFF_MASS)
            .filter(|v| v.is_finite() && *v > 50.0)
            .unwrap_or(1200.0);
        let center_of_mass = read_vehicle_vec3(car, VEH_OFF_CENTER_OF_MASS)
            .filter(|v| v.iter().all(|lane| lane.is_finite()))
            .unwrap_or([0.0; 3]);
        let detail_flags = car.detail_flags().unwrap_or(0xdfff);
        let vehicle_flags = read_vehicle_word(car, VEH_OFF_VEHICLE_FLAGS).unwrap_or(0);
        let velocity = read_vehicle_vec3(car, VEH_OFF_VELOCITY)
            .filter(|v| v.iter().all(|lane| lane.is_finite()))
            .unwrap_or([0.0; 3]);
        let angular_velocity = read_vehicle_vec3(car, VEH_OFF_ANGULAR_VELOCITY)
            .filter(|v| v.iter().all(|lane| lane.is_finite()))
            .unwrap_or([0.0; 3]);
        let speed = read_vehicle_f32(car, VEH_OFF_SPEED)
            .filter(|v| v.is_finite())
            .unwrap_or(0.0);

        let mut backend = SessionVehicleCalmBackend {
            car,
            services_memory,
            arena,
            collision,
            scene,
            actor_frame,
            wheels,
            mass,
            center_of_mass,
            detail_flags,
            vehicle_flags,
            velocity,
            angular_velocity,
            speed,
            pos,
            right,
            up,
            dir,
            elapsed_ms: 0,
            ticks_executed: 0,
            calm_streak: 0,
            traversal: CollisionTraversalState::default(),
        };

        let report = calm_vehicle(&mut backend, time_ms, Some(CALM_VEHICLE_MAX_TICKS))?;
        backend.car.session_handles_mut().calm_report = Some(report);
        Ok(report)
    }
}
