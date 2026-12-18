#![forbid(unsafe_code)]
//! `C_Vehicle` Part B (Effects, Sounds, and Callback Tail) -- ported from `mafia-re`.
//!
//! Covers 34 `Game.exe` functions from:
//! - `game/vehicles/C_Vehicle.cpp` (`0x4d1f30`..`0x4d1f90`): 7 callback setters
//! - `game/vehicles/C_Vehicle_effects.cpp` (`0x4d34b0`..`0x4df510`): skid marks,
//!   deformation, damage, windows, lights, and motor/wheel/exhaust/body particles
//! - `game/vehicles/C_Vehicle_sounds.cpp` (`0x4ebab0`..`0x4ef110`): engine,
//!   environmental, puncture, skid, handbrake, NFS, horn, siren, tyre break,
//!   crash, wheel, door, motor-off, and sound initialization

use std::ops::{Add, AddAssign, Mul, MulAssign, Neg, Sub, SubAssign};

// ---------------------------------------------------------------------------
// Constants (matching mafia-re C_Vehicle.h, g_colls.h, I3d_sound.h)
// ---------------------------------------------------------------------------

/// Threshold used by LS3D `S_vector::Magnitude` and `S_vector::Normalize`.
pub const MRG_ZERO: f32 = 1e-8_f32;

/// `COLLHF_MOVING` (`g_colls.h:144`).
pub const COLLHF_MOVING: u32 = 0x0001_0000;

/// `S_wheel::flags` bits (`C_Vehicle.h:189-206`).
pub const WHEELF_STEERED: u32 = 0x0000_0001;
pub const WHEELF_DRIVE: u32 = 0x0000_0002;
pub const WHEELF_HANDBRAKE: u32 = 0x0000_0004;
pub const WHEELF_COLLISION: u32 = 0x0000_0008;
pub const WHEELF_SKIDDING: u32 = 0x0000_0010;
pub const WHEELF_LOCKED: u32 = 0x0000_0020;
pub const WHEELF_BOTTOMED: u32 = 0x0000_0040;
pub const WHEELF_SPINNING: u32 = 0x0000_0080;
pub const WHEELF_HARD_SLIP: u32 = 0x0000_0100;
pub const WHEELF_STRIP: u32 = 0x0000_0200;
pub const WHEELF_ROLLING_FORWARD: u32 = 0x0001_0000;
pub const WHEELF_RECORDED_SKID: u32 = 0x0100_0000;
pub const WHEELF_DAMAGED: u32 = 0x1000_0000;
pub const WHEELF_RESTING: u32 = 0x2000_0000;
pub const WHEELF_DROPPED_OUT: u32 = 0x4000_0000;
pub const WHEELF_PUNCTURED: u32 = 0x8000_0000;

/// `C_Vehicle::lights` bits (`C_Vehicle.h:275-299`).
pub const VLIGHT_INDICATOR_L: u32 = 0x0000_0001;
pub const VLIGHT_INDICATOR_R: u32 = 0x0000_0002;
pub const VLIGHT_INDICATOR_AUTO: u32 = 0x0000_0008;
pub const VLIGHT_LIGHT_L: u32 = 0x0000_0010;
pub const VLIGHT_LIGHT_R: u32 = 0x0000_0020;
pub const VLIGHT_LIGHT: u32 = 0x0000_0080;
pub const VLIGHT_BRAKE: u32 = 0x0000_0100;
pub const VLIGHT_BRAKE_AUTO: u32 = 0x0000_0800;
pub const VLIGHT_REVERSE: u32 = 0x0000_1000;
pub const VLIGHT_REVERSE_AUTO: u32 = 0x0000_8000;
pub const VLIGHT_MAIN: u32 = 0x0001_0000;
pub const VLIGHT_PROJECTOR_INDICATOR: u32 = 0x0010_0000;
pub const VLIGHT_PROJECTOR_LIGHT: u32 = 0x0020_0000;
pub const VLIGHT_PROJECTOR_BACK_INDICATOR: u32 = 0x0040_0000;
pub const VLIGHT_PROJECTOR_MAIN: u32 = 0x0080_0000;
pub const VLIGHT_PROJECTOR_BRAKE: u32 = 0x0100_0000;
pub const VLIGHT_PROJECTOR_REVERSE: u32 = 0x0200_0000;
pub const VLIGHT_PROJECTORS: u32 = 0x0ff0_0000;
pub const VLIGHT_BLINK: u32 = 0x1000_0000;
pub const VLIGHT_FLASH: u32 = 0x2000_0000;

/// `C_Vehicle::detail_flags` bits (`C_Vehicle.h:335-353`).
pub const VEHDETAIL_AXLES: u32 = 0x0001;
pub const VEHDETAIL_STEERING_WHEEL: u32 = 0x0002;
pub const VEHDETAIL_ROTATION_WHEELS: u32 = 0x0004;
pub const VEHDETAIL_DOWNFORCE: u32 = 0x0008;
pub const VEHDETAIL_BODY_COLLS: u32 = 0x0010;
pub const VEHDETAIL_PLAYER: u32 = 0x0020;
pub const VEHDETAIL_SLAIF: u32 = 0x0040;
pub const VEHDETAIL_LIGHTS: u32 = 0x0080;
pub const VEHDETAIL_PROJECTORS: u32 = 0x0100;
pub const VEHDETAIL_PARTICLES: u32 = 0x0200;
pub const VEHDETAIL_BODY_COLLS_EACH_STEP: u32 = 0x0400;
pub const VEHDETAIL_WHEEL_RAYS: u32 = 0x0800;
pub const VEHDETAIL_PROJECTOR_LIGHTS: u32 = 0x1000;
pub const VEHDETAIL_DAMAGE: u32 = 0x4000;
pub const VEHDETAIL_DEFORM: u32 = 0x8000;
pub const VEHDETAIL_ALL: u32 = 0xdfff;

/// `S_LIGHT::type` (`C_Vehicle.h:723-731`).
pub const LIGHTTYPE_INDICATOR_L: u16 = 1;
pub const LIGHTTYPE_INDICATOR_R: u16 = 2;
pub const LIGHTTYPE_BACK_INDICATOR_L: u16 = 3;
pub const LIGHTTYPE_BACK_INDICATOR_R: u16 = 4;
pub const LIGHTTYPE_LIGHT_L: u16 = 5;
pub const LIGHTTYPE_LIGHT_R: u16 = 6;
pub const LIGHTTYPE_REAR: u16 = 7;
pub const LIGHTTYPE_BRAKE: u16 = 8;
pub const LIGHTTYPE_REVERSE: u16 = 9;

/// `S_LIGHT::flags` (`C_Vehicle.h:734-735`).
pub const LIGHTF_BROKEN: u32 = 0x0000_0001;
pub const LIGHTF_SPECIAL_PROJECTOR: u32 = 0x8000_0000;
pub const LIGHT_NO_DEFORM_ZONE: u16 = 0x8000;

/// `S_LPROJECTOR::flags` (`C_Vehicle.h:750-752`).
pub const LPROJF_TEXTURE_3: u16 = 0x0001;
pub const LPROJF_TEXTURE_2: u16 = 0x0002;
pub const LPROJF_PLACED: u16 = 0x0080;

/// `S_DEFORM_ZONE::flags` and `C_Vehicle::damage_flags` / `Deform` flags (`C_Vehicle.h:774-792`).
pub const DEFZONEF_HIDDEN: u16 = 1;
pub const DEFZONEF_DAMAGED: u16 = 2;
pub const DEFORMF_FORCE: u32 = 1;
pub const DEFORMF_NO_DAMAGE: u32 = 2;
pub const VEHDAMAGEF_DEFORMED: u32 = 1;
pub const VEHDAMAGEF_PARTS: u32 = 2;
pub const VEHDAMAGEF_MOTOR: u32 = 4;
pub const VEHDAMAGEF_GEARBOX: u32 = 8;

/// `S_DEFORM_ZONE::type` (`C_Vehicle.h:784-792`).
pub const DEFZONE_BODY: u16 = 1;
pub const DEFZONE_BUMPER: u16 = 2;
pub const DEFZONE_GLASS: u16 = 3;
pub const DEFZONE_MIRROR: u16 = 4;
pub const DEFZONE_LIGHT: u16 = 5;
pub const DEFZONE_WING: u16 = 6;
pub const DEFZONE_SPZ: u16 = 7;
pub const DEFZONE_DOOR: u16 = 8;
pub const DEFZONE_ROOF: u16 = 9;

/// Sound constants (`C_Vehicle.h:330-331`, `I3d_sound.h:15`, `C_Vehicle_sounds.cpp:1153`).
pub const VEHSND_AMBIENT: u32 = 0x3;
#[allow(clippy::approx_constant)]
pub const VEHSND_FULL_CONE: f32 = 6.283_185_f32;
pub const I3DLOAD_SOUND_FREQUENCY: u32 = 0x8;
pub const CRASHSND_REPLAY_TIME: u32 = 800;

/// MSVC `RAND_MAX` (`0x7fff`).
pub const MSVC_RAND_MAX: u32 = 0x7fff;

/// Safety cap for iterative skid-mark stepping (`Slaif` recursion guard).
const MAX_SLAIF_STEPS: usize = 64;
/// Safety cap on deform zones staged during `PrepareDeformZone`.
const MAX_PREPARE_DEFORM_ZONES: usize = 4096;

// ---------------------------------------------------------------------------
// Math Primitives (LS3D row-vector convention)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    pub fn sanitize(self) -> Self {
        Self {
            x: sanitize_f32(self.x),
            y: sanitize_f32(self.y),
            z: sanitize_f32(self.z),
        }
    }

    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    pub fn magnitude(self) -> f32 {
        let sq = self.square();
        if !sq.is_finite() || sq < MRG_ZERO {
            return 0.0;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }

    /// LS3D `S_vector::Normalize`: a null vector becomes a unit axis vector.
    pub fn normalize(&mut self) {
        let sq = self.square();
        if !sq.is_finite() {
            *self = Self::new(0.0, 1.0, 0.0);
            return;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return;
        }
        if sq < MRG_ZERO {
            if self.x != 0.0 {
                self.x = if self.x < 0.0 { -1.0 } else { 1.0 };
            } else if self.z != 0.0 {
                self.z = if self.z < 0.0 { -1.0 } else { 1.0 };
            } else {
                self.y = if self.y < 0.0 { -1.0 } else { 1.0 };
            }
            return;
        }
        let inv = 1.0 / sq.sqrt();
        self.x *= inv;
        self.y *= inv;
        self.z *= inv;
    }

    pub fn cross(self, rhs: Self) -> Self {
        Self {
            x: self.y * rhs.z - self.z * rhs.y,
            y: self.z * rhs.x - self.x * rhs.z,
            z: self.x * rhs.y - self.y * rhs.x,
        }
    }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl AddAssign for Vec3 {
    fn add_assign(&mut self, rhs: Self) {
        self.x += rhs.x;
        self.y += rhs.y;
        self.z += rhs.z;
    }
}

impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl SubAssign for Vec3 {
    fn sub_assign(&mut self, rhs: Self) {
        self.x -= rhs.x;
        self.y -= rhs.y;
        self.z -= rhs.z;
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;
    fn mul(self, rhs: f32) -> Self {
        Self::new(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

impl MulAssign<f32> for Vec3 {
    fn mul_assign(&mut self, rhs: f32) {
        self.x *= rhs;
        self.y *= rhs;
        self.z *= rhs;
    }
}

impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

/// Row-major 4x4 matrix matching LS3D `S_matrix` (`v * mat` row-vector product).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4 {
    pub rows: [[f32; 4]; 4],
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::identity()
    }
}

impl Mat4 {
    pub const fn identity() -> Self {
        Self {
            rows: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    pub const fn from_translation(t: Vec3) -> Self {
        Self {
            rows: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [t.x, t.y, t.z, 1.0],
            ],
        }
    }

    /// Computes `v * self` including translation (row 3).
    pub fn transform_point(&self, v: Vec3) -> Vec3 {
        let r = &self.rows;
        Vec3::new(
            v.x * r[0][0] + v.y * r[1][0] + v.z * r[2][0] + r[3][0],
            v.x * r[0][1] + v.y * r[1][1] + v.z * r[2][1] + r[3][1],
            v.x * r[0][2] + v.y * r[1][2] + v.z * r[2][2] + r[3][2],
        )
    }

    /// Computes `v * self` with row 3 zeroed (direction/vector transform).
    pub fn transform_vec(&self, v: Vec3) -> Vec3 {
        let r = &self.rows;
        Vec3::new(
            v.x * r[0][0] + v.y * r[1][0] + v.z * r[2][0],
            v.x * r[0][1] + v.y * r[1][1] + v.z * r[2][1],
            v.x * r[0][2] + v.y * r[1][2] + v.z * r[2][2],
        )
    }

    /// General affine 4x4 inverse (exact for LS3D frame matrices with column 3 = [0,0,0,1]).
    pub fn invert_affine(&self) -> Option<Self> {
        let r = &self.rows;
        let a00 = r[0][0];
        let a01 = r[0][1];
        let a02 = r[0][2];
        let a10 = r[1][0];
        let a11 = r[1][1];
        let a12 = r[1][2];
        let a20 = r[2][0];
        let a21 = r[2][1];
        let a22 = r[2][2];

        let c00 = a11 * a22 - a12 * a21;
        let c01 = a12 * a20 - a10 * a22;
        let c02 = a10 * a21 - a11 * a20;
        let det = a00 * c00 + a01 * c01 + a02 * c02;
        if !det.is_finite() || det.abs() < 1e-12 {
            return None;
        }
        let inv_det = 1.0 / det;

        let i00 = c00 * inv_det;
        let i01 = (a02 * a21 - a01 * a22) * inv_det;
        let i02 = (a01 * a12 - a02 * a11) * inv_det;
        let i10 = c01 * inv_det;
        let i11 = (a00 * a22 - a02 * a20) * inv_det;
        let i12 = (a02 * a10 - a00 * a12) * inv_det;
        let i20 = c02 * inv_det;
        let i21 = (a01 * a20 - a00 * a21) * inv_det;
        let i22 = (a00 * a11 - a01 * a10) * inv_det;

        let tx = r[3][0];
        let ty = r[3][1];
        let tz = r[3][2];
        let itx = -(tx * i00 + ty * i10 + tz * i20);
        let ity = -(tx * i01 + ty * i11 + tz * i21);
        let itz = -(tx * i02 + ty * i12 + tz * i22);

        let inv = Self {
            rows: [
                [i00, i01, i02, 0.0],
                [i10, i11, i12, 0.0],
                [i20, i21, i22, 0.0],
                [itx, ity, itz, 1.0],
            ],
        };
        if inv.rows.iter().flatten().all(|v| v.is_finite()) {
            Some(inv)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BBox {
    pub min: Vec3,
    pub max: Vec3,
}

fn sanitize_f32(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

fn safe_div(num: f32, denom: f32) -> f32 {
    if !num.is_finite() || !denom.is_finite() || denom == 0.0 {
        return 0.0;
    }
    let q = num / denom;
    if q.is_finite() {
        q
    } else {
        0.0
    }
}

fn safe_pitch_map(value: f32, v_min: f32, v_max: f32, pitch_min: f32, pitch_max: f32) -> f32 {
    let v_span = v_max - v_min;
    let p_span = pitch_max - pitch_min;
    if !v_span.is_finite() || !p_span.is_finite() || v_span == 0.0 {
        return sanitize_f32(pitch_min);
    }
    let ratio = safe_div(value - v_min, v_span);
    sanitize_f32(ratio * p_span + pitch_min)
}

fn clamp_axis(value: f32, limit: f32) -> f32 {
    let v = sanitize_f32(value);
    let lim = sanitize_f32(limit).abs();
    if v.abs() > lim {
        if v > 0.0 {
            lim
        } else {
            -lim
        }
    } else {
        v
    }
}

// ---------------------------------------------------------------------------
// Callbacks (C_Vehicle::SetCallbackPDW..SetCallbackVR)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct PartDetachedEvent {
    pub index: i32,
    pub velocity: Vec3,
    pub hit_point: Option<Vec3>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BreakGlassEvent {
    pub zone: i32,
    pub dir: Vec3,
    pub sound_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeformPartEvent {
    pub frame_id: u32,
    pub zone_type: u16,
    pub pos: Vec3,
    pub impulse: Vec3,
    pub deformed: bool,
}

/// Safe Rust context passed to all vehicle callback function pointers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VehicleCallbackContext {
    pub user_id: u64,
    pub wake_up_calls: u32,
    pub vehicle_reset_calls: u32,
    pub detached_parts: Vec<PartDetachedEvent>,
    pub detached_wheels: Vec<PartDetachedEvent>,
    pub broken_glass: Vec<BreakGlassEvent>,
    pub deform_events: Vec<DeformPartEvent>,
}

pub type CallbackPd = fn(&mut VehicleCallbackContext, i32, Vec3, Option<Vec3>) -> bool;
pub type CallbackPdw = fn(&mut VehicleCallbackContext, i32, Vec3, Option<Vec3>) -> bool;
pub type CallbackBg = fn(&mut VehicleCallbackContext, i32, Vec3, Option<&str>);
pub type CallbackWu = fn(&mut VehicleCallbackContext);
pub type CallbackCfb = fn(&mut VehicleCallbackContext, u32, Vec3, Vec3) -> Option<u32>;
pub type CallbackCfw = fn(&mut VehicleCallbackContext, u32, i32) -> Option<u32>;
pub type CallbackDvp = fn(&mut VehicleCallbackContext, u32, u16, Vec3, Vec3, bool);
pub type CallbackVr = fn(&mut VehicleCallbackContext);

#[derive(Clone, Copy, Default)]
pub struct VehicleCallbacks {
    pub callback_pd: Option<CallbackPd>,
    pub callback_pdw: Option<CallbackPdw>,
    pub callback_bg: Option<CallbackBg>,
    pub wake_up: Option<CallbackWu>,
    pub callback_cfb: Option<CallbackCfb>,
    pub callback_cfw: Option<CallbackCfw>,
    pub callback_dvp: Option<CallbackDvp>,
    pub callback_vr: Option<CallbackVr>,
}

// ---------------------------------------------------------------------------
// Scene Frame, Mesh, Material, Light, Particle & Sound Models
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameNode {
    pub id: u32,
    pub parent_id: Option<u32>,
    pub on: bool,
    pub pos: Vec3,
    pub world_pos: Vec3,
    pub dir: Vec3,
    pub up: Vec3,
    pub world_dir: Vec3,
    pub scale: Vec3,
    pub world_matrix: Mat4,
    pub update_count: u32,
}

impl FrameNode {
    pub fn new(id: u32) -> Self {
        Self {
            id,
            parent_id: None,
            on: false,
            pos: Vec3::ZERO,
            world_pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            up: Vec3::new(0.0, 1.0, 0.0),
            world_dir: Vec3::new(0.0, 0.0, 1.0),
            scale: Vec3::new(1.0, 1.0, 1.0),
            world_matrix: Mat4::identity(),
            update_count: 0,
        }
    }

    pub fn set_on(&mut self, on: bool) {
        self.on = on;
    }

    pub fn set_pos(&mut self, pos: Vec3) {
        self.pos = pos;
    }

    pub fn set_dir(&mut self, dir: Vec3, _roll: f32) {
        self.dir = dir;
    }

    pub fn set_dir1(&mut self, dir: Vec3, up: Vec3) {
        self.dir = dir;
        self.up = up;
    }

    pub fn set_scale(&mut self, scale: Vec3) {
        self.scale = scale;
    }

    pub fn link_to(&mut self, parent: Option<u32>) {
        self.parent_id = parent;
    }

    pub fn update(&mut self) {
        self.update_count = self.update_count.wrapping_add(1);
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MaterialHandle {
    pub id: u32,
    pub texture_name: String,
    pub ref_count: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshLod {
    pub vertices: Vec<Vec3>,
    pub fgroup0_material: Option<MaterialHandle>,
    pub bbox: BBox,
    pub bbox_updates: u32,
}

impl MeshLod {
    pub fn update_bbox(&mut self) {
        self.bbox_updates = self.bbox_updates.wrapping_add(1);
        let mut iter = self.vertices.iter().copied().filter(|v| v.is_finite());
        let Some(first) = iter.next() else {
            self.bbox = BBox::default();
            return;
        };
        let mut min = first;
        let mut max = first;
        for v in iter {
            if v.x < min.x {
                min.x = v.x;
            }
            if v.y < min.y {
                min.y = v.y;
            }
            if v.z < min.z {
                min.z = v.z;
            }
            if v.x > max.x {
                max.x = v.x;
            }
            if v.y > max.y {
                max.y = v.y;
            }
            if v.z > max.z {
                max.z = v.z;
            }
        }
        self.bbox = BBox { min, max };
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshObject {
    pub lods: Vec<MeshLod>,
    pub bound_volume_updates: u32,
    pub vertex_updates: u32,
}

impl MeshObject {
    pub fn num_lods(&self) -> usize {
        self.lods.len()
    }

    pub fn update_bound_volume(&mut self) {
        self.bound_volume_updates = self.bound_volume_updates.wrapping_add(1);
    }

    pub fn update_vertices(&mut self) {
        self.vertex_updates = self.vertex_updates.wrapping_add(1);
    }
}

/// `S_DEFORM_ZONE` (`C_Vehicle.h:757-773`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeformZone {
    pub frame: FrameNode,
    pub mesh: Option<MeshObject>,
    pub material: Option<MaterialHandle>,
    pub zone_type: u16,
    pub flags: u16,
    pub full_force: f32,
    pub min_force: f32,
    pub max_energy: f32,
    pub break_energy: f32,
    pub energy: f32,
    pub absorb_pct: f32,
    pub max_deform_x: f32,
    pub max_deform_y: f32,
    pub max_deform_z: f32,
}

/// `S_SLAIF` (`C_Vehicle.h:75-84`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SlaifSegment {
    pub model_1: FrameNode,
    pub visual_1: FrameNode,
    pub model_2: FrameNode,
    pub visual_2: FrameNode,
    pub laying: bool,
    pub starting: bool,
    pub join_on: bool,
}

/// `S_VEH_MATERIAL` (`C_Vehicle.h:45-60`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VehicleMaterial {
    pub id: i32,
    pub wheel_fast_particle: i32,
    pub wheel_particle: i32,
    pub body_particle: i32,
    pub has_skid_sound: bool,
    pub has_slaifs: bool,
}

/// `S_wheel` subset required by effects and sounds (`C_Vehicle.h:88-184`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WheelState {
    pub pos: Vec3,
    pub world_pos: Vec3,
    pub contact_pos: Vec3,
    pub ground_normal: Vec3,
    pub ground_velocity: Vec3,
    pub material: i32,
    pub slip_sin: f32,
    pub flags: u32,
    pub has_ground_coll: bool,
    pub ground_coll_flags: u32,
    pub slaifs: Vec<SlaifSegment>,
    pub width: f32,
    pub slaif_corner_left: Vec3,
    pub slaif_corner_right: Vec3,
    pub slaif_heading: Vec3,
    pub slaif_pos: Vec3,
    pub next_slaif: usize,
    pub skid_snd_angle_min: f32,
    pub skid_snd_angle_max: f32,
    pub bend_angle: f32,
    pub energy: f32,
    pub max_energy: f32,
    pub absorb_pct: f32,
    pub full_force: f32,
    pub min_force: f32,
    pub particle_timer: f32,
}

/// `S_DOOR` subset required by `DoWindows` and `DoorSnd` (`C_Vehicle.h:225-245`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DoorState {
    pub pos: Vec3,
    pub window: Option<FrameNode>,
    pub window_pos: Vec3,
    pub window_pos_2: Vec3,
    pub window_speed: f32,
    pub window_zone: usize,
    pub window_moving: bool,
    pub window_open: bool,
}

/// `S_vehicle_seat` subset (`C_Vehicle.h:261-271`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeatState {
    pub door_index: Option<usize>,
}

/// `I3D_projector` + `I3D_light` state owned by lamps and special projectors.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectorNode {
    pub frame: FrameNode,
    pub texture_id: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LightNode {
    pub frame: FrameNode,
    pub diffuse_power: f32,
}

/// `S_LIGHT` (`C_Vehicle.h:704-718`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VehicleLamp {
    pub frame: FrameNode,
    pub billboard: Option<FrameNode>,
    pub projector: Option<ProjectorNode>,
    pub projector_light: Option<LightNode>,
    pub lamp_type: u16,
    pub deform_zone: u16,
    pub flags: u32,
    pub energy: f32,
    pub projector_index: usize,
}

/// `S_LPROJECTOR` (`C_Vehicle.h:739-748`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpecialProjector {
    pub frame: FrameNode,
    pub projector: ProjectorNode,
    pub light: LightNode,
    pub texture_1: u32,
    pub texture_2: u32,
    pub texture_3: u32,
    pub flags: u16,
}

/// `S_EXHAUST` (`C_Vehicle.h:209-213`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExhaustPipe {
    pub pos: Vec3,
    pub dir: Vec3,
}

/// Recorded emission snapshot from an `I3D_emitor::Tick`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EmitorTickRecord {
    pub tick_ms: u32,
    pub pos: Vec3,
    pub velocity: Vec3,
    pub velocity_end: Vec3,
    pub color: Vec3,
    pub color_end: Vec3,
    pub max_particles: u32,
}

/// `I3D_emitor` runtime model (`C_Vehicle_effects.cpp:2188-2540`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParticleEmitor {
    pub emit_time: u32,
    pub color: Vec3,
    pub color_end: Vec3,
    pub max_particles: u32,
    pub velocity: Vec3,
    pub velocity_end: Vec3,
    pub pos: Vec3,
    pub sector_updates: u32,
    pub updates: u32,
    pub last_tick: Option<EmitorTickRecord>,
    pub tick_history: Vec<EmitorTickRecord>,
}

/// `S_VEH_PARTICLE` (`C_Vehicle.h:66-71`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VehicleParticle {
    pub emitor: Option<ParticleEmitor>,
    pub velocity: Vec3,
    pub velocity_end: Vec3,
}

/// `S_CAR_SND_CURVES` / `S_CAR_SND_CURVES_F` (`C_Vehicle.h:367-381`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SoundCurves {
    pub pitch_min: [f32; 5],
    pub pitch_max: [f32; 5],
    pub rev_a_min: [f32; 5],
    pub rev_a_max: [f32; 5],
    pub rev_b_min: [f32; 5],
    pub rev_b_max: [f32; 5],
    pub vol_min: [f32; 5],
    pub vol_max: [f32; 5],
    pub flag: [u8; 5],
}

/// `I3D_SOUNDTYPE` (`I3d_sound.h:7-12`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SoundType {
    #[default]
    Null = 0,
    Point = 1,
    Spot = 2,
    Ambient = 3,
}

/// `I3D_sound` runtime model (`I3d_sound.h` & `C_Vehicle_sounds.cpp`).
#[derive(Clone, Debug, PartialEq)]
pub struct SoundChannel {
    pub file_name: String,
    pub open_flags: u32,
    pub on: bool,
    pub playing: bool,
    pub looped: bool,
    pub volume: f32,
    pub out_vol: f32,
    pub frequency: f32,
    pub curr_time: u32,
    pub play_time: u32,
    pub sound_type: SoundType,
    pub cone_in: f32,
    pub cone_out: f32,
    pub near_range: f32,
    pub far_range: f32,
    pub mid_range: f32,
    pub mid_vol: f32,
    pub pos: Vec3,
    pub parent_frame: Option<u32>,
    pub immediate_stop_count: u32,
    pub update_count: u32,
}

impl Default for SoundChannel {
    fn default() -> Self {
        Self {
            file_name: String::new(),
            open_flags: 0,
            on: false,
            playing: false,
            looped: false,
            volume: 1.0,
            out_vol: 0.0,
            frequency: 1.0,
            curr_time: 0,
            play_time: 0,
            sound_type: SoundType::Null,
            cone_in: 0.0,
            cone_out: 0.0,
            near_range: 0.0,
            far_range: 0.0,
            mid_range: 0.0,
            mid_vol: 0.0,
            pos: Vec3::ZERO,
            parent_frame: None,
            immediate_stop_count: 0,
            update_count: 0,
        }
    }
}

impl SoundChannel {
    pub fn new(file_name: &str) -> Self {
        Self {
            file_name: file_name.to_string(),
            ..Self::default()
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn set_on(&mut self, on: bool, immediate: bool) {
        self.on = on;
        self.playing = on;
        if !on && immediate {
            self.immediate_stop_count = self.immediate_stop_count.wrapping_add(1);
        }
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = sanitize_f32(volume);
    }

    pub fn set_out_vol(&mut self, out_vol: f32) {
        self.out_vol = sanitize_f32(out_vol);
    }

    pub fn set_frequency(&mut self, freq: f32) {
        self.frequency = sanitize_f32(freq);
    }

    pub fn set_curr_time(&mut self, time: u32) {
        self.curr_time = time;
    }

    pub fn set_loop(&mut self, looped: bool) {
        self.looped = looped;
    }

    pub fn set_sound_type(&mut self, sound_type: SoundType) {
        self.sound_type = sound_type;
    }

    pub fn set_cone(&mut self, cone_in: f32, cone_out: f32) {
        self.cone_in = sanitize_f32(cone_in);
        self.cone_out = sanitize_f32(cone_out);
    }

    pub fn set_range(&mut self, near_range: f32, far_range: f32, mid: f32, mid_vol: f32) {
        self.near_range = sanitize_f32(near_range);
        self.far_range = sanitize_f32(far_range);
        self.mid_range = sanitize_f32(mid);
        self.mid_vol = sanitize_f32(mid_vol);
    }

    pub fn set_pos(&mut self, pos: Vec3) {
        self.pos = pos;
    }

    pub fn link_to(&mut self, parent: Option<u32>) {
        self.parent_frame = parent;
    }

    pub fn update(&mut self) {
        self.update_count = self.update_count.wrapping_add(1);
    }
}

/// Identifies a sound channel slot on [`VehicleEffectsSounds`] for [`VehicleEffectsSounds::sound_init`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundSlot {
    EngineSwitchA(usize),
    EngineNfsA,
    Engine1A(usize),
    Engine2A(usize),
    EngineReverseA(usize),
    IdleA,
    EnvironmentA,
    HornA,
    SirenA,
    HandbrakeA,
    GearA(usize),
    SkidA,
    Unknown6b4A,
    WheelA,
    TyreBreakA,
    Crash1A(usize),
    Crash2A(usize),
    DoorOpenA,
    DoorCloseA,
    PunctureA,
    EngineSwitchB(usize),
    EngineNfsB,
    EngineAiB,
    Engine1B(usize),
    Engine2B(usize),
    EngineReverseB(usize),
    IdleB,
    EnvironmentB,
    HornB,
    SirenB,
    HandbrakeB,
    GearB(usize),
    SkidB,
    Unknown998B,
    WheelB,
    TyreBreakB,
    Crash1B(usize),
    Crash2B(usize),
    DoorOpenB,
    DoorCloseB,
    PunctureB,
}

/// Sound-open hook used by [`VehicleEffectsSounds::sound_init`]. Returning `false`
/// simulates an `OpenSnd` failure (releasing the sound slot, as in C++).
pub type SoundOpenHook = fn(name: &str, open_flags: u32) -> bool;

// ---------------------------------------------------------------------------
// VehicleEffectsSounds: Complete Port of C_Vehicle Part B (34 Functions)
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct VehicleEffectsSounds {
    // Global/shared vehicle tables
    pub sound_volume: f32,
    pub materials: Vec<VehicleMaterial>,
    pub material_conv_tbl: [u8; 256],
    pub particles: Vec<VehicleParticle>,
    pub primary_sector_id: u32,
    pub model_frame_id: Option<u32>,
    pub model_sector_id: Option<u32>,
    pub sound_open_hook: Option<SoundOpenHook>,
    pub fail_frame_create: bool,

    // Deterministic MSVC-compatible LCG RNG state (for Deform / CrashSnd)
    pub rng_state: u32,

    // Callbacks and context
    pub callbacks: VehicleCallbacks,
    pub callback_ctx: VehicleCallbackContext,

    // Core transform/kinematics/detail state
    pub detail_flags: u32,
    pub old_detail_flags: u32,
    pub model_rendered: bool,
    pub lightness: f32,
    pub model_matrix: Mat4,
    pub inv_model_matrix: Mat4,
    pub world_pos: Vec3,
    pub model_dir: Vec3,
    pub velocity: Vec3,
    pub angular_velocity: Vec3,
    pub speed: f32,
    pub max_speed: f32,
    pub rotations: f32,
    pub min_rotations: f32,
    pub max_rotations: f32,
    pub gear: i32,
    pub reverse_gear_ratio: f32,
    pub gear_ratios: [f32; 11],
    pub drive_wheel_circumference: f32,
    pub brake_value: f32,
    pub steer: f32,
    pub engine_load: f32,
    pub engine_on: bool,
    pub engine_starting: bool,
    pub engine_stalled: bool,
    pub start_timer: f32,

    // Damage & deformation state
    pub damage_flags: u32,
    pub motor_min_power_factor: f32,
    pub motor_power_factor: f32,
    pub motor_energy: f32,
    pub motor_max_energy: f32,
    pub motor_absorb_pct: f32,
    pub motor_full_force: f32,
    pub motor_min_force: f32,
    pub gearbox_energy: f32,
    pub gearbox_max_energy: f32,
    pub gearbox_absorb_pct: f32,
    pub gearbox_full_force: f32,
    pub gearbox_min_force: f32,
    pub lamp_full_force: f32,
    pub lamp_min_force: f32,
    pub lamp_max_energy: f32,
    pub lamp_break_energy: f32,
    pub lamp_absorb_pct: f32,
    pub deform_zones_orig: Vec<DeformZone>,
    pub deform_zones: Vec<DeformZone>,
    pub next_material_id: u32,

    // Wheels, doors, seats, exhausts
    pub wheels: Vec<WheelState>,
    pub doors: Vec<DoorState>,
    pub seats: Vec<SeatState>,
    pub exhausts: Vec<ExhaustPipe>,

    // Lights & projectors
    pub lamps: Vec<VehicleLamp>,
    pub light_projectors: Vec<SpecialProjector>,
    pub lights: u32,
    pub old_lights: i32,
    pub blink_on_time: f32,
    pub blink_off_time: f32,
    pub blink_timer: f32,
    pub indicator_steer_min: f32,
    pub flash_period: f32,
    pub flash_timer: f32,

    // Motor & exhaust particle configuration
    pub smoke_energy: f32,
    pub heavy_smoke_energy: f32,
    pub smoke_max_speed: f32,
    pub smoke_particle: i32,
    pub heavy_smoke_particle: i32,
    pub smoke_timer: i64,
    pub smoke_pos: Vec3,
    pub exhaust_particle: i32,
    pub exhaust_timer: i64,
    pub exhaust_speed_min: f32,
    pub exhaust_speed_max: f32,

    // Sound state & parameters
    pub sounds_enabled: bool,
    pub inside_view: bool,
    pub inside_sounds: bool,
    pub handbrake_snd_played: bool,
    pub skid_spin_speed: f32,
    pub skid_spin_range: f32,
    pub skid_volume_rate: f32,
    pub skid_volume: f32,
    pub glass_break_sound_a: String,
    pub glass_break_sound_b: String,

    // Inside ("a") sound bank
    pub engine_switch_snd_a: [Option<SoundChannel>; 2],
    pub engine_nfs_snd_a: Option<SoundChannel>,
    pub engine_snd_1_a: [Option<SoundChannel>; 5],
    pub engine_snd_2_a: [Option<SoundChannel>; 5],
    pub engine_snd_reverse_a: [Option<SoundChannel>; 5],
    pub idle_snd_a: Option<SoundChannel>,
    pub environment_snd_a: Option<SoundChannel>,
    pub horn_snd_a: Option<SoundChannel>,
    pub siren_snd_a: Option<SoundChannel>,
    pub handbrake_snd_a: Option<SoundChannel>,
    pub gear_snd_a: [Option<SoundChannel>; 2],
    pub skid_snd_a: Option<SoundChannel>,
    pub unknown_6b4_a: Option<SoundChannel>,
    pub wheel_snd_a: Option<SoundChannel>,
    pub tyre_break_snd_a: Option<SoundChannel>,
    pub crash_snd_1_a: [Option<SoundChannel>; 4],
    pub crash_snd_2_a: [Option<SoundChannel>; 4],
    pub door_open_snd_a: Option<SoundChannel>,
    pub door_close_snd_a: Option<SoundChannel>,
    pub puncture_snd_a: Option<SoundChannel>,
    pub curves_a: [SoundCurves; 2],
    pub curves_a2: SoundCurves,
    pub idle_rotations_max_a: f32,
    pub idle_rotations_min_a: f32,
    pub idle_volume_a: f32,
    pub environment_pitch_min_a: f32,
    pub environment_pitch_max_a: f32,
    pub environment_speed_min_a: f32,
    pub environment_speed_max_a: f32,
    pub environment_speed_full_a: f32,
    pub puncture_pitch_min_a: f32,
    pub puncture_pitch_max_a: f32,
    pub puncture_speed_min_a: f32,
    pub puncture_speed_max_a: f32,
    pub puncture_speed_full_a: f32,
    pub crash_forces_a: [f32; 4],
    pub crash_airborne_a: [u8; 4],

    // Outside ("b") sound bank
    pub engine_switch_snd_b: [Option<SoundChannel>; 2],
    pub engine_nfs_snd_b: Option<SoundChannel>,
    pub engine_ai_snd_b: Option<SoundChannel>,
    pub engine_snd_1_b: [Option<SoundChannel>; 5],
    pub engine_snd_2_b: [Option<SoundChannel>; 5],
    pub engine_snd_reverse_b: [Option<SoundChannel>; 5],
    pub idle_snd_b: Option<SoundChannel>,
    pub environment_snd_b: Option<SoundChannel>,
    pub horn_snd_b: Option<SoundChannel>,
    pub siren_snd_b: Option<SoundChannel>,
    pub handbrake_snd_b: Option<SoundChannel>,
    pub gear_snd_b: [Option<SoundChannel>; 2],
    pub skid_snd_b: Option<SoundChannel>,
    pub unknown_998_b: Option<SoundChannel>,
    pub wheel_snd_b: Option<SoundChannel>,
    pub tyre_break_snd_b: Option<SoundChannel>,
    pub crash_snd_1_b: [Option<SoundChannel>; 4],
    pub crash_snd_2_b: [Option<SoundChannel>; 4],
    pub door_open_snd_b: Option<SoundChannel>,
    pub door_close_snd_b: Option<SoundChannel>,
    pub puncture_snd_b: Option<SoundChannel>,
    pub engine_ai_pitch_min_b: f32,
    pub engine_ai_pitch_max_b: f32,
    pub engine_ai_rotations_full_b: f32,
    pub engine_ai_volume_b: f32,
    pub curves_b: [SoundCurves; 2],
    pub curves_b2: SoundCurves,
    pub idle_rotations_max_b: f32,
    pub idle_rotations_min_b: f32,
    pub idle_volume_b: f32,
    pub environment_pitch_min_b: f32,
    pub environment_pitch_max_b: f32,
    pub environment_speed_min_b: f32,
    pub environment_speed_max_b: f32,
    pub environment_speed_full_b: f32,
    pub puncture_pitch_min_b: f32,
    pub puncture_pitch_max_b: f32,
    pub puncture_speed_min_b: f32,
    pub puncture_speed_max_b: f32,
    pub puncture_speed_full_b: f32,
    pub crash_forces_b: [f32; 4],
    pub crash_airborne_b: [u8; 4],
}

impl Default for VehicleEffectsSounds {
    fn default() -> Self {
        Self {
            sound_volume: 1.0,
            materials: Vec::new(),
            material_conv_tbl: [0; 256],
            particles: Vec::new(),
            primary_sector_id: 1,
            model_frame_id: Some(10),
            model_sector_id: Some(1),
            sound_open_hook: None,
            fail_frame_create: false,
            rng_state: 1,
            callbacks: VehicleCallbacks::default(),
            callback_ctx: VehicleCallbackContext::default(),
            detail_flags: VEHDETAIL_ALL,
            old_detail_flags: VEHDETAIL_ALL,
            model_rendered: true,
            lightness: 1.0,
            model_matrix: Mat4::identity(),
            inv_model_matrix: Mat4::identity(),
            world_pos: Vec3::ZERO,
            model_dir: Vec3::new(0.0, 0.0, 1.0),
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            speed: 0.0,
            max_speed: 50.0,
            rotations: 15.0,
            min_rotations: 10.0,
            max_rotations: 100.0,
            gear: 1,
            reverse_gear_ratio: 3.5,
            gear_ratios: [3.5, 3.5, 2.2, 1.5, 1.0, 0.8, 1.0, 1.0, 1.0, 1.0, 1.0],
            drive_wheel_circumference: 2.0,
            brake_value: 0.0,
            steer: 0.0,
            engine_load: 0.5,
            engine_on: false,
            engine_starting: false,
            engine_stalled: false,
            start_timer: 0.0,
            damage_flags: 0,
            motor_min_power_factor: 0.5,
            motor_power_factor: 1.0,
            motor_energy: 100.0,
            motor_max_energy: 100.0,
            motor_absorb_pct: 10.0,
            motor_full_force: 20.0,
            motor_min_force: 2.0,
            gearbox_energy: 100.0,
            gearbox_max_energy: 100.0,
            gearbox_absorb_pct: 10.0,
            gearbox_full_force: 20.0,
            gearbox_min_force: 2.0,
            lamp_full_force: 10.0,
            lamp_min_force: 1.0,
            lamp_max_energy: 100.0,
            lamp_break_energy: 50.0,
            lamp_absorb_pct: 0.0,
            deform_zones_orig: Vec::new(),
            deform_zones: Vec::new(),
            next_material_id: 100,
            wheels: Vec::new(),
            doors: Vec::new(),
            seats: Vec::new(),
            exhausts: Vec::new(),
            lamps: Vec::new(),
            light_projectors: Vec::new(),
            lights: 0,
            old_lights: 0,
            blink_on_time: 0.5,
            blink_off_time: 0.5,
            blink_timer: 0.0,
            indicator_steer_min: 0.2,
            flash_period: 0.25,
            flash_timer: 0.0,
            smoke_energy: 50.0,
            heavy_smoke_energy: 20.0,
            smoke_max_speed: 30.0,
            smoke_particle: 0,
            heavy_smoke_particle: 0,
            smoke_timer: 0,
            smoke_pos: Vec3::ZERO,
            exhaust_particle: 0,
            exhaust_timer: 0,
            exhaust_speed_min: 1.0,
            exhaust_speed_max: 5.0,
            sounds_enabled: true,
            inside_view: false,
            inside_sounds: false,
            handbrake_snd_played: false,
            skid_spin_speed: 2.0,
            skid_spin_range: 5.0,
            skid_volume_rate: 4.0,
            skid_volume: 0.0,
            glass_break_sound_a: String::new(),
            glass_break_sound_b: String::new(),
            engine_switch_snd_a: [None, None],
            engine_nfs_snd_a: None,
            engine_snd_1_a: [None, None, None, None, None],
            engine_snd_2_a: [None, None, None, None, None],
            engine_snd_reverse_a: [None, None, None, None, None],
            idle_snd_a: None,
            environment_snd_a: None,
            horn_snd_a: None,
            siren_snd_a: None,
            handbrake_snd_a: None,
            gear_snd_a: [None, None],
            skid_snd_a: None,
            unknown_6b4_a: None,
            wheel_snd_a: None,
            tyre_break_snd_a: None,
            crash_snd_1_a: [None, None, None, None],
            crash_snd_2_a: [None, None, None, None],
            door_open_snd_a: None,
            door_close_snd_a: None,
            puncture_snd_a: None,
            curves_a: [SoundCurves::default(); 2],
            curves_a2: SoundCurves::default(),
            idle_rotations_max_a: 25.0,
            idle_rotations_min_a: 10.0,
            idle_volume_a: 1.0,
            environment_pitch_min_a: 0.8,
            environment_pitch_max_a: 1.5,
            environment_speed_min_a: 5.0,
            environment_speed_max_a: 40.0,
            environment_speed_full_a: 20.0,
            puncture_pitch_min_a: 0.8,
            puncture_pitch_max_a: 1.5,
            puncture_speed_min_a: 2.0,
            puncture_speed_max_a: 30.0,
            puncture_speed_full_a: 15.0,
            crash_forces_a: [2.0, 6.0, 12.0, 20.0],
            crash_airborne_a: [0; 4],
            engine_switch_snd_b: [None, None],
            engine_nfs_snd_b: None,
            engine_ai_snd_b: None,
            engine_snd_1_b: [None, None, None, None, None],
            engine_snd_2_b: [None, None, None, None, None],
            engine_snd_reverse_b: [None, None, None, None, None],
            idle_snd_b: None,
            environment_snd_b: None,
            horn_snd_b: None,
            siren_snd_b: None,
            handbrake_snd_b: None,
            gear_snd_b: [None, None],
            skid_snd_b: None,
            unknown_998_b: None,
            wheel_snd_b: None,
            tyre_break_snd_b: None,
            crash_snd_1_b: [None, None, None, None],
            crash_snd_2_b: [None, None, None, None],
            door_open_snd_b: None,
            door_close_snd_b: None,
            puncture_snd_b: None,
            engine_ai_pitch_min_b: 0.8,
            engine_ai_pitch_max_b: 2.0,
            engine_ai_rotations_full_b: 30.0,
            engine_ai_volume_b: 1.0,
            curves_b: [SoundCurves::default(); 2],
            curves_b2: SoundCurves::default(),
            idle_rotations_max_b: 25.0,
            idle_rotations_min_b: 10.0,
            idle_volume_b: 1.0,
            environment_pitch_min_b: 0.8,
            environment_pitch_max_b: 1.5,
            environment_speed_min_b: 5.0,
            environment_speed_max_b: 40.0,
            environment_speed_full_b: 20.0,
            puncture_pitch_min_b: 0.8,
            puncture_pitch_max_b: 1.5,
            puncture_speed_min_b: 2.0,
            puncture_speed_max_b: 30.0,
            puncture_speed_full_b: 15.0,
            crash_forces_b: [2.0, 6.0, 12.0, 20.0],
            crash_airborne_b: [0; 4],
        }
    }
}

impl VehicleEffectsSounds {
    pub fn new() -> Self {
        Self::default()
    }

    /// MSVC CRT `rand()` linear congruential generator (0..=0x7fff).
    fn next_rand_from(state: &mut u32) -> u32 {
        *state = state.wrapping_mul(214_013).wrapping_add(2_531_011);
        (*state >> 16) & MSVC_RAND_MAX
    }

    fn next_rand(&mut self) -> u32 {
        Self::next_rand_from(&mut self.rng_state)
    }

    fn material_for_index(&self, material: i32) -> Option<&VehicleMaterial> {
        let tbl_idx = usize::try_from(material).ok()?;
        let conv = *self.material_conv_tbl.get(tbl_idx)? as usize;
        self.materials.get(conv)
    }

    fn current_gear_ratio(&self) -> f32 {
        if self.gear < 0 {
            return self.reverse_gear_ratio;
        }
        let idx = self.gear as usize;
        self.gear_ratios.get(idx).copied().unwrap_or(0.0)
    }

    // -----------------------------------------------------------------------
    // 1..7: Callback Setters (game/vehicles/C_Vehicle.cpp, 0x4d1f30..0x4d1f90)
    // -----------------------------------------------------------------------

    /// Port of `C_Vehicle::SetCallbackPDW` (`Game.exe` RVA `0xd1f30`, VA `0x004d1f30`).
    pub fn set_callback_pdw(&mut self, cb: Option<CallbackPdw>) {
        self.callbacks.callback_pdw = cb;
    }

    /// Port of `C_Vehicle::SetCallbackBG` (`Game.exe` RVA `0xd1f40`, VA `0x004d1f40`).
    pub fn set_callback_bg(&mut self, cb: Option<CallbackBg>) {
        self.callbacks.callback_bg = cb;
    }

    /// Port of `C_Vehicle::SetCallbackWU` (`Game.exe` RVA `0xd1f50`, VA `0x004d1f50`).
    pub fn set_callback_wu(&mut self, cb: Option<CallbackWu>) {
        self.callbacks.wake_up = cb;
    }

    /// Port of `C_Vehicle::SetCallbackCFB` (`Game.exe` RVA `0xd1f60`, VA `0x004d1f60`).
    pub fn set_callback_cfb(&mut self, cb: Option<CallbackCfb>) {
        self.callbacks.callback_cfb = cb;
    }

    /// Port of `C_Vehicle::SetCallbackCFW` (`Game.exe` RVA `0xd1f70`, VA `0x004d1f70`).
    pub fn set_callback_cfw(&mut self, cb: Option<CallbackCfw>) {
        self.callbacks.callback_cfw = cb;
    }

    /// Port of `C_Vehicle::SetCallbackDVP` (`Game.exe` RVA `0xd1f80`, VA `0x004d1f80`).
    pub fn set_callback_dvp(&mut self, cb: Option<CallbackDvp>) {
        self.callbacks.callback_dvp = cb;
    }

    /// Port of `C_Vehicle::SetCallbackVR` (`Game.exe` RVA `0xd1f90`, VA `0x004d1f90`).
    pub fn set_callback_vr(&mut self, cb: Option<CallbackVr>) {
        self.callbacks.callback_vr = cb;
    }

    // -----------------------------------------------------------------------
    // 8..9: Skid Marks (game/vehicles/C_Vehicle_effects.cpp)
    // -----------------------------------------------------------------------

    /// Port of `C_Vehicle::Slaif` (`Game.exe` RVA `0xd34b0`, VA `0x004d34b0`).
    ///
    /// Extends the active skid mark segment for `wheel` and starts the next ring
    /// segment once the current piece exceeds 0.3 m (iteratively capped to avoid
    /// unbounded recursion on degenerate input).
    pub fn slaif(&mut self, wheel: usize) {
        if wheel >= self.wheels.len() {
            return;
        }
        for _ in 0..MAX_SLAIF_STEPS {
            let (flags, material, has_coll, coll_flags) = {
                let w = &self.wheels[wheel];
                (w.flags, w.material, w.has_ground_coll, w.ground_coll_flags)
            };
            let has_slaifs = self
                .material_for_index(material)
                .map(|m| m.has_slaifs)
                .unwrap_or(false);
            if (flags & WHEELF_COLLISION) == 0
                || !has_slaifs
                || !has_coll
                || (coll_flags & COLLHF_MOVING) != 0
            {
                self.slaif_end(wheel);
                return;
            }

            let w = &mut self.wheels[wheel];
            if w.slaifs.len() <= w.next_slaif {
                return;
            }
            let slaif_count = w.slaifs.len();
            let cur = w.next_slaif;
            let prev_i = if cur == 0 { slaif_count - 1 } else { cur - 1 };

            if !w.slaifs[cur].laying {
                w.slaifs[cur].model_1.set_on(true);
            }

            if w.slaifs[cur].laying {
                let mut prev = w.slaif_pos;
                let mut dir = w.ground_normal * 0.05 + w.contact_pos - prev;
                let mut dist = dir.magnitude();
                if !dist.is_finite() || dist < 0.05 {
                    return;
                }
                if dist > 5.0 {
                    self.slaif_end(wheel);
                    return;
                }
                dir.normalize();

                let heading = w.ground_velocity;
                if heading.dot(w.slaif_heading) < 0.0 {
                    self.slaif_end(wheel);
                    continue;
                }

                if !w.slaifs[cur].starting {
                    let side = dir.cross(w.ground_normal);
                    let mut a = w.slaif_corner_left - w.slaif_corner_right;
                    let len = a.magnitude();
                    a.normalize();
                    if a.dot(dir) < 0.0 {
                        prev = side * (w.width * 0.5) + w.slaif_corner_right;
                        a += side;
                        let wv = w.slaif_corner_left - (side * w.width + w.slaif_corner_right);
                        let half = wv.magnitude() * 0.5;
                        let h = (len * len - half * half).max(0.0).sqrt();
                        if !w.slaifs[prev_i].join_on {
                            w.slaifs[prev_i].model_2.set_on(true);
                            w.slaifs[prev_i].join_on = true;
                        }
                        let corner = w.slaif_corner_right;
                        let normal = w.ground_normal;
                        w.slaifs[prev_i].model_2.set_pos(corner);
                        w.slaifs[prev_i].model_2.set_dir1(a, normal);
                        w.slaifs[prev_i]
                            .visual_2
                            .set_scale(Vec3::new(half * 2.0, 1.0, h));
                        w.slaifs[prev_i].model_2.update();
                    } else {
                        prev = w.slaif_corner_left - side * (w.width * 0.5);
                        a += side;
                        a = -a;
                        let wv = w.slaif_corner_right - (w.slaif_corner_left - side * w.width);
                        let half = wv.magnitude() * 0.5;
                        let h = (len * len - half * half).max(0.0).sqrt();
                        if !w.slaifs[prev_i].join_on {
                            w.slaifs[prev_i].model_2.set_on(true);
                            w.slaifs[prev_i].join_on = true;
                        }
                        let corner = w.slaif_corner_left;
                        let normal = w.ground_normal;
                        w.slaifs[prev_i].model_2.set_pos(corner);
                        w.slaifs[prev_i].model_2.set_dir1(a, normal);
                        w.slaifs[prev_i]
                            .visual_2
                            .set_scale(Vec3::new(half * 2.0, 1.0, h));
                        w.slaifs[prev_i].model_2.update();
                    }
                    dir = w.ground_normal * 0.05 + w.contact_pos - prev;
                    dist = dir.magnitude();
                    dir.normalize();
                }

                if dist <= 0.3 {
                    let width = w.width;
                    let normal = w.ground_normal;
                    w.slaifs[cur].model_1.set_pos(prev);
                    w.slaifs[cur].model_1.set_dir1(dir, normal);
                    w.slaifs[cur]
                        .visual_1
                        .set_scale(Vec3::new(width, 1.0, dist));
                    w.slaifs[cur].model_1.update();
                    return;
                }

                let mut corner_left = dir.cross(w.ground_normal);
                corner_left.normalize();
                corner_left *= w.width * 0.5;
                let corner_right = -corner_left;

                let width = w.width;
                let normal = w.ground_normal;
                w.slaifs[cur].model_1.set_pos(prev);
                w.slaifs[cur].model_1.set_dir1(dir, normal);
                w.slaifs[cur].visual_1.set_scale(Vec3::new(width, 1.0, 0.3));
                w.slaifs[cur].model_1.update();
                w.slaifs[cur].laying = false;
                w.slaifs[cur].starting = false;

                let mut next = cur + 1;
                if next >= slaif_count {
                    next = 0;
                }
                w.next_slaif = next;

                prev += dir * 0.3;
                w.slaif_corner_left = corner_left + prev;
                w.slaif_corner_right = corner_right + prev;
                w.slaif_pos = prev;

                w.slaifs[next].model_1.set_pos(prev);
                w.slaifs[next]
                    .visual_1
                    .set_scale(Vec3::new(width, 1.0, 0.01));
                w.slaifs[next].model_1.update();
                if !w.slaifs[next].laying {
                    w.slaifs[next].model_1.set_on(true);
                }
                w.slaifs[next].laying = true;
                w.slaifs[next].starting = false;
                w.slaif_heading = w.ground_velocity;
                w.slaif_heading.normalize();
            } else {
                let width = w.width;
                let pos = w.ground_normal * 0.05 + w.contact_pos;
                w.slaifs[cur].laying = true;
                w.slaif_pos = pos;
                w.slaifs[cur].model_1.set_pos(pos);
                w.slaifs[cur]
                    .visual_1
                    .set_scale(Vec3::new(width, 1.0, 0.01));
                w.slaifs[cur].model_1.update();
                w.slaifs[cur].starting = true;
                w.slaif_heading = w.ground_velocity;
                w.slaif_heading.normalize();
                return;
            }
        }
    }

    /// Port of `C_Vehicle::SlaifEnd` (`Game.exe` RVA `0xd4c90`, VA `0x004d4c90`).
    pub fn slaif_end(&mut self, wheel: usize) {
        let Some(w) = self.wheels.get_mut(wheel) else {
            return;
        };
        if w.slaifs.len() > w.next_slaif && w.slaifs[w.next_slaif].laying {
            w.slaifs[w.next_slaif].laying = false;
            w.next_slaif += 1;
            if w.next_slaif >= w.slaifs.len() {
                w.next_slaif = 0;
            }
        }
    }

    // -----------------------------------------------------------------------
    // 10..13: Deformation & Damage (game/vehicles/C_Vehicle_effects.cpp)
    // -----------------------------------------------------------------------

    /// Port of `C_Vehicle::PrepareDeformZone` (`Game.exe` RVA `0xd4d30`, VA `0x004d4d30`).
    ///
    /// Moves bumper zones to the tail of `deform_zones`, duplicates each zone's mesh
    /// (keeping at most 2 LODs), clones glass materials so damage does not mutate the
    /// original material, and atomically commits `deform_zones_orig`.
    pub fn prepare_deform_zone(&mut self) -> bool {
        if self.deform_zones.len() > MAX_PREPARE_DEFORM_ZONES {
            return false;
        }
        if !self.deform_zones.is_empty() {
            let mut last = self.deform_zones.len() - 1;
            for i in (0..self.deform_zones.len()).rev() {
                if self.deform_zones[i].zone_type == DEFZONE_BUMPER {
                    if i < last {
                        self.deform_zones.swap(last, i);
                    }
                    last = last.saturating_sub(1);
                }
            }
        }

        // Atomic staging: only commit changes if every zone succeeds.
        let mut staged_orig = Vec::with_capacity(self.deform_zones.len());
        let mut staged_glass_mats: Vec<(usize, MaterialHandle)> = Vec::new();
        let mut next_mat_id = self.next_material_id;

        for (i, src_zone) in self.deform_zones.iter().enumerate() {
            let Some(src_mesh) = src_zone.mesh.as_ref() else {
                return false;
            };
            let mut orig_zone = src_zone.clone();
            let mut dup_mesh = src_mesh.clone();
            if dup_mesh.lods.len() > 2 {
                dup_mesh.lods.truncate(2);
            }
            if src_zone.zone_type == DEFZONE_GLASS {
                if let Some(lod0) = dup_mesh.lods.first() {
                    if let Some(mut mat) = lod0.fgroup0_material.clone() {
                        mat.ref_count = mat.ref_count.saturating_add(1);
                        let mut cracked_mat = mat.clone();
                        cracked_mat.id = next_mat_id;
                        cracked_mat.ref_count = 1;
                        next_mat_id = next_mat_id.wrapping_add(1);
                        orig_zone.material = Some(mat);
                        staged_glass_mats.push((i, cracked_mat));
                    }
                }
            }
            orig_zone.mesh = Some(dup_mesh);
            staged_orig.push(orig_zone);
        }

        self.next_material_id = next_mat_id;
        for (idx, mat) in staged_glass_mats {
            self.deform_zones[idx].material = Some(mat);
        }
        self.deform_zones_orig.extend(staged_orig);
        true
    }

    /// Port of `C_Vehicle::InitDamage` (`Game.exe` RVA `0xd54e0`, VA `0x004d54e0`).
    pub fn init_damage(&mut self) {
        self.motor_energy = self.motor_max_energy;
        self.gearbox_energy = self.gearbox_max_energy;
        self.motor_power_factor = 1.0;

        for wheel in &mut self.wheels {
            wheel.bend_angle = 0.0;
            wheel.energy = wheel.max_energy;
        }
        for lamp in &mut self.lamps {
            lamp.energy = self.lamp_max_energy;
            lamp.flags &= !LIGHTF_BROKEN;
        }
        for proj in &mut self.light_projectors {
            proj.flags = LPROJF_TEXTURE_3 | LPROJF_TEXTURE_2;
            proj.projector.texture_id = proj.texture_1;
            proj.light.diffuse_power = 2.0;
        }
    }

    /// Helper implementing `C_Vehicle::SwitchSpecialProjectorTexture` (`0x4d6580`),
    /// invoked by [`Self::deform`].
    fn switch_special_projector_texture(&mut self, projector_frame_id: u32, texture_mask: u16) {
        for proj in self.light_projectors.iter_mut().rev() {
            if proj.projector.frame.id == projector_frame_id {
                proj.flags &= texture_mask;
                if (proj.flags & LPROJF_TEXTURE_3) != 0 {
                    proj.projector.texture_id = proj.texture_3;
                } else if (proj.flags & LPROJF_TEXTURE_2) != 0 {
                    proj.projector.texture_id = proj.texture_2;
                }
                proj.projector.frame.update();
                proj.light.diffuse_power = 1.0;
                proj.light.frame.update();
                break;
            }
        }
    }

    /// Helper implementing `C_Vehicle::DeformGlass` (`0x4d6670`), invoked by [`Self::deform`].
    fn deform_glass(&mut self, zone_idx: usize, dir: Vec3) {
        let Some(zone) = self.deform_zones.get_mut(zone_idx) else {
            return;
        };
        if zone.energy < zone.break_energy {
            if let (Some(mesh), Some(cracked_mat)) = (zone.mesh.as_mut(), zone.material.clone()) {
                if let Some(lod0) = mesh.lods.first_mut() {
                    lod0.fgroup0_material = Some(cracked_mat);
                }
            }
        }
        if zone.energy <= 0.0 {
            zone.flags |= DEFZONEF_HIDDEN;
            let name_opt = if self.inside_sounds {
                if self.glass_break_sound_a.is_empty() {
                    None
                } else {
                    Some(self.glass_break_sound_a.clone())
                }
            } else if self.glass_break_sound_b.is_empty() {
                None
            } else {
                Some(self.glass_break_sound_b.clone())
            };
            if let Some(cb) = self.callbacks.callback_bg {
                cb(
                    &mut self.callback_ctx,
                    zone_idx as i32,
                    dir,
                    name_opt.as_deref(),
                );
            }
        }
    }

    /// Port of `C_Vehicle::Deform` (`Game.exe` RVA `0xd5610`, VA `0x004d5610`).
    ///
    /// Applies an impact at world position `pos` along `dir` with `radius` and `force`
    /// to lamps, deform zones (LOD 0 & LOD 1 vertices), glass zones, and wheels.
    pub fn deform(
        &mut self,
        pos: Vec3,
        dir: Vec3,
        radius: f32,
        mut force: f32,
        flags: u32,
        hit_point: Option<Vec3>,
    ) {
        if !pos.is_finite() || !dir.is_finite() || !radius.is_finite() || !force.is_finite() {
            return;
        }
        let no_damage = (flags & DEFORMF_NO_DAMAGE) != 0;
        let radius_2 = radius * radius;

        // 1. Direct lamp damage (excluding lamps linked to a DEFZONE_LIGHT zone).
        if !no_damage && ((flags & DEFORMF_FORCE) != 0 || self.lamp_min_force < force) {
            let light_damage = safe_div(
                force - self.lamp_absorb_pct * 0.01 * force,
                self.lamp_full_force,
            ) * self.lamp_max_energy;

            let mut pending_switches: Vec<(u32, u16)> = Vec::new();
            for i in (0..self.lamps.len()).rev() {
                let lamp = &mut self.lamps[i];
                if (lamp.flags & LIGHTF_BROKEN) != 0 {
                    continue;
                }
                if (lamp.deform_zone & LIGHT_NO_DEFORM_ZONE) == 0 {
                    let zone_idx = lamp.deform_zone as usize;
                    if self
                        .deform_zones
                        .get(zone_idx)
                        .map(|z| z.zone_type == DEFZONE_LIGHT)
                        .unwrap_or(false)
                    {
                        continue;
                    }
                }
                if (lamp.frame.world_pos - pos).square() < radius_2 {
                    lamp.energy -= light_damage;
                    if lamp.energy < self.lamp_break_energy {
                        lamp.flags |= LIGHTF_BROKEN;
                    }
                    if lamp.energy < 0.0 {
                        lamp.energy = 0.0;
                    }
                    if (lamp.flags & LIGHTF_SPECIAL_PROJECTOR) != 0 {
                        if let Some(proj) = &lamp.projector {
                            let mask = if lamp.frame.pos.x < 0.0 {
                                LPROJF_TEXTURE_3
                            } else {
                                LPROJF_TEXTURE_2
                            };
                            pending_switches.push((proj.frame.id, mask));
                        }
                    }
                }
            }
            for (proj_id, mask) in pending_switches {
                self.switch_special_projector_texture(proj_id, mask);
            }
        }

        // 2. Deform zones (reverse order so bumpers prepared at the tail run first).
        for i in (0..self.deform_zones.len()).rev() {
            let (z_flags, z_min_force, z_absorb_pct, z_full_force, z_type, z_frame_id, z_mat) = {
                let z = &self.deform_zones[i];
                (
                    z.flags,
                    z.min_force,
                    z.absorb_pct,
                    z.full_force,
                    z.zone_type,
                    z.frame.id,
                    z.frame.world_matrix,
                )
            };
            if (z_flags & DEFZONEF_HIDDEN) != 0 {
                continue;
            }
            if (flags & DEFORMF_FORCE) == 0
                && !matches!(
                    z_min_force.partial_cmp(&force),
                    Some(std::cmp::Ordering::Less)
                )
            {
                continue;
            }

            let amount = force - (z_absorb_pct * 0.01) * force;
            let ratio = safe_div(amount, z_full_force).min(1.0);

            let inv_mat = z_mat.invert_affine().unwrap_or_else(Mat4::identity);
            let lpos = inv_mat.transform_point(pos);
            let mut ldir = inv_mat.transform_vec(dir);

            let (max_dx, max_dy, max_dz) = {
                let z = &self.deform_zones[i];
                (z.max_deform_x, z.max_deform_y, z.max_deform_z)
            };
            ldir.x = clamp_axis(ldir.x, max_dx);
            ldir.y = clamp_axis(ldir.y, max_dy);
            ldir.z = clamp_axis(ldir.z, max_dz);

            // Deform LOD 0
            let mut deformed0 = false;
            if let (Some(orig_mesh), Some(mesh)) = (
                self.deform_zones_orig.get(i).and_then(|z| z.mesh.as_ref()),
                self.deform_zones[i].mesh.as_mut(),
            ) {
                if let (Some(orig_lod0), Some(lod0)) =
                    (orig_mesh.lods.first(), mesh.lods.first_mut())
                {
                    let count = orig_lod0.vertices.len().min(lod0.vertices.len());
                    for j in (0..count).rev() {
                        if (lod0.vertices[j] - lpos).square() < radius_2 {
                            deformed0 = true;
                            let rnd = ((Self::next_rand_from(&mut self.rng_state) % 10) as f32
                                * 0.1)
                                * 0.3
                                + 0.7;
                            lod0.vertices[j] += (ldir * rnd) * ratio;
                            let mut delta = lod0.vertices[j] - orig_lod0.vertices[j];
                            delta.x = clamp_axis(delta.x, max_dx);
                            delta.y = clamp_axis(delta.y, max_dy);
                            delta.z = clamp_axis(delta.z, max_dz);
                            lod0.vertices[j] = orig_lod0.vertices[j] + delta;
                        }
                    }
                }
            }

            // Deform LOD 1 (if present)
            let mut deformed1 = false;
            if let (Some(orig_mesh), Some(mesh)) = (
                self.deform_zones_orig.get(i).and_then(|z| z.mesh.as_ref()),
                self.deform_zones[i].mesh.as_mut(),
            ) {
                if orig_mesh.num_lods() > 1 {
                    if let (Some(orig_lod1), Some(lod1)) =
                        (orig_mesh.lods.get(1), mesh.lods.get_mut(1))
                    {
                        let count = orig_lod1.vertices.len().min(lod1.vertices.len());
                        for j in (0..count).rev() {
                            if (lod1.vertices[j] - lpos).square() < radius_2 {
                                deformed1 = true;
                                let rnd = ((Self::next_rand_from(&mut self.rng_state) % 10) as f32
                                    * 0.1)
                                    * 0.3
                                    + 0.7;
                                lod1.vertices[j] += (ldir * rnd) * ratio;
                                let mut delta = lod1.vertices[j] - orig_lod1.vertices[j];
                                delta.x = clamp_axis(delta.x, max_dx);
                                delta.y = clamp_axis(delta.y, max_dy);
                                delta.z = clamp_axis(delta.z, max_dz);
                                lod1.vertices[j] = orig_lod1.vertices[j] + delta;
                            }
                        }
                    }
                }
            }

            if !deformed0 && !deformed1 {
                if let Some(cb) = self.callbacks.callback_dvp {
                    cb(
                        &mut self.callback_ctx,
                        z_frame_id,
                        z_type,
                        pos,
                        dir * force,
                        false,
                    );
                }
                continue;
            }
            if let Some(cb) = self.callbacks.callback_dvp {
                cb(
                    &mut self.callback_ctx,
                    z_frame_id,
                    z_type,
                    pos,
                    dir * force,
                    true,
                );
            }

            if z_type == DEFZONE_BUMPER {
                force = amount;
            }
            self.damage_flags |= VEHDAMAGEF_DEFORMED;

            if let Some(mesh) = self.deform_zones[i].mesh.as_mut() {
                if deformed0 {
                    if let Some(lod0) = mesh.lods.first_mut() {
                        lod0.update_bbox();
                    }
                }
                if deformed1 {
                    if let Some(lod1) = mesh.lods.get_mut(1) {
                        lod1.update_bbox();
                    }
                }
                mesh.update_bound_volume();
                mesh.update_vertices();
            }
            self.deform_zones[i].frame.update();

            if no_damage {
                continue;
            }

            {
                let z = &mut self.deform_zones[i];
                if (z.flags & DEFZONEF_DAMAGED) == 0 {
                    z.energy -= safe_div(amount, z.full_force) * z.max_energy;
                    if z.energy < 0.0 {
                        z.energy = 0.0;
                    }
                }
                z.flags |= DEFZONEF_DAMAGED;
            }
            self.damage_flags |= VEHDAMAGEF_PARTS;

            if z_type == DEFZONE_GLASS {
                self.deform_glass(i, dir);
            }

            let zone_energy = self.deform_zones[i].energy;
            let zone_world_pos = self.deform_zones[i].frame.world_pos;
            if zone_energy <= 0.0 {
                let rel = zone_world_pos - self.world_pos;
                let vel = self.velocity - self.angular_velocity.cross(rel);
                if let Some(cb) = self.callbacks.callback_pd {
                    cb(&mut self.callback_ctx, i as i32, vel, hit_point);
                }
                let mut pending_switches: Vec<(u32, u16)> = Vec::new();
                for j in (0..self.lamps.len()).rev() {
                    if self.lamps[j].frame.id == z_frame_id {
                        self.lamps[j].energy = 0.0;
                        self.lamps[j].flags |= LIGHTF_BROKEN;
                        if (self.lamps[j].flags & LIGHTF_SPECIAL_PROJECTOR) != 0 {
                            if let Some(proj) = &self.lamps[j].projector {
                                let mask = if self.lamps[j].frame.pos.x < 0.0 {
                                    LPROJF_TEXTURE_3
                                } else {
                                    LPROJF_TEXTURE_2
                                };
                                pending_switches.push((proj.frame.id, mask));
                            }
                        }
                    }
                }
                for (proj_id, mask) in pending_switches {
                    self.switch_special_projector_texture(proj_id, mask);
                }
            } else if z_type == DEFZONE_LIGHT {
                let mut pending_switches: Vec<(u32, u16)> = Vec::new();
                for j in (0..self.lamps.len()).rev() {
                    if self.lamps[j].deform_zone as usize == i {
                        self.lamps[j].energy = zone_energy;
                        if self.lamps[j].energy < self.lamp_break_energy {
                            self.lamps[j].flags |= LIGHTF_BROKEN;
                            if (self.lamps[j].flags & LIGHTF_SPECIAL_PROJECTOR) != 0 {
                                if let Some(proj) = &self.lamps[j].projector {
                                    let mask = if self.lamps[j].frame.pos.x < 0.0 {
                                        LPROJF_TEXTURE_3
                                    } else {
                                        LPROJF_TEXTURE_2
                                    };
                                    pending_switches.push((proj.frame.id, mask));
                                }
                            }
                        }
                    }
                }
                for (proj_id, mask) in pending_switches {
                    self.switch_special_projector_texture(proj_id, mask);
                }
            }
        }

        // 3. Wheel damage (within 1 m in vehicle local space).
        if !no_damage && (self.detail_flags & VEHDETAIL_DAMAGE) != 0 {
            let lpos = self.inv_model_matrix.transform_point(pos);
            for i in (0..self.wheels.len()).rev() {
                let (dropped, min_force, w_pos) = {
                    let w = &self.wheels[i];
                    ((w.flags & WHEELF_DROPPED_OUT) != 0, w.min_force, w.pos)
                };
                if dropped
                    || !matches!(
                        force.partial_cmp(&min_force),
                        Some(std::cmp::Ordering::Greater)
                    )
                {
                    continue;
                }
                if (w_pos - lpos).magnitude() < 1.0 {
                    self.damage_flags |= VEHDAMAGEF_PARTS;
                    let detached_vel = {
                        let w = &mut self.wheels[i];
                        if (w.flags & WHEELF_DAMAGED) == 0 {
                            w.flags |= WHEELF_DAMAGED;
                            w.energy -=
                                safe_div(force - (w.absorb_pct * 0.01) * force, w.full_force)
                                    * w.max_energy;
                            if w.energy < 0.0 {
                                w.energy = 0.0;
                                let rel = w.world_pos - self.world_pos;
                                Some(self.velocity - self.angular_velocity.cross(rel))
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    };
                    if let Some(vel) = detached_vel {
                        if let Some(cb) = self.callbacks.callback_pdw {
                            cb(&mut self.callback_ctx, i as i32, vel, None);
                        }
                    }
                }
            }
        }
    }

    /// Port of `C_Vehicle::DamageVehicle` (`Game.exe` RVA `0xd6720`, VA `0x004d6720`).
    pub fn damage_vehicle(&mut self, damage: f32) {
        if !damage.is_finite() {
            return;
        }
        if damage > self.motor_min_force && (self.damage_flags & VEHDAMAGEF_MOTOR) == 0 {
            self.motor_energy -= safe_div(
                damage - (self.motor_absorb_pct * 0.01) * damage,
                self.motor_full_force,
            ) * self.motor_max_energy;
            if self.motor_energy < 0.0 {
                self.motor_energy = 0.0;
            }
            self.damage_flags |= VEHDAMAGEF_MOTOR;
            self.motor_power_factor = safe_div(self.motor_energy, self.motor_max_energy)
                * (1.0 - self.motor_min_power_factor)
                + self.motor_min_power_factor;
        }
        if self.motor_energy <= 0.0 {
            self.engine_stalled = true;
        }
        if damage > self.gearbox_min_force && (self.damage_flags & VEHDAMAGEF_GEARBOX) == 0 {
            self.gearbox_energy -= safe_div(
                damage - (self.gearbox_absorb_pct * 0.01) * damage,
                self.gearbox_full_force,
            ) * self.gearbox_max_energy;
            if self.gearbox_energy < 0.0 {
                self.gearbox_energy = 0.0;
            }
            self.damage_flags |= VEHDAMAGEF_GEARBOX;
        }
    }

    // -----------------------------------------------------------------------
    // 14..15: Windows & Lights (game/vehicles/C_Vehicle_effects.cpp)
    // -----------------------------------------------------------------------

    /// Port of `C_Vehicle::DoWindows` (`Game.exe` RVA `0xd7ad0`, VA `0x004d7ad0`).
    pub fn do_windows(&mut self, time: f32) {
        if !time.is_finite() {
            return;
        }
        for s in (0..self.seats.len()).rev() {
            let Some(door_idx) = self.seats[s].door_index else {
                continue;
            };
            let Some(window_zone) = self.doors.get(door_idx).map(|d| d.window_zone) else {
                continue;
            };
            let zone_hidden = self
                .deform_zones
                .get(window_zone)
                .map(|z| (z.flags & DEFZONEF_HIDDEN) != 0)
                .unwrap_or(false);
            if zone_hidden {
                continue;
            }

            let door = &mut self.doors[door_idx];
            if !door.window_moving {
                continue;
            }
            let Some(window) = door.window.as_mut() else {
                continue;
            };

            let step = time * door.window_speed;
            if door.window_open {
                door.window_pos_2.y -= step;
                if door.window_pos_2.y < door.window_pos_2.z {
                    door.window_pos_2.y = door.window_pos_2.z;
                    door.window_moving = false;
                    window.set_on(false);
                } else {
                    let f = (door.window_pos_2.y - door.window_pos_2.z) * 2.0;
                    if door.window_pos.x <= 0.0 {
                        door.window_pos_2.x = door.window_pos.x - (1.0 - f) * 0.1;
                    } else {
                        door.window_pos_2.x = door.window_pos.x + (1.0 - f) * 0.1;
                    }
                }
            } else {
                door.window_pos_2.y += step;
                window.set_on(true);
                let f = (door.window_pos_2.y - door.window_pos_2.z) * 2.0;
                if door.window_pos.x <= 0.0 {
                    door.window_pos_2.x = door.window_pos.x - (1.0 - f) * 0.1;
                } else {
                    door.window_pos_2.x = door.window_pos.x + (1.0 - f) * 0.1;
                }
                if door.window_pos_2.y > door.window_pos.y {
                    door.window_pos_2.x = door.window_pos.x;
                    door.window_pos_2.y = door.window_pos.y;
                    door.window_moving = false;
                }
            }
            window.set_pos(Vec3::new(
                door.window_pos_2.x,
                door.window_pos_2.y,
                door.window_pos.z,
            ));
            window.update();
        }
    }

    /// Helper for `DoLights`: updates a lit lamp's billboard, projector, and projector light.
    fn apply_lamp_lit(&mut self, lamp_idx: usize, projector_flag: u32, is_rear: bool) {
        let lights = self.lights;
        let detail_flags = self.detail_flags;
        let model_sector = self.model_sector_id;
        let model_dir = self.model_dir;

        let lamp = &mut self.lamps[lamp_idx];
        if let Some(bb) = lamp.billboard.as_mut() {
            bb.set_on(true);
        }
        if (lights & projector_flag) == 0 || lamp.projector.is_none() {
            return;
        }
        let is_special = (lamp.flags & LIGHTF_SPECIAL_PROJECTOR) != 0;
        let proj_idx = lamp.projector_index;

        if (detail_flags & VEHDETAIL_PROJECTORS) != 0 {
            let (pos, dir) = if is_special {
                if let Some(sp) = self.light_projectors.get_mut(proj_idx) {
                    sp.flags |= LPROJF_PLACED;
                    (sp.frame.world_pos, sp.frame.world_dir)
                } else {
                    (lamp.frame.world_pos, lamp.frame.world_dir)
                }
            } else {
                (lamp.frame.world_pos, lamp.frame.world_dir)
            };
            if let Some(proj) = lamp.projector.as_mut() {
                if proj.frame.parent_id != model_sector {
                    proj.frame.link_to(model_sector);
                }
                proj.frame.set_pos(pos);
                proj.frame.set_dir(dir, 0.0);
                proj.frame.set_on(true);
                proj.frame.update();
            }
        } else if is_special {
            let placed = self
                .light_projectors
                .get(proj_idx)
                .map(|sp| (sp.flags & LPROJF_PLACED) != 0)
                .unwrap_or(false);
            if !placed {
                if let Some(proj) = lamp.projector.as_mut() {
                    proj.frame.set_on(false);
                }
            }
        } else if let Some(proj) = lamp.projector.as_mut() {
            proj.frame.set_on(false);
        }

        if (detail_flags & VEHDETAIL_PROJECTOR_LIGHTS) != 0 {
            let (pos, dir) = if is_special {
                if let Some(sp) = self.light_projectors.get_mut(proj_idx) {
                    sp.flags |= LPROJF_PLACED;
                    let d = if is_rear {
                        model_dir
                    } else {
                        sp.frame.world_dir
                    };
                    (sp.frame.world_pos, d)
                } else {
                    (lamp.frame.world_pos, lamp.frame.world_dir)
                }
            } else {
                (lamp.frame.world_pos, lamp.frame.world_dir)
            };
            if let Some(pl) = lamp.projector_light.as_mut() {
                if pl.frame.parent_id != model_sector {
                    pl.frame.link_to(model_sector);
                }
                pl.frame.set_pos(pos);
                pl.frame.set_dir(dir, 0.0);
                pl.frame.set_on(true);
                pl.frame.update();
            }
        } else if is_rear {
            // Exact C++ behavior (`C_Vehicle_effects.cpp:1773-1782`): LIGHTTYPE_REAR turns off projector_light.
            let should_turn_off = !is_special
                || !self
                    .light_projectors
                    .get(proj_idx)
                    .map(|sp| (sp.flags & LPROJF_PLACED) != 0)
                    .unwrap_or(false);
            if should_turn_off {
                if let Some(pl) = lamp.projector_light.as_mut() {
                    pl.frame.set_on(false);
                }
            }
        } else {
            // Exact C++ behavior for all other lamp types: turns off projector.
            let should_turn_off = !is_special
                || !self
                    .light_projectors
                    .get(proj_idx)
                    .map(|sp| (sp.flags & LPROJF_PLACED) != 0)
                    .unwrap_or(false);
            if should_turn_off {
                if let Some(proj) = lamp.projector.as_mut() {
                    proj.frame.set_on(false);
                }
            }
        }
    }

    /// Helper for `DoLights`: turns an unlit lamp's billboard, projector, and projector light off.
    fn apply_lamp_unlit(&mut self, lamp_idx: usize) {
        let lamp = &mut self.lamps[lamp_idx];
        if let Some(bb) = lamp.billboard.as_mut() {
            bb.set_on(false);
        }
        if lamp.projector.is_none() {
            return;
        }
        let is_special = (lamp.flags & LIGHTF_SPECIAL_PROJECTOR) != 0;
        let should_turn_off = !is_special
            || !self
                .light_projectors
                .get(lamp.projector_index)
                .map(|sp| (sp.flags & LPROJF_PLACED) != 0)
                .unwrap_or(false);
        if should_turn_off {
            if let Some(proj) = lamp.projector.as_mut() {
                proj.frame.set_on(false);
            }
            if let Some(pl) = lamp.projector_light.as_mut() {
                pl.frame.set_on(false);
            }
        }
    }

    /// Port of `C_Vehicle::DoLights` (`Game.exe` RVA `0xd7cd0`, VA `0x004d7cd0`).
    pub fn do_lights(&mut self, time: f32) {
        if !time.is_finite() {
            return;
        }
        if (self.detail_flags & VEHDETAIL_LIGHTS) == 0
            && (self.old_detail_flags & VEHDETAIL_LIGHTS) == 0
        {
            return;
        }

        // 1. Alternating police/emergency flasher
        self.flash_timer += time;
        if (self.lights & VLIGHT_LIGHT) != 0 {
            if self.flash_timer > self.flash_period {
                self.flash_timer = 0.0;
                self.lights ^= VLIGHT_FLASH;
            }
            if (self.lights & VLIGHT_FLASH) != 0 {
                self.lights &= !VLIGHT_LIGHT_R;
                self.lights |= VLIGHT_LIGHT_L;
            } else {
                self.lights &= !VLIGHT_LIGHT_L;
                self.lights |= VLIGHT_LIGHT_R;
            }
        } else if ((self.old_lights as u32) & VLIGHT_LIGHT) != 0 {
            self.lights &= !(VLIGHT_LIGHT_L | VLIGHT_LIGHT_R);
        }

        // 2. Turn indicator blink phase
        self.blink_timer += time;
        if (self.lights & VLIGHT_BLINK) != 0 {
            if self.blink_timer >= self.blink_on_time {
                self.blink_timer = 0.0;
                self.lights &= !VLIGHT_BLINK;
            }
        } else if self.blink_timer >= self.blink_off_time {
            self.blink_timer = 0.0;
            self.lights |= VLIGHT_BLINK;
        }

        // 3. Auto reverse, brake, and steering-driven indicators
        if (self.lights & VLIGHT_REVERSE_AUTO) != 0 {
            if self.gear < 0 {
                self.lights |= VLIGHT_REVERSE;
            } else {
                self.lights &= !VLIGHT_REVERSE;
            }
        }
        if (self.lights & VLIGHT_BRAKE_AUTO) != 0 {
            if self.brake_value > 0.0 {
                self.lights |= VLIGHT_BRAKE;
            } else {
                self.lights &= !VLIGHT_BRAKE;
            }
        }
        if (self.lights & VLIGHT_INDICATOR_AUTO) != 0 {
            if self.steer.abs() > self.indicator_steer_min {
                if self.steer > 0.0 {
                    self.lights = (self.lights & !VLIGHT_INDICATOR_L) | VLIGHT_INDICATOR_R;
                } else {
                    self.lights = (self.lights & !VLIGHT_INDICATOR_R) | VLIGHT_INDICATOR_L;
                }
            } else {
                self.lights &= !(VLIGHT_INDICATOR_L | VLIGHT_INDICATOR_R);
            }
        }

        // 4. Reset per-tick special projector placement markers
        for proj in &mut self.light_projectors {
            proj.flags &= !LPROJF_PLACED;
        }

        // 5. Update every lamp billboard & projector
        let detail_lights = (self.detail_flags & VEHDETAIL_LIGHTS) != 0;
        let lights = self.lights;
        for i in (0..self.lamps.len()).rev() {
            let lamp_type = self.lamps[i].lamp_type;
            let not_broken = (self.lamps[i].flags & LIGHTF_BROKEN) == 0;
            match lamp_type {
                LIGHTTYPE_INDICATOR_L => {
                    let lit = (lights & VLIGHT_INDICATOR_L) != 0
                        && (lights & VLIGHT_BLINK) != 0
                        && not_broken
                        && detail_lights;
                    if lit {
                        self.apply_lamp_lit(i, VLIGHT_PROJECTOR_INDICATOR, false);
                    } else {
                        self.apply_lamp_unlit(i);
                    }
                }
                LIGHTTYPE_INDICATOR_R => {
                    let lit = (lights & VLIGHT_INDICATOR_R) != 0
                        && (lights & VLIGHT_BLINK) != 0
                        && not_broken
                        && detail_lights;
                    if lit {
                        self.apply_lamp_lit(i, VLIGHT_PROJECTOR_INDICATOR, false);
                    } else {
                        self.apply_lamp_unlit(i);
                    }
                }
                LIGHTTYPE_BACK_INDICATOR_L => {
                    let lit = if (lights & VLIGHT_INDICATOR_L) != 0 {
                        (lights & VLIGHT_BLINK) != 0 && not_broken && detail_lights
                    } else {
                        (lights & VLIGHT_BRAKE) != 0 && not_broken && detail_lights
                    };
                    if lit {
                        self.apply_lamp_lit(i, VLIGHT_PROJECTOR_BACK_INDICATOR, false);
                    } else {
                        self.apply_lamp_unlit(i);
                    }
                }
                LIGHTTYPE_BACK_INDICATOR_R => {
                    let lit = if (lights & VLIGHT_INDICATOR_R) != 0 {
                        (lights & VLIGHT_BLINK) != 0 && not_broken && detail_lights
                    } else {
                        (lights & VLIGHT_BRAKE) != 0 && not_broken && detail_lights
                    };
                    if lit {
                        self.apply_lamp_lit(i, VLIGHT_PROJECTOR_BACK_INDICATOR, false);
                    } else {
                        self.apply_lamp_unlit(i);
                    }
                }
                LIGHTTYPE_LIGHT_L => {
                    let lit = (lights & VLIGHT_LIGHT_L) != 0 && not_broken && detail_lights;
                    if lit {
                        self.apply_lamp_lit(i, VLIGHT_PROJECTOR_LIGHT, false);
                    } else {
                        self.apply_lamp_unlit(i);
                    }
                }
                LIGHTTYPE_LIGHT_R => {
                    let lit = (lights & VLIGHT_LIGHT_R) != 0 && not_broken && detail_lights;
                    if lit {
                        self.apply_lamp_lit(i, VLIGHT_PROJECTOR_LIGHT, false);
                    } else {
                        self.apply_lamp_unlit(i);
                    }
                }
                LIGHTTYPE_REAR => {
                    let lit = (lights & VLIGHT_MAIN) != 0 && not_broken && detail_lights;
                    if lit {
                        self.apply_lamp_lit(i, VLIGHT_PROJECTOR_MAIN, true);
                    } else {
                        self.apply_lamp_unlit(i);
                    }
                }
                LIGHTTYPE_BRAKE => {
                    let lit = (lights & VLIGHT_BRAKE) != 0 && not_broken && detail_lights;
                    if lit {
                        self.apply_lamp_lit(i, VLIGHT_PROJECTOR_BRAKE, false);
                    } else {
                        self.apply_lamp_unlit(i);
                    }
                }
                LIGHTTYPE_REVERSE => {
                    let lit = (lights & VLIGHT_REVERSE) != 0 && not_broken && detail_lights;
                    if lit {
                        self.apply_lamp_lit(i, VLIGHT_PROJECTOR_REVERSE, false);
                    } else {
                        self.apply_lamp_unlit(i);
                    }
                }
                _ => {}
            }
            if let Some(bb) = self.lamps[i].billboard.as_mut() {
                bb.update();
            }
        }
        self.old_lights = self.lights as i32;
    }

    // -----------------------------------------------------------------------
    // 16..19: Particles (game/vehicles/C_Vehicle_effects.cpp)
    // -----------------------------------------------------------------------

    /// Helper that drives a particle emitter tick while preserving original colors.
    #[allow(clippy::too_many_arguments)]
    fn run_emitor_tick(
        particle: &mut VehicleParticle,
        lightness: f32,
        pos: Vec3,
        v1: Vec3,
        v2: Vec3,
        tick_ms: u32,
        max_particles: u32,
        update_sector: bool,
    ) {
        let Some(emitor) = particle.emitor.as_mut() else {
            return;
        };
        let orig_color = emitor.color;
        let orig_color_end = emitor.color_end;
        let lit_color = orig_color * lightness;
        let lit_color_end = orig_color_end * lightness;

        emitor.color = lit_color;
        emitor.color_end = lit_color_end;
        emitor.max_particles = max_particles;
        emitor.velocity = v1;
        emitor.velocity_end = v2;
        emitor.pos = pos;
        if update_sector {
            emitor.sector_updates = emitor.sector_updates.wrapping_add(1);
        }
        emitor.updates = emitor.updates.wrapping_add(1);

        let rec = EmitorTickRecord {
            tick_ms,
            pos,
            velocity: v1,
            velocity_end: v2,
            color: lit_color,
            color_end: lit_color_end,
            max_particles,
        };
        emitor.last_tick = Some(rec);
        emitor.tick_history.push(rec);

        // Restore unlit colors just like C++ (`SetParam(PP_COLOR, color)`).
        emitor.color = orig_color;
        emitor.color_end = orig_color_end;
    }

    /// Port of `C_Vehicle::UpdateMotorParticles` (`Game.exe` RVA `0xdd7a0`, VA `0x004dd7a0`).
    ///
    /// Returns `false` when a valid particle table slot is active for motor smoke,
    /// and `true` otherwise (matching the original's inverted return sense).
    pub fn update_motor_particles(&mut self, time: u32) -> bool {
        if (self.detail_flags & VEHDETAIL_PARTICLES) == 0 {
            return true;
        }
        if !(self.smoke_energy > self.motor_energy && self.smoke_max_speed > self.speed) {
            return true;
        }
        let mut index = self.smoke_particle;
        if self.heavy_smoke_energy > self.motor_energy
            && self.heavy_smoke_particle > 0
            && (self.heavy_smoke_particle as usize) < self.particles.len()
        {
            index = self.heavy_smoke_particle;
        }
        if index <= 0 || (index as usize) >= self.particles.len() {
            return true;
        }
        let idx = index as usize;
        if self.particles[idx].emitor.is_some() && self.model_rendered {
            self.smoke_timer = self.smoke_timer.saturating_add(i64::from(time));
            let emit_time = self.particles[idx].emitor.as_ref().unwrap().emit_time;
            if emit_time > 0 && self.smoke_timer >= i64::from(emit_time) {
                let tick_ms = self.smoke_timer.clamp(0, i64::from(u32::MAX)) as u32;
                let max_particles =
                    (self.smoke_timer / i64::from(emit_time)).clamp(0, i64::from(u32::MAX)) as u32;
                let pos = self.model_matrix.transform_point(self.smoke_pos);
                let d = pos - self.world_pos;
                let v = self.velocity - self.angular_velocity.cross(d);
                let v1 = v + self.particles[idx].velocity;
                let v2 = v * 0.1 + self.particles[idx].velocity_end;
                let lightness = sanitize_f32(self.lightness);
                Self::run_emitor_tick(
                    &mut self.particles[idx],
                    lightness,
                    pos,
                    v1,
                    v2,
                    tick_ms,
                    max_particles,
                    true,
                );
                self.smoke_timer = 0;
            }
        }
        false
    }

    /// Port of `C_Vehicle::UpdateWheelParticles` (`Game.exe` RVA `0xde500`, VA `0x004de500`).
    pub fn update_wheel_particles(&mut self, time: u32) {
        if (self.detail_flags & VEHDETAIL_PARTICLES) == 0 {
            return;
        }
        let lightness = sanitize_f32(self.lightness);
        for i in (0..self.wheels.len()).rev() {
            let (flags, material, ground_vel, contact_pos) = {
                let w = &self.wheels[i];
                (w.flags, w.material, w.ground_velocity, w.contact_pos)
            };
            if (flags & WHEELF_DROPPED_OUT) != 0 || (flags & WHEELF_COLLISION) == 0 {
                continue;
            }
            let Some(mat) = self.material_for_index(material) else {
                continue;
            };
            let wheel_part = mat.wheel_particle;
            let wheel_fast_part = mat.wheel_fast_particle;

            let mut emitted = false;
            if wheel_part > 0
                && (flags & (WHEELF_RECORDED_SKID | WHEELF_SPINNING | WHEELF_LOCKED)) != 0
                && (wheel_part as usize) < self.particles.len()
                && self.particles[wheel_part as usize].emitor.is_some()
                && (ground_vel.square() > 1.0 || (flags & WHEELF_SPINNING) != 0)
            {
                emitted = true;
                let part = wheel_part as usize;
                self.wheels[i].particle_timer += time as f32;
                let emit_time = self.particles[part].emitor.as_ref().unwrap().emit_time;
                if emit_time > 0 && self.wheels[i].particle_timer >= emit_time as f32 {
                    let timer = self.wheels[i].particle_timer;
                    let max_particles = safe_div(timer, emit_time as f32).max(0.0) as u32;
                    let v1 = ground_vel + self.particles[part].velocity;
                    let v2 = ground_vel * 0.01 + self.particles[part].velocity_end;
                    Self::run_emitor_tick(
                        &mut self.particles[part],
                        lightness,
                        contact_pos,
                        v1,
                        v2,
                        timer.max(0.0) as u32,
                        max_particles,
                        true,
                    );
                    self.wheels[i].particle_timer = 0.0;
                }
            }

            if wheel_fast_part > 0
                && !emitted
                && self.speed > 3.0
                && (wheel_fast_part as usize) < self.particles.len()
                && self.particles[wheel_fast_part as usize].emitor.is_some()
            {
                let part = wheel_fast_part as usize;
                self.wheels[i].particle_timer += time as f32;
                let emit_time = self.particles[part].emitor.as_ref().unwrap().emit_time;
                if emit_time > 0 && self.wheels[i].particle_timer >= emit_time as f32 {
                    let timer = self.wheels[i].particle_timer;
                    let max_particles = safe_div(timer, emit_time as f32).max(0.0) as u32;
                    let t = ground_vel * 0.65;
                    let v1 = t + self.particles[part].velocity;
                    let v2 = t * 0.001 + self.particles[part].velocity_end;
                    Self::run_emitor_tick(
                        &mut self.particles[part],
                        lightness,
                        contact_pos,
                        v1,
                        v2,
                        timer.max(0.0) as u32,
                        max_particles,
                        true,
                    );
                    self.wheels[i].particle_timer = 0.0;
                }
            }
        }
    }

    /// Port of `C_Vehicle::UpdateExhaustParticles` (`Game.exe` RVA `0xdee90`, VA `0x004dee90`).
    pub fn update_exhaust_particles(&mut self, time: u32) {
        if (self.detail_flags & VEHDETAIL_PARTICLES) == 0
            || !self.engine_on
            || !matches!(
                self.speed.partial_cmp(&self.max_speed),
                Some(std::cmp::Ordering::Less)
            )
            || self.exhaust_particle <= 0
        {
            return;
        }
        let idx = self.exhaust_particle as usize;
        if idx >= self.particles.len() || self.particles[idx].emitor.is_none() {
            return;
        }
        self.exhaust_timer = self.exhaust_timer.saturating_add(i64::from(time));
        let emit_time = self.particles[idx].emitor.as_ref().unwrap().emit_time;
        if emit_time == 0 || self.exhaust_timer < i64::from(emit_time) {
            return;
        }

        if let Some(emitor) = self.particles[idx].emitor.as_mut() {
            emitor.sector_updates = emitor.sector_updates.wrapping_add(1);
        }
        let tick_ms = self.exhaust_timer.clamp(0, i64::from(u32::MAX)) as u32;
        let max_particles =
            (self.exhaust_timer / i64::from(emit_time)).clamp(0, i64::from(u32::MAX)) as u32;
        let rot_ratio = safe_div(self.rotations, self.max_rotations);
        let speed_scale =
            self.exhaust_speed_min + (self.exhaust_speed_max - self.exhaust_speed_min) * rot_ratio;
        let lightness = sanitize_f32(self.lightness);

        for j in (0..self.exhausts.len()).rev() {
            let ex = self.exhausts[j];
            let mut r1 = self.model_matrix.transform_vec(ex.dir);
            r1 *= speed_scale;
            r1 *= -1.0;
            let pos = self.model_matrix.transform_point(ex.pos);
            let d = pos - self.world_pos;
            let v = self.velocity - self.angular_velocity.cross(d);
            let t = v + r1;
            let v1 = t + self.particles[idx].velocity;
            let v2 = t * 0.1 + self.particles[idx].velocity_end;
            Self::run_emitor_tick(
                &mut self.particles[idx],
                lightness,
                pos,
                v1,
                v2,
                tick_ms,
                max_particles,
                false,
            );
        }
        self.exhaust_timer = 0;
    }

    /// Port of `C_Vehicle::UpdateBodyParticles` (`Game.exe` RVA `0xdf510`, VA `0x004df510`).
    pub fn update_body_particles(&mut self, time: u32, pos: Vec3, material: i32) -> bool {
        if (self.detail_flags & VEHDETAIL_PARTICLES) == 0 || !pos.is_finite() {
            return false;
        }
        let Some(mat) = self.material_for_index(material) else {
            return false;
        };
        let part = mat.body_particle.unsigned_abs() as usize;
        if part == 0 || part >= self.particles.len() {
            return false;
        }
        let Some(emitor) = self.particles[part].emitor.as_ref() else {
            return false;
        };
        let emit_time = emitor.emit_time;
        if emit_time == 0 || time < emit_time {
            return false;
        }
        let max_particles = time / emit_time;
        let d = pos - self.world_pos;
        let v = self.velocity - self.angular_velocity.cross(d);
        let v1 = v + self.particles[part].velocity;
        let v2 = v * 0.01 + self.particles[part].velocity_end;
        let lightness = sanitize_f32(self.lightness);
        Self::run_emitor_tick(
            &mut self.particles[part],
            lightness,
            pos,
            v1,
            v2,
            time,
            max_particles,
            true,
        );
        true
    }

    // -----------------------------------------------------------------------
    // 20..34: Sounds (game/vehicles/C_Vehicle_sounds.cpp)
    // -----------------------------------------------------------------------

    /// Helper implementing `C_Vehicle::SoundOff` (`0x4eec80`), invoked by `EngineSnd(false)`.
    fn sound_off_all(&mut self) {
        let stop = |slot: &mut Option<SoundChannel>| {
            if let Some(snd) = slot.as_mut() {
                snd.set_on(false, true);
            }
        };
        for s in &mut self.engine_switch_snd_a {
            stop(s);
        }
        stop(&mut self.engine_nfs_snd_a);
        for s in &mut self.engine_snd_1_a {
            stop(s);
        }
        for s in &mut self.engine_snd_2_a {
            stop(s);
        }
        for s in &mut self.engine_snd_reverse_a {
            stop(s);
        }
        stop(&mut self.idle_snd_a);
        stop(&mut self.environment_snd_a);
        stop(&mut self.horn_snd_a);
        stop(&mut self.siren_snd_a);
        stop(&mut self.handbrake_snd_a);
        for s in &mut self.gear_snd_a {
            stop(s);
        }
        stop(&mut self.skid_snd_a);
        stop(&mut self.unknown_6b4_a);
        stop(&mut self.wheel_snd_a);
        stop(&mut self.tyre_break_snd_a);
        for i in (0..4).rev() {
            stop(&mut self.crash_snd_1_a[i]);
            stop(&mut self.crash_snd_2_a[i]);
        }
        stop(&mut self.door_open_snd_a);
        stop(&mut self.door_close_snd_a);
        stop(&mut self.puncture_snd_a);

        for s in &mut self.engine_switch_snd_b {
            stop(s);
        }
        stop(&mut self.engine_nfs_snd_b);
        stop(&mut self.engine_ai_snd_b);
        for s in &mut self.engine_snd_1_b {
            stop(s);
        }
        for s in &mut self.engine_snd_2_b {
            stop(s);
        }
        for s in &mut self.engine_snd_reverse_b {
            stop(s);
        }
        stop(&mut self.idle_snd_b);
        stop(&mut self.environment_snd_b);
        stop(&mut self.horn_snd_b);
        stop(&mut self.siren_snd_b);
        stop(&mut self.handbrake_snd_b);
        for s in &mut self.gear_snd_b {
            stop(s);
        }
        stop(&mut self.skid_snd_b);
        stop(&mut self.unknown_998_b);
        stop(&mut self.wheel_snd_b);
        stop(&mut self.tyre_break_snd_b);
        for i in (0..4).rev() {
            stop(&mut self.crash_snd_1_b[i]);
            stop(&mut self.crash_snd_2_b[i]);
        }
        stop(&mut self.door_open_snd_b);
        stop(&mut self.door_close_snd_b);
        stop(&mut self.puncture_snd_b);
    }

    /// Port of `C_Vehicle::EngineSnd` (`Game.exe` RVA `0xebab0`, VA `0x004ebab0`).
    pub fn engine_snd(&mut self, on: bool) {
        let mut idle = true;
        if self.sounds_enabled {
            for s in self
                .engine_switch_snd_a
                .iter()
                .chain(self.engine_switch_snd_b.iter())
            {
                if s.as_ref().map(|c| c.is_playing()).unwrap_or(false) {
                    idle = false;
                }
            }
        }

        if on {
            if !self.engine_starting && !self.engine_on && idle {
                if self.sounds_enabled {
                    let slot = if self.inside_view {
                        &mut self.engine_switch_snd_a[0]
                    } else {
                        &mut self.engine_switch_snd_b[0]
                    };
                    if let Some(snd) = slot.as_mut() {
                        snd.set_curr_time(0);
                        snd.set_on(true, false);
                        snd.set_volume(self.sound_volume);
                    }
                }
                self.engine_starting = true;
            }
            if self.engine_starting {
                let mut ready = true;
                if self.sounds_enabled {
                    for s in self
                        .engine_switch_snd_a
                        .iter()
                        .chain(self.engine_switch_snd_b.iter())
                    {
                        if let Some(snd) = s.as_ref() {
                            if snd.is_playing()
                                && snd.play_time > 300
                                && snd.play_time.saturating_sub(snd.curr_time) > 300
                            {
                                self.start_timer = 0.0;
                                ready = false;
                            }
                        }
                    }
                }
                if ready {
                    self.engine_on = true;
                    self.inside_sounds = self.inside_view;
                }
            }
        } else if self.engine_starting {
            self.sound_off_all();
            if self.sounds_enabled {
                let slot = if self.inside_view {
                    &mut self.engine_switch_snd_a[1]
                } else {
                    &mut self.engine_switch_snd_b[1]
                };
                if let Some(snd) = slot.as_mut() {
                    snd.set_on(true, false);
                    snd.set_volume(self.sound_volume);
                }
            }
            for s in self
                .engine_switch_snd_a
                .iter_mut()
                .chain(self.engine_switch_snd_b.iter_mut())
            {
                if let Some(snd) = s.as_mut() {
                    snd.set_curr_time(0);
                }
            }
            self.engine_on = false;
            self.engine_starting = false;
            self.engine_stalled = false;
        }
    }

    fn apply_engine_curve_slot(
        snd: &mut SoundChannel,
        curves: &SoundCurves,
        i: usize,
        rot: f32,
        load_weight: f32,
        eff_volume: f32,
        check_flag_gear: Option<i32>,
    ) {
        let flag_ok = match check_flag_gear {
            Some(gear) => curves.flag[i] == 0 || gear != 0,
            None => true,
        };
        if rot >= curves.rev_a_min[i] && rot <= curves.rev_a_max[i] && flag_ok {
            let mut vol = (curves.vol_min[i] - curves.vol_max[i]) * load_weight + curves.vol_max[i];
            if vol > 0.01 {
                if rot < curves.rev_b_min[i] && curves.rev_a_min[i] != curves.rev_b_min[i] {
                    vol *= safe_div(
                        rot - curves.rev_a_min[i],
                        curves.rev_b_min[i] - curves.rev_a_min[i],
                    );
                } else if rot > curves.rev_b_max[i] && curves.rev_a_max[i] != curves.rev_b_max[i] {
                    vol *= 1.0
                        - safe_div(
                            rot - curves.rev_b_max[i],
                            curves.rev_a_max[i] - curves.rev_b_max[i],
                        );
                }
            }
            let freq = safe_pitch_map(
                rot,
                curves.rev_a_min[i],
                curves.rev_a_max[i],
                curves.pitch_min[i],
                curves.pitch_max[i],
            );
            if !snd.is_playing() {
                if vol > 0.01 {
                    snd.set_on(true, false);
                    snd.set_frequency(freq);
                    snd.set_volume(eff_volume * vol);
                }
            } else if vol < 0.01 {
                snd.set_on(false, false);
            } else {
                snd.set_frequency(freq);
                snd.set_volume(eff_volume * vol);
            }
        } else if snd.is_playing() {
            snd.set_on(false, false);
        }
    }

    /// Port of `C_Vehicle::EngineFreq` (`Game.exe` RVA `0xebe40`, VA `0x004ebe40`).
    pub fn engine_freq(&mut self, time: f32) {
        if !self.engine_on || !time.is_finite() {
            return;
        }
        self.start_timer += time;
        if self.start_timer > 0.3 {
            self.start_timer = 0.3;
        }
        let eff_volume = sanitize_f32(self.sound_volume * self.start_timer / 0.3);

        let mut rot = sanitize_f32(self.rotations);
        if rot < self.min_rotations {
            rot = self.min_rotations;
        } else if rot > self.max_rotations - 0.001 {
            rot = self.max_rotations - 0.001;
        }

        // Switch inside/outside banks if view changed.
        if self.inside_sounds != self.inside_view {
            if self.inside_sounds {
                for i in (0..5).rev() {
                    if let Some(s) = self.engine_snd_1_a[i].as_mut() {
                        s.set_on(false, false);
                    }
                    if let Some(s) = self.engine_snd_2_a[i].as_mut() {
                        s.set_on(false, false);
                    }
                    if let Some(s) = self.engine_snd_reverse_a[i].as_mut() {
                        s.set_on(false, false);
                    }
                }
                if let Some(s) = self.idle_snd_a.as_mut() {
                    s.set_on(false, false);
                }
                if let Some(s) = self.environment_snd_a.as_mut() {
                    s.set_on(false, false);
                }
            } else {
                for i in (0..5).rev() {
                    if let Some(s) = self.engine_snd_1_b[i].as_mut() {
                        s.set_on(false, false);
                    }
                    if let Some(s) = self.engine_snd_2_b[i].as_mut() {
                        s.set_on(false, false);
                    }
                    if let Some(s) = self.engine_snd_reverse_b[i].as_mut() {
                        s.set_on(false, false);
                    }
                }
                if let Some(s) = self.idle_snd_b.as_mut() {
                    s.set_on(false, false);
                }
                if let Some(s) = self.environment_snd_b.as_mut() {
                    s.set_on(false, false);
                }
                if let Some(s) = self.engine_ai_snd_b.as_mut() {
                    s.set_on(false, false);
                }
            }
            self.inside_sounds = self.inside_view;
        }

        if (self.detail_flags & VEHDETAIL_PLAYER) == 0 && !self.inside_sounds {
            if let Some(ai_snd) = self.engine_ai_snd_b.as_mut() {
                let mut vol = self.engine_ai_volume_b;
                if rot < self.engine_ai_rotations_full_b {
                    vol *= safe_div(
                        rot - self.min_rotations,
                        self.engine_ai_rotations_full_b - self.min_rotations,
                    );
                }
                let freq = safe_pitch_map(
                    rot,
                    self.min_rotations,
                    self.max_rotations,
                    self.engine_ai_pitch_min_b,
                    self.engine_ai_pitch_max_b,
                );
                if !ai_snd.is_playing() {
                    ai_snd.set_on(true, false);
                }
                ai_snd.set_frequency(freq);
                ai_snd.set_volume(eff_volume * vol);
            }
        } else {
            let inside = self.inside_sounds;
            if self.gear >= 0 {
                let rev_bank = if inside {
                    &mut self.engine_snd_reverse_a
                } else {
                    &mut self.engine_snd_reverse_b
                };
                for i in (0..5).rev() {
                    if let Some(s) = rev_bank[i].as_mut() {
                        s.set_on(false, false);
                    }
                }

                let gear = self.gear;
                let load = sanitize_f32(self.engine_load);
                let curves_0 = if inside {
                    self.curves_a[0]
                } else {
                    self.curves_b[0]
                };
                let bank_1 = if inside {
                    &mut self.engine_snd_1_a
                } else {
                    &mut self.engine_snd_1_b
                };
                for i in (0..5).rev() {
                    if let Some(snd) = bank_1[i].as_mut() {
                        Self::apply_engine_curve_slot(
                            snd,
                            &curves_0,
                            i,
                            rot,
                            load,
                            eff_volume,
                            Some(gear),
                        );
                    }
                }

                let curves_1 = if inside {
                    self.curves_a[1]
                } else {
                    self.curves_b[1]
                };
                let bank_2 = if inside {
                    &mut self.engine_snd_2_a
                } else {
                    &mut self.engine_snd_2_b
                };
                for i in (0..5).rev() {
                    if let Some(snd) = bank_2[i].as_mut() {
                        Self::apply_engine_curve_slot(
                            snd,
                            &curves_1,
                            i,
                            rot,
                            1.0 - load,
                            eff_volume,
                            Some(gear),
                        );
                    }
                }
            } else {
                let (bank_1, bank_2) = if inside {
                    (&mut self.engine_snd_1_a, &mut self.engine_snd_2_a)
                } else {
                    (&mut self.engine_snd_1_b, &mut self.engine_snd_2_b)
                };
                for i in (0..5).rev() {
                    if let Some(s) = bank_1[i].as_mut() {
                        s.set_on(false, false);
                    }
                    if let Some(s) = bank_2[i].as_mut() {
                        s.set_on(false, false);
                    }
                }

                let load = sanitize_f32(self.engine_load);
                let curves_r = if inside {
                    self.curves_a2
                } else {
                    self.curves_b2
                };
                let rev_bank = if inside {
                    &mut self.engine_snd_reverse_a
                } else {
                    &mut self.engine_snd_reverse_b
                };
                for i in (0..5).rev() {
                    if let Some(snd) = rev_bank[i].as_mut() {
                        Self::apply_engine_curve_slot(
                            snd, &curves_r, i, rot, load, eff_volume, None,
                        );
                    }
                }
            }
        }

        // Idle sound envelope
        let (idle_slot, idle_min, idle_max, idle_vol) = if self.inside_sounds {
            (
                &mut self.idle_snd_a,
                self.idle_rotations_min_a,
                self.idle_rotations_max_a,
                self.idle_volume_a,
            )
        } else {
            (
                &mut self.idle_snd_b,
                self.idle_rotations_min_b,
                self.idle_rotations_max_b,
                self.idle_volume_b,
            )
        };
        if let Some(idle_snd) = idle_slot.as_mut() {
            if rot >= idle_min && rot <= idle_max {
                let vol = safe_div(idle_max - rot, idle_max - idle_min) * idle_vol;
                if !idle_snd.is_playing() {
                    if vol > 0.01 {
                        idle_snd.set_on(true, false);
                        idle_snd.set_volume(eff_volume * vol);
                    }
                } else if vol < 0.01 {
                    idle_snd.set_on(false, false);
                } else {
                    idle_snd.set_volume(eff_volume * vol);
                }
            } else if idle_snd.is_playing() {
                idle_snd.set_on(false, false);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_speed_envelope(
        snd: &mut SoundChannel,
        mut speed: f32,
        speed_min: f32,
        speed_max: f32,
        speed_full: f32,
        pitch_min: f32,
        pitch_max: f32,
        sound_volume: f32,
    ) {
        let mut volume = 1.0_f32;
        if speed > speed_max {
            speed = speed_max;
        }
        if speed >= speed_min {
            if speed < speed_full && speed_full != speed_min {
                volume = safe_div(speed - speed_min, speed_full - speed_min);
            }
            let freq = safe_pitch_map(speed, speed_min, speed_max, pitch_min, pitch_max);
            if !snd.is_playing() {
                if volume > 0.01 {
                    snd.set_on(true, false);
                    snd.set_frequency(freq);
                    snd.set_volume(sound_volume * volume);
                }
            } else if volume < 0.01 {
                snd.set_on(false, false);
            } else {
                snd.set_frequency(freq);
                snd.set_volume(sound_volume * volume);
            }
        } else if snd.is_playing() {
            snd.set_on(false, false);
        }
    }

    /// Port of `C_Vehicle::EnvironmentalSnd` (`Game.exe` RVA `0xecde0`, VA `0x004ecde0`).
    pub fn environmental_snd(&mut self) {
        let speed = self.velocity.magnitude();
        let sound_volume = sanitize_f32(self.sound_volume);
        if self.inside_sounds {
            if let Some(snd) = self.environment_snd_a.as_mut() {
                Self::apply_speed_envelope(
                    snd,
                    speed,
                    self.environment_speed_min_a,
                    self.environment_speed_max_a,
                    self.environment_speed_full_a,
                    self.environment_pitch_min_a,
                    self.environment_pitch_max_a,
                    sound_volume,
                );
            }
        } else if (self.detail_flags & VEHDETAIL_PLAYER) != 0 {
            if let Some(snd) = self.environment_snd_b.as_mut() {
                Self::apply_speed_envelope(
                    snd,
                    speed,
                    self.environment_speed_min_b,
                    self.environment_speed_max_b,
                    self.environment_speed_full_b,
                    self.environment_pitch_min_b,
                    self.environment_pitch_max_b,
                    sound_volume,
                );
            }
        }
    }

    /// Port of `C_Vehicle::CrashTyreSnd` (`Game.exe` RVA `0xed160`, VA `0x004ed160`).
    pub fn crash_tyre_snd(&mut self, on: bool) {
        if on {
            let speed = sanitize_f32(self.velocity.dot(self.model_dir)).abs();
            let sound_volume = sanitize_f32(self.sound_volume);
            if self.inside_sounds {
                if let Some(snd) = self.puncture_snd_a.as_mut() {
                    Self::apply_speed_envelope(
                        snd,
                        speed,
                        self.puncture_speed_min_a,
                        self.puncture_speed_max_a,
                        self.puncture_speed_full_a,
                        self.puncture_pitch_min_a,
                        self.puncture_pitch_max_a,
                        sound_volume,
                    );
                }
            } else if (self.detail_flags & VEHDETAIL_PLAYER) != 0 {
                if let Some(snd) = self.puncture_snd_b.as_mut() {
                    Self::apply_speed_envelope(
                        snd,
                        speed,
                        self.puncture_speed_min_b,
                        self.puncture_speed_max_b,
                        self.puncture_speed_full_b,
                        self.puncture_pitch_min_b,
                        self.puncture_pitch_max_b,
                        sound_volume,
                    );
                }
            }
        } else {
            if let Some(snd) = self.puncture_snd_a.as_mut() {
                snd.set_on(false, false);
            }
            if let Some(snd) = self.puncture_snd_b.as_mut() {
                snd.set_on(false, false);
            }
        }
    }

    /// Port of `C_Vehicle::SkidSnd` (`Game.exe` RVA `0xed4f0`, VA `0x004ed4f0`).
    pub fn skid_snd(&mut self, time: f32) {
        if !time.is_finite() {
            return;
        }
        let mut max_skid = 0.0_f32;
        let gear_ratio = self.current_gear_ratio();

        for i in (0..self.wheels.len()).rev() {
            let w = &self.wheels[i];
            if (w.flags & WHEELF_COLLISION) == 0 {
                continue;
            }
            let has_skid_sound = self
                .material_for_index(w.material)
                .map(|m| m.has_skid_sound)
                .unwrap_or(false);
            if !has_skid_sound {
                continue;
            }

            let mut skid = 0.0_f32;
            if (w.flags & WHEELF_LOCKED) != 0 || w.slip_sin > w.skid_snd_angle_max {
                skid = 1.0;
            } else if w.slip_sin > w.skid_snd_angle_min {
                let t = safe_div(
                    w.slip_sin - w.skid_snd_angle_min,
                    w.skid_snd_angle_max - w.skid_snd_angle_min,
                );
                if t > skid {
                    skid = t;
                }
            }

            let sq = w.ground_velocity.square();
            if sq < 4.0 {
                skid = skid * sq * 0.25;
            }

            if (w.flags & WHEELF_SPINNING) != 0 {
                let a = safe_div(self.rotations, gear_ratio) * self.drive_wheel_circumference;
                let b = self.skid_spin_speed + self.speed;
                if a > b {
                    let t = if self.skid_spin_range + self.speed < a {
                        1.0
                    } else {
                        safe_div(a - b, self.skid_spin_range)
                    };
                    if t > skid {
                        skid = t;
                    }
                }
            }

            if skid > max_skid {
                max_skid = skid;
            }
            if max_skid > 0.99999 {
                max_skid = 1.0;
                break;
            }
        }

        let step = time * self.skid_volume_rate;
        if step > max_skid - self.skid_volume {
            self.skid_volume = max_skid;
        } else {
            self.skid_volume += step;
        }
        if self.skid_volume >= 0.99999 {
            self.skid_volume = 1.0;
        }

        if self.skid_volume < 0.01 {
            if let Some(snd) = self.skid_snd_a.as_mut() {
                snd.set_on(false, false);
            }
            if let Some(snd) = self.skid_snd_b.as_mut() {
                snd.set_on(false, false);
            }
        } else if self.inside_sounds {
            if let Some(snd) = self.skid_snd_a.as_mut() {
                if !snd.is_playing() {
                    snd.set_on(true, false);
                }
                snd.set_volume(self.sound_volume * self.skid_volume);
            }
            if let Some(snd) = self.skid_snd_b.as_mut() {
                snd.set_on(false, false);
            }
        } else {
            if let Some(snd) = self.skid_snd_b.as_mut() {
                if !snd.is_playing() {
                    snd.set_on(true, false);
                }
                snd.set_volume(self.sound_volume * self.skid_volume);
            }
            if let Some(snd) = self.skid_snd_a.as_mut() {
                snd.set_on(false, false);
            }
        }
    }

    /// Port of `C_Vehicle::HandBrake` (`Game.exe` RVA `0xed910`, VA `0x004ed910`).
    pub fn hand_brake(&mut self) {
        if (self.detail_flags & VEHDETAIL_PLAYER) != 0 {
            let slot = if self.inside_sounds {
                &mut self.handbrake_snd_a
            } else {
                &mut self.handbrake_snd_b
            };
            if let Some(snd) = slot.as_mut() {
                if !snd.is_playing() && !self.handbrake_snd_played {
                    snd.set_on(true, false);
                    snd.set_volume(self.sound_volume);
                }
            }
            self.handbrake_snd_played = true;
        }
    }

    /// Port of `C_Vehicle::EngineSndNFS` (`Game.exe` RVA `0xed9b0`, VA `0x004ed9b0`).
    pub fn engine_snd_nfs(&mut self) {
        let mut idle = true;
        if self
            .engine_nfs_snd_a
            .as_ref()
            .map(|s| s.is_playing())
            .unwrap_or(false)
        {
            idle = false;
        }
        if self
            .engine_nfs_snd_b
            .as_ref()
            .map(|s| s.is_playing())
            .unwrap_or(false)
        {
            return;
        }
        if idle {
            let slot = if self.inside_sounds {
                &mut self.engine_nfs_snd_a
            } else {
                &mut self.engine_nfs_snd_b
            };
            if let Some(snd) = slot.as_mut() {
                snd.set_on(true, false);
                snd.set_volume(self.sound_volume);
            }
        }
    }

    /// Port of `C_Vehicle::HornSnd` (`Game.exe` RVA `0xeda40`, VA `0x004eda40`).
    pub fn horn_snd(&mut self, on: bool) {
        if on {
            if self.inside_sounds {
                if let Some(snd) = self.horn_snd_a.as_mut() {
                    if !snd.is_playing() {
                        snd.set_on(true, false);
                        snd.set_volume(self.sound_volume);
                    }
                }
                if let Some(snd) = self.horn_snd_b.as_mut() {
                    snd.set_on(false, false);
                }
            } else {
                if let Some(snd) = self.horn_snd_b.as_mut() {
                    if !snd.is_playing() {
                        snd.set_on(true, false);
                        snd.set_volume(self.sound_volume);
                    }
                }
                if let Some(snd) = self.horn_snd_a.as_mut() {
                    snd.set_on(false, false);
                }
            }
        } else {
            if let Some(snd) = self.horn_snd_a.as_mut() {
                snd.set_on(false, false);
            }
            if let Some(snd) = self.horn_snd_b.as_mut() {
                snd.set_on(false, false);
            }
        }
    }

    /// Port of `C_Vehicle::SirenSnd` (`Game.exe` RVA `0xedb10`, VA `0x004edb10`).
    pub fn siren_snd(&mut self, on: bool) {
        if on {
            if self.inside_sounds {
                if let Some(snd) = self.siren_snd_a.as_mut() {
                    if !snd.is_playing() {
                        snd.set_on(true, false);
                        snd.set_volume(self.sound_volume);
                    }
                }
                if let Some(snd) = self.siren_snd_b.as_mut() {
                    snd.set_on(false, false);
                }
            } else {
                if let Some(snd) = self.siren_snd_b.as_mut() {
                    if !snd.is_playing() {
                        snd.set_on(true, false);
                        snd.set_volume(self.sound_volume);
                    }
                }
                if let Some(snd) = self.siren_snd_a.as_mut() {
                    snd.set_on(false, false);
                }
            }
        } else {
            if let Some(snd) = self.siren_snd_a.as_mut() {
                snd.set_on(false, false);
            }
            if let Some(snd) = self.siren_snd_b.as_mut() {
                snd.set_on(false, false);
            }
        }
    }

    /// Port of `C_Vehicle::TyreBreakSnd` (`Game.exe` RVA `0xedbe0`, VA `0x004edbe0`).
    pub fn tyre_break_snd(&mut self, wheel: usize) {
        if !self.sounds_enabled {
            return;
        }
        if self.inside_sounds {
            if let Some(snd) = self.tyre_break_snd_a.as_mut() {
                snd.set_on(true, false);
                snd.set_volume(self.sound_volume);
            }
        } else if let Some(snd) = self.tyre_break_snd_b.as_mut() {
            snd.set_on(true, false);
            snd.set_volume(self.sound_volume);
            if let Some(w) = self.wheels.get(wheel) {
                snd.set_pos(w.pos);
            }
        }
    }

    /// Port of `C_Vehicle::CrashSnd` (`Game.exe` RVA `0xedca0`, VA `0x004edca0`).
    pub fn crash_snd(&mut self, force: f32, muted: bool) {
        if !force.is_finite() {
            return;
        }
        let forces = if self.inside_sounds {
            self.crash_forces_a
        } else {
            self.crash_forces_b
        };
        if !matches!(
            force.partial_cmp(&forces[0]),
            Some(std::cmp::Ordering::Greater)
        ) {
            return;
        }
        let level = if force < forces[1] {
            0
        } else if force < forces[2] {
            1
        } else if force < forces[3] {
            2
        } else {
            3
        };

        let airborne = if self.inside_sounds {
            self.crash_airborne_a[level]
        } else {
            self.crash_airborne_b[level]
        };
        if airborne != 0 && muted {
            return;
        }

        let has_both = if self.inside_sounds {
            self.crash_snd_1_a[level].is_some() && self.crash_snd_2_a[level].is_some()
        } else {
            self.crash_snd_1_b[level].is_some() && self.crash_snd_2_b[level].is_some()
        };

        let pick_first = if has_both {
            self.next_rand() < MSVC_RAND_MAX / 2
        } else {
            false
        };

        let sound_volume = self.sound_volume;
        let (s1_slot, s2_slot) = if self.inside_sounds {
            (
                &mut self.crash_snd_1_a[level],
                &mut self.crash_snd_2_a[level],
            )
        } else {
            (
                &mut self.crash_snd_1_b[level],
                &mut self.crash_snd_2_b[level],
            )
        };

        match (s1_slot.as_mut(), s2_slot.as_mut()) {
            (Some(s1), Some(s2)) => {
                if pick_first {
                    if s1.is_playing() {
                        return;
                    }
                    if s2.is_playing() && s2.curr_time < CRASHSND_REPLAY_TIME {
                        return;
                    }
                    s1.set_on(true, false);
                    s1.set_volume(sound_volume);
                } else {
                    if s2.is_playing() {
                        return;
                    }
                    if s1.is_playing() && s1.curr_time < CRASHSND_REPLAY_TIME {
                        return;
                    }
                    s2.set_on(true, false);
                    s2.set_volume(sound_volume);
                }
            }
            (Some(s1), None) => {
                if !s1.is_playing() {
                    s1.set_on(true, false);
                    s1.set_volume(sound_volume);
                }
            }
            (None, Some(s2)) => {
                if !s2.is_playing() {
                    s2.set_on(true, false);
                    s2.set_volume(sound_volume);
                }
            }
            (None, None) => {}
        }
    }

    /// Port of `C_Vehicle::WheelSnd` (`Game.exe` RVA `0xee950`, VA `0x004ee950`).
    pub fn wheel_snd(&mut self) {
        let slot = if self.inside_sounds {
            &mut self.wheel_snd_a
        } else {
            &mut self.wheel_snd_b
        };
        if let Some(snd) = slot.as_mut() {
            snd.set_on(true, false);
            snd.set_volume(self.sound_volume);
        }
    }

    /// Port of `C_Vehicle::DoorSnd` (`Game.exe` RVA `0xee9b0`, VA `0x004ee9b0`).
    pub fn door_snd(&mut self, door: usize, open: bool) {
        if !self.sounds_enabled {
            return;
        }
        let door_pos = self
            .seats
            .get(door)
            .and_then(|s| s.door_index)
            .and_then(|idx| self.doors.get(idx))
            .map(|d| d.pos);
        let Some(pos) = door_pos else {
            return;
        };

        let slot = match (open, self.inside_sounds) {
            (true, true) => &mut self.door_open_snd_a,
            (true, false) => &mut self.door_open_snd_b,
            (false, true) => &mut self.door_close_snd_a,
            (false, false) => &mut self.door_close_snd_b,
        };
        if let Some(snd) = slot.as_mut() {
            snd.set_on(true, false);
            snd.set_volume(self.sound_volume);
            snd.set_pos(pos);
        }
    }

    /// Port of `C_Vehicle::MotorSoundOff` (`Game.exe` RVA `0xeeb50`, VA `0x004eeb50`).
    pub fn motor_sound_off(&mut self) {
        let stop = |slot: &mut Option<SoundChannel>| {
            if let Some(snd) = slot.as_mut() {
                snd.set_on(false, true);
            }
        };
        for s in &mut self.engine_snd_1_a {
            stop(s);
        }
        for s in &mut self.engine_snd_2_a {
            stop(s);
        }
        for s in &mut self.engine_snd_reverse_a {
            stop(s);
        }
        stop(&mut self.idle_snd_a);
        stop(&mut self.engine_ai_snd_b);
        for s in &mut self.engine_snd_1_b {
            stop(s);
        }
        for s in &mut self.engine_snd_2_b {
            stop(s);
        }
        for s in &mut self.engine_snd_reverse_b {
            stop(s);
        }
        stop(&mut self.idle_snd_b);
    }

    /// Returns a reference to the sound channel in `slot`, if valid and populated.
    pub fn sound_slot(&self, slot: SoundSlot) -> Option<&SoundChannel> {
        match slot {
            SoundSlot::EngineSwitchA(i) => self.engine_switch_snd_a.get(i)?.as_ref(),
            SoundSlot::EngineNfsA => self.engine_nfs_snd_a.as_ref(),
            SoundSlot::Engine1A(i) => self.engine_snd_1_a.get(i)?.as_ref(),
            SoundSlot::Engine2A(i) => self.engine_snd_2_a.get(i)?.as_ref(),
            SoundSlot::EngineReverseA(i) => self.engine_snd_reverse_a.get(i)?.as_ref(),
            SoundSlot::IdleA => self.idle_snd_a.as_ref(),
            SoundSlot::EnvironmentA => self.environment_snd_a.as_ref(),
            SoundSlot::HornA => self.horn_snd_a.as_ref(),
            SoundSlot::SirenA => self.siren_snd_a.as_ref(),
            SoundSlot::HandbrakeA => self.handbrake_snd_a.as_ref(),
            SoundSlot::GearA(i) => self.gear_snd_a.get(i)?.as_ref(),
            SoundSlot::SkidA => self.skid_snd_a.as_ref(),
            SoundSlot::Unknown6b4A => self.unknown_6b4_a.as_ref(),
            SoundSlot::WheelA => self.wheel_snd_a.as_ref(),
            SoundSlot::TyreBreakA => self.tyre_break_snd_a.as_ref(),
            SoundSlot::Crash1A(i) => self.crash_snd_1_a.get(i)?.as_ref(),
            SoundSlot::Crash2A(i) => self.crash_snd_2_a.get(i)?.as_ref(),
            SoundSlot::DoorOpenA => self.door_open_snd_a.as_ref(),
            SoundSlot::DoorCloseA => self.door_close_snd_a.as_ref(),
            SoundSlot::PunctureA => self.puncture_snd_a.as_ref(),
            SoundSlot::EngineSwitchB(i) => self.engine_switch_snd_b.get(i)?.as_ref(),
            SoundSlot::EngineNfsB => self.engine_nfs_snd_b.as_ref(),
            SoundSlot::EngineAiB => self.engine_ai_snd_b.as_ref(),
            SoundSlot::Engine1B(i) => self.engine_snd_1_b.get(i)?.as_ref(),
            SoundSlot::Engine2B(i) => self.engine_snd_2_b.get(i)?.as_ref(),
            SoundSlot::EngineReverseB(i) => self.engine_snd_reverse_b.get(i)?.as_ref(),
            SoundSlot::IdleB => self.idle_snd_b.as_ref(),
            SoundSlot::EnvironmentB => self.environment_snd_b.as_ref(),
            SoundSlot::HornB => self.horn_snd_b.as_ref(),
            SoundSlot::SirenB => self.siren_snd_b.as_ref(),
            SoundSlot::HandbrakeB => self.handbrake_snd_b.as_ref(),
            SoundSlot::GearB(i) => self.gear_snd_b.get(i)?.as_ref(),
            SoundSlot::SkidB => self.skid_snd_b.as_ref(),
            SoundSlot::Unknown998B => self.unknown_998_b.as_ref(),
            SoundSlot::WheelB => self.wheel_snd_b.as_ref(),
            SoundSlot::TyreBreakB => self.tyre_break_snd_b.as_ref(),
            SoundSlot::Crash1B(i) => self.crash_snd_1_b.get(i)?.as_ref(),
            SoundSlot::Crash2B(i) => self.crash_snd_2_b.get(i)?.as_ref(),
            SoundSlot::DoorOpenB => self.door_open_snd_b.as_ref(),
            SoundSlot::DoorCloseB => self.door_close_snd_b.as_ref(),
            SoundSlot::PunctureB => self.puncture_snd_b.as_ref(),
        }
    }

    fn sound_slot_cell_mut(&mut self, slot: SoundSlot) -> Option<&mut Option<SoundChannel>> {
        match slot {
            SoundSlot::EngineSwitchA(i) => self.engine_switch_snd_a.get_mut(i),
            SoundSlot::EngineNfsA => Some(&mut self.engine_nfs_snd_a),
            SoundSlot::Engine1A(i) => self.engine_snd_1_a.get_mut(i),
            SoundSlot::Engine2A(i) => self.engine_snd_2_a.get_mut(i),
            SoundSlot::EngineReverseA(i) => self.engine_snd_reverse_a.get_mut(i),
            SoundSlot::IdleA => Some(&mut self.idle_snd_a),
            SoundSlot::EnvironmentA => Some(&mut self.environment_snd_a),
            SoundSlot::HornA => Some(&mut self.horn_snd_a),
            SoundSlot::SirenA => Some(&mut self.siren_snd_a),
            SoundSlot::HandbrakeA => Some(&mut self.handbrake_snd_a),
            SoundSlot::GearA(i) => self.gear_snd_a.get_mut(i),
            SoundSlot::SkidA => Some(&mut self.skid_snd_a),
            SoundSlot::Unknown6b4A => Some(&mut self.unknown_6b4_a),
            SoundSlot::WheelA => Some(&mut self.wheel_snd_a),
            SoundSlot::TyreBreakA => Some(&mut self.tyre_break_snd_a),
            SoundSlot::Crash1A(i) => self.crash_snd_1_a.get_mut(i),
            SoundSlot::Crash2A(i) => self.crash_snd_2_a.get_mut(i),
            SoundSlot::DoorOpenA => Some(&mut self.door_open_snd_a),
            SoundSlot::DoorCloseA => Some(&mut self.door_close_snd_a),
            SoundSlot::PunctureA => Some(&mut self.puncture_snd_a),
            SoundSlot::EngineSwitchB(i) => self.engine_switch_snd_b.get_mut(i),
            SoundSlot::EngineNfsB => Some(&mut self.engine_nfs_snd_b),
            SoundSlot::EngineAiB => Some(&mut self.engine_ai_snd_b),
            SoundSlot::Engine1B(i) => self.engine_snd_1_b.get_mut(i),
            SoundSlot::Engine2B(i) => self.engine_snd_2_b.get_mut(i),
            SoundSlot::EngineReverseB(i) => self.engine_snd_reverse_b.get_mut(i),
            SoundSlot::IdleB => Some(&mut self.idle_snd_b),
            SoundSlot::EnvironmentB => Some(&mut self.environment_snd_b),
            SoundSlot::HornB => Some(&mut self.horn_snd_b),
            SoundSlot::SirenB => Some(&mut self.siren_snd_b),
            SoundSlot::HandbrakeB => Some(&mut self.handbrake_snd_b),
            SoundSlot::GearB(i) => self.gear_snd_b.get_mut(i),
            SoundSlot::SkidB => Some(&mut self.skid_snd_b),
            SoundSlot::Unknown998B => Some(&mut self.unknown_998_b),
            SoundSlot::WheelB => Some(&mut self.wheel_snd_b),
            SoundSlot::TyreBreakB => Some(&mut self.tyre_break_snd_b),
            SoundSlot::Crash1B(i) => self.crash_snd_1_b.get_mut(i),
            SoundSlot::Crash2B(i) => self.crash_snd_2_b.get_mut(i),
            SoundSlot::DoorOpenB => Some(&mut self.door_open_snd_b),
            SoundSlot::DoorCloseB => Some(&mut self.door_close_snd_b),
            SoundSlot::PunctureB => Some(&mut self.puncture_snd_b),
        }
    }

    /// Port of `C_Vehicle::SoundInit` (`Game.exe` RVA `0xef110`, VA `0x004ef110`).
    ///
    /// Creates or reopens the sound channel in `slot`, configuring ambient vs. point
    /// mode, range/cone parameters, loop flag, parent link, and optional smoke offset.
    /// An empty `name` unlinks, stops, and releases any existing sound in `slot`.
    #[allow(clippy::too_many_arguments)]
    pub fn sound_init(
        &mut self,
        name: &str,
        slot: SoundSlot,
        flags: u32,
        near_range: f32,
        far_range: f32,
        mid: f32,
        mid_vol: f32,
        looped: bool,
        at_smoke: bool,
    ) {
        let primary_sector = self.primary_sector_id;
        let model_frame = self.model_frame_id;
        let smoke_pos = self.smoke_pos;
        let open_hook = self.sound_open_hook;
        let fail_create = self.fail_frame_create;

        let Some(cell) = self.sound_slot_cell_mut(slot) else {
            return;
        };

        if !name.is_empty() {
            let open_flags = flags & I3DLOAD_SOUND_FREQUENCY;
            if let Some(existing) = cell.as_mut() {
                if existing.file_name == name {
                    return;
                }
                existing.set_on(false, false);
                let ok = open_hook.map(|h| h(name, open_flags)).unwrap_or(true);
                if !ok {
                    *cell = None;
                    return;
                }
                existing.file_name.clear();
                existing.file_name.push_str(name);
                existing.open_flags = open_flags;
            } else {
                if fail_create {
                    *cell = None;
                    return;
                }
                let ok = open_hook.map(|h| h(name, open_flags)).unwrap_or(true);
                if !ok {
                    *cell = None;
                    return;
                }
                let mut created = SoundChannel::new(name);
                created.open_flags = open_flags;
                *cell = Some(created);
            }

            if let Some(snd) = cell.as_mut() {
                snd.set_on(false, false);
                snd.set_volume(1.0);
                snd.set_out_vol(0.0);
                if looped {
                    snd.set_loop(true);
                }
                if (flags & VEHSND_AMBIENT) != 0 {
                    snd.set_sound_type(SoundType::Ambient);
                    snd.set_cone(0.0, 0.0);
                    snd.link_to(Some(primary_sector));
                } else {
                    snd.set_sound_type(SoundType::Point);
                    snd.set_cone(VEHSND_FULL_CONE, VEHSND_FULL_CONE);
                    snd.set_range(near_range, far_range, mid, mid_vol);
                    snd.link_to(model_frame);
                }
                if at_smoke {
                    snd.set_pos(smoke_pos);
                }
                snd.update();
            }
        } else if let Some(snd) = cell.as_mut() {
            snd.link_to(None);
            snd.set_on(false, false);
            *cell = None;
        }
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn on_pd(ctx: &mut VehicleCallbackContext, index: i32, vel: Vec3, hit: Option<Vec3>) -> bool {
        ctx.detached_parts.push(PartDetachedEvent {
            index,
            velocity: vel,
            hit_point: hit,
        });
        true
    }

    fn on_pdw(ctx: &mut VehicleCallbackContext, index: i32, vel: Vec3, hit: Option<Vec3>) -> bool {
        ctx.detached_wheels.push(PartDetachedEvent {
            index,
            velocity: vel,
            hit_point: hit,
        });
        true
    }

    fn on_bg(ctx: &mut VehicleCallbackContext, zone: i32, dir: Vec3, sound: Option<&str>) {
        ctx.broken_glass.push(BreakGlassEvent {
            zone,
            dir,
            sound_name: sound.map(str::to_string),
        });
    }

    fn on_wu(ctx: &mut VehicleCallbackContext) {
        ctx.wake_up_calls += 1;
    }

    fn on_cfb(_ctx: &mut VehicleCallbackContext, id: u32, _a: Vec3, _b: Vec3) -> Option<u32> {
        Some(id + 1)
    }

    fn on_cfw(_ctx: &mut VehicleCallbackContext, id: u32, wheel: i32) -> Option<u32> {
        Some(id.wrapping_add(wheel as u32))
    }

    fn on_dvp(
        ctx: &mut VehicleCallbackContext,
        frame_id: u32,
        zone_type: u16,
        pos: Vec3,
        impulse: Vec3,
        deformed: bool,
    ) {
        ctx.deform_events.push(DeformPartEvent {
            frame_id,
            zone_type,
            pos,
            impulse,
            deformed,
        });
    }

    fn on_vr(ctx: &mut VehicleCallbackContext) {
        ctx.vehicle_reset_calls += 1;
    }

    fn make_basic_vehicle() -> VehicleEffectsSounds {
        let mut v = VehicleEffectsSounds::new();
        v.materials.push(VehicleMaterial {
            id: 0,
            wheel_fast_particle: 2,
            wheel_particle: 1,
            body_particle: -3,
            has_skid_sound: true,
            has_slaifs: true,
        });
        v.material_conv_tbl[0] = 0;
        v
    }

    #[test]
    fn callback_setters_store_and_clear_all_seven_slots() {
        let mut v = VehicleEffectsSounds::new();
        v.set_callback_pdw(Some(on_pdw));
        v.set_callback_bg(Some(on_bg));
        v.set_callback_wu(Some(on_wu));
        v.set_callback_cfb(Some(on_cfb));
        v.set_callback_cfw(Some(on_cfw));
        v.set_callback_dvp(Some(on_dvp));
        v.set_callback_vr(Some(on_vr));

        assert!(v.callbacks.callback_pdw.is_some());
        assert!(v.callbacks.callback_bg.is_some());
        assert!(v.callbacks.wake_up.is_some());
        assert!(v.callbacks.callback_cfb.is_some());
        assert!(v.callbacks.callback_cfw.is_some());
        assert!(v.callbacks.callback_dvp.is_some());
        assert!(v.callbacks.callback_vr.is_some());

        (v.callbacks.wake_up.unwrap())(&mut v.callback_ctx);
        (v.callbacks.callback_vr.unwrap())(&mut v.callback_ctx);
        assert_eq!(
            (v.callbacks.callback_cfb.unwrap())(&mut v.callback_ctx, 7, Vec3::ZERO, Vec3::ZERO),
            Some(8)
        );
        assert_eq!(
            (v.callbacks.callback_cfw.unwrap())(&mut v.callback_ctx, 10, 2),
            Some(12)
        );
        assert_eq!(v.callback_ctx.wake_up_calls, 1);
        assert_eq!(v.callback_ctx.vehicle_reset_calls, 1);

        v.set_callback_pdw(None);
        assert!(v.callbacks.callback_pdw.is_none());
    }

    #[test]
    fn slaif_starts_extends_splits_joins_and_ends() {
        let mut v = make_basic_vehicle();
        let mut wheel = WheelState {
            flags: WHEELF_COLLISION,
            has_ground_coll: true,
            ground_coll_flags: 0,
            material: 0,
            width: 0.25,
            ground_normal: Vec3::new(0.0, 1.0, 0.0),
            ground_velocity: Vec3::new(0.0, 0.0, 5.0),
            contact_pos: Vec3::new(0.0, 0.0, 0.0),
            slaifs: vec![SlaifSegment::default(); 4],
            ..WheelState::default()
        };
        wheel.next_slaif = 0;
        v.wheels.push(wheel);

        // First call starts segment 0.
        v.slaif(0);
        assert!(v.wheels[0].slaifs[0].laying);
        assert!(v.wheels[0].slaifs[0].starting);
        assert!(v.wheels[0].slaifs[0].model_1.on);

        // Short move (< 0.3m) stretches segment 0 without advancing.
        v.wheels[0].contact_pos = Vec3::new(0.0, 0.0, 0.2);
        v.slaif(0);
        assert_eq!(v.wheels[0].next_slaif, 0);
        assert!((v.wheels[0].slaifs[0].visual_1.scale.z - 0.2).abs() < 1e-4);

        // Move past 0.3m splits into segment 1 and continues stretching.
        v.wheels[0].contact_pos = Vec3::new(0.05, 0.0, 0.75);
        v.slaif(0);
        assert!(v.wheels[0].next_slaif >= 2);
        assert!(!v.wheels[0].slaifs[0].laying);
        assert!(v.wheels[0].slaifs[0].join_on || v.wheels[0].slaifs[1].join_on);

        // Moving collision ends the active mark cleanly.
        let active_before = v.wheels[0].next_slaif;
        v.wheels[0].ground_coll_flags = COLLHF_MOVING;
        v.slaif(0);
        assert!(!v.wheels[0].slaifs[active_before].laying);
        assert_eq!(v.wheels[0].next_slaif, (active_before + 1) % 4);
    }

    #[test]
    fn slaif_heading_reversal_and_excess_distance_terminate_safely() {
        let mut v = make_basic_vehicle();
        v.wheels.push(WheelState {
            flags: WHEELF_COLLISION,
            has_ground_coll: true,
            material: 0,
            width: 0.2,
            ground_normal: Vec3::new(0.0, 1.0, 0.0),
            ground_velocity: Vec3::new(0.0, 0.0, 4.0),
            contact_pos: Vec3::ZERO,
            slaifs: vec![SlaifSegment::default(); 2],
            ..WheelState::default()
        });
        v.slaif(0);
        // Reverse velocity triggers SlaifEnd + fresh start on next slot.
        v.wheels[0].contact_pos = Vec3::new(0.0, 0.0, 0.2);
        v.wheels[0].ground_velocity = Vec3::new(0.0, 0.0, -4.0);
        v.slaif(0);
        assert_eq!(v.wheels[0].next_slaif, 1);
        assert!(v.wheels[0].slaifs[1].starting);

        // Teleport > 5m ends the mark without hanging.
        v.wheels[0].contact_pos = Vec3::new(0.0, 0.0, 20.0);
        v.slaif(0);
        assert!(!v.wheels[0].slaifs[1].laying);
        assert_eq!(v.wheels[0].next_slaif, 0);
    }

    #[test]
    fn prepare_deform_zone_moves_bumpers_trims_lods_and_clones_glass_mat() {
        let mut v = VehicleEffectsSounds::new();
        let make_mesh = |lods: usize, mat_name: &str| MeshObject {
            lods: (0..lods)
                .map(|_| MeshLod {
                    vertices: vec![Vec3::new(0.0, 0.0, 0.0)],
                    fgroup0_material: Some(MaterialHandle {
                        id: 1,
                        texture_name: mat_name.to_string(),
                        ref_count: 1,
                    }),
                    bbox: BBox::default(),
                    bbox_updates: 0,
                })
                .collect(),
            bound_volume_updates: 0,
            vertex_updates: 0,
        };

        v.deform_zones.push(DeformZone {
            zone_type: DEFZONE_BUMPER,
            mesh: Some(make_mesh(3, "bumper")),
            ..DeformZone::default()
        });
        v.deform_zones.push(DeformZone {
            zone_type: DEFZONE_BODY,
            mesh: Some(make_mesh(2, "body")),
            ..DeformZone::default()
        });
        v.deform_zones.push(DeformZone {
            zone_type: DEFZONE_GLASS,
            mesh: Some(make_mesh(3, "glass")),
            ..DeformZone::default()
        });

        assert!(v.prepare_deform_zone());
        // Bumper moved to the end so reverse iteration in Deform hits it first.
        assert_eq!(v.deform_zones.last().unwrap().zone_type, DEFZONE_BUMPER);
        assert_eq!(v.deform_zones_orig.len(), 3);
        for z in &v.deform_zones_orig {
            assert!(z.mesh.as_ref().unwrap().num_lods() <= 2);
        }
        // Glass zone got its own distinct material clone while orig retained ref_count 2.
        let glass_idx = v
            .deform_zones
            .iter()
            .position(|z| z.zone_type == DEFZONE_GLASS)
            .unwrap();
        let live_mat = v.deform_zones[glass_idx].material.as_ref().unwrap();
        let orig_mat = v.deform_zones_orig[glass_idx].material.as_ref().unwrap();
        assert_ne!(live_mat.id, orig_mat.id);
        assert_eq!(orig_mat.ref_count, 2);
    }

    #[test]
    fn init_damage_restores_motor_gearbox_wheels_lamps_and_projectors() {
        let mut v = VehicleEffectsSounds::new();
        v.motor_energy = 10.0;
        v.gearbox_energy = 5.0;
        v.motor_power_factor = 0.5;
        v.wheels.push(WheelState {
            bend_angle: 0.4,
            energy: 2.0,
            max_energy: 80.0,
            ..WheelState::default()
        });
        v.lamps.push(VehicleLamp {
            flags: LIGHTF_BROKEN,
            energy: 0.0,
            ..VehicleLamp::default()
        });
        v.light_projectors.push(SpecialProjector {
            texture_1: 11,
            texture_2: 22,
            texture_3: 33,
            flags: 0,
            projector: ProjectorNode {
                frame: FrameNode::new(50),
                texture_id: 22,
            },
            light: LightNode {
                frame: FrameNode::new(51),
                diffuse_power: 1.0,
            },
            ..SpecialProjector::default()
        });

        v.init_damage();
        assert_eq!(v.motor_energy, v.motor_max_energy);
        assert_eq!(v.gearbox_energy, v.gearbox_max_energy);
        assert_eq!(v.motor_power_factor, 1.0);
        assert_eq!(v.wheels[0].bend_angle, 0.0);
        assert_eq!(v.wheels[0].energy, 80.0);
        assert_eq!(v.lamps[0].flags & LIGHTF_BROKEN, 0);
        assert_eq!(v.lamps[0].energy, v.lamp_max_energy);
        assert_eq!(
            v.light_projectors[0].flags,
            LPROJF_TEXTURE_3 | LPROJF_TEXTURE_2
        );
        assert_eq!(v.light_projectors[0].projector.texture_id, 11);
        assert_eq!(v.light_projectors[0].light.diffuse_power, 2.0);
    }

    #[test]
    fn deform_handles_bumper_absorption_glass_break_lamps_and_wheels() {
        let mut v = VehicleEffectsSounds::new();
        v.callbacks.callback_pd = Some(on_pd);
        v.set_callback_pdw(Some(on_pdw));
        v.set_callback_bg(Some(on_bg));
        v.set_callback_dvp(Some(on_dvp));
        v.glass_break_sound_b = "glass_break.wav".to_string();

        // Special projector for front lamps
        v.light_projectors.push(SpecialProjector {
            frame: FrameNode::new(99),
            projector: ProjectorNode {
                frame: FrameNode::new(100),
                texture_id: 1,
            },
            light: LightNode {
                frame: FrameNode::new(101),
                diffuse_power: 2.0,
            },
            texture_1: 1,
            texture_2: 2,
            texture_3: 3,
            flags: LPROJF_TEXTURE_3 | LPROJF_TEXTURE_2,
        });

        let mut lamp_frame = FrameNode::new(200);
        lamp_frame.pos = Vec3::new(-0.5, 0.5, 2.0);
        lamp_frame.world_pos = Vec3::new(0.0, 0.0, 0.2);
        v.lamps.push(VehicleLamp {
            frame: lamp_frame,
            projector: Some(ProjectorNode {
                frame: FrameNode::new(100),
                texture_id: 1,
            }),
            deform_zone: LIGHT_NO_DEFORM_ZONE,
            flags: LIGHTF_SPECIAL_PROJECTOR,
            energy: 100.0,
            projector_index: 0,
            ..VehicleLamp::default()
        });

        // Glass zone + Bumper zone
        let make_zone = |id: u32, ztype: u16, absorb: f32, max_e: f32| DeformZone {
            frame: FrameNode::new(id),
            mesh: Some(MeshObject {
                lods: vec![MeshLod {
                    vertices: vec![Vec3::new(0.0, 0.0, 0.0)],
                    fgroup0_material: Some(MaterialHandle {
                        id: 5,
                        texture_name: "orig_glass".to_string(),
                        ref_count: 1,
                    }),
                    bbox: BBox::default(),
                    bbox_updates: 0,
                }],
                ..MeshObject::default()
            }),
            zone_type: ztype,
            full_force: 10.0,
            min_force: 1.0,
            max_energy: max_e,
            break_energy: 80.0,
            energy: max_e,
            absorb_pct: absorb,
            max_deform_x: 0.5,
            max_deform_y: 0.5,
            max_deform_z: 0.5,
            ..DeformZone::default()
        };

        v.deform_zones.push(make_zone(10, DEFZONE_GLASS, 0.0, 50.0));
        v.deform_zones
            .push(make_zone(11, DEFZONE_BUMPER, 20.0, 100.0));
        assert!(v.prepare_deform_zone());

        v.wheels.push(WheelState {
            pos: Vec3::new(0.1, 0.0, 0.0),
            world_pos: Vec3::new(0.1, 0.0, 0.0),
            energy: 10.0,
            max_energy: 50.0,
            full_force: 10.0,
            min_force: 1.0,
            absorb_pct: 0.0,
            ..WheelState::default()
        });

        v.deform(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, -1.0),
            1.5,
            20.0,
            0,
            Some(Vec3::new(0.0, 0.0, 0.0)),
        );

        // Lamp broke and switched special projector texture_3 (left side x < 0).
        assert_ne!(v.lamps[0].flags & LIGHTF_BROKEN, 0);
        assert_eq!(v.light_projectors[0].projector.texture_id, 3);
        assert_eq!(v.light_projectors[0].light.diffuse_power, 1.0);

        // Glass zone broke, hid itself, and fired callback_BG + callback_PD.
        assert_eq!(v.callback_ctx.broken_glass.len(), 1);
        assert_eq!(
            v.callback_ctx.broken_glass[0].sound_name.as_deref(),
            Some("glass_break.wav")
        );
        assert!(!v.callback_ctx.detached_parts.is_empty());

        // Wheel dropped to 0 energy and fired callback_PDW.
        assert_eq!(v.wheels[0].energy, 0.0);
        assert_eq!(v.callback_ctx.detached_wheels.len(), 1);

        // DVP fired for both zones.
        assert_eq!(v.callback_ctx.deform_events.len(), 2);
        assert!(v.callback_ctx.deform_events.iter().all(|e| e.deformed));
    }

    #[test]
    fn damage_vehicle_scales_motor_power_and_stalls_at_zero() {
        let mut v = VehicleEffectsSounds::new();
        v.motor_min_force = 2.0;
        v.motor_full_force = 20.0;
        v.motor_max_energy = 100.0;
        v.motor_energy = 100.0;
        v.motor_absorb_pct = 0.0;
        v.motor_min_power_factor = 0.4;
        v.gearbox_min_force = 5.0;
        v.gearbox_full_force = 20.0;
        v.gearbox_max_energy = 100.0;
        v.gearbox_energy = 100.0;
        v.gearbox_absorb_pct = 0.0;

        v.damage_vehicle(10.0);
        assert!((v.motor_energy - 50.0).abs() < 1e-4);
        assert!((v.motor_power_factor - 0.7).abs() < 1e-4);
        assert!((v.gearbox_energy - 50.0).abs() < 1e-4);
        assert!(!v.engine_stalled);

        // Repeated call in same tick is gated by VEHDAMAGEF_MOTOR / VEHDAMAGEF_GEARBOX.
        v.damage_vehicle(30.0);
        assert!((v.motor_energy - 50.0).abs() < 1e-4);

        // Clearing per-tick flags allows lethal hit to stall engine.
        v.damage_flags = 0;
        v.damage_vehicle(30.0);
        assert_eq!(v.motor_energy, 0.0);
        assert!(v.engine_stalled);
        assert!((v.motor_power_factor - 0.4).abs() < 1e-4);
    }

    #[test]
    fn do_windows_opens_and_closes_respecting_hidden_glass_zone() {
        let mut v = VehicleEffectsSounds::new();
        v.deform_zones.push(DeformZone {
            flags: 0,
            ..DeformZone::default()
        });
        v.doors.push(DoorState {
            pos: Vec3::new(-0.8, 0.0, 0.0),
            window: Some(FrameNode::new(30)),
            window_pos: Vec3::new(-0.8, 1.0, 0.2),
            window_pos_2: Vec3::new(-0.8, 1.0, 0.5),
            window_speed: 0.5,
            window_zone: 0,
            window_moving: true,
            window_open: true,
        });
        v.seats.push(SeatState {
            door_index: Some(0),
        });

        // Partially open
        v.do_windows(0.5);
        assert!(v.doors[0].window_moving);
        assert!((v.doors[0].window_pos_2.y - 0.75).abs() < 1e-5);
        assert!((v.doors[0].window_pos_2.x - (-0.85)).abs() < 1e-5);

        // Fully open -> stops moving and hides window frame
        v.do_windows(1.0);
        assert!(!v.doors[0].window_moving);
        assert!(!v.doors[0].window.as_ref().unwrap().on);
        assert!((v.doors[0].window_pos_2.y - 0.5).abs() < 1e-5);

        // Close window back up
        v.doors[0].window_open = false;
        v.doors[0].window_moving = true;
        v.do_windows(2.0);
        assert!(!v.doors[0].window_moving);
        assert!(v.doors[0].window.as_ref().unwrap().on);
        assert_eq!(v.doors[0].window_pos_2.y, 1.0);
        assert_eq!(v.doors[0].window_pos_2.x, -0.8);
    }

    #[test]
    fn do_lights_updates_blink_flash_auto_flags_and_all_lamp_types() {
        let mut v = VehicleEffectsSounds::new();
        v.lights = VLIGHT_LIGHT
            | VLIGHT_REVERSE_AUTO
            | VLIGHT_BRAKE_AUTO
            | VLIGHT_INDICATOR_AUTO
            | VLIGHT_MAIN
            | VLIGHT_PROJECTOR_MAIN
            | VLIGHT_PROJECTOR_INDICATOR;
        v.gear = -1;
        v.brake_value = 0.8;
        v.steer = 0.5;
        v.indicator_steer_min = 0.2;
        v.flash_period = 0.1;
        v.blink_off_time = 0.1;

        let make_lamp = |t: u16| VehicleLamp {
            frame: FrameNode::new(u32::from(t)),
            billboard: Some(FrameNode::new(100 + u32::from(t))),
            projector: Some(ProjectorNode {
                frame: FrameNode::new(200 + u32::from(t)),
                texture_id: 1,
            }),
            projector_light: Some(LightNode {
                frame: FrameNode::new(300 + u32::from(t)),
                diffuse_power: 1.0,
            }),
            lamp_type: t,
            ..VehicleLamp::default()
        };
        for t in 1..=9 {
            v.lamps.push(make_lamp(t));
        }

        v.do_lights(0.2);
        assert_ne!(v.lights & VLIGHT_FLASH, 0);
        assert_ne!(v.lights & VLIGHT_LIGHT_L, 0);
        assert_eq!(v.lights & VLIGHT_LIGHT_R, 0);
        assert_ne!(v.lights & VLIGHT_BLINK, 0);
        assert_ne!(v.lights & VLIGHT_REVERSE, 0);
        assert_ne!(v.lights & VLIGHT_BRAKE, 0);
        assert_ne!(v.lights & VLIGHT_INDICATOR_R, 0);

        // Indicator R, Back Indicator L (via brake), Back Indicator R (via indicator+blink),
        // Light L, Rear (via MAIN), Brake, Reverse should all have billboards on.
        assert!(!v.lamps[0].billboard.as_ref().unwrap().on); // INDICATOR_L
        assert!(v.lamps[1].billboard.as_ref().unwrap().on); // INDICATOR_R
        assert!(v.lamps[2].billboard.as_ref().unwrap().on); // BACK_INDICATOR_L (brake fallback)
        assert!(v.lamps[3].billboard.as_ref().unwrap().on); // BACK_INDICATOR_R
        assert!(v.lamps[4].billboard.as_ref().unwrap().on); // LIGHT_L
        assert!(!v.lamps[5].billboard.as_ref().unwrap().on); // LIGHT_R
        assert!(v.lamps[6].billboard.as_ref().unwrap().on); // REAR
        assert!(v.lamps[7].billboard.as_ref().unwrap().on); // BRAKE
        assert!(v.lamps[8].billboard.as_ref().unwrap().on); // REVERSE
    }

    #[test]
    fn particle_updaters_emit_and_restore_emitor_colors() {
        let mut v = make_basic_vehicle();
        v.lightness = 0.5;
        v.velocity = Vec3::new(0.0, 0.0, 10.0);
        v.speed = 10.0;
        v.engine_on = true;
        v.motor_energy = 10.0;
        v.smoke_energy = 50.0;
        v.heavy_smoke_energy = 20.0;
        v.smoke_particle = 1;
        v.heavy_smoke_particle = 2;
        v.exhaust_particle = 3;
        v.exhausts.push(ExhaustPipe {
            pos: Vec3::new(0.0, 0.2, -2.0),
            dir: Vec3::new(0.0, 0.0, 1.0),
        });

        let make_part = |emit_time: u32| VehicleParticle {
            emitor: Some(ParticleEmitor {
                emit_time,
                color: Vec3::new(1.0, 0.8, 0.6),
                color_end: Vec3::new(0.4, 0.4, 0.4),
                ..ParticleEmitor::default()
            }),
            velocity: Vec3::new(0.0, 1.0, 0.0),
            velocity_end: Vec3::new(0.0, 0.5, 0.0),
        };
        v.particles = vec![
            VehicleParticle::default(),
            make_part(50),
            make_part(50),
            make_part(50),
        ];

        // Motor smoke switches to heavy_smoke_particle (index 2) when motor_energy < 20.
        assert!(!v.update_motor_particles(100));
        let em2 = v.particles[2].emitor.as_ref().unwrap();
        assert_eq!(em2.last_tick.unwrap().max_particles, 2);
        assert_eq!(em2.last_tick.unwrap().color, Vec3::new(0.5, 0.4, 0.3));
        assert_eq!(em2.color, Vec3::new(1.0, 0.8, 0.6)); // restored

        // Wheel particles (skidding uses wheel_particle=1, fast rolling uses wheel_fast_particle=2)
        v.wheels.push(WheelState {
            flags: WHEELF_COLLISION | WHEELF_LOCKED,
            material: 0,
            ground_velocity: Vec3::new(0.0, 0.0, 4.0),
            contact_pos: Vec3::new(1.0, 0.0, 1.0),
            ..WheelState::default()
        });
        v.update_wheel_particles(100);
        assert_eq!(
            v.particles[1]
                .emitor
                .as_ref()
                .unwrap()
                .last_tick
                .unwrap()
                .max_particles,
            2
        );

        // Exhaust particles
        v.update_exhaust_particles(100);
        assert_eq!(
            v.particles[3]
                .emitor
                .as_ref()
                .unwrap()
                .last_tick
                .unwrap()
                .max_particles,
            2
        );

        // Body particles (uses abs(body_particle) = 3)
        assert!(v.update_body_particles(150, Vec3::new(0.0, 1.0, 0.0), 0));
        assert_eq!(
            v.particles[3]
                .emitor
                .as_ref()
                .unwrap()
                .last_tick
                .unwrap()
                .max_particles,
            3
        );
        assert!(!v.update_body_particles(10, Vec3::new(0.0, 1.0, 0.0), 0));
    }

    #[test]
    fn engine_snd_and_engine_freq_and_motor_sound_off_lifecycle() {
        let mut v = VehicleEffectsSounds::new();
        let mut start_snd = SoundChannel::new("start.wav");
        start_snd.play_time = 1000;
        v.engine_switch_snd_b[0] = Some(start_snd);
        v.engine_switch_snd_b[1] = Some(SoundChannel::new("stop.wav"));
        v.engine_snd_1_b[0] = Some(SoundChannel::new("eng1.wav"));
        v.idle_snd_b = Some(SoundChannel::new("idle.wav"));
        v.curves_b[0].rev_a_min[0] = 10.0;
        v.curves_b[0].rev_a_max[0] = 60.0;
        v.curves_b[0].rev_b_min[0] = 20.0;
        v.curves_b[0].rev_b_max[0] = 50.0;
        v.curves_b[0].pitch_min[0] = 0.8;
        v.curves_b[0].pitch_max[0] = 1.8;
        v.curves_b[0].vol_min[0] = 0.5;
        v.curves_b[0].vol_max[0] = 1.0;

        // First call starts cranking; since play_time - curr_time > 300, engine not yet on.
        v.engine_snd(true);
        assert!(v.engine_starting);
        assert!(!v.engine_on);
        assert!(v.engine_switch_snd_b[0].as_ref().unwrap().is_playing());

        // Advance past tail threshold -> engine turns on.
        v.engine_switch_snd_b[0].as_mut().unwrap().curr_time = 800;
        v.engine_snd(true);
        assert!(v.engine_on);

        // EngineFreq ramps start_timer and modulates engine_snd_1_b[0] + idle_snd_b.
        v.rotations = 20.0;
        v.engine_freq(0.3);
        let eng = v.engine_snd_1_b[0].as_ref().unwrap();
        assert!(eng.is_playing());
        assert!((eng.frequency - 1.0).abs() < 1e-4);
        assert!(v.idle_snd_b.as_ref().unwrap().is_playing());

        // MotorSoundOff immediately silences motor/idle channels.
        v.motor_sound_off();
        assert!(!v.engine_snd_1_b[0].as_ref().unwrap().is_playing());
        assert!(!v.idle_snd_b.as_ref().unwrap().is_playing());

        // EngineSnd(false) triggers shutdown switch sound and clears flags.
        v.engine_snd(false);
        assert!(!v.engine_on);
        assert!(!v.engine_starting);
        assert!(v.engine_switch_snd_b[1].as_ref().unwrap().is_playing());
    }

    #[test]
    fn environmental_puncture_skid_and_aux_sounds() {
        let mut v = make_basic_vehicle();
        v.environment_snd_b = Some(SoundChannel::new("env.wav"));
        v.puncture_snd_b = Some(SoundChannel::new("punc.wav"));
        v.skid_snd_b = Some(SoundChannel::new("skid.wav"));
        v.handbrake_snd_b = Some(SoundChannel::new("hb.wav"));
        v.engine_nfs_snd_b = Some(SoundChannel::new("nfs.wav"));
        v.horn_snd_b = Some(SoundChannel::new("horn.wav"));
        v.siren_snd_b = Some(SoundChannel::new("siren.wav"));
        v.tyre_break_snd_b = Some(SoundChannel::new("tyre.wav"));
        v.wheel_snd_b = Some(SoundChannel::new("wheel.wav"));
        v.door_open_snd_b = Some(SoundChannel::new("door_o.wav"));
        v.door_close_snd_b = Some(SoundChannel::new("door_c.wav"));

        v.velocity = Vec3::new(0.0, 0.0, 12.5);
        v.speed = 12.5;
        v.environmental_snd();
        let env = v.environment_snd_b.as_ref().unwrap();
        assert!(env.is_playing());
        assert!((env.volume - 0.5).abs() < 1e-4);

        v.crash_tyre_snd(true);
        assert!(v.puncture_snd_b.as_ref().unwrap().is_playing());
        v.crash_tyre_snd(false);
        assert!(!v.puncture_snd_b.as_ref().unwrap().is_playing());

        v.wheels.push(WheelState {
            flags: WHEELF_COLLISION | WHEELF_LOCKED,
            material: 0,
            pos: Vec3::new(0.8, 0.0, 1.2),
            ground_velocity: Vec3::new(0.0, 0.0, 5.0),
            ..WheelState::default()
        });
        v.skid_snd(0.5);
        assert!(v.skid_snd_b.as_ref().unwrap().is_playing());
        assert!((v.skid_volume - 1.0).abs() < 1e-4);

        v.hand_brake();
        assert!(v.handbrake_snd_b.as_ref().unwrap().is_playing());
        assert!(v.handbrake_snd_played);

        v.engine_snd_nfs();
        assert!(v.engine_nfs_snd_b.as_ref().unwrap().is_playing());

        v.horn_snd(true);
        assert!(v.horn_snd_b.as_ref().unwrap().is_playing());
        v.horn_snd(false);
        assert!(!v.horn_snd_b.as_ref().unwrap().is_playing());

        v.siren_snd(true);
        assert!(v.siren_snd_b.as_ref().unwrap().is_playing());
        v.siren_snd(false);
        assert!(!v.siren_snd_b.as_ref().unwrap().is_playing());

        v.tyre_break_snd(0);
        let tb = v.tyre_break_snd_b.as_ref().unwrap();
        assert!(tb.is_playing());
        assert_eq!(tb.pos, Vec3::new(0.8, 0.0, 1.2));

        v.wheel_snd();
        assert!(v.wheel_snd_b.as_ref().unwrap().is_playing());

        v.doors.push(DoorState {
            pos: Vec3::new(-0.9, 0.5, 0.1),
            ..DoorState::default()
        });
        v.seats.push(SeatState {
            door_index: Some(0),
        });
        v.door_snd(0, true);
        assert!(v.door_open_snd_b.as_ref().unwrap().is_playing());
        assert_eq!(
            v.door_open_snd_b.as_ref().unwrap().pos,
            Vec3::new(-0.9, 0.5, 0.1)
        );
        v.door_snd(0, false);
        assert!(v.door_close_snd_b.as_ref().unwrap().is_playing());
    }

    #[test]
    fn crash_snd_respects_force_tiers_airborne_muting_and_replay_cooldown() {
        let mut v = VehicleEffectsSounds::new();
        v.crash_forces_b = [2.0, 6.0, 12.0, 20.0];
        v.crash_airborne_b = [0, 1, 0, 0];
        v.crash_snd_1_b[1] = Some(SoundChannel::new("c1_1.wav"));
        v.crash_snd_2_b[1] = Some(SoundChannel::new("c2_1.wav"));

        // Muted airborne level 1 does not play.
        v.crash_snd(8.0, true);
        assert!(!v.crash_snd_1_b[1].as_ref().unwrap().is_playing());
        assert!(!v.crash_snd_2_b[1].as_ref().unwrap().is_playing());

        // Unmuted plays one of the pair.
        v.crash_snd(8.0, false);
        let p1 = v.crash_snd_1_b[1].as_ref().unwrap().is_playing();
        let p2 = v.crash_snd_2_b[1].as_ref().unwrap().is_playing();
        assert!(p1 ^ p2);

        // While the playing one has curr_time < 800ms, the other cannot start.
        v.crash_snd(8.0, false);
        let p1_after = v.crash_snd_1_b[1].as_ref().unwrap().is_playing();
        let p2_after = v.crash_snd_2_b[1].as_ref().unwrap().is_playing();
        assert!(p1_after ^ p2_after);
    }

    #[test]
    fn sound_init_creates_reopens_skips_same_name_and_releases_on_empty() {
        fn reject_missing(name: &str, _flags: u32) -> bool {
            name != "MISSING.WAV"
        }

        let mut v = VehicleEffectsSounds::new();
        v.smoke_pos = Vec3::new(0.0, 0.7, 1.5);
        v.sound_open_hook = Some(reject_missing);

        // Point sound at smoke position
        v.sound_init(
            "ENGINE.WAV",
            SoundSlot::IdleB,
            I3DLOAD_SOUND_FREQUENCY,
            4.0,
            50.0,
            0.3,
            0.2,
            true,
            true,
        );
        let snd = v.sound_slot(SoundSlot::IdleB).unwrap();
        assert_eq!(snd.file_name, "ENGINE.WAV");
        assert_eq!(snd.sound_type, SoundType::Point);
        assert_eq!(snd.cone_in, VEHSND_FULL_CONE);
        assert_eq!(snd.near_range, 4.0);
        assert_eq!(snd.far_range, 50.0);
        assert_eq!(snd.pos, v.smoke_pos);
        assert!(snd.looped);
        assert_eq!(snd.update_count, 1);

        // Re-initializing with identical name is a no-op.
        v.sound_init(
            "ENGINE.WAV",
            SoundSlot::IdleB,
            I3DLOAD_SOUND_FREQUENCY,
            4.0,
            50.0,
            0.3,
            0.2,
            true,
            true,
        );
        assert_eq!(v.sound_slot(SoundSlot::IdleB).unwrap().update_count, 1);

        // Ambient sound switches type and links to primary sector.
        v.sound_init(
            "AMBIENT.WAV",
            SoundSlot::IdleB,
            VEHSND_AMBIENT,
            4.0,
            50.0,
            0.3,
            0.2,
            false,
            false,
        );
        let snd = v.sound_slot(SoundSlot::IdleB).unwrap();
        assert_eq!(snd.sound_type, SoundType::Ambient);
        assert_eq!(snd.parent_frame, Some(v.primary_sector_id));

        // Failing open releases existing sound.
        v.sound_init(
            "MISSING.WAV",
            SoundSlot::IdleB,
            0,
            4.0,
            50.0,
            0.3,
            0.2,
            false,
            false,
        );
        assert!(v.sound_slot(SoundSlot::IdleB).is_none());

        // Empty name releases sound cleanly.
        v.sound_init(
            "HORN.WAV",
            SoundSlot::HornB,
            0,
            4.0,
            50.0,
            0.3,
            0.2,
            true,
            false,
        );
        assert!(v.sound_slot(SoundSlot::HornB).is_some());
        v.sound_init("", SoundSlot::HornB, 0, 4.0, 50.0, 0.3, 0.2, false, false);
        assert!(v.sound_slot(SoundSlot::HornB).is_none());
    }

    #[test]
    fn non_finite_and_zero_denominator_inputs_do_not_panic_or_produce_nan() {
        let mut v = make_basic_vehicle();
        v.motor_full_force = 0.0;
        v.motor_max_energy = 0.0;
        v.gearbox_full_force = 0.0;
        v.damage_vehicle(f32::NAN);
        v.damage_vehicle(10.0);
        assert!(v.motor_energy.is_finite());
        assert!(v.motor_power_factor.is_finite());
        assert!(v.gearbox_energy.is_finite());

        v.deform(
            Vec3::new(f32::NAN, 0.0, 0.0),
            Vec3::ZERO,
            1.0,
            10.0,
            0,
            None,
        );
        v.do_windows(f32::INFINITY);
        v.do_lights(f32::NAN);
        v.engine_on = true;
        v.max_rotations = v.min_rotations;
        v.engine_freq(f32::NAN);
        v.engine_freq(0.1);
        v.skid_snd(f32::NAN);
        v.crash_snd(f32::NAN, false);
    }
}
