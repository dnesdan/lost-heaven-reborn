#![forbid(unsafe_code)]
//! C_Vehicle Part A (Core/Physics) -- ported from mafia-re `game/vehicles/C_Vehicle.cpp`.
//!
//! Self-contained behavioral port of the 35 assigned `C_Vehicle` lifecycle, projector,
//! reset, tyre-table, force/collision, moment, encoding, deform-zone lookup, door config,
//! transform update, body-collision track, sector lighting, state serialization, and
//! callback registration methods.

use std::collections::BTreeSet;
use std::ops::{Add, Neg, Sub};

/// PI constant matching LS3DF `I3D_math.h` (`#define PI 3.1415927f`).
pub const PI: f32 = std::f32::consts::PI;
/// Exact `6.283185f` constant from `C_Vehicle.cpp` (one ULP below `f32::consts::TAU`).
const VEHICLE_TAU: f32 = f32::from_bits(0x40c9_0fda);
/// Zero-epsilon matching LS3DF `MRG_ZERO`.
pub const MRG_ZERO: f32 = 1.0e-8;

/// Saved vehicle state format version (`VEHICLE_STATE_VERSION`).
pub const VEHICLE_STATE_VERSION: i32 = 9;
/// Packed header size of `S_VEHICLE_STATE` (`0x171` = 369 bytes).
pub const VEHICLE_STATE_HEADER_SIZE: usize = 369;
/// Packed size of `S_VEHICLE_STATE_LAMP` (12 bytes).
pub const VEHICLE_STATE_LAMP_SIZE: usize = 12;
/// Packed size of `S_VEHICLE_STATE_ZONE` (18 bytes).
pub const VEHICLE_STATE_ZONE_SIZE: usize = 18;
/// Packed size of `S_VEHICLE_STATE_SEAT` (18 bytes).
pub const VEHICLE_STATE_SEAT_SIZE: usize = 18;
/// Packed size of `S_VEHICLE_STATE_WHEEL` (100 bytes).
pub const VEHICLE_STATE_WHEEL_SIZE: usize = 100;

/// Sane upper caps for untrusted deserialized vehicle state buffers.
const MAX_STATE_LAMPS: usize = 4096;
const MAX_STATE_ZONES: usize = 4096;
const MAX_STATE_SEATS: usize = 256;
const MAX_STATE_WHEELS: usize = 256;
const MAX_STATE_ZONE_DELTAS: usize = 65_536;
const MAX_PARENT_WALK_DEPTH: usize = 256;

// --- Wheel flags (`WHEELF_*`) ---
pub const WHEELF_STEERED: u32 = 0x1;
pub const WHEELF_DRIVE: u32 = 0x2;
pub const WHEELF_HANDBRAKE: u32 = 0x4;
pub const WHEELF_COLLISION: u32 = 0x8;
pub const WHEELF_SKIDDING: u32 = 0x10;
pub const WHEELF_LOCKED: u32 = 0x20;
pub const WHEELF_BOTTOMED: u32 = 0x40;
pub const WHEELF_SPINNING: u32 = 0x80;
pub const WHEELF_HARD_SLIP: u32 = 0x100;
pub const WHEELF_STRIP: u32 = 0x200;
pub const WHEELF_ROLLING_FORWARD: u32 = 0x10000;
pub const WHEELF_RECORDED_SKID: u32 = 0x0100_0000;
pub const WHEELF_DAMAGED: u32 = 0x1000_0000;
pub const WHEELF_RESTING: u32 = 0x2000_0000;
pub const WHEELF_DROPPED_OUT: u32 = 0x4000_0000;
pub const WHEELF_PUNCTURED: u32 = 0x8000_0000;

// --- Door flags (`DOORF_*`) ---
pub const DOORF_MOVING: u16 = 2;
pub const DOORF_I: u16 = 4;
pub const DOORF_BACK: u16 = 8;

// --- Vehicle flags (`VEHF_*`) ---
pub const VEHF_AWAKE: u32 = 0x1;
pub const VEHF_AT_REST: u32 = 0x2;
pub const VEHF_GEAR_HOLD: u32 = 0x4;
pub const VEHF_UNSTABLE: u32 = 0x8;
pub const VEHF_AUTO_BRAKE: u32 = 0x0100_0000;
pub const VEHF_ON_BRIDGE: u32 = 0x0200_0000;
pub const VEHF_LOCKED: u32 = 0x1000_0000;

// --- Gear flags (`GEARF_*`) ---
pub const GEARF_ENGAGING: i32 = 0x1;
pub const GEARF_DISENGAGING: i32 = 0x2;
pub const GEARF_SLIPPING: i32 = 0x4;
pub const GEARF_SLIP_HOLD: i32 = 0x8;
pub const GEARF_IDLE: i32 = 0x10;
pub const GEARF_CLUTCH_ON: i32 = 0x20;

// --- Detail flags (`VEHDETAIL_*`) ---
pub const VEHDETAIL_AXLES: i32 = 0x1;
pub const VEHDETAIL_STEERING_WHEEL: i32 = 0x2;
pub const VEHDETAIL_ROTATION_WHEELS: i32 = 0x4;
pub const VEHDETAIL_DOWNFORCE: i32 = 0x8;
pub const VEHDETAIL_BODY_COLLS: i32 = 0x10;
pub const VEHDETAIL_PLAYER: i32 = 0x20;
pub const VEHDETAIL_SLAIF: i32 = 0x40;
pub const VEHDETAIL_LIGHTS: i32 = 0x80;
pub const VEHDETAIL_PROJECTORS: i32 = 0x100;
pub const VEHDETAIL_PARTICLES: i32 = 0x200;
pub const VEHDETAIL_BODY_COLLS_EACH_STEP: i32 = 0x400;
pub const VEHDETAIL_WHEEL_RAYS: i32 = 0x800;
pub const VEHDETAIL_PROJECTOR_LIGHTS: i32 = 0x1000;
pub const VEHDETAIL_DAMAGE: i32 = 0x4000;
pub const VEHDETAIL_DEFORM: i32 = 0x8000;
pub const VEHDETAIL_ALL: i32 = 0xdfff;

// --- Init / control / deactivate flags ---
pub const VEHINITF_NO_SLAIFS: i32 = 0x1;
pub const VEHINITF_NO_RUNNING_GEAR: i32 = 0x2;
pub const INITCARF_FORCE: u32 = 0x1;
pub const INITCARF_SOUNDS: u32 = 0x2;
pub const VEHCONTROL_NORMAL: i32 = 0;
pub const VEHCONTROL_TRACKS: i32 = 1;
pub const VEHCONTROL_FIXED_STEERING: i32 = 2;
pub const VEHDEACT_UNLINK: u32 = 0x1;
pub const VEHDEACT_SLAIFS_OFF: u32 = 0x2;

// --- Strip kind flags (`STRIPKIND_*`) ---
pub const STRIPF_DYNAMIC: i16 = 1;
pub const STRIPF_FRONT: i16 = 2;
pub const STRIPF_BACK: i16 = 4;
pub const STRIPKIND_MIDDLE: i16 = STRIPF_DYNAMIC;
pub const STRIPKIND_FRONT: i16 = STRIPF_DYNAMIC | STRIPF_FRONT;
pub const STRIPKIND_BACK: i16 = STRIPF_DYNAMIC | STRIPF_BACK;

// --- Light types & flags (`LIGHTTYPE_*`, `LIGHTF_*`, `LPROJF_*`) ---
pub const LIGHTTYPE_INDICATOR_L: u16 = 1;
pub const LIGHTTYPE_INDICATOR_R: u16 = 2;
pub const LIGHTTYPE_BACK_INDICATOR_L: u16 = 3;
pub const LIGHTTYPE_BACK_INDICATOR_R: u16 = 4;
pub const LIGHTTYPE_LIGHT_L: u16 = 5;
pub const LIGHTTYPE_LIGHT_R: u16 = 6;
pub const LIGHTTYPE_REAR: u16 = 7;
pub const LIGHTTYPE_BRAKE: u16 = 8;
pub const LIGHTTYPE_REVERSE: u16 = 9;

pub const LIGHTF_BROKEN: u32 = 0x1;
pub const LIGHTF_SPECIAL_PROJECTOR: u32 = 0x8000_0000;
pub const LIGHT_NO_DEFORM_ZONE: u16 = 0x8000;

pub const LPROJF_TEXTURE_3: u16 = 0x1;
pub const LPROJF_TEXTURE_2: u16 = 0x2;
pub const LPROJF_PLACED: u16 = 0x80;

// --- Projector / Light driver constants ---
pub const PROJECTOR_MODE_ADD_FADE: u32 = 2;
pub const I3DLIGHT_SPOT: u32 = 2;
pub const I3DLIGHTMODE_VERTEX: u32 = 0x1;
pub const I3DLIGHTMODE_DYNAMIC_LM: u32 = 0x4;

// --- Deform zone types & flags (`DEFZONE_*`, `DEFZONEF_*`, `VEHDAMAGEF_*`) ---
pub const DEFZONE_BODY: u16 = 1;
pub const DEFZONE_BUMPER: u16 = 2;
pub const DEFZONE_GLASS: u16 = 3;
pub const DEFZONE_MIRROR: u16 = 4;
pub const DEFZONE_LIGHT: u16 = 5;
pub const DEFZONE_WING: u16 = 6;
pub const DEFZONE_SPZ: u16 = 7;
pub const DEFZONE_DOOR: u16 = 8;
pub const DEFZONE_ROOF: u16 = 9;

pub const DEFZONEF_HIDDEN: u16 = 1;
pub const DEFZONEF_DAMAGED: u16 = 2;
pub const VEHDAMAGEF_DEFORMED: i32 = 1;
pub const VEHDAMAGEF_PARTS: i32 = 2;
pub const VEHDAMAGEF_MOTOR: i32 = 4;
pub const VEHDAMAGEF_GEARBOX: i32 = 8;

/// Frame handle inside `VehicleRuntime`'s scene graph.
pub type FrameId = usize;
/// Texture handle created by the texture loader.
pub type TextureId = u32;
/// Sector handle for light/sound sector lists.
pub type SectorId = u32;

// --- Callback types matching `C_Vehicle.h` (`VEH_CALLBACK_*`) ---
pub type VehCallbackAci = fn(
    context: u64,
    pos: Vector3,
    dir: Vector3,
    out_v1: &mut Vector3,
    out_v2: &mut Vector3,
    out_f1: &mut f32,
    out_v3: &mut Vector3,
    out_f2: &mut f32,
    out_flag: &mut bool,
) -> bool;

pub type VehCallbackCc =
    fn(context: u64, other_id: u64, v1: Vector3, v2: Vector3, v3: Vector3, f: f32);

pub type VehCallbackCc1 = fn(context: u64, other_id: u64, v1: Vector3, v2: Vector3, v3: Vector3);

pub type VehCallbackAf = fn(context: u64, other_id: u64, flag: &mut bool) -> bool;

pub type VehCallbackWc = fn(
    context: u64,
    impuls: Vector3,
    impuls2: Vector3,
    pos: Vector3,
    radius: f32,
    velocity: Vector3,
    other_id: Option<u64>,
    extra_id: Option<u64>,
    body_hit: bool,
);

pub type VehCallbackPd = fn(context: u64, index: i32, pos: Vector3, dir: Option<Vector3>) -> bool;

pub type VehCallbackWu = fn(context: u64);
pub type VehCallbackVr = fn(context: u64);

/// 3D vector matching LS3DF `S_vector`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vector3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vector3 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn zero(&mut self) {
        self.x = 0.0;
        self.y = 0.0;
        self.z = 0.0;
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    pub fn sanitized(self) -> Self {
        Self {
            x: if self.x.is_finite() { self.x } else { 0.0 },
            y: if self.y.is_finite() { self.y } else { 0.0 },
            z: if self.z.is_finite() { self.z } else { 0.0 },
        }
    }

    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    pub fn mul_comp(self, rhs: Self) -> Self {
        Self::new(self.x * rhs.x, self.y * rhs.y, self.z * rhs.z)
    }

    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    pub fn cross(self, rhs: Self) -> Self {
        Self::new(
            self.y * rhs.z - self.z * rhs.y,
            self.z * rhs.x - self.x * rhs.z,
            self.x * rhs.y - self.y * rhs.x,
        )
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

    /// LS3DF `S_vector::Normalize`: a near-zero vector becomes a unit axis vector.
    pub fn normalize(&mut self) {
        let sq = self.square();
        if !sq.is_finite() {
            self.x = 0.0;
            self.y = 1.0;
            self.z = 0.0;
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

    pub fn normalized(mut self) -> Self {
        self.normalize();
        self
    }

    /// LS3DF `S_vector::AngleTo`.
    pub fn angle_to(self, other: Self) -> f32 {
        let f = self.magnitude() * other.magnitude();
        if !f.is_finite() || f < MRG_ZERO {
            return 0.0;
        }
        let cos_val = (self.dot(other) / f).clamp(-1.0, 1.0);
        if !cos_val.is_finite() {
            return 0.0;
        }
        cos_val.acos()
    }

    /// Row-vector * affine 4x4 matrix (`S_vector::operator*(const S_matrix &)`).
    pub fn transform(self, m: &Matrix4) -> Self {
        Self::new(
            self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0] + m.m[3][0],
            self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1] + m.m[3][1],
            self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2] + m.m[3][2],
        )
    }

    /// Row-vector * upper 3x3 rotation part (`S_vector::RotateByMatrix`).
    pub fn rotate_by_matrix(self, m: &Matrix4) -> Self {
        Self::new(
            self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0],
            self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1],
            self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2],
        )
    }
}

impl Add for Vector3 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Sub for Vector3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl Neg for Vector3 {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

/// Quaternion matching LS3DF `S_quat` (`s` scalar first, then vector `v`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub s: f32,
    pub v: Vector3,
}

impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat {
    pub const IDENTITY: Self = Self {
        s: 1.0,
        v: Vector3::ZERO,
    };

    pub const fn new(s: f32, x: f32, y: f32, z: f32) -> Self {
        Self {
            s,
            v: Vector3::new(x, y, z),
        }
    }

    /// LS3DF `S_quat::Make(axis, angle)`.
    pub fn from_axis_angle(axis: Vector3, angle: f32) -> Self {
        if !angle.is_finite() || !axis.is_finite() {
            return Self::IDENTITY;
        }
        let half = angle * 0.5;
        let s = half.cos();
        let v = axis.scale(half.sin());
        let sq = v.square() + s * s;
        if (sq - 1.0).abs() < MRG_ZERO {
            return Self { s, v };
        }
        if sq < MRG_ZERO {
            return Self::IDENTITY;
        }
        let inv = 1.0 / sq.sqrt();
        Self {
            s: s * inv,
            v: v.scale(inv),
        }
    }

    /// LS3DF `S_quat::RotationMatrix` (`I3d_math.cpp`).
    pub fn rotation_matrix(self) -> Matrix4 {
        if !self.s.is_finite() || !self.v.is_finite() || self.s.abs() >= 1.0 {
            return Matrix4::IDENTITY;
        }
        let x2 = self.v.x + self.v.x;
        let y2 = self.v.y + self.v.y;
        let z2 = self.v.z + self.v.z;
        let xx = self.v.x * x2;
        let xy = self.v.x * y2;
        let xz = self.v.x * z2;
        let yy = self.v.y * y2;
        let yz = self.v.y * z2;
        let zz = self.v.z * z2;
        let wx = self.s * x2;
        let wy = self.s * y2;
        let wz = self.s * z2;
        Matrix4 {
            m: [
                [1.0 - (yy + zz), xy - wz, xz + wy, 0.0],
                [xy + wz, 1.0 - (xx + zz), yz - wx, 0.0],
                [xz - wy, yz + wx, 1.0 - (xx + yy), 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    /// Constructs a quaternion from orthonormal basis rows `(right, up, dir)`.
    pub fn from_basis(right: Vector3, up: Vector3, dir: Vector3) -> Self {
        // Transpose matches LS3DF's row-vector convention in `RotationMatrix()`.
        let m00 = right.x;
        let m01 = right.y;
        let m02 = right.z;
        let m10 = up.x;
        let m11 = up.y;
        let m12 = up.z;
        let m20 = dir.x;
        let m21 = dir.y;
        let m22 = dir.z;
        let trace = m00 + m11 + m22;
        let (s, x, y, z) = if trace > 0.0 {
            let r = (trace + 1.0).sqrt();
            let s = 0.5 * r;
            let inv = 0.5 / r;
            (s, (m21 - m12) * inv, (m02 - m20) * inv, (m10 - m01) * inv)
        } else if m00 >= m11 && m00 >= m22 {
            let r = (1.0 + m00 - m11 - m22).max(MRG_ZERO).sqrt();
            let x = 0.5 * r;
            let inv = 0.5 / r;
            ((m21 - m12) * inv, x, (m01 + m10) * inv, (m02 + m20) * inv)
        } else if m11 >= m22 {
            let r = (1.0 + m11 - m00 - m22).max(MRG_ZERO).sqrt();
            let y = 0.5 * r;
            let inv = 0.5 / r;
            ((m02 - m20) * inv, (m01 + m10) * inv, y, (m12 + m21) * inv)
        } else {
            let r = (1.0 + m22 - m00 - m11).max(MRG_ZERO).sqrt();
            let z = 0.5 * r;
            let inv = 0.5 / r;
            ((m10 - m01) * inv, (m02 + m20) * inv, (m12 + m21) * inv, z)
        };
        let sq = s * s + x * x + y * y + z * z;
        if !sq.is_finite() || sq < MRG_ZERO {
            Self::IDENTITY
        } else {
            let inv = 1.0 / sq.sqrt();
            Self::new(s * inv, x * inv, y * inv, z * inv)
        }
    }
}

/// Row-major 4x4 affine matrix matching LS3DF `S_matrix` (rows are right, up, dir, translation).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix4 {
    pub m: [[f32; 4]; 4],
}

impl Default for Matrix4 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Matrix4 {
    pub const IDENTITY: Self = Self {
        m: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };

    pub fn row(&self, r: usize) -> Vector3 {
        let idx = r.min(3);
        Vector3::new(self.m[idx][0], self.m[idx][1], self.m[idx][2])
    }

    pub fn set_row(&mut self, r: usize, v: Vector3) {
        if r < 4 {
            self.m[r][0] = v.x;
            self.m[r][1] = v.y;
            self.m[r][2] = v.z;
        }
    }

    pub fn without_translation(mut self) -> Self {
        self.m[3][0] = 0.0;
        self.m[3][1] = 0.0;
        self.m[3][2] = 0.0;
        self
    }

    /// Affine matrix multiplication `self * rhs`.
    pub fn mul_affine(&self, rhs: &Self) -> Self {
        let mut out = Self::IDENTITY;
        for r in 0..3 {
            for c in 0..3 {
                out.m[r][c] = self.m[r][0] * rhs.m[0][c]
                    + self.m[r][1] * rhs.m[1][c]
                    + self.m[r][2] * rhs.m[2][c];
            }
            out.m[r][3] = 0.0;
        }
        for c in 0..3 {
            out.m[3][c] = self.m[3][0] * rhs.m[0][c]
                + self.m[3][1] * rhs.m[1][c]
                + self.m[3][2] * rhs.m[2][c]
                + rhs.m[3][c];
        }
        out.m[3][3] = 1.0;
        out
    }

    /// LS3DF `S_matrix::Inverse`: affine inverse; singular matrix yields identity and `false`.
    pub fn inverse(&self) -> (Self, bool) {
        let mut out = Self::IDENTITY;
        let c00 = self.m[1][1] * self.m[2][2] - self.m[2][1] * self.m[1][2];
        let c10 = self.m[2][2] * self.m[1][0] - self.m[2][0] * self.m[1][2];
        let c20 = self.m[2][1] * self.m[1][0] - self.m[1][1] * self.m[2][0];
        let det = self.m[0][0] * c00 - c10 * self.m[0][1] + c20 * self.m[0][2];
        if !det.is_finite() || det.abs() < MRG_ZERO {
            return (Self::IDENTITY, false);
        }
        let inv_det = 1.0 / det;
        out.m[0][0] = inv_det * c00;
        out.m[0][1] = -(self.m[2][2] * self.m[0][1] - self.m[2][1] * self.m[0][2]) * inv_det;
        out.m[0][2] = (self.m[1][2] * self.m[0][1] - self.m[0][2] * self.m[1][1]) * inv_det;
        out.m[0][3] = 0.0;
        out.m[1][0] = -inv_det * c10;
        out.m[1][1] = (self.m[0][0] * self.m[2][2] - self.m[0][2] * self.m[2][0]) * inv_det;
        out.m[1][2] = -(self.m[0][0] * self.m[1][2] - self.m[0][2] * self.m[1][0]) * inv_det;
        out.m[1][3] = 0.0;
        out.m[2][0] = inv_det * c20;
        out.m[2][1] = -(self.m[2][1] * self.m[0][0] - self.m[2][0] * self.m[0][1]) * inv_det;
        out.m[2][2] = (self.m[1][1] * self.m[0][0] - self.m[1][0] * self.m[0][1]) * inv_det;
        out.m[2][3] = 0.0;
        out.m[3][0] =
            -(self.m[3][0] * out.m[0][0] + self.m[3][1] * out.m[1][0] + self.m[3][2] * out.m[2][0]);
        out.m[3][1] =
            -(self.m[3][0] * out.m[0][1] + self.m[3][1] * out.m[1][1] + self.m[3][2] * out.m[2][1]);
        out.m[3][2] =
            -(self.m[3][0] * out.m[0][2] + self.m[3][1] * out.m[1][2] + self.m[3][2] * out.m[2][2]);
        out.m[3][3] = 1.0;
        (out, true)
    }

    pub fn from_trs(pos: Vector3, rot: Quat, scale: Vector3) -> Self {
        let mut r = rot.rotation_matrix();
        for c in 0..3 {
            r.m[0][c] *= scale.x;
            r.m[1][c] *= scale.y;
            r.m[2][c] *= scale.z;
        }
        r.m[3][0] = pos.x;
        r.m[3][1] = pos.y;
        r.m[3][2] = pos.z;
        r.m[3][3] = 1.0;
        r
    }

    pub fn get_scale(&self) -> Vector3 {
        Vector3::new(
            self.row(0).magnitude(),
            self.row(1).magnitude(),
            self.row(2).magnitude(),
        )
    }
}

/// Axis-aligned bounding box (`I3D_bbox`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BBox {
    pub min: Vector3,
    pub max: Vector3,
}

impl BBox {
    pub fn from_vertices(verts: &[Vector3]) -> Self {
        if verts.is_empty() {
            return Self::default();
        }
        let mut min = Vector3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY);
        let mut max = Vector3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        for v in verts {
            if v.x.is_finite() {
                min.x = min.x.min(v.x);
                max.x = max.x.max(v.x);
            }
            if v.y.is_finite() {
                min.y = min.y.min(v.y);
                max.y = max.y.max(v.y);
            }
            if v.z.is_finite() {
                min.z = min.z.min(v.z);
                max.z = max.z.max(v.z);
            }
        }
        if !min.is_finite() || !max.is_finite() {
            Self::default()
        } else {
            Self { min, max }
        }
    }
}

/// Frame classification matching `I3D_frame` types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind {
    Model,
    Visual,
    Dummy,
    Light,
    Projector,
    Sector,
}

/// Mesh LOD level (`I3D_mesh_level`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MeshLod {
    pub vertices: Vec<Vector3>,
    pub bbox: BBox,
    pub material_id: Option<u32>,
}

impl MeshLod {
    pub fn update_bbox(&mut self) {
        self.bbox = BBox::from_vertices(&self.vertices);
    }
}

/// Mesh object (`I3D_mesh_object`) with up to N LODs.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MeshObject {
    pub lods: Vec<MeshLod>,
    pub bound_volume_updated: bool,
}

impl MeshObject {
    pub fn num_lods(&self) -> usize {
        self.lods.len()
    }

    pub fn update_bound_volume(&mut self) {
        for lod in &mut self.lods {
            lod.update_bbox();
        }
        self.bound_volume_updated = true;
    }
}

/// Headlight projector properties (`I3D_projector`).
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectorState {
    pub scale: Vector3,
    pub color: Vector3,
    pub mode: u32,
    pub texture: Option<TextureId>,
    pub orthogonal: bool,
}

impl Default for ProjectorState {
    fn default() -> Self {
        Self {
            scale: Vector3::new(1.0, 1.0, 1.0),
            color: Vector3::new(1.0, 1.0, 1.0),
            mode: 0,
            texture: None,
            orthogonal: false,
        }
    }
}

/// Spot light properties (`I3D_light`).
#[derive(Debug, Clone, PartialEq)]
pub struct SpotLightState {
    pub light_type: u32,
    pub mode: u32,
    pub diffuse_power: f32,
    pub range_near: f32,
    pub range_far: f32,
    pub cone_inner: f32,
    pub cone_outer: f32,
    pub diffuse: Vector3,
}

impl Default for SpotLightState {
    fn default() -> Self {
        Self {
            light_type: 0,
            mode: 0,
            diffuse_power: 1.0,
            range_near: 0.0,
            range_far: 0.0,
            cone_inner: 0.0,
            cone_outer: 0.0,
            diffuse: Vector3::new(1.0, 1.0, 1.0),
        }
    }
}

/// Scene frame node (`I3D_frame`).
#[derive(Debug, Clone, PartialEq)]
pub struct SceneFrame {
    pub id: FrameId,
    pub name: String,
    pub property: String,
    pub kind: FrameKind,
    pub parent: Option<FrameId>,
    pub deleted: bool,
    pub on: bool,
    pub local_pos: Vector3,
    pub local_rot: Quat,
    pub local_scale: Vector3,
    pub local_matrix: Matrix4,
    pub world_matrix: Matrix4,
    pub bbox: BBox,
    pub mesh: Option<MeshObject>,
    pub projector: Option<ProjectorState>,
    pub light: Option<SpotLightState>,
    pub vertices_dirty_lod: u32,
    pub update_count: u32,
}

impl SceneFrame {
    pub fn new(id: FrameId, name: impl Into<String>, kind: FrameKind) -> Self {
        Self {
            id,
            name: name.into(),
            property: String::new(),
            kind,
            parent: None,
            deleted: false,
            on: true,
            local_pos: Vector3::ZERO,
            local_rot: Quat::IDENTITY,
            local_scale: Vector3::new(1.0, 1.0, 1.0),
            local_matrix: Matrix4::IDENTITY,
            world_matrix: Matrix4::IDENTITY,
            bbox: BBox::default(),
            mesh: None,
            projector: None,
            light: None,
            vertices_dirty_lod: 0,
            update_count: 0,
        }
    }

    pub fn world_pos(&self) -> Vector3 {
        self.world_matrix.row(3)
    }

    pub fn world_dir(&self) -> Vector3 {
        self.world_matrix.row(2).normalized()
    }

    pub fn local_dir(&self) -> Vector3 {
        self.local_matrix.row(2).normalized()
    }

    pub fn set_dir(&mut self, dir: Vector3, _roll: f32) {
        let d = dir.normalized();
        let ref_up = if d.y.abs() > 0.99 {
            Vector3::new(0.0, 0.0, 1.0)
        } else {
            Vector3::new(0.0, 1.0, 0.0)
        };
        let right = ref_up.cross(d).normalized();
        let up = d.cross(right).normalized();
        self.local_rot = Quat::from_basis(right, up, d);
        self.recompute_local_matrix();
    }

    pub fn set_dir1(&mut self, dir: Vector3, up: Vector3) {
        let d = dir.normalized();
        let u = up.normalized();
        let right = u.cross(d).normalized();
        let ortho_up = d.cross(right).normalized();
        self.local_rot = Quat::from_basis(right, ortho_up, d);
        self.recompute_local_matrix();
    }

    pub fn recompute_local_matrix(&mut self) {
        self.local_matrix = Matrix4::from_trs(self.local_pos, self.local_rot, self.local_scale);
    }
}

/// Tyre surface grip curve (`S_SRFC_CURVE`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SurfaceCurve {
    pub grip_max: f32,
    pub angle: f32,
    pub skid_factor: f32,
    pub spin_speed: f32,
    pub grip_long_min: f32,
    pub grip_long_max: f32,
    pub grip_long_range: f32,
    pub grip_lat_min: f32,
    pub grip_lat_max: f32,
    pub grip_lat_range: f32,
    pub rolling_friction: f32,
}

/// Tyre behavior on one surface material (`S_SRFC`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TyreSurface {
    pub material: i32,
    pub curve: [SurfaceCurve; 2],
}

/// Tyre definition (`S_TYRE`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TyreDef {
    pub id: i32,
    pub name: String,
    pub surfaces: Option<Vec<TyreSurface>>,
}

/// Skid mark pair (`S_SLAIF`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WheelSlaif {
    pub model_1: Option<FrameId>,
    pub visual_1: Option<FrameId>,
    pub model_2: Option<FrameId>,
    pub visual_2: Option<FrameId>,
    pub laying: bool,
    pub starting: bool,
    pub join_on: bool,
}

/// Vehicle wheel runtime state (`S_wheel`).
#[derive(Debug, Clone, PartialEq)]
pub struct WheelState {
    pub name: String,
    pub frame: FrameId,
    pub parent: FrameId,
    pub cam_offset: f32,
    pub pos: Vector3,
    pub world_pos: Vector3,
    pub contact_pos: Vector3,
    pub support_force: Vector3,
    pub ground_normal: Vector3,
    pub ground_velocity: Vector3,
    pub roll_dir: Vector3,
    pub roll_travel: Vector3,
    pub rest_travel: Vector3,
    pub tyre_force: Vector3,
    pub spring_stiffness: f32,
    pub spring_length: f32,
    pub spring_force: f32,
    pub compression: f32,
    pub damping_extend: f32,
    pub damping_compress: f32,
    pub grip_long: f32,
    pub grip_lat: f32,
    pub tyre_id: i32,
    pub tyre: i32,
    pub surface: i32,
    pub material: i32,
    pub grip_max: f32,
    pub slip_angle: f32,
    pub skid_factor: f32,
    pub spin_speed: f32,
    pub spin: f32,
    pub spin_rate: f32,
    pub grip_long_range: f32,
    pub grip_long_max: f32,
    pub grip_lat_range: f32,
    pub grip_lat_max: f32,
    pub rolling_friction: f32,
    pub flat_grip_max: f32,
    pub flat_slip_angle: f32,
    pub flat_skid_factor: f32,
    pub flat_spin_speed: f32,
    pub flat_grip_long_range: f32,
    pub flat_grip_long_max: f32,
    pub flat_grip_lat_range: f32,
    pub flat_grip_lat_max: f32,
    pub flat_rolling_friction: f32,
    pub slip_sin: f32,
    pub radius: f32,
    pub radius_2: f32,
    pub roll_angle: f32,
    pub brake_force: f32,
    pub steer_ratio: f32,
    pub flags: u32,
    pub ground_coll: Option<u64>,
    pub slaifs: Vec<WheelSlaif>,
    pub width: f32,
    pub next_slaif: u32,
    pub skid_angle: f32,
    pub skid_snd_angle_min: f32,
    pub skid_snd_angle_max: f32,
    pub bend_angle_max: f32,
    pub bend_angle: f32,
    pub energy: f32,
    pub max_energy: f32,
    pub absorb_pct: f32,
    pub full_force: f32,
    pub min_force: f32,
    pub bend_energy: f32,
    pub bump_flat_min: f32,
    pub bump_flat_max: f32,
    pub bump_len_min: f32,
    pub bump_len_max: f32,
    pub bump_height_max: f32,
    pub bump: Vector3,
    pub bump_height: f32,
    pub bump_distance: f32,
    pub particle_timer: f32,
}

impl WheelState {
    pub fn new(name: impl Into<String>, frame: FrameId, parent: FrameId, radius: f32) -> Self {
        Self {
            name: name.into(),
            frame,
            parent,
            cam_offset: 0.0,
            pos: Vector3::ZERO,
            world_pos: Vector3::ZERO,
            contact_pos: Vector3::ZERO,
            support_force: Vector3::ZERO,
            ground_normal: Vector3::new(0.0, 1.0, 0.0),
            ground_velocity: Vector3::ZERO,
            roll_dir: Vector3::ZERO,
            roll_travel: Vector3::ZERO,
            rest_travel: Vector3::ZERO,
            tyre_force: Vector3::ZERO,
            spring_stiffness: 50_000.0,
            spring_length: 0.2,
            spring_force: 0.0,
            compression: 0.0,
            damping_extend: 800.0,
            damping_compress: 2000.0,
            grip_long: 0.0,
            grip_lat: 0.0,
            tyre_id: 0,
            tyre: 0,
            surface: 0,
            material: 0,
            grip_max: 12_000.0,
            slip_angle: 9.0 * (PI / 180.0),
            skid_factor: 0.9,
            spin_speed: 40.0 / 3.6,
            spin: 0.0,
            spin_rate: 0.7,
            grip_long_range: 0.7,
            grip_long_max: 1.5,
            grip_lat_range: 0.7,
            grip_lat_max: 1.5,
            rolling_friction: 0.02,
            flat_grip_max: 12_000.0,
            flat_slip_angle: 9.0 * (PI / 180.0),
            flat_skid_factor: 0.9,
            flat_spin_speed: 30.0 / 3.6,
            flat_grip_long_range: 0.65,
            flat_grip_long_max: 1.1,
            flat_grip_lat_range: 0.65,
            flat_grip_lat_max: 1.1,
            flat_rolling_friction: 0.1,
            slip_sin: 0.0,
            radius,
            radius_2: radius * 0.8,
            roll_angle: 0.0,
            brake_force: 6000.0,
            steer_ratio: 1.0,
            flags: 0,
            ground_coll: None,
            slaifs: Vec::new(),
            width: 0.25,
            next_slaif: 0,
            skid_angle: 20.0 * (PI / 180.0),
            skid_snd_angle_min: 6.0 * (PI / 180.0),
            skid_snd_angle_max: 17.0 * (PI / 180.0),
            bend_angle_max: 15.0 * (PI / 180.0),
            bend_angle: 0.0,
            energy: 100.0,
            max_energy: 100.0,
            absorb_pct: 50.0,
            full_force: 100.0 / 3.6 * 1400.0,
            min_force: 30.0 / 3.6 * 1400.0,
            bend_energy: 60.0,
            bump_flat_min: 10.0,
            bump_flat_max: 20.0,
            bump_len_min: 1.0,
            bump_len_max: 2.0,
            bump_height_max: 0.02,
            bump: Vector3::ZERO,
            bump_height: 0.0,
            bump_distance: 1000.0,
            particle_timer: 0.0,
        }
    }
}

/// Vehicle door (`S_DOOR`).
#[derive(Debug, Clone, PartialEq)]
pub struct DoorState {
    pub frame: FrameId,
    pub rot: Quat,
    pub pos: Vector3,
    pub angle: f32,
    pub target_angle: f32,
    pub max_angle: f32,
    pub open_speed: f32,
    pub flags: u16,
    pub window: Option<FrameId>,
    pub window_pos: Vector3,
    pub window_pos_2: Vector3,
    pub window_speed: f32,
    pub window_zone: u16,
    pub window_moving: bool,
    pub window_open: bool,
}

impl DoorState {
    pub fn new(frame: FrameId) -> Self {
        Self {
            frame,
            rot: Quat::IDENTITY,
            pos: Vector3::ZERO,
            angle: 0.0,
            target_angle: 0.0,
            max_angle: 1.25,
            open_speed: 1.45,
            flags: 0,
            window: None,
            window_pos: Vector3::ZERO,
            window_pos_2: Vector3::ZERO,
            window_speed: 0.3,
            window_zone: 0,
            window_moving: false,
            window_open: false,
        }
    }
}

/// Vehicle seat (`S_vehicle_seat`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VehicleSeat {
    pub pos: Vector3,
    pub dir: Vector3,
    pub mass: f32,
    pub unknown_1c: i32,
    pub door_index: Option<usize>,
}

/// Track strip (`S_STRIP`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StripState {
    pub frame: FrameId,
    pub length: f32,
    pub number: u16,
    pub kind: i16,
}

/// Vehicle lamp (`S_LIGHT`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VehicleLamp {
    pub frame: FrameId,
    pub billboard: Option<FrameId>,
    pub projector: Option<FrameId>,
    pub projector_light: Option<FrameId>,
    pub light_type: u16,
    pub deform_zone: u16,
    pub flags: u32,
    pub energy: f32,
    pub projector_index: u16,
}

/// Special dual-lamp projector (`S_LPROJECTOR`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SpecialLightProjector {
    pub frame: FrameId,
    pub projector: FrameId,
    pub light: Option<FrameId>,
    pub texture_1: TextureId,
    pub texture_2: TextureId,
    pub texture_3: TextureId,
    pub flags: u16,
}

/// Axle frame record (`S_AXLE`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AxleState {
    pub frame: FrameId,
    pub index: i32,
    pub pos: Vector3,
    pub left: bool,
    pub single: bool,
}

/// Deform zone (`S_DEFORM_ZONE`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DeformZone {
    pub frame: FrameId,
    pub mesh: MeshObject,
    pub material_id: Option<u32>,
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

/// Body collision sphere (`S_COLBODY_EMITOR`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ColBodyEmitor {
    pub frame: Option<FrameId>,
    pub pos: Vector3,
    pub track: Vector3,
    pub add_track: Vector3,
    pub start_pos: Vector3,
    pub radius: f32,
    pub particle_timer: i32,
}

/// Body collision hierarchy node (`S_COLBODY_HEAD`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ColBodyHead {
    pub emitors: Vec<ColBodyEmitor>,
    pub children: Vec<ColBodyHead>,
    pub frame: Option<FrameId>,
    pub pos: Vector3,
    pub track: Vector3,
    pub add_track: Vector3,
    pub start_pos: Vector3,
    pub radius: f32,
    pub is_box: bool,
    pub bbox: BBox,
}

/// Output of `C_Vehicle::GetRVelMassJ`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RVelMassJ {
    pub rvel: Vector3,
    pub point_vel: Vector3,
    pub mass: f32,
    pub rot_response: Vector3,
}

/// Recorded deform event emitted by `DoCollision` when `VEHDETAIL_DEFORM` is active.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeformEvent {
    pub pos: Vector3,
    pub dir: Vector3,
    pub radius: f32,
    pub force: f32,
    pub flags: u32,
}

/// Sector light registry entry used by `AddProjectorLightsToSectors` /
/// `DeleteProjectorLightsFromSectors`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LightSector {
    pub id: SectorId,
    pub lights: Vec<FrameId>,
}

impl LightSector {
    pub fn new(id: SectorId) -> Self {
        Self {
            id,
            lights: Vec::new(),
        }
    }

    pub fn add_light(&mut self, light: FrameId) {
        self.lights.push(light);
    }

    pub fn delete_light(&mut self, light: FrameId) {
        if let Some(pos) = self.lights.iter().rposition(|&id| id == light) {
            self.lights.remove(pos);
        }
    }
}

/// Sound curve parameters (`S_CAR_SND_CURVES` / `S_CAR_SND_CURVES_F`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CarSoundCurves {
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

/// Car initialization parameters (`S_CARINIT`).
#[derive(Debug, Clone, PartialEq)]
pub struct CarInit {
    pub mass: f32,
    pub engine_power: f32,
    pub power_pct: f32,
    pub power_rotations: f32,
    pub max_rotations: f32,
    pub min_rotations: f32,
    pub moment_peak: f32,
    pub moment_at_idle: f32,
    pub moment_at_max: f32,
    pub peak_start_rotations: f32,
    pub peak_end_rotations: f32,
    pub engine_braking: f32,
    pub engine_inertia: f32,
    pub clutch_moment: f32,
    pub clutch_disengage_time: f32,
    pub clutch_engage_time: f32,
    pub clutch_slip_rotations: f32,
    pub clutch_bite_rotations: f32,
    pub clutch_full_rotations: f32,
    pub num_gears: f32,
    pub gear_ratios: [f32; 11],
    pub upshift_rotations_pct: [f32; 11],
    pub downshift_rotations_pct: [f32; 11],
    pub drag_coef: f32,
    pub drag_area: f32,
    pub downforce_front_coef: f32,
    pub downforce_front_area: f32,
    pub downforce_rear_coef: f32,
    pub downforce_rear_area: f32,
    pub steer_max_slow: f32,
    pub steer_max_fast: f32,
    pub steer_diff_max: f32,
    pub steer_speed_slow: f32,
    pub steer_back_speed_slow: f32,
    pub steer_speed_fast: f32,
    pub steer_back_speed_fast: f32,
    pub center_of_mass_frac_x: f32,
    pub center_of_mass_frac_y: f32,
    pub center_of_mass_frac_z: f32,
    pub gravity: f32,
    pub tank_size: f32,
    pub fuel_consumption: f32,
    pub spring_stiffness: [f32; 10],
    pub spring_length: [f32; 10],
    pub damping_extend: [f32; 10],
    pub damping_compress: [f32; 10],
    pub tyre_id: [i32; 10],
    pub grip_max: [f32; 10],
    pub slip_angle: [f32; 10],
    pub skid_factor: [f32; 10],
    pub spin_speed: [f32; 10],
    pub grip_long_min: [f32; 10],
    pub grip_long_max: [f32; 10],
    pub grip_lat_min: [f32; 10],
    pub grip_lat_max: [f32; 10],
    pub rolling_friction: [f32; 10],
    pub flat_grip_max: [f32; 10],
    pub flat_slip_angle: [f32; 10],
    pub flat_skid_factor: [f32; 10],
    pub flat_spin_speed: [f32; 10],
    pub flat_grip_long_min: [f32; 10],
    pub flat_grip_long_max: [f32; 10],
    pub flat_grip_lat_min: [f32; 10],
    pub flat_grip_lat_max: [f32; 10],
    pub flat_rolling_friction: [f32; 10],
    pub steer_pct: [f32; 10],
    pub axle_drive: [bool; 10],
    pub axle_steered: [bool; 10],
    pub axle_handbrake: [bool; 10],
    pub brake_pct_left: [f32; 10],
    pub brake_pct_right: [f32; 10],
    pub skid_angle: [f32; 10],
    pub skid_snd_angle_min: [f32; 10],
    pub skid_snd_angle_max: [f32; 10],
    pub inertia_y: f32,
    pub inertia_z: f32,
    pub inertia_x: f32,
    pub brake_force: f32,
    pub brake_ramp_time: f32,
    pub handbrake_force: f32,
    pub handbrake_ramp_time: f32,
    pub own_body_material: bool,
    pub body_friction: f32,
    pub body_bounce: f32,
    pub traction_control_gear: i32,
    pub antilock: bool,
    pub stability_control: bool,
    pub fixed_steering: bool,
    pub strip_speed: f32,
    pub has_roof: bool,
    pub exhaust_particle: i32,
    pub max_speed: f32,
    pub exhaust_speed_min: f32,
    pub exhaust_speed_max: f32,
    pub unknown_610: f32,
    pub unknown_614: f32,
    pub unknown_618: f32,
    pub unknown_61c: f32,
    pub own_bumps: bool,
    pub bump_flat_max: f32,
    pub bump_flat_min: f32,
    pub bump_len_max: f32,
    pub bump_len_min: f32,
    pub bump_height_max: f32,
    pub motor_full_speed: f32,
    pub motor_min_speed: f32,
    pub motor_max_energy: f32,
    pub motor_absorb_pct: f32,
    pub motor_min_power_factor: f32,
    pub smoke_energy: f32,
    pub heavy_smoke_energy: f32,
    pub smoke_max_speed: f32,
    pub smoke_particle: i32,
    pub heavy_smoke_particle: i32,
    pub gearbox_full_speed: f32,
    pub gearbox_min_speed: f32,
    pub gearbox_max_energy: f32,
    pub gearbox_absorb_pct: f32,
    pub wheel_full_speed: f32,
    pub wheel_min_speed: f32,
    pub wheel_max_energy: f32,
    pub wheel_absorb_pct: f32,
    pub wheel_bend_angle_max: f32,
    pub wheel_bend_energy: f32,
    pub body_full_speed: f32,
    pub body_min_speed: f32,
    pub body_absorb_pct: f32,
    pub body_max_deform_x: f32,
    pub body_max_deform_y: f32,
    pub body_max_deform_z: f32,
    pub bumper_full_speed: f32,
    pub bumper_min_speed: f32,
    pub bumper_max_energy: f32,
    pub bumper_absorb_pct: f32,
    pub bumper_max_deform_x: f32,
    pub bumper_max_deform_y: f32,
    pub bumper_max_deform_z: f32,
    pub glass_full_speed: f32,
    pub glass_min_speed: f32,
    pub glass_max_energy: f32,
    pub glass_absorb_pct: f32,
    pub glass_max_deform_x: f32,
    pub glass_max_deform_y: f32,
    pub glass_max_deform_z: f32,
    pub glass_break_energy: f32,
    pub glass_texture: String,
    pub glass_alpha_texture: String,
    pub light_full_speed: f32,
    pub light_min_speed: f32,
    pub light_max_energy: f32,
    pub light_break_energy: f32,
    pub light_absorb_pct: f32,
    pub light_max_deform_x: f32,
    pub light_max_deform_y: f32,
    pub light_max_deform_z: f32,
    pub spz_full_speed: f32,
    pub spz_min_speed: f32,
    pub spz_max_energy: f32,
    pub spz_absorb_pct: f32,
    pub spz_max_deform_x: f32,
    pub spz_max_deform_y: f32,
    pub spz_max_deform_z: f32,
    pub mirror_full_speed: f32,
    pub mirror_min_speed: f32,
    pub mirror_max_energy: f32,
    pub mirror_absorb_pct: f32,
    pub mirror_max_deform_x: f32,
    pub mirror_max_deform_y: f32,
    pub mirror_max_deform_z: f32,
    pub wing_full_speed: f32,
    pub wing_min_speed: f32,
    pub wing_max_energy: f32,
    pub wing_absorb_pct: f32,
    pub wing_max_deform_x: f32,
    pub wing_max_deform_y: f32,
    pub wing_max_deform_z: f32,
    pub door_full_speed: f32,
    pub door_min_speed: f32,
    pub door_max_energy: f32,
    pub door_absorb_pct: f32,
    pub door_max_deform_x: f32,
    pub door_max_deform_y: f32,
    pub door_max_deform_z: f32,
    pub roof_full_speed: f32,
    pub roof_min_speed: f32,
    pub roof_max_energy: f32,
    pub roof_absorb_pct: f32,
    pub roof_max_deform_x: f32,
    pub roof_max_deform_y: f32,
    pub roof_max_deform_z: f32,
    pub skid_spin_speed: f32,
    pub skid_spin_range: f32,
    pub skid_volume_rate: f32,
    pub load_moment_min_pct: f32,
    pub load_moment_max_pct: f32,
    pub load_rise_rate: f32,
    pub load_fall_rate: f32,
    pub crash_speeds_a: [f32; 4],
    pub crash_airborne_a: [u8; 4],
    pub crash_speeds_b: [f32; 4],
    pub crash_airborne_b: [u8; 4],
}

impl Default for CarInit {
    fn default() -> Self {
        Self {
            mass: 0.0,
            engine_power: 0.0,
            power_pct: 0.0,
            power_rotations: 0.0,
            max_rotations: 0.0,
            min_rotations: 0.0,
            moment_peak: 0.0,
            moment_at_idle: 0.0,
            moment_at_max: 0.0,
            peak_start_rotations: 0.0,
            peak_end_rotations: 0.0,
            engine_braking: 0.0,
            engine_inertia: 0.0,
            clutch_moment: 0.0,
            clutch_disengage_time: 0.0,
            clutch_engage_time: 0.0,
            clutch_slip_rotations: 0.0,
            clutch_bite_rotations: 0.0,
            clutch_full_rotations: 0.0,
            num_gears: 0.0,
            gear_ratios: [0.0; 11],
            upshift_rotations_pct: [0.0; 11],
            downshift_rotations_pct: [0.0; 11],
            drag_coef: 0.0,
            drag_area: 0.0,
            downforce_front_coef: 0.0,
            downforce_front_area: 0.0,
            downforce_rear_coef: 0.0,
            downforce_rear_area: 0.0,
            steer_max_slow: 0.0,
            steer_max_fast: 0.0,
            steer_diff_max: 0.0,
            steer_speed_slow: 0.0,
            steer_back_speed_slow: 0.0,
            steer_speed_fast: 0.0,
            steer_back_speed_fast: 0.0,
            center_of_mass_frac_x: 0.0,
            center_of_mass_frac_y: 0.0,
            center_of_mass_frac_z: 0.0,
            gravity: 0.0,
            tank_size: 0.0,
            fuel_consumption: 0.0,
            spring_stiffness: [0.0; 10],
            spring_length: [0.0; 10],
            damping_extend: [0.0; 10],
            damping_compress: [0.0; 10],
            tyre_id: [0; 10],
            grip_max: [0.0; 10],
            slip_angle: [0.0; 10],
            skid_factor: [0.0; 10],
            spin_speed: [0.0; 10],
            grip_long_min: [0.0; 10],
            grip_long_max: [0.0; 10],
            grip_lat_min: [0.0; 10],
            grip_lat_max: [0.0; 10],
            rolling_friction: [0.0; 10],
            flat_grip_max: [0.0; 10],
            flat_slip_angle: [0.0; 10],
            flat_skid_factor: [0.0; 10],
            flat_spin_speed: [0.0; 10],
            flat_grip_long_min: [0.0; 10],
            flat_grip_long_max: [0.0; 10],
            flat_grip_lat_min: [0.0; 10],
            flat_grip_lat_max: [0.0; 10],
            flat_rolling_friction: [0.0; 10],
            steer_pct: [0.0; 10],
            axle_drive: [false; 10],
            axle_steered: [false; 10],
            axle_handbrake: [false; 10],
            brake_pct_left: [0.0; 10],
            brake_pct_right: [0.0; 10],
            skid_angle: [0.0; 10],
            skid_snd_angle_min: [0.0; 10],
            skid_snd_angle_max: [0.0; 10],
            inertia_y: 0.0,
            inertia_z: 0.0,
            inertia_x: 0.0,
            brake_force: 0.0,
            brake_ramp_time: 0.0,
            handbrake_force: 0.0,
            handbrake_ramp_time: 0.0,
            own_body_material: false,
            body_friction: 0.0,
            body_bounce: 0.0,
            traction_control_gear: 0,
            antilock: false,
            stability_control: false,
            fixed_steering: false,
            strip_speed: 0.0,
            has_roof: false,
            exhaust_particle: 0,
            max_speed: 0.0,
            exhaust_speed_min: 0.0,
            exhaust_speed_max: 0.0,
            unknown_610: 0.0,
            unknown_614: 0.0,
            unknown_618: 0.0,
            unknown_61c: 0.0,
            own_bumps: false,
            bump_flat_max: 0.0,
            bump_flat_min: 0.0,
            bump_len_max: 0.0,
            bump_len_min: 0.0,
            bump_height_max: 0.0,
            motor_full_speed: 0.0,
            motor_min_speed: 0.0,
            motor_max_energy: 0.0,
            motor_absorb_pct: 0.0,
            motor_min_power_factor: 0.0,
            smoke_energy: 0.0,
            heavy_smoke_energy: 0.0,
            smoke_max_speed: 0.0,
            smoke_particle: 0,
            heavy_smoke_particle: 0,
            gearbox_full_speed: 0.0,
            gearbox_min_speed: 0.0,
            gearbox_max_energy: 0.0,
            gearbox_absorb_pct: 0.0,
            wheel_full_speed: 0.0,
            wheel_min_speed: 0.0,
            wheel_max_energy: 0.0,
            wheel_absorb_pct: 0.0,
            wheel_bend_angle_max: 0.0,
            wheel_bend_energy: 0.0,
            body_full_speed: 0.0,
            body_min_speed: 0.0,
            body_absorb_pct: 0.0,
            body_max_deform_x: 0.0,
            body_max_deform_y: 0.0,
            body_max_deform_z: 0.0,
            bumper_full_speed: 0.0,
            bumper_min_speed: 0.0,
            bumper_max_energy: 0.0,
            bumper_absorb_pct: 0.0,
            bumper_max_deform_x: 0.0,
            bumper_max_deform_y: 0.0,
            bumper_max_deform_z: 0.0,
            glass_full_speed: 0.0,
            glass_min_speed: 0.0,
            glass_max_energy: 0.0,
            glass_absorb_pct: 0.0,
            glass_max_deform_x: 0.0,
            glass_max_deform_y: 0.0,
            glass_max_deform_z: 0.0,
            glass_break_energy: 0.0,
            glass_texture: String::new(),
            glass_alpha_texture: String::new(),
            light_full_speed: 0.0,
            light_min_speed: 0.0,
            light_max_energy: 0.0,
            light_break_energy: 0.0,
            light_absorb_pct: 0.0,
            light_max_deform_x: 0.0,
            light_max_deform_y: 0.0,
            light_max_deform_z: 0.0,
            spz_full_speed: 0.0,
            spz_min_speed: 0.0,
            spz_max_energy: 0.0,
            spz_absorb_pct: 0.0,
            spz_max_deform_x: 0.0,
            spz_max_deform_y: 0.0,
            spz_max_deform_z: 0.0,
            mirror_full_speed: 0.0,
            mirror_min_speed: 0.0,
            mirror_max_energy: 0.0,
            mirror_absorb_pct: 0.0,
            mirror_max_deform_x: 0.0,
            mirror_max_deform_y: 0.0,
            mirror_max_deform_z: 0.0,
            wing_full_speed: 0.0,
            wing_min_speed: 0.0,
            wing_max_energy: 0.0,
            wing_absorb_pct: 0.0,
            wing_max_deform_x: 0.0,
            wing_max_deform_y: 0.0,
            wing_max_deform_z: 0.0,
            door_full_speed: 0.0,
            door_min_speed: 0.0,
            door_max_energy: 0.0,
            door_absorb_pct: 0.0,
            door_max_deform_x: 0.0,
            door_max_deform_y: 0.0,
            door_max_deform_z: 0.0,
            roof_full_speed: 0.0,
            roof_min_speed: 0.0,
            roof_max_energy: 0.0,
            roof_absorb_pct: 0.0,
            roof_max_deform_x: 0.0,
            roof_max_deform_y: 0.0,
            roof_max_deform_z: 0.0,
            skid_spin_speed: 0.0,
            skid_spin_range: 0.0,
            skid_volume_rate: 0.0,
            load_moment_min_pct: 0.0,
            load_moment_max_pct: 0.0,
            load_rise_rate: 0.0,
            load_fall_rate: 0.0,
            crash_speeds_a: [0.0; 4],
            crash_airborne_a: [0; 4],
            crash_speeds_b: [0.0; 4],
            crash_airborne_b: [0; 4],
        }
    }
}

/// Core runtime state of `C_Vehicle` (Part A).
#[derive(Debug, Clone)]
pub struct VehicleRuntime {
    // Scene graph & tables
    pub frames: Vec<SceneFrame>,
    pub model_frame: FrameId,
    pub body_frame: Option<FrameId>,
    pub primary_sector: Option<FrameId>,
    pub model_sector: Option<FrameId>,
    pub scene_sector_pos: Vector3,
    pub frame_name: String,
    pub v_tyre: Vec<TyreDef>,
    pub v_light_sector: Vec<LightSector>,
    pub missing_textures: BTreeSet<String>,
    pub loaded_textures: Vec<String>,
    pub next_texture_id: TextureId,

    // Callbacks
    pub callback_context: u64,
    pub callback_aci: Option<VehCallbackAci>,
    pub callback_cc: Option<VehCallbackCc>,
    pub callback_cc1: Option<VehCallbackCc1>,
    pub callback_af: Option<VehCallbackAf>,
    pub callback_wc: Option<VehCallbackWc>,
    pub callback_pd: Option<VehCallbackPd>,
    pub wake_up: Option<VehCallbackWu>,
    pub callback_vr: Option<VehCallbackVr>,

    // Transforms & geometry
    pub model_pos: Vector3,
    pub world_pos: Vector3,
    pub model_dir: Vector3,
    pub model_right: Vector3,
    pub model_up: Vector3,
    pub model_matrix: Matrix4,
    pub inv_model_matrix: Matrix4,
    pub model_rot_matrix: Matrix4,
    pub inv_model_rot_matrix: Matrix4,
    pub box_min: Vector3,
    pub box_max: Vector3,
    pub vehicle_size: Vector3,
    pub vehicle_size_2: Vector3,
    pub pivot_pos: Vector3,
    pub pivot_pos_2: Vector3,

    // Parts
    pub steering_wheel: Option<FrameId>,
    pub steering_wheel_dir: Vector3,
    pub smoke_pos: Vector3,
    pub strips_l: Vec<StripState>,
    pub strips_r: Vec<StripState>,
    pub middle_axles: Vec<AxleState>,
    pub side_axles: Vec<AxleState>,
    pub wheels: Vec<WheelState>,
    pub num_axles: usize,
    pub seats: Vec<VehicleSeat>,
    pub door_list: Vec<DoorState>,
    pub lamps: Vec<VehicleLamp>,
    pub light_projectors: Vec<SpecialLightProjector>,
    pub deform_zones: Vec<DeformZone>,
    pub deform_zones_orig: Vec<DeformZone>,
    pub body_colls: Vec<ColBodyHead>,
    pub deform_events: Vec<DeformEvent>,

    // Motion & dynamics
    pub velocity: Vector3,
    pub velocity_dir: Vector3,
    pub angular_velocity: Vector3,
    pub force_sum: Vector3,
    pub torque_sum: Vector3,
    pub speed: f32,
    pub velocity_angle: f32,
    pub mass: f32,
    pub empty_mass: f32,
    pub center_of_mass: Vector3,
    pub empty_center_of_mass: Vector3,
    pub center_of_mass_frac_x: f32,
    pub center_of_mass_frac_y: f32,
    pub center_of_mass_frac_z: f32,
    pub weight_force: Vector3,
    pub inv_inertia: Vector3,
    pub empty_inv_inertia: Vector3,
    pub gravity: f32,

    // Engine, transmission, controls
    pub init: CarInit,
    pub init_flags: i32,
    pub detail_flags: i32,
    pub old_detail_flags: i32,
    pub control_mode: i32,
    pub vehicle_flags: u32,
    pub gear_flags: i32,
    pub damage_flags: i32,
    pub gear: i32,
    pub wanted_gear: i32,
    pub num_gears: i32,
    pub reverse_gear_ratio: f32,
    pub gear_ratios: [f32; 11],
    pub upshift_rotations: [f32; 11],
    pub downshift_rotations: [f32; 11],
    pub rotations: f32,
    pub prev_rotations: f32,
    pub min_rotations: f32,
    pub max_rotations: f32,
    pub power_rotations: f32,
    pub power_rotations_init: f32,
    pub peak_start_rotations: f32,
    pub peak_end_rotations: f32,
    pub moment_at_idle: f32,
    pub moment_peak: f32,
    pub moment_at_power: f32,
    pub moment_at_max: f32,
    pub engine_power: f32,
    pub power_efficiency: f32,
    pub engine_braking: f32,
    pub engine_inertia: f32,
    pub idle_throttle: f32,
    pub engine_load: f32,
    pub engine_on: bool,
    pub engine_starting: bool,
    pub engine_stalled: bool,
    pub start_timer: f32,
    pub cut_time: f32,
    pub motor_cut: bool,
    pub motor_cut_engine_on: bool,
    pub auto_gearing: bool,
    pub wheelspin: bool,
    pub wheel_grip_moment: f32,
    pub drive_wheel_grounded: bool,
    pub drive_wheel_radius: f32,
    pub drive_wheel_circumference: f32,
    pub num_drive_wheels: f32,
    pub top_gear_speed: f32,

    // Clutch / brake / steering / fuel
    pub clutch_moment: f32,
    pub clutch_disengage_rate: f32,
    pub clutch_engage_rate: f32,
    pub clutch_slip_rotations: f32,
    pub clutch_bite_rotations: f32,
    pub clutch_full_rotations: f32,
    pub clutch_engagement: f32,
    pub clutch_smoothed: f32,
    pub clutch_value: f32,
    pub clutch_linearity: f32,
    pub brake_force: f32,
    pub brake_ramp_time: f32,
    pub brake_timer: f32,
    pub brake_value: f32,
    pub forward_force_max: f32,
    pub brake_force_max: f32,
    pub side_force_max: f32,
    pub handbrake_force: f32,
    pub handbrake_ramp_time: f32,
    pub handbrake_timer: f32,
    pub handbrake_value: f32,
    pub handbrake_lock: bool,
    pub handbrake_snd_played: bool,
    pub steer_max_slow: f32,
    pub steer_max_fast: f32,
    pub steer_max: f32,
    pub steer_speed_slow: f32,
    pub steer_back_speed_slow: f32,
    pub steer_speed_fast: f32,
    pub steer_back_speed_fast: f32,
    pub steer_target: f32,
    pub steer: f32,
    pub steer_diff_max: f32,
    pub steer_diff: f32,
    pub steering_linearity: f32,
    pub turn_radius: f32,
    pub min_turn_radius: f32,
    pub power_forward: f32,
    pub power_reverse: f32,
    pub prev_power_forward: f32,
    pub prev_power_reverse: f32,
    pub power_forward_applied: f32,
    pub power_reverse_applied: f32,
    pub reverse_timer: f32,
    pub speed_limit: f32,
    pub max_speed: f32,
    pub tank_size: f32,
    pub tank_fuel: f32,
    pub fuel_use_rate: f32,
    pub odometer: f32,
    pub step_distance: f32,
    pub time_step: f32,

    // Aerodynamics & misc parameters
    pub drag_coef: f32,
    pub drag_area: f32,
    pub downforce_front_coef: f32,
    pub downforce_front_area: f32,
    pub downforce_rear_coef: f32,
    pub downforce_rear_area: f32,
    pub downforce_front_pos: Vector3,
    pub downforce_rear_pos: Vector3,
    pub own_body_material: bool,
    pub body_friction: f32,
    pub body_bounce: f32,
    pub own_bumps: bool,
    pub traction_control_gear: i32,
    pub antilock: bool,
    pub stability_control: bool,
    pub has_roof: bool,
    pub strip_speed: f32,
    pub exhaust_particle: i32,
    pub exhaust_speed_min: f32,
    pub exhaust_speed_max: f32,
    pub exhaust_timer: i32,
    pub smoke_timer: i32,
    pub puncture_timer: u16,
    pub rest_timer: i32,
    pub lock_count: i32,
    pub horn: bool,
    pub siren: bool,
    pub sounds_enabled: bool,
    pub inside_view: bool,
    pub inside_sounds: bool,
    pub has_driver: bool,
    pub model_rendered: bool,
    pub analog_steer: bool,
    pub analog_power: bool,
    pub analog_brake: bool,
    pub analog_clutch: bool,
    pub wake_request: bool,
    pub dynamic_colls_on: bool,
    pub upper_coll_on: bool,
    pub special_dynamic_colls: bool,

    // Lights & timers
    pub lights: u32,
    pub old_lights: i32,
    pub blink_on_time: f32,
    pub blink_off_time: f32,
    pub blink_timer: f32,
    pub indicator_steer_min: f32,
    pub flash_period: f32,
    pub flash_timer: f32,

    // Damage & smoke thresholds
    pub motor_power_factor: f32,
    pub motor_min_power_factor: f32,
    pub motor_energy: f32,
    pub motor_max_energy: f32,
    pub motor_absorb_pct: f32,
    pub motor_full_force: f32,
    pub motor_min_force: f32,
    pub smoke_energy: f32,
    pub heavy_smoke_energy: f32,
    pub smoke_max_speed: f32,
    pub smoke_particle: i32,
    pub heavy_smoke_particle: i32,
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

    // Skid & load curves
    pub skid_spin_speed: f32,
    pub skid_spin_range: f32,
    pub skid_volume_rate: f32,
    pub skid_volume: f32,
    pub load_moment_min: f32,
    pub load_moment_max: f32,
    pub load_rise_rate: f32,
    pub load_fall_rate: f32,
    pub crash_forces_a: [f32; 4],
    pub crash_airborne_a: [u8; 4],
    pub crash_forces_b: [f32; 4],
    pub crash_airborne_b: [u8; 4],

    // Preserved unknown state fields from `S_VEHICLE_STATE`
    pub unknown_140: i32,
    pub unknown_150: i32,
    pub unknown_1a0: i32,
    pub unknown_2c4: Vector3,
    pub unknown_2d0: f32,
    pub unknown_558: f32,
    pub wheel_rotation_updates: u32,
    pub sound_off_calls: u32,
}

impl Default for VehicleRuntime {
    fn default() -> Self {
        Self::new("vehicle")
    }
}

impl VehicleRuntime {
    /// Creates a new vehicle runtime with a primary sector, model root, and body frame.
    pub fn new(model_name: impl Into<String>) -> Self {
        let name = model_name.into();
        let primary_sector = SceneFrame::new(0, "PRIMARY_SECTOR", FrameKind::Sector);
        let mut model = SceneFrame::new(1, name.clone(), FrameKind::Model);
        model.parent = Some(0);
        let mut body = SceneFrame::new(2, format!("{name}.BODY"), FrameKind::Visual);
        body.parent = Some(1);

        Self {
            frames: vec![primary_sector, model, body],
            model_frame: 1,
            body_frame: Some(2),
            primary_sector: Some(0),
            model_sector: Some(0),
            scene_sector_pos: Vector3::ZERO,
            frame_name: name,
            v_tyre: Vec::new(),
            v_light_sector: Vec::new(),
            missing_textures: BTreeSet::new(),
            loaded_textures: Vec::new(),
            next_texture_id: 1,

            callback_context: 0,
            callback_aci: None,
            callback_cc: None,
            callback_cc1: None,
            callback_af: None,
            callback_wc: None,
            callback_pd: None,
            wake_up: None,
            callback_vr: None,

            model_pos: Vector3::ZERO,
            world_pos: Vector3::ZERO,
            model_dir: Vector3::new(0.0, 0.0, 1.0),
            model_right: Vector3::new(1.0, 0.0, 0.0),
            model_up: Vector3::new(0.0, 1.0, 0.0),
            model_matrix: Matrix4::IDENTITY,
            inv_model_matrix: Matrix4::IDENTITY,
            model_rot_matrix: Matrix4::IDENTITY,
            inv_model_rot_matrix: Matrix4::IDENTITY,
            box_min: Vector3::new(-1.0, 0.0, -2.0),
            box_max: Vector3::new(1.0, 1.5, 2.0),
            vehicle_size: Vector3::new(2.0, 1.5, 4.0),
            vehicle_size_2: Vector3::new(2.0, 1.5, 4.0),
            pivot_pos: Vector3::new(1.0, 0.0, 2.0),
            pivot_pos_2: Vector3::new(1.0, 0.0, 2.0),

            steering_wheel: None,
            steering_wheel_dir: Vector3::new(0.0, 0.0, 1.0),
            smoke_pos: Vector3::ZERO,
            strips_l: Vec::new(),
            strips_r: Vec::new(),
            middle_axles: Vec::new(),
            side_axles: Vec::new(),
            wheels: Vec::new(),
            num_axles: 0,
            seats: Vec::new(),
            door_list: Vec::new(),
            lamps: Vec::new(),
            light_projectors: Vec::new(),
            deform_zones: Vec::new(),
            deform_zones_orig: Vec::new(),
            body_colls: Vec::new(),
            deform_events: Vec::new(),

            velocity: Vector3::ZERO,
            velocity_dir: Vector3::ZERO,
            angular_velocity: Vector3::ZERO,
            force_sum: Vector3::ZERO,
            torque_sum: Vector3::ZERO,
            speed: 0.0,
            velocity_angle: 0.0,
            mass: 1400.0,
            empty_mass: 1400.0,
            center_of_mass: Vector3::ZERO,
            empty_center_of_mass: Vector3::ZERO,
            center_of_mass_frac_x: 0.5,
            center_of_mass_frac_y: 0.2,
            center_of_mass_frac_z: 0.5,
            weight_force: Vector3::new(0.0, -14000.0, 0.0),
            inv_inertia: Vector3::new(1.0 / 2200.0, 1.0 / 2200.0, 1.0 / 1300.0),
            empty_inv_inertia: Vector3::new(1.0 / 2200.0, 1.0 / 2200.0, 1.0 / 1300.0),
            gravity: 10.0,

            init: CarInit::default(),
            init_flags: 0,
            detail_flags: VEHDETAIL_ALL,
            old_detail_flags: VEHDETAIL_ALL,
            control_mode: VEHCONTROL_NORMAL,
            vehicle_flags: 0,
            gear_flags: GEARF_CLUTCH_ON,
            damage_flags: 0,
            gear: 1,
            wanted_gear: 1,
            num_gears: 4,
            reverse_gear_ratio: 14.0,
            gear_ratios: [14.0, 14.0, 9.8, 6.5, 4.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            upshift_rotations: [0.0; 11],
            downshift_rotations: [0.0; 11],
            rotations: 0.0,
            prev_rotations: 0.0,
            min_rotations: 550.0 / 60.0,
            max_rotations: 4600.0 / 60.0,
            power_rotations: 4200.0 / 60.0,
            power_rotations_init: 4200.0 / 60.0,
            peak_start_rotations: 2800.0 / 60.0,
            peak_end_rotations: 3200.0 / 60.0,
            moment_at_idle: 80.0,
            moment_peak: 240.0,
            moment_at_power: 236.4,
            moment_at_max: 160.0,
            engine_power: 104_000.0,
            power_efficiency: 0.8,
            engine_braking: 100.0,
            engine_inertia: 0.24,
            idle_throttle: 0.1,
            engine_load: 0.0,
            engine_on: false,
            engine_starting: false,
            engine_stalled: false,
            start_timer: 0.0,
            cut_time: 0.028,
            motor_cut: false,
            motor_cut_engine_on: false,
            auto_gearing: true,
            wheelspin: false,
            wheel_grip_moment: 0.0,
            drive_wheel_grounded: false,
            drive_wheel_radius: 0.35,
            drive_wheel_circumference: 0.35 * VEHICLE_TAU,
            num_drive_wheels: 2.0,
            top_gear_speed: 37.0,

            clutch_moment: 340.0,
            clutch_disengage_rate: 4.0,
            clutch_engage_rate: 1.0 / 0.6,
            clutch_slip_rotations: 550.0 / 60.0,
            clutch_bite_rotations: 550.0 / 60.0,
            clutch_full_rotations: 2800.0 / 60.0,
            clutch_engagement: 1.0,
            clutch_smoothed: 1.0,
            clutch_value: 1.0,
            clutch_linearity: 0.5,
            brake_force: 6000.0,
            brake_ramp_time: 1.0,
            brake_timer: 0.0,
            brake_value: 0.0,
            forward_force_max: 0.0,
            brake_force_max: 0.0,
            side_force_max: 0.0,
            handbrake_force: 30_000.0,
            handbrake_ramp_time: 0.7,
            handbrake_timer: 0.0,
            handbrake_value: 0.0,
            handbrake_lock: false,
            handbrake_snd_played: false,
            steer_max_slow: 40.0 * (PI / 180.0),
            steer_max_fast: 30.0 * (PI / 180.0),
            steer_max: 40.0 * (PI / 180.0),
            steer_speed_slow: 60.0 * (PI / 180.0),
            steer_back_speed_slow: 100.0 * (PI / 180.0),
            steer_speed_fast: 60.0 * (PI / 180.0),
            steer_back_speed_fast: 100.0 * (PI / 180.0),
            steer_target: 0.0,
            steer: 0.0,
            steer_diff_max: 10.0 * (PI / 180.0),
            steer_diff: 0.0,
            steering_linearity: 0.5,
            turn_radius: 0.0,
            min_turn_radius: 1.0,
            power_forward: 0.0,
            power_reverse: 0.0,
            prev_power_forward: 0.0,
            prev_power_reverse: 0.0,
            power_forward_applied: 0.0,
            power_reverse_applied: 0.0,
            reverse_timer: 0.0,
            speed_limit: 1000.0,
            max_speed: 35.0 / 3.6,
            tank_size: 50.0,
            tank_fuel: 50.0,
            fuel_use_rate: 0.0,
            odometer: 0.0,
            step_distance: 0.0,
            time_step: 0.0,

            drag_coef: 0.6,
            drag_area: 1.63,
            downforce_front_coef: 1.2,
            downforce_front_area: 1.4,
            downforce_rear_coef: 1.2,
            downforce_rear_area: 1.4,
            downforce_front_pos: Vector3::ZERO,
            downforce_rear_pos: Vector3::ZERO,
            own_body_material: false,
            body_friction: 0.32,
            body_bounce: 1.0,
            own_bumps: false,
            traction_control_gear: 20,
            antilock: false,
            stability_control: false,
            has_roof: true,
            strip_speed: 1.0,
            exhaust_particle: 0,
            exhaust_speed_min: 0.2,
            exhaust_speed_max: 1.4,
            exhaust_timer: 0,
            smoke_timer: 0,
            puncture_timer: 30_000,
            rest_timer: 0,
            lock_count: 0,
            horn: false,
            siren: false,
            sounds_enabled: true,
            inside_view: false,
            inside_sounds: false,
            has_driver: false,
            model_rendered: true,
            analog_steer: false,
            analog_power: false,
            analog_brake: false,
            analog_clutch: false,
            wake_request: false,
            dynamic_colls_on: false,
            upper_coll_on: false,
            special_dynamic_colls: false,

            lights: 0,
            old_lights: 0,
            blink_on_time: 0.4,
            blink_off_time: 0.3,
            blink_timer: 0.0,
            indicator_steer_min: 0.2,
            flash_period: 0.3,
            flash_timer: 0.0,

            motor_power_factor: 1.0,
            motor_min_power_factor: 0.5,
            motor_energy: 100.0,
            motor_max_energy: 100.0,
            motor_absorb_pct: 85.0,
            motor_full_force: 140.0 / 3.6 * 1400.0,
            motor_min_force: 20.0 / 3.6 * 1400.0,
            smoke_energy: 60.0,
            heavy_smoke_energy: 30.0,
            smoke_max_speed: 35.0 / 3.6,
            smoke_particle: 0,
            heavy_smoke_particle: 0,
            gearbox_energy: 100.0,
            gearbox_max_energy: 100.0,
            gearbox_absorb_pct: 75.0,
            gearbox_full_force: 100.0 / 3.6 * 1400.0,
            gearbox_min_force: 20.0 / 3.6 * 1400.0,
            lamp_full_force: 50.0 / 3.6 * 1400.0,
            lamp_min_force: 10.0 / 3.6 * 1400.0,
            lamp_max_energy: 100.0,
            lamp_break_energy: 80.0,
            lamp_absorb_pct: 20.0,

            skid_spin_speed: 5.0 / 3.6,
            skid_spin_range: 10.0 / 3.6,
            skid_volume_rate: 2.5,
            skid_volume: 0.0,
            load_moment_min: 0.0,
            load_moment_max: 48.0,
            load_rise_rate: 0.0,
            load_fall_rate: 0.0,
            crash_forces_a: [0.0; 4],
            crash_airborne_a: [0; 4],
            crash_forces_b: [0.0; 4],
            crash_airborne_b: [0; 4],

            unknown_140: 0,
            unknown_150: 0,
            unknown_1a0: 0,
            unknown_2c4: Vector3::ZERO,
            unknown_2d0: 0.0,
            unknown_558: 0.0,
            wheel_rotation_updates: 0,
            sound_off_calls: 0,
        }
    }

    /// Adds a child frame to the vehicle's scene graph and returns its `FrameId`.
    pub fn add_frame(
        &mut self,
        name: impl Into<String>,
        kind: FrameKind,
        parent: Option<FrameId>,
    ) -> FrameId {
        let id = self.frames.len();
        let mut frame = SceneFrame::new(id, name, kind);
        frame.parent = parent;
        self.frames.push(frame);
        self.update_frame(id);
        id
    }

    /// Recomputes `local_matrix` and `world_matrix` for `frame_id` and its descendants.
    pub fn update_frame(&mut self, frame_id: FrameId) {
        if frame_id >= self.frames.len() {
            return;
        }
        self.frames[frame_id].recompute_local_matrix();
        let parent_world = self.compute_world_matrix(self.frames[frame_id].parent);
        let local = self.frames[frame_id].local_matrix;
        self.frames[frame_id].world_matrix = local.mul_affine(&parent_world);
        self.frames[frame_id].update_count = self.frames[frame_id].update_count.saturating_add(1);

        // Propagate to direct and nested children in breadth-first order.
        let mut stack = vec![frame_id];
        let mut visited = 0usize;
        while let Some(parent_id) = stack.pop() {
            visited += 1;
            if visited > self.frames.len().saturating_add(1) {
                break;
            }
            let pworld = self.frames[parent_id].world_matrix;
            for idx in 0..self.frames.len() {
                if !self.frames[idx].deleted && self.frames[idx].parent == Some(parent_id) {
                    self.frames[idx].recompute_local_matrix();
                    let lmat = self.frames[idx].local_matrix;
                    self.frames[idx].world_matrix = lmat.mul_affine(&pworld);
                    stack.push(idx);
                }
            }
        }
    }

    fn compute_world_matrix(&self, start: Option<FrameId>) -> Matrix4 {
        let mut chain = Vec::new();
        let mut cur = start;
        let mut steps = 0usize;
        while let Some(id) = cur {
            if id >= self.frames.len() || steps >= MAX_PARENT_WALK_DEPTH {
                break;
            }
            chain.push(id);
            cur = self.frames[id].parent;
            steps += 1;
        }
        let mut mat = Matrix4::IDENTITY;
        for &id in chain.iter().rev() {
            mat = self.frames[id].local_matrix.mul_affine(&mat);
        }
        mat
    }

    fn is_descendant_of(&self, frame_id: FrameId, ancestor: FrameId) -> bool {
        let mut cur = self.frames.get(frame_id).and_then(|f| f.parent);
        let mut steps = 0usize;
        while let Some(id) = cur {
            if id == ancestor {
                return true;
            }
            if id >= self.frames.len() || steps >= MAX_PARENT_WALK_DEPTH {
                break;
            }
            cur = self.frames[id].parent;
            steps += 1;
        }
        false
    }

    fn enum_frames_under(&self, root: FrameId, kinds: &[FrameKind], pattern: &str) -> Vec<FrameId> {
        let mut out = Vec::new();
        for f in &self.frames {
            if f.deleted || !kinds.contains(&f.kind) {
                continue;
            }
            if !self.is_descendant_of(f.id, root) {
                continue;
            }
            let suffix = self.frame_short_name(&f.name);
            if wildcard_match(pattern, suffix) {
                out.push(f.id);
            }
        }
        out
    }

    fn find_first_frame_under(
        &self,
        root: FrameId,
        kinds: &[FrameKind],
        pattern: &str,
    ) -> Option<FrameId> {
        self.enum_frames_under(root, kinds, pattern)
            .into_iter()
            .next()
    }

    fn frame_short_name<'a>(&self, full_name: &'a str) -> &'a str {
        if !self.frame_name.is_empty() {
            if let Some(rest) = full_name.strip_prefix(&self.frame_name) {
                if let Some(after_dot) = rest.strip_prefix('.') {
                    return after_dot;
                }
            }
        }
        full_name
    }

    fn load_texture(&mut self, name: &str) -> Option<TextureId> {
        if name.is_empty() || self.missing_textures.contains(name) {
            return None;
        }
        let id = self.next_texture_id;
        self.next_texture_id = self.next_texture_id.saturating_add(1).max(1);
        self.loaded_textures.push(name.to_string());
        Some(id)
    }

    fn set_frame_on(&mut self, id: FrameId, on: bool) {
        if let Some(f) = self.frames.get_mut(id) {
            f.on = on;
        }
    }

    fn link_frame(&mut self, id: FrameId, parent: Option<FrameId>) {
        if let Some(f) = self.frames.get_mut(id) {
            f.parent = parent;
        }
    }

    fn delete_frame(&mut self, id: FrameId) {
        if let Some(f) = self.frames.get_mut(id) {
            f.parent = None;
            f.deleted = true;
        }
    }

    fn trigger_wake_up(&self) {
        if let Some(cb) = self.wake_up {
            cb(self.callback_context);
        }
    }

    // =========================================================================
    // 1. C_Vehicle::InitRest (0x004bfa50 / RVA 0xbfa50)
    // =========================================================================
    /// Completes vehicle initialization: model axes, steering wheel, motor smoke,
    /// track strips, wheel rest positions, deform zones, seat window links, lights,
    /// and default `S_CARINIT` parameters.
    pub fn init_rest(&mut self) -> bool {
        if self.model_frame >= self.frames.len() {
            return false;
        }
        let mpos = self.frames[self.model_frame].local_pos;
        let mrot = self.frames[self.model_frame].local_rot;
        let rot_matrix = mrot.rotation_matrix();
        self.model_pos = mpos;
        self.model_dir = Vector3::new(0.0, 0.0, 1.0).transform(&rot_matrix);
        self.model_right = Vector3::new(1.0, 0.0, 0.0).transform(&rot_matrix);
        self.model_up = Vector3::new(0.0, 1.0, 0.0).transform(&rot_matrix);

        // Steering wheel ("SWHEEL")
        self.steering_wheel =
            self.find_first_frame_under(self.model_frame, &[FrameKind::Visual], "SWHEEL");
        if let Some(sw) = self.steering_wheel {
            self.steering_wheel_dir = self.frames[sw].local_dir();
        }

        // Motor smoke ("SMOKE_MOTOR")
        let smoke =
            self.find_first_frame_under(self.model_frame, &[FrameKind::Dummy], "SMOKE_MOTOR");
        if let Some(smoke_id) = smoke {
            let body_local = self
                .body_frame
                .and_then(|bf| self.frames.get(bf))
                .map(|f| f.local_matrix)
                .unwrap_or(Matrix4::IDENTITY);
            self.smoke_pos = self.frames[smoke_id].local_pos.transform(&body_local);
            self.delete_frame(smoke_id);
        } else {
            self.smoke_pos = Vector3::ZERO;
        }

        // Track strips (left and right)
        let name_len = self.frame_name.len();
        self.collect_strips("STRIPL*", 0, true, false, name_len);
        self.collect_strips("STRIPML*", STRIPKIND_MIDDLE, true, true, name_len);
        self.collect_strips("STRIPFL*", STRIPKIND_FRONT, true, true, name_len);
        self.collect_strips("STRIPBL*", STRIPKIND_BACK, true, true, name_len);
        self.collect_strips("STRIPR*", 0, false, false, name_len);
        self.collect_strips("STRIPMR*", STRIPKIND_MIDDLE, false, true, name_len);
        self.collect_strips("STRIPFR*", STRIPKIND_FRONT, false, true, name_len);
        self.collect_strips("STRIPBR*", STRIPKIND_BACK, false, true, name_len);

        // Wheel rest positions
        for w in &mut self.wheels {
            if let Some(parent_frame) = self.frames.get(w.parent) {
                w.pos = parent_frame.local_pos;
            }
            w.compression = 0.0;
            w.ground_velocity.zero();
            w.roll_dir.zero();
            w.roll_angle = 0.0;
        }

        self.auto_gearing = true;

        // Deform zones
        self.enum_deform_zones();
        self.prepare_deform_zones();

        // Bind each seat's door window to its deform zone index
        for s in (0..self.seats.len()).rev() {
            if let Some(door_idx) = self.seats[s].door_index {
                if let Some(door) = self.door_list.get_mut(door_idx) {
                    if let Some(win_id) = door.window {
                        for z in (0..self.deform_zones.len()).rev() {
                            if self.deform_zones[z].frame == win_id {
                                door.window_zone = z as u16;
                                break;
                            }
                        }
                    }
                }
            }
        }

        // Lights and special projectors
        self.init_lights();

        // Default S_CARINIT parameters (matching C_Vehicle.cpp lines 655-873)
        let mut init = CarInit {
            mass: 1400.0,
            engine_power: 130.0,
            power_pct: 80.0,
            power_rotations: 4200.0,
            max_rotations: 4600.0,
            min_rotations: 550.0,
            moment_peak: 240.0,
            moment_at_idle: 80.0,
            moment_at_max: 160.0,
            peak_start_rotations: 2800.0,
            peak_end_rotations: 3200.0,
            engine_braking: 100.0,
            engine_inertia: 0.24,
            clutch_moment: 340.0,
            clutch_disengage_time: 0.25,
            clutch_engage_time: 0.6,
            clutch_slip_rotations: 550.0,
            clutch_bite_rotations: 550.0,
            clutch_full_rotations: 2800.0,
            num_gears: 4.0,
            drag_coef: 0.6,
            drag_area: 1.63,
            downforce_front_coef: 1.2,
            downforce_front_area: 1.4,
            downforce_rear_coef: 1.2,
            downforce_rear_area: 1.4,
            steer_max_slow: 40.0,
            steer_max_fast: 30.0,
            steer_diff_max: 10.0,
            steer_speed_slow: 60.0,
            steer_back_speed_slow: 100.0,
            steer_speed_fast: 60.0,
            steer_back_speed_fast: 100.0,
            center_of_mass_frac_x: 0.5,
            center_of_mass_frac_y: 0.2,
            center_of_mass_frac_z: 0.5,
            tank_size: 50.0,
            fuel_consumption: 17.5,
            traction_control_gear: 20,
            antilock: false,
            stability_control: false,
            fixed_steering: false,
            strip_speed: 1.0,
            has_roof: true,
            exhaust_particle: 0,
            max_speed: 35.0,
            exhaust_speed_min: 0.2,
            exhaust_speed_max: 1.4,
            unknown_610: 0.0,
            unknown_614: 3.0,
            unknown_618: -4.0,
            unknown_61c: 2.0,
            own_bumps: true,
            bump_flat_max: 20.0,
            bump_flat_min: 10.0,
            bump_len_max: 2.0,
            bump_len_min: 1.0,
            bump_height_max: 0.02,
            gravity: 10.0,
            inertia_y: 2200.0,
            inertia_z: 1300.0,
            inertia_x: 2200.0,
            brake_ramp_time: 1.0,
            brake_force: 6.0,
            handbrake_force: 30.0,
            handbrake_ramp_time: 0.7,
            own_body_material: true,
            body_friction: 0.32,
            body_bounce: 1.0,
            motor_full_speed: 140.0,
            motor_min_speed: 20.0,
            motor_max_energy: 100.0,
            motor_absorb_pct: 85.0,
            motor_min_power_factor: 0.5,
            smoke_energy: 60.0,
            heavy_smoke_energy: 30.0,
            smoke_max_speed: 35.0,
            smoke_particle: 0,
            gearbox_full_speed: 100.0,
            gearbox_min_speed: 20.0,
            gearbox_max_energy: 100.0,
            gearbox_absorb_pct: 75.0,
            wheel_full_speed: 100.0,
            wheel_min_speed: 30.0,
            wheel_max_energy: 100.0,
            wheel_absorb_pct: 50.0,
            wheel_bend_angle_max: 15.0,
            wheel_bend_energy: 60.0,
            body_full_speed: 70.0,
            body_min_speed: 10.0,
            body_absorb_pct: 30.0,
            body_max_deform_x: 30.0,
            body_max_deform_y: 30.0,
            body_max_deform_z: 30.0,
            bumper_full_speed: 100.0,
            bumper_min_speed: 10.0,
            bumper_max_energy: 100.0,
            bumper_absorb_pct: 30.0,
            bumper_max_deform_x: 10.0,
            bumper_max_deform_y: 10.0,
            bumper_max_deform_z: 30.0,
            glass_full_speed: 30.0,
            glass_min_speed: 10.0,
            glass_max_energy: 100.0,
            glass_absorb_pct: 0.0,
            glass_max_deform_x: 5.0,
            glass_max_deform_y: 5.0,
            glass_max_deform_z: 5.0,
            glass_break_energy: 80.0,
            glass_texture: "2ft19r.bmp".to_string(),
            glass_alpha_texture: "2ft19r+.bmp".to_string(),
            light_full_speed: 50.0,
            light_min_speed: 10.0,
            light_max_energy: 100.0,
            light_break_energy: 80.0,
            light_absorb_pct: 20.0,
            light_max_deform_x: 5.0,
            light_max_deform_y: 5.0,
            light_max_deform_z: 5.0,
            spz_full_speed: 50.0,
            spz_min_speed: 10.0,
            spz_max_energy: 100.0,
            spz_absorb_pct: 20.0,
            spz_max_deform_x: 5.0,
            spz_max_deform_y: 5.0,
            spz_max_deform_z: 5.0,
            mirror_full_speed: 50.0,
            mirror_min_speed: 10.0,
            mirror_max_energy: 100.0,
            mirror_absorb_pct: 20.0,
            mirror_max_deform_x: 5.0,
            mirror_max_deform_y: 5.0,
            mirror_max_deform_z: 5.0,
            wing_full_speed: 50.0,
            wing_min_speed: 10.0,
            wing_max_energy: 100.0,
            wing_absorb_pct: 20.0,
            wing_max_deform_x: 10.0,
            wing_max_deform_y: 5.0,
            wing_max_deform_z: 10.0,
            door_full_speed: 50.0,
            door_min_speed: 10.0,
            door_max_energy: 100.0,
            door_absorb_pct: 20.0,
            door_max_deform_x: 10.0,
            door_max_deform_y: 5.0,
            door_max_deform_z: 10.0,
            roof_full_speed: 50.0,
            roof_min_speed: 10.0,
            roof_max_energy: 100.0,
            roof_absorb_pct: 20.0,
            roof_max_deform_x: 10.0,
            roof_max_deform_y: 5.0,
            roof_max_deform_z: 10.0,
            skid_spin_speed: 5.0,
            skid_spin_range: 10.0,
            skid_volume_rate: 2.5,
            load_moment_min_pct: 0.0,
            load_moment_max_pct: 20.0,
            ..CarInit::default()
        };
        init.gear_ratios[0] = 14.0;
        init.gear_ratios[1] = 14.0;
        init.gear_ratios[2] = 9.8;
        init.gear_ratios[3] = 6.5;
        init.gear_ratios[4] = 4.5;
        init.upshift_rotations_pct[1] = 75.0;
        init.upshift_rotations_pct[2] = 75.8;
        init.upshift_rotations_pct[3] = 80.2;
        init.downshift_rotations_pct[2] = 20.5;
        init.downshift_rotations_pct[3] = 20.9;
        init.downshift_rotations_pct[4] = 20.5;

        let axles = self.num_axles.min(10);
        for axle in 0..axles {
            init.spring_stiffness[axle] = 50.0;
            init.spring_length[axle] = 0.2;
            init.damping_extend[axle] = 800.0;
            init.damping_compress[axle] = 2000.0;
            init.tyre_id[axle] = 0;
            init.grip_max[axle] = 12.0;
            init.slip_angle[axle] = 9.0;
            init.skid_factor[axle] = 0.9;
            init.spin_speed[axle] = 40.0;
            init.grip_long_min[axle] = 0.8;
            init.grip_long_max[axle] = 1.5;
            init.grip_lat_min[axle] = 0.8;
            init.grip_lat_max[axle] = 1.5;
            init.rolling_friction[axle] = 0.02;
            init.flat_grip_max[axle] = 12.0;
            init.flat_slip_angle[axle] = 9.0;
            init.flat_skid_factor[axle] = 0.9;
            init.flat_spin_speed[axle] = 30.0;
            init.flat_grip_long_min[axle] = 0.45;
            init.flat_grip_long_max[axle] = 1.1;
            init.flat_grip_lat_min[axle] = 0.45;
            init.flat_grip_lat_max[axle] = 1.1;
            init.flat_rolling_friction[axle] = 0.1;
            init.steer_pct[axle] = 100.0;
            if axle == 1 {
                init.axle_drive[1] = true;
            } else if axle == 0 {
                init.axle_steered[0] = true;
            }
            if axles > 0 && axle == axles - 1 {
                init.axle_handbrake[axle] = true;
            }
            if axle < 1 {
                init.brake_pct_left[axle] = 100.0;
                init.brake_pct_right[axle] = 100.0;
            } else {
                init.brake_pct_left[axle] = 80.0;
                init.brake_pct_right[axle] = 80.0;
            }
            init.skid_angle[axle] = 20.0;
            init.skid_snd_angle_min[axle] = 6.0;
            init.skid_snd_angle_max[axle] = 17.0;
        }

        self.apply_init_car(&mut init, 0)
    }

    fn collect_strips(
        &mut self,
        pattern: &str,
        kind: i16,
        left: bool,
        dynamic: bool,
        name_len: usize,
    ) {
        let found = self.enum_frames_under(self.model_frame, &[FrameKind::Visual], pattern);
        for fid in found {
            let mut strip = StripState {
                frame: fid,
                length: 0.0,
                number: 0,
                kind,
            };
            if dynamic {
                let bbox = self.frames[fid].bbox;
                strip.length = bbox.max.z - bbox.min.z;
                let fname = self.frames[fid].name.as_str();
                let num_str = fname
                    .get(name_len.saturating_add(8)..)
                    .unwrap_or_else(|| self.frame_short_name(fname).get(7..).unwrap_or(""));
                let base_num = parse_c_int(num_str).max(0) as u32;
                let doubled = base_num.saturating_mul(2);
                strip.number = (if left {
                    doubled
                } else {
                    doubled.saturating_add(1)
                })
                .min(u16::MAX as u32) as u16;
            }
            if left {
                self.strips_l.push(strip);
            } else {
                self.strips_r.push(strip);
            }
        }
    }

    fn enum_deform_zones(&mut self) {
        let visuals = self.enum_frames_under(self.model_frame, &[FrameKind::Visual], "*");
        for fid in visuals {
            let prop = self.frames[fid].property.clone();
            if let Some(zone_type) = parse_deform_zone_type(&prop) {
                let mesh = self.frames[fid].mesh.clone().unwrap_or_default();
                self.deform_zones.push(DeformZone {
                    frame: fid,
                    mesh,
                    material_id: None,
                    zone_type,
                    ..DeformZone::default()
                });
            }
        }
    }

    fn prepare_deform_zones(&mut self) {
        let len = self.deform_zones.len();
        if len > 0 {
            let mut last = len - 1;
            for i in (0..len).rev() {
                if self.deform_zones[i].zone_type == DEFZONE_BUMPER {
                    if i < last {
                        self.deform_zones.swap(i, last);
                    }
                    last = last.saturating_sub(1);
                }
            }
        }
        self.deform_zones_orig.clear();
        for z in &mut self.deform_zones {
            let mut orig = z.clone();
            if orig.mesh.lods.len() > 2 {
                orig.mesh.lods.truncate(2);
            }
            if z.zone_type == DEFZONE_GLASS {
                if let Some(lod0) = orig.mesh.lods.first() {
                    orig.material_id = lod0.material_id;
                    z.material_id = lod0.material_id;
                }
            }
            self.deform_zones_orig.push(orig);
        }
    }

    fn init_lights(&mut self) {
        struct LightCategory {
            pattern: &'static str,
            fixed_type: Option<u16>,
            sided_types: Option<(u16, u16)>,
        }
        let categories = [
            LightCategory {
                pattern: "LIGHTRE*",
                fixed_type: Some(LIGHTTYPE_REAR),
                sided_types: None,
            },
            LightCategory {
                pattern: "LIGHTIN*",
                fixed_type: None,
                sided_types: Some((LIGHTTYPE_INDICATOR_R, LIGHTTYPE_INDICATOR_L)),
            },
            LightCategory {
                pattern: "LIGHTBI*",
                fixed_type: None,
                sided_types: Some((LIGHTTYPE_BACK_INDICATOR_R, LIGHTTYPE_BACK_INDICATOR_L)),
            },
            LightCategory {
                pattern: "LIGHTLI*",
                fixed_type: None,
                sided_types: Some((LIGHTTYPE_LIGHT_R, LIGHTTYPE_LIGHT_L)),
            },
            LightCategory {
                pattern: "LIGHTBR*",
                fixed_type: Some(LIGHTTYPE_BRAKE),
                sided_types: None,
            },
            LightCategory {
                pattern: "LIGHTBA*",
                fixed_type: Some(LIGHTTYPE_REVERSE),
                sided_types: None,
            },
        ];
        let (inv_model, _) = self.frames[self.model_frame].world_matrix.inverse();

        for cat in &categories {
            let pattern = cat.pattern;
            let fixed_type = cat.fixed_type;
            let sided_types = cat.sided_types;
            let found = self.enum_frames_under(
                self.model_frame,
                &[FrameKind::Visual, FrameKind::Dummy],
                pattern,
            );
            for fid in found {
                let billboard = self.find_first_frame_under(
                    fid,
                    &[
                        FrameKind::Model,
                        FrameKind::Visual,
                        FrameKind::Dummy,
                        FrameKind::Light,
                        FrameKind::Projector,
                        FrameKind::Sector,
                    ],
                    "BILLBOARD*",
                );
                if let Some(bb) = billboard {
                    self.set_frame_on(bb, false);
                }
                let mut proj_light = None;
                let projector = self.create_light_projector(fid, &mut proj_light);
                if let Some(p) = projector {
                    self.set_frame_on(p, false);
                }
                let light_type = if let Some(t) = fixed_type {
                    t
                } else if let Some((pos_x_type, neg_x_type)) = sided_types {
                    let local = self.frames[fid].world_pos().transform(&inv_model);
                    if local.x > 0.0 {
                        pos_x_type
                    } else {
                        neg_x_type
                    }
                } else {
                    0
                };
                self.lamps.push(VehicleLamp {
                    frame: fid,
                    billboard,
                    projector,
                    projector_light: proj_light,
                    light_type,
                    deform_zone: u16::MAX,
                    flags: 0,
                    energy: 0.0,
                    projector_index: 0,
                });
            }
        }

        // Tie each lamp to its deform zone (direct DEFZONE_LIGHT or ancestor deform zone)
        for k in (0..self.lamps.len()).rev() {
            self.lamps[k].deform_zone = u16::MAX;
            let lamp_frame = self.lamps[k].frame;
            let mut matched = false;
            for j in (0..self.deform_zones.len()).rev() {
                if lamp_frame == self.deform_zones[j].frame
                    && self.deform_zones[j].zone_type == DEFZONE_LIGHT
                {
                    self.lamps[k].deform_zone = j as u16;
                    matched = true;
                    break;
                }
            }
            if !matched {
                let mut parent = self.frames.get(lamp_frame).and_then(|f| f.parent);
                let mut steps = 0usize;
                while let Some(pid) = parent {
                    if pid == self.model_frame || steps >= MAX_PARENT_WALK_DEPTH {
                        break;
                    }
                    let mut found_z = false;
                    for j in (0..self.deform_zones.len()).rev() {
                        if pid == self.deform_zones[j].frame {
                            self.lamps[k].deform_zone = j as u16;
                            found_z = true;
                            break;
                        }
                    }
                    if found_z {
                        break;
                    }
                    parent = self.frames.get(pid).and_then(|f| f.parent);
                    steps += 1;
                }
            }
        }

        // Special projectors ("PROJECTOR*" dummies with 2 "LIGHT*" children)
        let proj_frames =
            self.enum_frames_under(self.model_frame, &[FrameKind::Dummy], "PROJECTOR*");
        for pf in proj_frames {
            let pair = self.enum_frames_under(pf, &[FrameKind::Visual, FrameKind::Dummy], "LIGHT*");
            if pair.len() != 2 {
                continue;
            }
            let a = (0..self.lamps.len()).rev().find(|&idx| {
                self.lamps[idx].frame == pair[0] && self.lamps[idx].projector.is_none()
            });
            let b = (0..self.lamps.len()).rev().find(|&idx| {
                self.lamps[idx].frame == pair[1] && self.lamps[idx].projector.is_none()
            });
            if let (Some(ai), Some(bi)) = (a, b) {
                if ai == bi {
                    continue;
                }
                let mut pl = None;
                let proj = self.create_special_light_projector(pf, &mut pl);
                self.lamps[ai].projector = proj;
                self.lamps[ai].projector_light = pl;
                self.lamps[bi].projector = proj;
                self.lamps[bi].projector_light = pl;
                if proj.is_some() {
                    let p_idx = self.light_projectors.len().saturating_sub(1) as u16;
                    self.lamps[ai].flags |= LIGHTF_SPECIAL_PROJECTOR;
                    self.lamps[bi].flags |= LIGHTF_SPECIAL_PROJECTOR;
                    self.lamps[ai].projector_index = p_idx;
                    self.lamps[bi].projector_index = p_idx;
                }
            }
        }
    }

    /// Applies `S_CARINIT` parameters (helper used by `InitRest`).
    fn apply_init_car(&mut self, init: &mut CarInit, flags: u32) -> bool {
        let force = (flags & INITCARF_FORCE) != 0;

        self.unknown_2c4 = Vector3::new(init.unknown_610, init.unknown_614, init.unknown_618);
        self.unknown_2d0 = init.unknown_61c;
        self.has_roof = init.has_roof;
        self.own_body_material = init.own_body_material;

        if init.body_friction < 0.0 || !init.body_friction.is_finite() {
            if !force {
                return false;
            }
            init.body_friction = self.body_friction;
        } else {
            self.body_friction = init.body_friction;
        }
        if init.body_bounce < 1.0 || !init.body_bounce.is_finite() {
            if !force {
                return false;
            }
            init.body_bounce = self.body_bounce;
        } else {
            self.body_bounce = init.body_bounce;
        }

        self.traction_control_gear = init.traction_control_gear;
        self.antilock = init.antilock;
        self.stability_control = init.stability_control;
        self.control_mode = if init.fixed_steering {
            VEHCONTROL_FIXED_STEERING
        } else {
            VEHCONTROL_NORMAL
        };
        self.strip_speed = init.strip_speed;

        if init.exhaust_particle < 0 {
            if !force {
                return false;
            }
            init.exhaust_particle = self.exhaust_particle;
        } else {
            self.exhaust_particle = init.exhaust_particle;
        }
        if init.max_speed < 0.0 || !init.max_speed.is_finite() {
            if !force {
                return false;
            }
            init.max_speed = self.max_speed * 3.6;
        } else {
            self.max_speed = init.max_speed / 3.6;
        }
        if init.exhaust_speed_min < 0.0 || !init.exhaust_speed_min.is_finite() {
            if !force {
                return false;
            }
            init.exhaust_speed_min = self.exhaust_speed_min;
        } else {
            self.exhaust_speed_min = init.exhaust_speed_min;
        }
        if init.exhaust_speed_max < init.exhaust_speed_min || !init.exhaust_speed_max.is_finite() {
            if !force {
                return false;
            }
            init.exhaust_speed_max = self.exhaust_speed_max;
        } else {
            self.exhaust_speed_max = init.exhaust_speed_max;
        }

        if init.inertia_y <= 0.0 || !init.inertia_y.is_finite() {
            if !force {
                return false;
            }
            init.inertia_y = safe_inv(self.empty_inv_inertia.y);
        } else {
            self.empty_inv_inertia.y = 1.0 / init.inertia_y;
        }
        if init.inertia_z <= 0.0 || !init.inertia_z.is_finite() {
            if !force {
                return false;
            }
            init.inertia_z = safe_inv(self.empty_inv_inertia.z);
        } else {
            self.empty_inv_inertia.z = 1.0 / init.inertia_z;
        }
        if init.inertia_x <= 0.0 || !init.inertia_x.is_finite() {
            if !force {
                return false;
            }
            init.inertia_x = safe_inv(self.empty_inv_inertia.x);
        } else {
            self.empty_inv_inertia.x = 1.0 / init.inertia_x;
        }
        self.inv_inertia = self.empty_inv_inertia;

        for (init_frac, field) in [
            (
                &mut init.center_of_mass_frac_z,
                &mut self.center_of_mass_frac_z,
            ),
            (
                &mut init.center_of_mass_frac_y,
                &mut self.center_of_mass_frac_y,
            ),
            (
                &mut init.center_of_mass_frac_x,
                &mut self.center_of_mass_frac_x,
            ),
        ] {
            if !init_frac.is_finite() || *init_frac < 0.0 || *init_frac > 1.001 {
                if !force {
                    return false;
                }
                *init_frac = *field;
            } else {
                *field = *init_frac;
            }
            if *field > 1.0 {
                *field = 1.0;
            }
        }
        self.empty_center_of_mass = Vector3::new(
            (self.box_max.x - self.box_min.x) * self.center_of_mass_frac_x + self.box_min.x,
            (self.box_max.y - self.box_min.y) * self.center_of_mass_frac_y + self.box_min.y,
            (self.box_max.z - self.box_min.z) * self.center_of_mass_frac_z + self.box_min.z,
        );
        self.center_of_mass = self.empty_center_of_mass;

        if init.gravity <= 0.0 || !init.gravity.is_finite() {
            if !force {
                return false;
            }
            init.gravity = self.gravity;
        } else {
            self.gravity = init.gravity;
        }
        if init.mass <= 0.0 || !init.mass.is_finite() {
            if !force {
                return false;
            }
            init.mass = self.empty_mass;
        } else {
            self.empty_mass = init.mass;
        }
        self.mass = self.empty_mass;
        self.weight_force = Vector3::new(0.0, -self.mass * self.gravity, 0.0);

        if init.brake_ramp_time <= 0.0 || !init.brake_ramp_time.is_finite() {
            if !force {
                return false;
            }
            init.brake_ramp_time = self.brake_ramp_time;
        } else {
            self.brake_ramp_time = init.brake_ramp_time;
        }
        if init.brake_force < 0.0 || !init.brake_force.is_finite() {
            if !force {
                return false;
            }
            init.brake_force = self.brake_force * 0.001;
        } else {
            self.brake_force = init.brake_force * 1000.0;
        }
        if init.handbrake_ramp_time <= 0.0 || !init.handbrake_ramp_time.is_finite() {
            if !force {
                return false;
            }
            init.handbrake_ramp_time = self.handbrake_ramp_time;
        } else {
            self.handbrake_ramp_time = init.handbrake_ramp_time;
        }
        if init.handbrake_force < 0.0 || !init.handbrake_force.is_finite() {
            if !force {
                return false;
            }
            init.handbrake_force = self.handbrake_force * 0.001;
        } else {
            self.handbrake_force = init.handbrake_force * 1000.0;
        }

        self.drive_wheel_radius = 0.0001;
        self.drive_wheel_circumference = 0.01;
        let axles = self.num_axles.min(10);
        for i in 0..axles {
            for j in (2 * i)..(2 * i + 2).min(self.wheels.len()) {
                if init.spring_stiffness[i] <= 0.0 {
                    if !force {
                        return false;
                    }
                    init.spring_stiffness[i] = self.wheels[j].spring_stiffness * 0.001;
                } else {
                    self.wheels[j].spring_stiffness = init.spring_stiffness[i] * 1000.0;
                }
                if init.spring_length[i] <= 0.009 {
                    if !force {
                        return false;
                    }
                    init.spring_length[i] = self.wheels[j].spring_length;
                } else {
                    self.wheels[j].spring_length = init.spring_length[i];
                }
                if init.damping_extend[i] <= 0.0 {
                    if !force {
                        return false;
                    }
                    init.damping_extend[i] = self.wheels[j].damping_extend;
                } else {
                    self.wheels[j].damping_extend = init.damping_extend[i];
                }
                if init.damping_compress[i] <= 0.0 {
                    if !force {
                        return false;
                    }
                    init.damping_compress[i] = self.wheels[j].damping_compress;
                } else {
                    self.wheels[j].damping_compress = init.damping_compress[i];
                }
                if init.tyre_id[i] < 0 {
                    if !force {
                        return false;
                    }
                    init.tyre_id[i] = 0;
                } else {
                    self.wheels[j].tyre_id = init.tyre_id[i];
                }
                let found_tyre = self
                    .v_tyre
                    .iter()
                    .rposition(|t| t.id == self.wheels[j].tyre_id);
                if let Some(ti) = found_tyre {
                    self.wheels[j].tyre = ti as i32;
                } else {
                    self.wheels[j].tyre = -1;
                    self.wheels[j].tyre_id = -1;
                }
                self.wheels[j].material = 0;
                self.wheels[j].grip_max = init.grip_max[i] * 1000.0;
                self.wheels[j].slip_angle = init.slip_angle[i] * (PI / 180.0);
                self.wheels[j].skid_factor = init.skid_factor[i];
                self.wheels[j].spin_speed = init.spin_speed[i] / 3.6;
                self.wheels[j].grip_long_max = init.grip_long_max[i];
                self.wheels[j].grip_long_range = init.grip_long_max[i] - init.grip_long_min[i];
                self.wheels[j].grip_lat_max = init.grip_lat_max[i];
                self.wheels[j].grip_lat_range = init.grip_lat_max[i] - init.grip_lat_min[i];
                self.wheels[j].rolling_friction = init.rolling_friction[i];
                self.wheels[j].flat_grip_max = init.flat_grip_max[i] * 1000.0;
                self.wheels[j].flat_slip_angle = init.flat_slip_angle[i] * (PI / 180.0);
                self.wheels[j].flat_skid_factor = init.flat_skid_factor[i];
                self.wheels[j].flat_spin_speed = init.flat_spin_speed[i] / 3.6;
                self.wheels[j].flat_grip_long_max = init.flat_grip_long_max[i];
                self.wheels[j].flat_grip_long_range =
                    init.flat_grip_long_max[i] - init.flat_grip_long_min[i];
                self.wheels[j].flat_grip_lat_max = init.flat_grip_lat_max[i];
                self.wheels[j].flat_grip_lat_range =
                    init.flat_grip_lat_max[i] - init.flat_grip_lat_min[i];
                self.wheels[j].flat_rolling_friction = init.flat_rolling_friction[i];
                self.wheels[j].steer_ratio = init.steer_pct[i] / 100.0;

                if init.axle_drive[i] {
                    self.wheels[j].flags |= WHEELF_DRIVE;
                } else {
                    self.wheels[j].flags &= !WHEELF_DRIVE;
                }
                if init.axle_steered[i] {
                    self.wheels[j].flags |= WHEELF_STEERED;
                } else {
                    self.wheels[j].flags &= !WHEELF_STEERED;
                }
                if init.axle_handbrake[i] {
                    self.wheels[j].flags |= WHEELF_HANDBRAKE;
                } else {
                    self.wheels[j].flags &= !WHEELF_HANDBRAKE;
                }
                self.wheels[j].flags &= !WHEELF_STRIP;
                let has_strip = self
                    .strips_l
                    .iter()
                    .chain(self.strips_r.iter())
                    .any(|s| (s.kind & STRIPF_DYNAMIC) != 0 && s.number as usize == j);
                if has_strip {
                    self.wheels[j].flags |= WHEELF_STRIP;
                }
                if j % 2 == 1 {
                    self.wheels[j].brake_force = init.brake_pct_right[i] * self.brake_force / 100.0;
                } else {
                    self.wheels[j].brake_force = init.brake_pct_left[i] * self.brake_force / 100.0;
                }
                self.wheels[j].skid_angle = init.skid_angle[i] * (PI / 180.0);
                if init.skid_snd_angle_min[i] > init.skid_snd_angle_max[i] {
                    return false;
                }
                self.wheels[j].skid_snd_angle_min = init.skid_snd_angle_min[i] * (PI / 180.0);
                self.wheels[j].skid_snd_angle_max = init.skid_snd_angle_max[i] * (PI / 180.0);
                if (self.wheels[j].flags & WHEELF_DRIVE) != 0 {
                    let circumference = self.wheels[j].radius * VEHICLE_TAU;
                    if circumference > self.drive_wheel_circumference {
                        self.drive_wheel_circumference = circumference;
                        self.drive_wheel_radius = self.wheels[j].radius;
                    }
                }
                self.wheels[j].bump_flat_max = init.bump_flat_max;
                self.wheels[j].bump_flat_min = init.bump_flat_min;
                self.wheels[j].bump_len_max = init.bump_len_max;
                self.wheels[j].bump_len_min = init.bump_len_min;
                self.wheels[j].bump_height_max = init.bump_height_max;
            }
        }
        self.own_bumps = init.own_bumps;
        self.forward_force_max = self.wheels.iter().map(|w| w.brake_force).sum();
        self.num_drive_wheels = self
            .wheels
            .iter()
            .filter(|w| (w.flags & WHEELF_DRIVE) != 0)
            .count() as f32;
        if (self.init_flags & VEHINITF_NO_RUNNING_GEAR) == 0 && self.num_drive_wheels == 0.0 {
            return false;
        }

        // Steering & aerodynamics
        self.steer_max_slow = init.steer_max_slow * (PI / 180.0);
        self.steer_max_fast = init.steer_max_fast * (PI / 180.0);
        self.steer_diff_max = init.steer_diff_max * (PI / 180.0);
        self.steer_speed_slow = init.steer_speed_slow * (PI / 180.0);
        self.steer_back_speed_slow = init.steer_back_speed_slow * (PI / 180.0);
        self.steer_speed_fast = init.steer_speed_fast * (PI / 180.0);
        self.steer_back_speed_fast = init.steer_back_speed_fast * (PI / 180.0);
        self.drag_coef = init.drag_coef;
        self.drag_area = init.drag_area;
        self.downforce_front_coef = init.downforce_front_coef;
        self.downforce_front_area = init.downforce_front_area;
        self.downforce_rear_coef = init.downforce_rear_coef;
        self.downforce_rear_area = init.downforce_rear_area;
        self.downforce_front_pos = Vector3::new(
            self.empty_center_of_mass.x,
            self.empty_center_of_mass.y,
            self.box_max.z,
        );
        self.downforce_rear_pos = Vector3::new(
            self.empty_center_of_mass.x,
            self.empty_center_of_mass.y,
            self.box_min.z,
        );

        // Engine RPMs (RPM -> RPS) & clutch
        self.power_rotations_init = init.power_rotations / 60.0;
        self.max_rotations = init.max_rotations / 60.0;
        self.min_rotations = init.min_rotations / 60.0;
        self.unknown_558 = self.min_rotations * 0.5;
        self.clutch_moment = init.clutch_moment;
        self.clutch_disengage_rate = safe_inv(init.clutch_disengage_time);
        self.clutch_engage_rate = safe_inv(init.clutch_engage_time);
        self.clutch_slip_rotations = init.clutch_slip_rotations / 60.0;
        self.clutch_bite_rotations = init.clutch_bite_rotations / 60.0;
        self.clutch_full_rotations = init.clutch_full_rotations / 60.0;

        // Gears
        if !init.num_gears.is_finite() || init.num_gears < 1.0 || init.num_gears > 10.0 {
            if !force {
                return false;
            }
            init.num_gears = self.num_gears as f32;
        } else {
            self.num_gears = init.num_gears as i32;
        }
        for i in 1..11 {
            self.gear_ratios[i] = init.gear_ratios[i];
        }
        self.reverse_gear_ratio = init.gear_ratios[0];
        self.gear_ratios[0] = self.gear_ratios[1];
        let top_ratio = self.gear_ratios[self.num_gears.clamp(1, 10) as usize];
        self.top_gear_speed =
            safe_div(self.drive_wheel_circumference, top_ratio) * self.max_rotations;

        for i in 1..11 {
            self.upshift_rotations[i] = ((self.max_rotations - self.min_rotations)
                * (init.upshift_rotations_pct[i] / 100.0)
                + self.min_rotations)
                .min(self.max_rotations);
            self.downshift_rotations[i] = ((self.max_rotations - self.min_rotations)
                * (init.downshift_rotations_pct[i] / 100.0)
                + self.min_rotations)
                .max(self.min_rotations);
        }
        self.downshift_rotations[1] = 0.0;

        self.engine_power = init.engine_power * 1000.0;
        self.power_efficiency = init.power_pct / 100.0;
        self.engine_power *= self.power_efficiency;
        self.power_rotations = init.power_rotations / 60.0;
        self.moment_at_power = safe_div(self.engine_power, self.power_rotations * VEHICLE_TAU);
        self.peak_start_rotations = init.peak_start_rotations / 60.0;
        self.peak_end_rotations = init.peak_end_rotations / 60.0;
        self.moment_peak = init.moment_peak;
        self.moment_at_idle = init.moment_at_idle;
        self.moment_at_max = init.moment_at_max;
        self.engine_braking = init.engine_braking;
        let idle_brake = safe_div(self.min_rotations, self.max_rotations) * self.engine_braking;
        self.idle_throttle = safe_div(idle_brake, idle_brake + self.moment_at_idle);
        self.engine_inertia = init.engine_inertia;
        self.tank_size = init.tank_size;
        if init.fuel_consumption > 0.0 {
            let r = safe_div((init.max_rotations / 60.0) * 0.416_666_67, top_ratio);
            let denom = safe_div(100_000.0, r * self.drive_wheel_circumference);
            self.fuel_use_rate = safe_div(init.fuel_consumption, denom) * 1.7;
        }
        self.skid_spin_speed = init.skid_spin_speed / 3.6;
        self.skid_spin_range = init.skid_spin_range / 3.6;
        self.skid_volume_rate = init.skid_volume_rate;
        self.load_moment_min = init.load_moment_min_pct * self.engine_braking * -0.01;
        self.load_moment_max = init.load_moment_max_pct * self.moment_peak / 100.0;
        self.load_rise_rate = init.load_rise_rate;
        self.load_fall_rate = init.load_fall_rate;

        for i in 0..4 {
            self.crash_forces_a[i] = self.mass * (init.crash_speeds_a[i] / 3.6);
            self.crash_airborne_a[i] = init.crash_airborne_a[i];
            self.crash_forces_b[i] = self.mass * (init.crash_speeds_b[i] / 3.6);
            self.crash_airborne_b[i] = init.crash_airborne_b[i];
        }

        // Damage & deform parameters
        self.motor_full_force = (init.motor_full_speed / 3.6) * self.mass;
        self.motor_min_force = (init.motor_min_speed / 3.6) * self.mass;
        self.motor_max_energy = init.motor_max_energy;
        self.motor_absorb_pct = init.motor_absorb_pct;
        self.motor_min_power_factor = init.motor_min_power_factor;
        self.smoke_energy = init.smoke_energy;
        self.heavy_smoke_energy = init.heavy_smoke_energy;
        self.smoke_max_speed = init.smoke_max_speed / 3.6;
        self.smoke_particle = init.smoke_particle;
        self.heavy_smoke_particle = init.heavy_smoke_particle;
        self.gearbox_full_force = (init.gearbox_full_speed / 3.6) * self.mass;
        self.gearbox_min_force = (init.gearbox_min_speed / 3.6) * self.mass;
        self.gearbox_max_energy = init.gearbox_max_energy;
        self.gearbox_absorb_pct = init.gearbox_absorb_pct;
        for w in &mut self.wheels {
            w.bend_angle_max = init.wheel_bend_angle_max * (PI / 180.0);
            w.max_energy = init.wheel_max_energy;
            w.bend_energy = init.wheel_bend_energy;
            w.full_force = (init.wheel_full_speed / 3.6) * self.mass;
            w.min_force = (init.wheel_min_speed / 3.6) * self.mass;
            w.absorb_pct = init.wheel_absorb_pct;
        }
        self.lamp_full_force = (init.light_full_speed / 3.6) * self.mass;
        self.lamp_min_force = (init.light_min_speed / 3.6) * self.mass;
        self.lamp_max_energy = init.light_max_energy;
        self.lamp_break_energy = init.light_break_energy;
        self.lamp_absorb_pct = init.light_absorb_pct;

        let shared_zones = self.deform_zones.len().min(self.deform_zones_orig.len());
        for i in 0..shared_zones {
            let ztype = self.deform_zones[i].zone_type;
            let (full_s, min_s, max_e, abs_p, dx, dy, dz, brk_e) = match ztype {
                DEFZONE_BODY => (
                    init.body_full_speed,
                    init.body_min_speed,
                    100.0,
                    init.body_absorb_pct,
                    init.body_max_deform_x,
                    init.body_max_deform_y,
                    init.body_max_deform_z,
                    None,
                ),
                DEFZONE_BUMPER => (
                    init.bumper_full_speed,
                    init.bumper_min_speed,
                    init.bumper_max_energy,
                    init.bumper_absorb_pct,
                    init.bumper_max_deform_x,
                    init.bumper_max_deform_y,
                    init.bumper_max_deform_z,
                    None,
                ),
                DEFZONE_GLASS => (
                    init.glass_full_speed,
                    init.glass_min_speed,
                    init.glass_max_energy,
                    init.glass_absorb_pct,
                    init.glass_max_deform_x,
                    init.glass_max_deform_y,
                    init.glass_max_deform_z,
                    Some(init.glass_break_energy),
                ),
                DEFZONE_LIGHT => (
                    init.light_full_speed,
                    init.light_min_speed,
                    init.light_max_energy,
                    init.light_absorb_pct,
                    init.light_max_deform_x,
                    init.light_max_deform_y,
                    init.light_max_deform_z,
                    Some(init.light_break_energy),
                ),
                DEFZONE_SPZ => (
                    init.spz_full_speed,
                    init.spz_min_speed,
                    init.spz_max_energy,
                    init.spz_absorb_pct,
                    init.spz_max_deform_x,
                    init.spz_max_deform_y,
                    init.spz_max_deform_z,
                    None,
                ),
                DEFZONE_MIRROR => (
                    init.mirror_full_speed,
                    init.mirror_min_speed,
                    init.mirror_max_energy,
                    init.mirror_absorb_pct,
                    init.mirror_max_deform_x,
                    init.mirror_max_deform_y,
                    init.mirror_max_deform_z,
                    None,
                ),
                DEFZONE_WING => (
                    init.wing_full_speed,
                    init.wing_min_speed,
                    init.wing_max_energy,
                    init.wing_absorb_pct,
                    init.wing_max_deform_x,
                    init.wing_max_deform_y,
                    init.wing_max_deform_z,
                    None,
                ),
                DEFZONE_DOOR => (
                    init.door_full_speed,
                    init.door_min_speed,
                    init.door_max_energy,
                    init.door_absorb_pct,
                    init.door_max_deform_x,
                    init.door_max_deform_y,
                    init.door_max_deform_z,
                    None,
                ),
                DEFZONE_ROOF => (
                    init.roof_full_speed,
                    init.roof_min_speed,
                    init.roof_max_energy,
                    init.roof_absorb_pct,
                    init.roof_max_deform_x,
                    init.roof_max_deform_y,
                    init.roof_max_deform_z,
                    None,
                ),
                _ => continue,
            };
            for zone in [&mut self.deform_zones[i], &mut self.deform_zones_orig[i]] {
                zone.full_force = (full_s / 3.6) * self.mass;
                zone.min_force = (min_s / 3.6) * self.mass;
                zone.max_energy = max_e;
                zone.absorb_pct = abs_p;
                zone.max_deform_x = dx / 100.0;
                zone.max_deform_y = dy / 100.0;
                zone.max_deform_z = dz / 100.0;
                if let Some(be) = brk_e {
                    zone.break_energy = be;
                }
            }
        }

        // Minimum turn radius
        self.min_turn_radius = 1.0;
        if self.wheels.len() > 2 {
            let front_p = self.wheels[0].parent;
            let rear_p = self.wheels[self.wheels.len() - 2].parent;
            if front_p < self.frames.len() && rear_p < self.frames.len() {
                let delta = self.frames[front_p]
                    .local_pos
                    .sub(self.frames[rear_p].local_pos);
                let scale = self.frames[front_p]
                    .parent
                    .and_then(|p| self.frames.get(p))
                    .map(|f| f.world_matrix.get_scale())
                    .unwrap_or(Vector3::new(1.0, 1.0, 1.0));
                let v = delta.z * scale.z;
                let denom = (PI - (self.steer_max_slow + PI * 0.5)).cos();
                let front_steered = (self.wheels[0].flags & WHEELF_STEERED) != 0;
                let rear_steered = (self.wheels[self.wheels.len() - 1].flags & WHEELF_STEERED) != 0;
                if front_steered || rear_steered {
                    let radius = safe_div(v, denom);
                    let under = (radius * radius - v * v).max(0.0);
                    self.min_turn_radius = under.sqrt();
                    if front_steered && rear_steered {
                        self.min_turn_radius *= 0.5;
                    }
                } else {
                    self.turn_radius = 100_000_000.0;
                }
                self.min_turn_radius *= 1.1;
            }
        }

        self.init = init.clone();
        true
    }

    // =========================================================================
    // 2. C_Vehicle::InitAxis (0x004c0f70 / RVA 0xc0f70)
    // =========================================================================
    /// Discovers `AXIS<type><number>` visual frames (`'0'` middle, `'L'` left, `'R'` right),
    /// parses optional `[ x y z ]` cm offsets from properties, and flags single-side axles.
    pub fn init_axis(&mut self) {
        let mut frames = self.enum_frames_under(self.model_frame, &[FrameKind::Visual], "AXIS*");
        let base = self.frame_name.len().saturating_add(6);

        // Pass 1: middle axles ('0')
        let mut i = frames.len();
        while i > 0 {
            i -= 1;
            let fid = frames[i];
            let name = self.frames[fid].name.as_bytes();
            let (kind_char, idx_str) = extract_axis_kind_and_index(name, base, &self.frame_name);
            let idx = parse_c_int(idx_str);
            if idx >= 0 && (idx as usize) < self.num_axles && kind_char == Some(b'0') {
                let pos = parse_bracket_vec3(&self.frames[fid].property)
                    .unwrap_or(Vector3::ZERO)
                    .scale(0.01);
                self.middle_axles.push(AxleState {
                    frame: fid,
                    index: idx,
                    pos,
                    left: false,
                    single: true,
                });
                frames.remove(i);
            }
        }

        // Pass 2: side axles ('L' / 'R')
        let mut left_count = [0i32; 20];
        let mut right_count = [0i32; 20];
        let mut i = frames.len();
        while i > 0 {
            i -= 1;
            let fid = frames[i];
            let name = self.frames[fid].name.as_bytes();
            let (kind_char, idx_str) = extract_axis_kind_and_index(name, base, &self.frame_name);
            let idx = parse_c_int(idx_str);
            let mut pos = parse_bracket_vec3(&self.frames[fid].property)
                .unwrap_or(Vector3::ZERO)
                .scale(0.01);
            if idx >= 0 && (idx as usize) < self.num_axles && (idx as usize) < 20 {
                if kind_char == Some(b'L') {
                    self.side_axles.push(AxleState {
                        frame: fid,
                        index: idx,
                        pos,
                        left: true,
                        single: false,
                    });
                    frames.remove(i);
                    left_count[idx as usize] = left_count[idx as usize].saturating_add(1);
                } else if kind_char == Some(b'R') {
                    pos.x = -pos.x;
                    self.side_axles.push(AxleState {
                        frame: fid,
                        index: idx,
                        pos,
                        left: false,
                        single: false,
                    });
                    frames.remove(i);
                    right_count[idx as usize] = right_count[idx as usize].saturating_add(1);
                }
            }
        }

        // Pass 3: mark side axles that are alone on their side for their index
        for a in self.side_axles.iter_mut().rev() {
            if a.index >= 0 && (a.index as usize) < 20 {
                let idx = a.index as usize;
                if a.left {
                    if left_count[idx] == 1 {
                        a.single = true;
                    }
                } else if right_count[idx] == 1 {
                    a.single = true;
                }
            }
        }
    }

    // =========================================================================
    // 3. C_Vehicle::CreateLightProjector (0x004c2440 / RVA 0xc2440)
    // =========================================================================
    /// Creates a headlight projector and spot light from `[texture_name]` in `frm`'s property.
    pub fn create_light_projector(
        &mut self,
        frm: FrameId,
        light_out: &mut Option<FrameId>,
    ) -> Option<FrameId> {
        let prop = self.frames.get(frm)?.property.clone();
        if prop.len() <= 2 {
            return None;
        }
        let open = prop.find('[')?;
        let rest = &prop[open + 1..];
        let close = rest.rfind(']')?;
        if close == 0 {
            return None;
        }
        let tex_name = &rest[..close];
        let wpos = self.frames[frm].world_pos();
        let wdir = self.frames[frm].world_dir();

        let proj_id = self.add_frame(format!("PROJ_{frm}"), FrameKind::Projector, None);
        let tex = self.load_texture(tex_name);
        {
            let p = &mut self.frames[proj_id];
            p.local_pos = wpos;
            p.set_dir(wdir, 0.0);
            p.local_scale = Vector3::new(8.0, 5.0, 20.0);
            p.projector = Some(ProjectorState {
                scale: Vector3::new(8.0, 5.0, 20.0),
                color: Vector3::new(0.5, 0.5, 0.5),
                mode: PROJECTOR_MODE_ADD_FADE,
                texture: tex,
                orthogonal: false,
            });
            p.on = false;
            p.parent = None;
        }
        self.update_frame(proj_id);

        let light_id = self.add_frame(format!("PLIGHT_{frm}"), FrameKind::Light, None);
        {
            let l = &mut self.frames[light_id];
            l.local_pos = wpos;
            l.set_dir(wdir, 0.0);
            l.light = Some(SpotLightState {
                light_type: I3DLIGHT_SPOT,
                mode: I3DLIGHTMODE_VERTEX | I3DLIGHTMODE_DYNAMIC_LM,
                diffuse_power: 2.0,
                range_near: 25.0,
                range_far: 60.0,
                cone_inner: 0.52,
                cone_outer: 1.22,
                diffuse: Vector3::new(0.769, 0.675, 0.541),
            });
            l.on = false;
            l.parent = None;
        }
        self.update_frame(light_id);

        *light_out = Some(light_id);
        Some(proj_id)
    }

    // =========================================================================
    // 4. C_Vehicle::CreateSpecialLightProjector (0x004c29f0 / RVA 0xc29f0)
    // =========================================================================
    /// Creates a dual-headlight special projector with 3 comma-separated textures `[t1,t2,t3]`
    /// and a spot light oriented along `model_dir`, registering it in `light_projectors`.
    pub fn create_special_light_projector(
        &mut self,
        frm: FrameId,
        light_out: &mut Option<FrameId>,
    ) -> Option<FrameId> {
        let prop = self.frames.get(frm)?.property.clone();
        if prop.len() <= 2 {
            return None;
        }
        let open = prop.find('[')?;
        let after_open = &prop[open + 1..];
        let c1 = after_open.find(',')?;
        let name1 = &after_open[..c1];
        let after_c1 = &after_open[c1 + 1..];
        let c2 = after_c1.find(',')?;
        let name2 = &after_c1[..c2];
        let after_c2 = &after_c1[c2 + 1..];
        let close = after_c2.find(']')?;
        let name3 = &after_c2[..close];

        let wpos = self.frames[frm].world_pos();
        let wdir = self.frames[frm].world_dir();

        // Load all three textures; if any fails, abort cleanly without leaving dangling frames.
        let tex1 = self.load_texture(name1)?;
        let tex2 = self.load_texture(name2)?;
        let tex3 = self.load_texture(name3)?;

        let proj_id = self.add_frame(format!("SPROJ_{frm}"), FrameKind::Projector, None);
        {
            let p = &mut self.frames[proj_id];
            p.local_pos = wpos;
            p.set_dir(wdir, 0.0);
            p.local_scale = Vector3::new(8.0, 5.0, 20.0);
            p.projector = Some(ProjectorState {
                scale: Vector3::new(8.0, 5.0, 20.0),
                color: Vector3::new(0.5, 0.5, 0.5),
                mode: PROJECTOR_MODE_ADD_FADE,
                texture: None,
                orthogonal: false,
            });
            p.on = false;
            p.parent = None;
        }
        self.update_frame(proj_id);

        let light_id = self.add_frame(format!("SPLIGHT_{frm}"), FrameKind::Light, None);
        let dir = self.model_dir;
        {
            let l = &mut self.frames[light_id];
            l.local_pos = wpos;
            l.set_dir(dir, 0.0);
            l.light = Some(SpotLightState {
                light_type: I3DLIGHT_SPOT,
                mode: I3DLIGHTMODE_VERTEX | I3DLIGHTMODE_DYNAMIC_LM,
                diffuse_power: 2.0,
                range_near: 25.0,
                range_far: 60.0,
                cone_inner: 0.52,
                cone_outer: 1.22,
                diffuse: Vector3::new(0.769, 0.675, 0.541),
            });
            l.on = false;
            l.parent = None;
        }
        self.update_frame(light_id);

        *light_out = Some(light_id);
        self.light_projectors.push(SpecialLightProjector {
            frame: frm,
            projector: proj_id,
            light: Some(light_id),
            texture_1: tex1,
            texture_2: tex2,
            texture_3: tex3,
            flags: 0,
        });
        Some(proj_id)
    }

    // =========================================================================
    // 5. C_Vehicle::Reset1 (0x004c3420 / RVA 0xc3420)
    // =========================================================================
    /// Re-syncs the vehicle to its model frame, rotates velocities into world space,
    /// places wheels and skid marks, links projectors/lights to `model_sector`, and wakes.
    pub fn reset1(&mut self) {
        if self.model_frame >= self.frames.len() {
            return;
        }
        self.update_frame(self.model_frame);
        let m = self.frames[self.model_frame].world_matrix;
        self.model_matrix = m;
        let (inv, _) = m.inverse();
        self.inv_model_matrix = inv;
        self.model_rot_matrix = self.model_matrix.without_translation();
        self.inv_model_rot_matrix = self.inv_model_matrix.without_translation();
        self.model_right = self.model_matrix.row(0);
        self.model_up = self.model_matrix.row(1);
        self.model_dir = self.model_matrix.row(2);
        self.model_pos = self.frames[self.model_frame].world_pos();
        self.world_pos = self.center_of_mass.transform(&self.model_matrix);
        self.model_sector = self.frames[self.model_frame].parent;
        self.scene_sector_pos = self.world_pos;

        self.angular_velocity = self.angular_velocity.transform(&self.model_rot_matrix);
        self.velocity = self.velocity.transform(&self.model_rot_matrix);

        let primary_sec = self.primary_sector;
        let up = self.model_up;
        let mut slaif_links = Vec::new();
        for w in &mut self.wheels {
            if let Some(wf) = self.frames.get(w.frame) {
                w.world_pos = wf.world_pos();
            }
            w.contact_pos = w.world_pos.add(up.scale(-w.radius));
            for s in &w.slaifs {
                if let Some(m1) = s.model_1 {
                    slaif_links.push(m1);
                }
                if let Some(m2) = s.model_2 {
                    slaif_links.push(m2);
                }
            }
            w.flags &= !(WHEELF_DAMAGED
                | WHEELF_RECORDED_SKID
                | WHEELF_SPINNING
                | WHEELF_SKIDDING
                | WHEELF_COLLISION);
            w.ground_coll = None;
        }
        for mid in slaif_links {
            self.link_frame(mid, primary_sec);
        }

        self.handbrake_snd_played = false;
        self.clutch_value = 1.0;
        self.clutch_smoothed = 1.0;
        self.smoke_timer = 0;
        self.drive_wheel_grounded = false;
        self.power_forward = 0.0;
        self.power_reverse = 0.0;
        self.horn = false;
        self.siren = false;
        self.exhaust_timer = 0;

        self.link_all_projectors_to_model_sector();
        self.wheel_rotation_updates = self.wheel_rotation_updates.saturating_add(1);
        self.dynamic_colls_on = true;
        self.upper_coll_on = true;
        self.wake_request = true;
        self.brake_value = 0.0;
        self.power_reverse = 0.0;
        self.power_forward = 0.0;
    }

    // =========================================================================
    // 6. C_Vehicle::Reset (0x004c3860 / RVA 0xc3860)
    // =========================================================================
    /// Full vehicle reset at `start_speed` (starts engine immediately if nonzero),
    /// clearing controls/wheels and optionally repairing damage and deformations.
    pub fn reset(&mut self, start_speed: f32, repair: bool) {
        if self.model_frame >= self.frames.len() {
            return;
        }
        self.update_frame(self.model_frame);
        let wheel_count = self.wheels.len();
        for i in 0..wheel_count {
            let parent_id = self.wheels[i].parent;
            let rest_pos = self.wheels[i].pos;
            let steered = (self.wheels[i].flags & WHEELF_STEERED) != 0;
            if parent_id < self.frames.len() {
                if steered {
                    self.frames[parent_id].local_rot =
                        Quat::from_axis_angle(Vector3::new(0.0, 1.0, 0.0), 0.0);
                }
                self.frames[parent_id].local_pos = rest_pos;
                self.update_frame(parent_id);
            }
        }

        let m = self.frames[self.model_frame].world_matrix;
        self.model_matrix = m;
        let (inv, _) = m.inverse();
        self.inv_model_matrix = inv;
        self.model_rot_matrix = self.model_matrix.without_translation();
        self.inv_model_rot_matrix = self.inv_model_matrix.without_translation();
        self.model_right = self.model_matrix.row(0);
        self.model_up = self.model_matrix.row(1);
        self.model_dir = self.model_matrix.row(2);
        self.model_pos = self.frames[self.model_frame].world_pos();
        self.world_pos = self.center_of_mass.transform(&self.model_matrix);
        self.model_sector = self.frames[self.model_frame].parent;
        self.scene_sector_pos = self.world_pos;

        self.drive_wheel_grounded = false;
        self.angular_velocity.zero();
        self.velocity.zero();
        self.velocity_dir = self.velocity;
        self.skid_volume = 0.0;
        self.vehicle_flags = VEHF_AWAKE;
        self.handbrake_timer = 0.0;
        self.wake_request = false;
        self.speed = 0.0;
        self.rotations = 0.0;
        self.prev_rotations = 0.0;

        let clean_speed = if start_speed.is_finite() {
            start_speed
        } else {
            0.0
        };
        if clean_speed != 0.0 {
            self.velocity = self.model_dir.scale(clean_speed);
            self.velocity_dir = self.velocity.normalized();
            self.speed = clean_speed;
            self.set_engine_on_immediate(true);
        } else {
            self.set_engine_on_immediate(false);
        }

        self.engine_load = 0.0;
        self.gear = 1;
        self.wanted_gear = 1;
        self.handbrake_value = 0.0;
        self.brake_timer = 0.0;
        self.clutch_engagement = 1.0;
        self.steer = 0.0;
        self.brake_value = 0.0;
        self.engine_stalled = false;
        self.power_forward_applied = 0.0;
        self.power_reverse_applied = 0.0;
        self.steer_target = 0.0;
        self.horn = false;
        self.siren = false;
        self.reverse_timer = 0.0;
        self.steer_diff = 0.0;

        let mut wheel_frames_on = Vec::new();
        for i in (0..self.wheels.len()).rev() {
            let fid = self.wheels[i].frame;
            if let Some(wf) = self.frames.get(fid) {
                self.wheels[i].world_pos = wf.world_pos();
            }
            self.wheels[i].flags &= !(WHEELF_SPINNING
                | WHEELF_BOTTOMED
                | WHEELF_LOCKED
                | WHEELF_SKIDDING
                | WHEELF_COLLISION);
            if repair {
                self.puncture_timer = 30_000;
                self.wheels[i].flags &= !(WHEELF_DROPPED_OUT | WHEELF_PUNCTURED);
                wheel_frames_on.push(fid);
            }
            self.wheels[i].next_slaif = 0;
            self.wheels[i].compression = 0.0;
            self.wheels[i].flags &= !WHEELF_DAMAGED;
            self.wheels[i].ground_velocity.zero();
            self.wheels[i].roll_dir.zero();
            self.wheels[i].roll_angle = 0.0;
            self.wheels[i].material = 0;
            self.wheels[i].bump.zero();
            self.wheels[i].bump_distance = 1000.0;
            self.wheels[i].ground_coll = None;
            self.wheels[i].particle_timer = 0.0;
            self.wheels[i].spring_force = 0.0;
        }
        for fid in wheel_frames_on {
            self.set_frame_on(fid, true);
        }

        self.gear_flags &=
            !(GEARF_ENGAGING | GEARF_DISENGAGING | GEARF_SLIPPING | GEARF_SLIP_HOLD | GEARF_IDLE);
        self.clutch_value = 1.0;
        self.clutch_smoothed = 1.0;
        self.exhaust_timer = 0;
        self.smoke_timer = 0;
        self.velocity_angle = 0.0;

        if repair {
            self.init_damage();
            self.init_deform(false);
        }

        self.handbrake_snd_played = false;
        self.link_all_projectors_to_model_sector();
        self.wheel_rotation_updates = self.wheel_rotation_updates.saturating_add(1);
        self.dynamic_colls_on = true;
        self.upper_coll_on = true;
        self.motor_cut = false;
        self.wake_request = true;
        self.brake_value = 0.0;
        self.power_reverse = 0.0;
        self.power_forward = 0.0;
    }

    fn set_engine_on_immediate(&mut self, on: bool) {
        self.start_timer = 5000.0;
        if on {
            self.engine_on = true;
            self.engine_starting = true;
            self.engine_stalled = false;
            self.start_timer = 0.0;
        } else {
            self.engine_on = false;
            self.engine_starting = false;
            self.engine_stalled = false;
        }
    }

    fn init_damage(&mut self) {
        self.motor_energy = self.motor_max_energy;
        self.gearbox_energy = self.gearbox_max_energy;
        self.motor_power_factor = 1.0;
        for w in &mut self.wheels {
            w.bend_angle = 0.0;
            w.energy = w.max_energy;
        }
        for lamp in &mut self.lamps {
            lamp.energy = self.lamp_max_energy;
            lamp.flags &= !LIGHTF_BROKEN;
        }
        let mut updates = Vec::new();
        for lp in &mut self.light_projectors {
            lp.flags = LPROJF_TEXTURE_3 | LPROJF_TEXTURE_2;
            updates.push((lp.projector, lp.texture_1, lp.light));
        }
        for (proj_id, tex1, light_opt) in updates {
            if let Some(proj) = self
                .frames
                .get_mut(proj_id)
                .and_then(|f| f.projector.as_mut())
            {
                proj.texture = Some(tex1);
            }
            if let Some(lid) = light_opt {
                if let Some(l) = self.frames.get_mut(lid).and_then(|f| f.light.as_mut()) {
                    l.diffuse_power = 2.0;
                }
            }
        }
    }

    fn init_deform(&mut self, init_only: bool) {
        let count = self.deform_zones.len();
        for i in (0..count).rev() {
            if i < self.deform_zones_orig.len() {
                if !init_only {
                    let orig_lods = self.deform_zones_orig[i].mesh.lods.clone();
                    let zone_type = self.deform_zones[i].zone_type;
                    let orig_mat = self.deform_zones_orig[i].material_id;
                    let zone_frame = self.deform_zones[i].frame;
                    if let (Some(dst0), Some(src0)) =
                        (self.deform_zones[i].mesh.lods.get_mut(0), orig_lods.first())
                    {
                        let n = dst0.vertices.len().min(src0.vertices.len());
                        dst0.vertices[..n].copy_from_slice(&src0.vertices[..n]);
                        if zone_type == DEFZONE_GLASS {
                            dst0.material_id = orig_mat;
                        }
                        dst0.update_bbox();
                    }
                    if orig_lods.len() > 1 {
                        if let (Some(dst1), Some(src1)) =
                            (self.deform_zones[i].mesh.lods.get_mut(1), orig_lods.get(1))
                        {
                            let n = dst1.vertices.len().min(src1.vertices.len());
                            dst1.vertices[..n].copy_from_slice(&src1.vertices[..n]);
                            dst1.update_bbox();
                        }
                    }
                    self.deform_zones[i].mesh.update_bound_volume();
                    self.deform_zones[i].flags = 0;
                    if let Some(f) = self.frames.get_mut(zone_frame) {
                        f.on = true;
                        f.vertices_dirty_lod = f.vertices_dirty_lod.saturating_add(1);
                    }
                    self.update_frame(zone_frame);
                }
                self.deform_zones[i].energy = self.deform_zones[i].max_energy;
            }
        }
        if let Some(cb) = self.callback_vr {
            cb(self.callback_context);
        }
    }

    fn link_all_projectors_to_model_sector(&mut self) {
        let sec = self.model_sector;
        let mut to_link = Vec::new();
        for lamp in self.lamps.iter().rev() {
            if let Some(proj) = lamp.projector {
                if (lamp.flags & LIGHTF_SPECIAL_PROJECTOR) == 0 {
                    to_link.push(proj);
                    if let Some(pl) = lamp.projector_light {
                        to_link.push(pl);
                    }
                }
            }
        }
        for lp in self.light_projectors.iter().rev() {
            to_link.push(lp.projector);
            if let Some(l) = lp.light {
                to_link.push(l);
            }
        }
        for id in to_link {
            self.link_frame(id, sec);
        }
    }

    // =========================================================================
    // 7. C_Vehicle::SetTyres (0x004c5820 / RVA 0xc5820)
    // =========================================================================
    /// Replaces the tyre table with the default `"user"` tyre at index 0 followed
    /// by deep copies of `tyres` and each tyre's surface list.
    pub fn set_tyres(&mut self, tyres: &[TyreDef]) -> bool {
        self.close_tyres();
        self.v_tyre.push(TyreDef {
            id: 0,
            name: "user".to_string(),
            surfaces: None,
        });
        for src in tyres {
            let surfaces = src.surfaces.clone().unwrap_or_default();
            self.v_tyre.push(TyreDef {
                id: src.id,
                name: src.name.clone(),
                surfaces: Some(surfaces),
            });
        }
        true
    }

    // =========================================================================
    // 8. C_Vehicle::CloseTyres (0x004c5b80 / RVA 0xc5b80)
    // =========================================================================
    /// Releases all tyre surfaces (in reverse order) and clears the tyre table.
    pub fn close_tyres(&mut self) {
        for tyre in self.v_tyre.iter_mut().rev() {
            tyre.surfaces = None;
        }
        self.v_tyre.clear();
    }

    // =========================================================================
    // 9. C_Vehicle::GetInit (0x004cb040 / RVA 0xcb040)
    // =========================================================================
    /// Copies the vehicle's `CarInit` out; returns `false` when `out` is `None`.
    pub fn get_init(&self, out: Option<&mut CarInit>) -> bool {
        let Some(dst) = out else {
            return false;
        };
        *dst = self.init.clone();
        true
    }

    // =========================================================================
    // 10. C_Vehicle::ExternalForce (0x004cbbd0 / RVA 0xcbbd0)
    // =========================================================================
    /// Applies an external force at world position `pos` with optional axis scaling
    /// on the induced torque (bit 0 suppresses linear force, bit 1 suppresses torque).
    pub fn external_force(
        &mut self,
        force: Vector3,
        pos: Vector3,
        flags: u32,
        axis_scale: Vector3,
    ) {
        let f = force.sanitized();
        let p = pos.sanitized();
        let scale = axis_scale.sanitized();
        if (flags & 1) == 0 {
            self.force_sum = self.force_sum.add(f);
        }
        if (flags & 2) == 0 {
            let a = self.inv_model_matrix.without_translation();
            let b = self.model_matrix.without_translation();
            let mut t = f.cross(p.sub(self.world_pos)).transform(&a);
            t = t.mul_comp(scale);
            t = t.transform(&b);
            self.torque_sum = self.torque_sum.add(t);
        }
        self.wake_request = true;
        self.trigger_wake_up();
    }

    // =========================================================================
    // 11. C_Vehicle::DoCollision (0x004cbd70 / RVA 0xcbd70)
    // =========================================================================
    /// Applies a dynamic body collision impulse `normal * bounce` at `pos`, updating
    /// linear/angular velocity, deformation, damage, and `callback_WC`.
    pub fn do_collision(
        &mut self,
        other_id: Option<u64>,
        bounce: f32,
        pos: Vector3,
        normal: Vector3,
        move_vec: Vector3,
        _unused: f32,
    ) {
        let b = if bounce.is_finite() { bounce } else { 0.0 };
        let p = pos.sanitized();
        let n = normal.sanitized();
        let mv = move_vec.sanitized();

        let r = p.sub(self.world_pos);
        let impuls = n.scale(b);
        let inv_mass = safe_inv(self.mass);
        self.velocity = self.velocity.add(impuls.scale(inv_mass));

        let mut d = r.cross(impuls);
        d = d.transform(&self.inv_model_rot_matrix);
        d = d.mul_comp(self.inv_inertia);
        d = d.transform(&self.model_rot_matrix);
        self.angular_velocity = self.angular_velocity.sub(d);

        let back = mv.neg();
        let force = impuls.magnitude();
        if (self.detail_flags & VEHDETAIL_DEFORM) != 0 {
            self.deform_events.push(DeformEvent {
                pos: p,
                dir: back,
                radius: 0.45,
                force,
                flags: 0,
            });
        }
        if (self.detail_flags & VEHDETAIL_DAMAGE) != 0 {
            self.damage_vehicle(force);
            if let Some(cb) = self.callback_wc {
                cb(
                    self.callback_context,
                    impuls,
                    impuls,
                    p,
                    0.45,
                    self.velocity,
                    other_id,
                    None,
                    true,
                );
            }
        }
        self.velocity_dir = self.velocity.normalized();
        self.wake_request = true;
    }

    fn damage_vehicle(&mut self, damage: f32) {
        if !damage.is_finite() {
            return;
        }
        if damage > self.motor_min_force && (self.damage_flags & VEHDAMAGEF_MOTOR) == 0 {
            let absorbed = damage - (self.motor_absorb_pct * 0.01) * damage;
            self.motor_energy -= safe_div(absorbed, self.motor_full_force) * self.motor_max_energy;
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
            let absorbed = damage - (self.gearbox_absorb_pct * 0.01) * damage;
            self.gearbox_energy -=
                safe_div(absorbed, self.gearbox_full_force) * self.gearbox_max_energy;
            if self.gearbox_energy < 0.0 {
                self.gearbox_energy = 0.0;
            }
            self.damage_flags |= VEHDAMAGEF_GEARBOX;
        }
    }

    // =========================================================================
    // 12. C_Vehicle::DoCollisionStatic (0x004cc140 / RVA 0xcc140)
    // =========================================================================
    /// Resolves collision with an immovable (or rail-bound) obstacle moving at `move_vec`.
    pub fn do_collision_static(&mut self, pos: Vector3, normal: Vector3, move_vec: Vector3) {
        let p = pos.sanitized();
        let n_in = normal.sanitized();
        let mv = move_vec.sanitized();

        let r = p.sub(self.world_pos);
        let rvel = self.velocity.sub(self.angular_velocity.cross(r)).sub(mv);
        let n = n_in.neg();
        let approach = rvel.dot(n);
        if approach.is_finite() && approach < 0.0 {
            let bounce = approach * -1.1;
            let mut d = r.cross(n);
            d = d.transform(&self.inv_model_rot_matrix);
            d = d.mul_comp(self.inv_inertia);
            d = d.transform(&self.model_rot_matrix);
            let inv_mass = safe_inv(self.mass);
            let mut denom = d.cross(r).dot(n) + inv_mass;
            if !denom.is_finite() || denom.abs() < 1.0e-6 {
                denom = 1.0e-6;
            }
            let f = n.scale(bounce / denom);
            self.velocity = self.velocity.add(f.scale(inv_mass));
            let mut d2 = r.cross(f);
            d2 = d2.transform(&self.inv_model_rot_matrix);
            d2 = d2.mul_comp(self.inv_inertia);
            d2 = d2.transform(&self.model_rot_matrix);
            self.angular_velocity = self.angular_velocity.sub(d2);
        }
        self.wake_request = true;
    }

    // =========================================================================
    // 13. C_Vehicle::GetRVelMassJ (0x004cc4b0 / RVA 0xcc4b0)
    // =========================================================================
    /// Computes the lever arm `rvel`, point velocity, mass, and angular response along `dir`.
    pub fn get_rvel_mass_j(&self, pos: Vector3, dir: Vector3) -> RVelMassJ {
        let p = pos.sanitized();
        let d = dir.sanitized();
        let rvel = p.sub(self.world_pos);
        let point_vel = self.velocity.sub(self.angular_velocity.cross(rvel));
        let mut rot_response = rvel.cross(d);
        rot_response = rot_response.transform(&self.inv_model_rot_matrix);
        rot_response = rot_response.mul_comp(self.inv_inertia);
        rot_response = rot_response.transform(&self.model_rot_matrix);
        RVelMassJ {
            rvel,
            point_vel,
            mass: self.mass,
            rot_response,
        }
    }

    // =========================================================================
    // 14. C_Vehicle::_GetMaxMomentByRot (0x004cc630 / RVA 0xcc630)
    // =========================================================================
    /// Computes maximum engine torque at RPM `rot` and `gear` (with optional engine drag).
    pub fn get_max_moment_by_rot(&self, rot: f32, gear: i32, with_drag: bool) -> Option<f32> {
        if !rot.is_finite()
            || gear < -1
            || gear > self.num_gears
            || rot + 0.001 < self.init.min_rotations
            || rot - 0.001 > self.init.max_rotations
        {
            return None;
        }
        let rot_rps = rot / 60.0;
        let mut m = self.compute_moment(rot_rps, 1.0);
        if with_drag {
            m += self.compute_moment(rot_rps, 0.0);
        }
        if gear != 0 {
            let ratio = if gear == -1 {
                // In C++ layout, `reverse_gear_ratio` precedes `gear_ratios[0]`, so
                // `gear_ratios[-1]` reads `reverse_gear_ratio`.
                self.reverse_gear_ratio
            } else {
                let idx = (gear as usize).min(self.gear_ratios.len() - 1);
                self.gear_ratios[idx]
            };
            m *= ratio;
        }
        Some(m)
    }

    /// Piecewise-linear engine torque curve (`C_Vehicle::ComputeMoment`).
    fn compute_moment(&self, rot: f32, throttle: f32) -> f32 {
        let r = if rot < self.min_rotations {
            self.min_rotations
        } else {
            rot
        };
        let moment = if r <= self.peak_start_rotations {
            let t = safe_div(
                r - self.min_rotations,
                self.peak_start_rotations - self.min_rotations,
            );
            if self.moment_peak >= self.moment_at_idle {
                (self.moment_peak - self.moment_at_idle) * t + self.moment_at_idle
            } else {
                self.moment_at_idle - (self.moment_at_idle - self.moment_peak) * t
            }
        } else if r <= self.peak_end_rotations {
            self.moment_peak
        } else if r <= self.power_rotations {
            let t = safe_div(
                r - self.peak_end_rotations,
                self.power_rotations - self.peak_end_rotations,
            );
            if self.moment_at_power >= self.moment_peak {
                (self.moment_at_power - self.moment_peak) * t + self.moment_peak
            } else {
                self.moment_peak - (self.moment_peak - self.moment_at_power) * t
            }
        } else {
            let t = safe_div(
                r - self.power_rotations,
                self.max_rotations - self.power_rotations,
            );
            if self.moment_at_max >= self.moment_at_power {
                (self.moment_at_max - self.moment_at_power) * t + self.moment_at_power
            } else {
                self.moment_at_power - (self.moment_at_power - self.moment_at_max) * t
            }
        };
        let braking = safe_div(rot, self.max_rotations) * self.engine_braking;
        (moment + braking) * throttle - braking
    }

    // =========================================================================
    // 15. C_Vehicle::CodePos (0x004cca40 / RVA 0xcca40)
    // =========================================================================
    /// Packs a vehicle-relative position into `bits` bits (x and y get `bits/3`, z gets the rest).
    pub fn code_pos(&self, bits: i32, pos: Vector3) -> u32 {
        if bits < 3 {
            return 0;
        }
        let clamped_bits = bits.min(32) as u32;
        let n = clamped_bits / 3;
        let nz = n + (clamped_bits % 3);
        let mask_n = (1u64 << n) - 1;
        let mask_nz = (1u64 << nz) - 1;

        let p = pos.sanitized().add(self.pivot_pos_2.sanitized());
        let fx = safe_div(p.x, self.vehicle_size_2.x) * (mask_n as f32);
        let fy = safe_div(p.y, self.vehicle_size_2.y) * (mask_n as f32);
        let fz = safe_div(p.z, self.vehicle_size_2.z) * (mask_nz as f32);

        let x = quantize_axis(fx, mask_n);
        let y = quantize_axis(fy, mask_n);
        let z = quantize_axis(fz, mask_nz);
        ((((x << n) | y) << nz) | z) as u32
    }

    // =========================================================================
    // 16. C_Vehicle::DecodePos (0x004ccaf0 / RVA 0xccaf0)
    // =========================================================================
    /// Unpacks a position packed by `code_pos`.
    pub fn decode_pos(&self, bits: i32, code: u32) -> Vector3 {
        if bits < 3 {
            return self.pivot_pos_2.neg();
        }
        let clamped_bits = bits.min(32) as u32;
        let n = clamped_bits / 3;
        let nz = n + (clamped_bits % 3);
        let mask = (1u64 << n) - 1;
        let maskz = (1u64 << nz) - 1;
        let mut c = code as u64;

        let vz = ((c & maskz) as f32 / (maskz as f32)) * self.vehicle_size_2.z;
        c >>= nz;
        let vy = ((c & mask) as f32 / (mask as f32)) * self.vehicle_size_2.y;
        c >>= n;
        let vx = ((c & mask) as f32 / (mask as f32)) * self.vehicle_size_2.x;
        Vector3::new(vx, vy, vz).sub(self.pivot_pos_2)
    }

    // =========================================================================
    // 17. C_Vehicle::CodeIndexDan (0x004ccbc0 / RVA 0xccbc0)
    // =========================================================================
    /// Computes the 32-bit XOR hash of a deform zone's frame name after the last dot.
    pub fn code_index_dan(&self, index: usize) -> u32 {
        let Some(zone) = self.deform_zones.get(index) else {
            return u32::MAX;
        };
        let Some(frame) = self.frames.get(zone.frame) else {
            return u32::MAX;
        };
        let name = match frame.name.rfind('.') {
            Some(dot) => &frame.name[dot + 1..],
            None => frame.name.as_str(),
        };
        let bytes = name.as_bytes();
        if bytes.is_empty() {
            return u32::MAX;
        }
        let mut code = 0u32;
        for chunk in bytes.chunks(4) {
            let mut word = [0u8; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            code ^= u32::from_le_bytes(word);
        }
        code
    }

    // =========================================================================
    // 18. C_Vehicle::DecodeIndexDan (0x004cccc0 / RVA 0xcccc0)
    // =========================================================================
    /// Finds the deform zone index whose `code_index_dan` equals `code`, or `-1`.
    pub fn decode_index_dan(&self, code: u32) -> i32 {
        if code == u32::MAX {
            return -1;
        }
        for i in (0..self.deform_zones.len()).rev() {
            if self.code_index_dan(i) == code {
                return i as i32;
            }
        }
        -1
    }

    fn zone_model_space_pos(&self, index: usize) -> Option<Vector3> {
        let zone = self.deform_zones.get(index)?;
        let frame = self.frames.get(zone.frame)?;
        let mut pos = frame.local_pos;
        let mut parent = frame.parent;
        let mut steps = 0usize;
        while let Some(pid) = parent {
            if pid == self.model_frame || pid >= self.frames.len() || steps >= MAX_PARENT_WALK_DEPTH
            {
                break;
            }
            pos = pos.transform(&self.frames[pid].local_matrix);
            parent = self.frames[pid].parent;
            steps += 1;
        }
        Some(pos)
    }

    // =========================================================================
    // 19. C_Vehicle::CodeZonePos (0x004ccd20 / RVA 0xccd20)
    // =========================================================================
    /// Packs the model-space position of deform zone `index` into `bits` bits.
    pub fn code_zone_pos(&self, bits: i32, index: usize) -> u32 {
        let Some(pos) = self.zone_model_space_pos(index) else {
            return 0;
        };
        self.code_pos(bits, pos)
    }

    // =========================================================================
    // 20. C_Vehicle::FindZoneByPos (0x004ccf20 / RVA 0xccf20)
    // =========================================================================
    /// Finds the deform zone nearest to the position unpacked from `(bits, code)`,
    /// optionally filtered by `zone_type > 0` and `visible_only`, returning `-1` if none.
    pub fn find_zone_by_pos(
        &self,
        bits: i32,
        code: u32,
        zone_type: u16,
        visible_only: bool,
    ) -> i32 {
        let target = self.decode_pos(bits, code);
        let mut best = 1000.0f32;
        let mut result = -1i32;
        for i in (0..self.deform_zones.len()).rev() {
            let z = &self.deform_zones[i];
            if zone_type > 0 && z.zone_type != zone_type {
                continue;
            }
            if visible_only && (z.flags & DEFZONEF_HIDDEN) != 0 {
                continue;
            }
            if let Some(pos) = self.zone_model_space_pos(i) {
                let dist = pos.sub(target).square();
                if dist.is_finite() && dist < best {
                    best = dist;
                    result = i as i32;
                }
            }
        }
        result
    }

    // =========================================================================
    // 21. C_Vehicle::SetMaxDoorAngle (0x004cdac0 / RVA 0xcdac0)
    // =========================================================================
    /// Sets the maximum opening angle for `seat_index`'s door if present.
    pub fn set_max_door_angle(&mut self, seat_index: usize, angle: f32) {
        if let Some(door_idx) = self.seats.get(seat_index).and_then(|s| s.door_index) {
            if let Some(door) = self.door_list.get_mut(door_idx) {
                door.max_angle = angle;
            }
        }
    }

    // =========================================================================
    // 22. C_Vehicle::SetSpeedDoorOpen (0x004cdae0 / RVA 0xcdae0)
    // =========================================================================
    /// Sets the opening speed for `seat_index`'s door and returns the previous speed (or `0.0`).
    pub fn set_speed_door_open(&mut self, seat_index: usize, speed: f32) -> f32 {
        if let Some(door_idx) = self.seats.get(seat_index).and_then(|s| s.door_index) {
            if let Some(door) = self.door_list.get_mut(door_idx) {
                let old = door.open_speed;
                door.open_speed = speed;
                return old;
            }
        }
        0.0
    }

    // =========================================================================
    // 23. C_Vehicle::UpdateImportantVariables (0x004cde90 / RVA 0xcde90)
    // =========================================================================
    /// Refreshes cached world/inverse/rotation matrices, positions, axes, velocity_dir, and speed.
    pub fn update_important_variables(&mut self) {
        if self.model_frame >= self.frames.len() {
            return;
        }
        let m = self.frames[self.model_frame].world_matrix;
        self.model_matrix = m;
        let (inv, _) = m.inverse();
        self.inv_model_matrix = inv;
        self.model_rot_matrix = self.model_matrix.without_translation();
        self.inv_model_rot_matrix = self.inv_model_matrix.without_translation();
        self.model_pos = self.frames[self.model_frame].world_pos();
        self.world_pos = self.center_of_mass.transform(&self.model_matrix);
        self.model_right = self.model_matrix.row(0);
        self.model_up = self.model_matrix.row(1);
        self.model_dir = self.model_matrix.row(2);
        self.velocity_dir = self.velocity.normalized();
        self.speed = self.velocity.magnitude();
    }

    // =========================================================================
    // 24. C_Vehicle::ClearBodyCollAddTrack (0x004ce190 / RVA 0xce190)
    // =========================================================================
    /// Recursively zeroes `add_track` on each body collision head, its emitors, and children.
    pub fn clear_body_coll_add_track(heads: &mut [ColBodyHead]) {
        for head in heads.iter_mut().rev() {
            head.add_track.zero();
            for emitor in head.emitors.iter_mut().rev() {
                emitor.add_track.zero();
            }
            if !head.children.is_empty() {
                Self::clear_body_coll_add_track(&mut head.children);
            }
        }
    }

    // =========================================================================
    // 25. C_Vehicle::AddProjectorLightsToSectors (0x004ce290 / RVA 0xce290)
    // =========================================================================
    /// Adds non-shared lamp projector lights and special projector lights to all `v_light_sector`s.
    pub fn add_projector_lights_to_sectors(&mut self) {
        for i in (0..self.lamps.len()).rev() {
            if let Some(light) = self.lamps[i].projector_light {
                let is_special = self
                    .light_projectors
                    .iter()
                    .rev()
                    .any(|lp| lp.light == Some(light));
                if !is_special {
                    for sec in self.v_light_sector.iter_mut().rev() {
                        sec.add_light(light);
                    }
                }
            }
        }
        for i in (0..self.light_projectors.len()).rev() {
            if let Some(light) = self.light_projectors[i].light {
                for sec in self.v_light_sector.iter_mut().rev() {
                    sec.add_light(light);
                }
            }
        }
    }

    // =========================================================================
    // 26. C_Vehicle::DeleteProjectorLightsFromSectors (0x004ce3f0 / RVA 0xce3f0)
    // =========================================================================
    /// Removes projector lights from all `v_light_sector`s and unlinks them.
    pub fn delete_projector_lights_from_sectors(&mut self) {
        let mut to_unlink = Vec::new();
        for i in (0..self.lamps.len()).rev() {
            if let Some(light) = self.lamps[i].projector_light {
                let is_special = self
                    .light_projectors
                    .iter()
                    .rev()
                    .any(|lp| lp.light == Some(light));
                if !is_special {
                    for sec in self.v_light_sector.iter_mut().rev() {
                        sec.delete_light(light);
                    }
                }
                to_unlink.push(light);
            }
        }
        for i in (0..self.light_projectors.len()).rev() {
            if let Some(light) = self.light_projectors[i].light {
                for sec in self.v_light_sector.iter_mut().rev() {
                    sec.delete_light(light);
                }
                to_unlink.push(light);
            }
        }
        for light in to_unlink {
            self.link_frame(light, None);
        }
    }

    // =========================================================================
    // 27. C_Vehicle::GetVehicleStateSize (0x004ceb30 / RVA 0xceb30)
    // =========================================================================
    /// Computes the exact packed binary size of the serialized vehicle state.
    pub fn get_vehicle_state_size(&self) -> u32 {
        let lamps_size = self.lamps.len().saturating_mul(VEHICLE_STATE_LAMP_SIZE);
        let mut zones_size = self
            .deform_zones
            .len()
            .saturating_mul(VEHICLE_STATE_ZONE_SIZE);
        for z in (0..self.deform_zones.len()).rev() {
            let (Some(orig_zone), Some(cur_zone)) =
                (self.deform_zones_orig.get(z), self.deform_zones.get(z))
            else {
                continue;
            };
            if let (Some(a), Some(b)) = (orig_zone.mesh.lods.first(), cur_zone.mesh.lods.first()) {
                let count = count_deformed_vertices(&a.vertices, &b.vertices);
                zones_size = zones_size.saturating_add(count.saturating_mul(4));
            }
            if orig_zone.mesh.num_lods() > 1 {
                if let (Some(a), Some(b)) = (orig_zone.mesh.lods.get(1), cur_zone.mesh.lods.get(1))
                {
                    let count = count_deformed_vertices(&a.vertices, &b.vertices);
                    zones_size = zones_size.saturating_add(count.saturating_mul(4));
                }
            }
        }
        let seats_size = self.seats.len().saturating_mul(VEHICLE_STATE_SEAT_SIZE);
        let wheels_size = self.wheels.len().saturating_mul(VEHICLE_STATE_WHEEL_SIZE);
        let total = VEHICLE_STATE_HEADER_SIZE
            .saturating_add(lamps_size)
            .saturating_add(zones_size)
            .saturating_add(seats_size)
            .saturating_add(wheels_size);
        total.min(u32::MAX as usize) as u32
    }

    // =========================================================================
    // 28. C_Vehicle::SaveVehicleState (0x004cee00 / RVA 0xcee00)
    // =========================================================================
    /// Serializes the vehicle state into `buf` in packed `S_VEHICLE_STATE` v9 format.
    /// Returns `false` if `buf` is smaller than `get_vehicle_state_size()`.
    pub fn save_vehicle_state(&self, buf: &mut [u8]) -> bool {
        let total_size = self.get_vehicle_state_size();
        if buf.len() < total_size as usize {
            return false;
        }
        let mut w = ByteWriter::new(&mut buf[..total_size as usize]);
        let model_rot = self
            .frames
            .get(self.model_frame)
            .map(|f| f.local_rot)
            .unwrap_or(Quat::IDENTITY);

        // Header (369 bytes)
        w.write_i32(VEHICLE_STATE_VERSION);
        w.write_u32(total_size);
        w.write_vec3(self.model_pos);
        w.write_quat(model_rot);
        w.write_vec3(self.velocity);
        w.write_vec3(self.angular_velocity);
        w.write_bool(self.handbrake_lock);
        w.write_i32(self.lock_count);
        w.write_i32(self.damage_flags);
        w.write_u32(self.lights);
        w.write_i32(self.old_lights);
        w.write_f32(self.blink_on_time);
        w.write_f32(self.blink_off_time);
        w.write_f32(self.blink_timer);
        w.write_f32(self.indicator_steer_min);
        w.write_f32(self.flash_period);
        w.write_f32(self.flash_timer);
        w.write_i32(self.unknown_140);
        w.write_f32(self.side_force_max);
        w.write_f32(self.brake_force_max);
        w.write_i32(self.unknown_150);
        w.write_f32(self.steering_linearity);
        w.write_f32(self.clutch_linearity);
        w.write_i32(self.unknown_1a0);
        w.write_u32(self.vehicle_flags);
        w.write_i32(self.rest_timer);
        w.write_f32(self.motor_power_factor);
        w.write_f32(self.motor_energy);
        w.write_f32(self.gearbox_energy);
        w.write_i32(self.traction_control_gear);
        w.write_bool(self.antilock);
        w.write_bool(self.has_driver);
        w.write_bool(self.model_rendered);
        w.write_f32(self.turn_radius);
        w.write_f32(self.min_turn_radius);
        w.write_f32(self.prev_power_forward);
        w.write_f32(self.prev_power_reverse);
        w.write_f32(self.brake_timer);
        w.write_vec3(self.center_of_mass);
        w.write_bool(self.sounds_enabled);
        w.write_f32(self.handbrake_value);
        w.write_vec3(self.inv_inertia);
        w.write_bool(self.inside_view);
        w.write_bool(self.inside_sounds);
        w.write_f32(self.reverse_timer);
        w.write_f32(self.engine_load);
        w.write_f32(self.speed_limit);
        w.write_bool(self.analog_steer);
        w.write_bool(self.analog_power);
        w.write_bool(self.analog_brake);
        w.write_bool(self.analog_clutch);
        w.write_f32(self.time_step);
        w.write_bool(self.auto_gearing);
        w.write_f32(self.power_forward_applied);
        w.write_f32(self.power_reverse_applied);
        w.write_f32(self.rotations);
        w.write_bool(self.wheelspin);
        w.write_f32(self.wheel_grip_moment);
        w.write_i32(self.gear);
        w.write_i32(self.wanted_gear);
        w.write_f32(self.step_distance);
        w.write_f32(self.brake_value);
        w.write_f32(self.clutch_engagement);
        w.write_f32(self.clutch_smoothed);
        w.write_f32(self.clutch_value);
        w.write_i32(self.gear_flags);
        w.write_bool(self.engine_stalled);
        w.write_f32(self.mass);
        w.write_f32(self.steer_max);
        w.write_f32(self.steer_target);
        w.write_f32(self.steer);
        w.write_f32(self.steer_diff);
        w.write_bool(self.engine_starting);
        w.write_f32(self.cut_time);
        w.write_bool(self.engine_on);
        w.write_f32(self.tank_fuel);
        w.write_bool(self.wake_request);
        w.write_f32(self.velocity_angle);
        w.write_i32(self.detail_flags);
        w.write_i32(self.old_detail_flags);
        w.write_vec3(self.force_sum);
        w.write_vec3(self.torque_sum);
        w.write_f32(self.odometer);
        w.write_bool(self.motor_cut);
        w.write_bool(self.motor_cut_engine_on);
        w.write_bool(self.special_dynamic_colls);
        w.write_i32(self.lamps.len() as i32);
        w.write_i32(self.deform_zones.len() as i32);
        w.write_i32(self.seats.len() as i32);
        w.write_i32(self.wheels.len() as i32);
        w.write_bool(!self.dynamic_colls_on);

        // Lamps
        for lamp in &self.lamps {
            let lpos = self
                .frames
                .get(lamp.frame)
                .map(|f| f.world_pos().transform(&self.inv_model_matrix))
                .unwrap_or(Vector3::ZERO);
            w.write_u32(self.code_pos(32, lpos));
            w.write_u32(lamp.flags);
            w.write_f32(lamp.energy);
        }

        // Deform zones + vertex deltas
        for z in 0..self.deform_zones.len() {
            let zone = &self.deform_zones[z];
            let (deltas0, deltas1) = match self.deform_zones_orig.get(z) {
                Some(orig) => {
                    let d0 = match (orig.mesh.lods.first(), zone.mesh.lods.first()) {
                        (Some(a), Some(b)) => encode_vertex_deltas(&a.vertices, &b.vertices),
                        _ => Vec::new(),
                    };
                    let d1 = if orig.mesh.num_lods() > 1 {
                        match (orig.mesh.lods.get(1), zone.mesh.lods.get(1)) {
                            (Some(a), Some(b)) => encode_vertex_deltas(&a.vertices, &b.vertices),
                            _ => Vec::new(),
                        }
                    } else {
                        Vec::new()
                    };
                    (d0, d1)
                }
                None => (Vec::new(), Vec::new()),
            };
            w.write_u32(self.code_index_dan(z));
            w.write_i16(zone.flags as i16);
            w.write_f32(zone.energy);
            w.write_i32(deltas0.len() as i32);
            w.write_i32(deltas1.len() as i32);
            for d in deltas0 {
                w.write_u32(d);
            }
            for d in deltas1 {
                w.write_u32(d);
            }
        }

        // Seats
        for seat in &self.seats {
            w.write_f32(seat.mass);
            w.write_i32(seat.unknown_1c);
            if let Some(door) = seat.door_index.and_then(|di| self.door_list.get(di)) {
                w.write_f32(door.angle);
                w.write_f32(door.target_angle);
                w.write_u16(door.flags);
            } else {
                w.write_f32(0.0);
                w.write_f32(0.0);
                w.write_u16(0);
            }
        }

        // Wheels
        for wheel in &self.wheels {
            w.write_vec3(wheel.support_force);
            w.write_vec3(wheel.ground_normal);
            w.write_vec3(wheel.ground_velocity);
            w.write_vec3(wheel.roll_dir);
            w.write_vec3(wheel.tyre_force);
            w.write_f32(wheel.compression);
            w.write_f32(wheel.grip_long);
            w.write_f32(wheel.grip_lat);
            w.write_i32(wheel.surface);
            w.write_i32(wheel.material);
            w.write_f32(wheel.slip_sin);
            w.write_f32(wheel.roll_angle);
            w.write_u32(wheel.flags & !WHEELF_SKIDDING);
            w.write_f32(wheel.bend_angle);
            w.write_f32(wheel.energy);
        }

        w.pos == total_size as usize
    }

    // =========================================================================
    // 29. C_Vehicle::LoadVehicleState (0x004cfab0 / RVA 0xcfab0)
    // =========================================================================
    /// Parses and validates a packed `S_VEHICLE_STATE` v9 buffer atomically;
    /// commits state mutations only if the entire buffer is valid.
    pub fn load_vehicle_state(&mut self, buf: &[u8]) -> bool {
        let Some(parsed) = parse_vehicle_state(buf) else {
            return false;
        };

        // Deactivate (VEHDEACT_UNLINK)
        self.deactivate_unlink();

        // Restore model transform & flip upright if upside down
        if self.model_frame < self.frames.len() {
            self.frames[self.model_frame].local_pos = parsed.pos;
            self.frames[self.model_frame].local_rot = parsed.rot;
            self.update_frame(self.model_frame);
            let m = self.frames[self.model_frame].world_matrix;
            if m.row(1).angle_to(Vector3::new(0.0, -1.0, 0.0)) < 0.52 {
                let mut dir = m.row(2);
                let mut up = m.row(1).neg();
                let right = up.cross(dir);
                dir = right.cross(up);
                up.normalize();
                dir.normalize();
                self.model_dir = dir;
                self.model_up = up;
                self.model_right = right;
                self.frames[self.model_frame].set_dir1(dir, up);
                self.update_frame(self.model_frame);
            }
        }

        self.reset1();

        self.velocity = parsed.velocity;
        self.speed = self.velocity.magnitude();
        self.velocity_dir = self.velocity.normalized();
        self.angular_velocity = parsed.angular_velocity;
        self.handbrake_lock = parsed.handbrake_lock;
        self.lock_count = parsed.lock_count;
        self.damage_flags = parsed.damage_flags;
        self.lights = parsed.lights;
        self.old_lights = parsed.old_lights;
        self.blink_on_time = parsed.blink_on_time;
        self.blink_off_time = parsed.blink_off_time;
        self.blink_timer = parsed.blink_timer;
        self.indicator_steer_min = parsed.indicator_steer_min;
        self.flash_period = parsed.flash_period;
        self.flash_timer = parsed.flash_timer;
        self.unknown_140 = parsed.unknown_140;
        self.side_force_max = parsed.side_force_max;
        self.brake_force_max = parsed.brake_force_max;
        self.unknown_150 = parsed.unknown_150;
        self.steering_linearity = parsed.steering_linearity;
        self.clutch_linearity = parsed.clutch_linearity;
        self.unknown_1a0 = parsed.unknown_1a0;
        self.vehicle_flags = parsed.vehicle_flags;
        self.rest_timer = parsed.rest_timer;
        self.motor_power_factor = parsed.motor_power_factor;
        self.motor_energy = parsed.motor_energy;
        self.gearbox_energy = parsed.gearbox_energy;
        self.traction_control_gear = parsed.traction_control_gear;
        self.antilock = parsed.antilock;
        self.has_driver = parsed.has_driver;
        self.model_rendered = parsed.model_rendered;
        self.turn_radius = parsed.turn_radius;
        self.min_turn_radius = parsed.min_turn_radius;
        self.prev_power_forward = parsed.prev_power_forward;
        self.prev_power_reverse = parsed.prev_power_reverse;
        self.brake_timer = parsed.brake_timer;
        self.center_of_mass = parsed.center_of_mass;
        self.sounds_enabled = parsed.sounds_enabled;
        self.handbrake_value = parsed.handbrake_value;
        self.inv_inertia = parsed.inv_inertia;
        self.inside_view = parsed.inside_view;
        self.inside_sounds = parsed.inside_sounds;
        self.reverse_timer = parsed.reverse_timer;
        self.engine_load = parsed.engine_load;
        self.speed_limit = parsed.speed_limit;
        self.analog_steer = parsed.analog_steer;
        self.analog_power = parsed.analog_power;
        self.analog_brake = parsed.analog_brake;
        self.analog_clutch = parsed.analog_clutch;
        self.time_step = parsed.time_step;
        self.auto_gearing = parsed.auto_gearing;
        self.power_forward_applied = parsed.power_forward_applied;
        self.power_reverse_applied = parsed.power_reverse_applied;
        self.rotations = parsed.rotations;
        self.wheelspin = parsed.wheelspin;
        self.wheel_grip_moment = parsed.wheel_grip_moment;
        self.gear = parsed.gear;
        self.wanted_gear = parsed.wanted_gear;
        self.step_distance = parsed.step_distance;
        self.brake_value = parsed.brake_value;
        self.clutch_engagement = parsed.clutch_engagement;
        self.clutch_value = parsed.clutch_value;
        self.clutch_smoothed = parsed.clutch_smoothed;
        self.gear_flags = parsed.gear_flags;
        self.engine_stalled = parsed.engine_stalled;
        self.mass = parsed.mass;
        self.steer_max = parsed.steer_max;
        self.steer_target = parsed.steer_target;
        self.steer = parsed.steer;
        self.steer_diff = parsed.steer_diff;
        self.engine_starting = parsed.engine_starting;
        self.cut_time = parsed.cut_time;
        self.engine_on = parsed.engine_on;
        self.tank_fuel = parsed.tank_fuel;
        self.wake_request = parsed.wake_request;
        self.velocity_angle = parsed.velocity_angle;
        self.detail_flags = parsed.detail_flags;
        self.old_detail_flags = parsed.old_detail_flags;
        self.force_sum = parsed.force_sum;
        self.torque_sum = parsed.torque_sum;
        self.odometer = parsed.odometer;
        self.motor_cut = parsed.motor_cut;
        self.motor_cut_engine_on = parsed.motor_cut_engine_on;
        self.special_dynamic_colls = parsed.special_dynamic_colls;
        self.dynamic_colls_on = !parsed.dynamic_colls_off;

        // Restore lamps by matching nearest lamp position
        for rec in &parsed.lamps {
            let pos = self.decode_pos(32, rec.code);
            let mut best: Option<usize> = None;
            let mut best_dist = 1.0e11f32;
            for j in (0..self.lamps.len()).rev() {
                if let Some(lf) = self.frames.get(self.lamps[j].frame) {
                    let lpos = lf.world_pos().transform(&self.inv_model_matrix);
                    let dist = lpos.sub(pos).square();
                    if dist.is_finite() && dist < best_dist {
                        best_dist = dist;
                        best = Some(j);
                    }
                }
            }
            if let Some(idx) = best {
                self.lamps[idx].flags = rec.flags;
                self.lamps[idx].energy = rec.energy;
            }
        }

        // Restore deform zones and vertex displacements
        let zone_limit = parsed.zones.len().min(self.deform_zones.len());
        for rec in parsed.zones.iter().take(zone_limit) {
            let zone_idx = self.decode_index_dan(rec.code);
            if zone_idx < 0 {
                continue;
            }
            let z = zone_idx as usize;
            if z >= self.deform_zones.len() || z >= self.deform_zones_orig.len() {
                continue;
            }
            self.deform_zones[z].flags = rec.flags as u16;
            self.deform_zones[z].energy = rec.energy;
            let zone_frame = self.deform_zones[z].frame;
            if (self.deform_zones[z].flags & DEFZONEF_HIDDEN) != 0
                && self.deform_zones[z].zone_type != DEFZONE_BODY
            {
                self.set_frame_on(zone_frame, false);
            }

            // LOD 0
            if let (Some(orig0), Some(dst0)) = (
                self.deform_zones_orig[z].mesh.lods.first(),
                self.deform_zones[z].mesh.lods.first_mut(),
            ) {
                apply_vertex_deltas(&orig0.vertices, &mut dst0.vertices, &rec.deltas_lod0);
                dst0.update_bbox();
            }
            // LOD 1
            if self.deform_zones_orig[z].mesh.num_lods() > 1 {
                if let (Some(orig1), Some(dst1)) = (
                    self.deform_zones_orig[z].mesh.lods.get(1),
                    self.deform_zones[z].mesh.lods.get_mut(1),
                ) {
                    apply_vertex_deltas(&orig1.vertices, &mut dst1.vertices, &rec.deltas_lod1);
                    dst1.update_bbox();
                }
            }
            self.deform_zones[z].mesh.update_bound_volume();
            if let Some(f) = self.frames.get_mut(zone_frame) {
                f.vertices_dirty_lod = f.vertices_dirty_lod.saturating_add(1);
            }
            self.update_frame(zone_frame);
        }

        // Restore seats & doors
        for (i, rec) in parsed.seats.iter().enumerate() {
            if i < self.seats.len() {
                self.seats[i].unknown_1c = rec.unknown_1c;
                self.seats[i].mass = rec.mass;
                if let Some(di) = self.seats[i].door_index {
                    if let Some(door) = self.door_list.get_mut(di) {
                        door.angle = rec.door_angle;
                        door.target_angle = rec.door_target_angle;
                        door.flags = rec.door_flags;
                    }
                }
            }
        }

        // Restore wheels
        let up = self.model_up;
        for (i, rec) in parsed.wheels.iter().enumerate() {
            if i < self.wheels.len() {
                let parent_id = self.wheels[i].parent;
                let frame_id = self.wheels[i].frame;
                {
                    let w = &mut self.wheels[i];
                    w.support_force = rec.support_force;
                    w.ground_normal = rec.ground_normal;
                    w.ground_velocity = rec.ground_velocity;
                    w.roll_dir = rec.roll_dir;
                    w.tyre_force = rec.tyre_force;
                    w.compression = rec.compression;
                    w.grip_long = rec.grip_long;
                    w.grip_lat = rec.grip_lat;
                    w.surface = rec.surface;
                    w.material = rec.material;
                    w.slip_sin = rec.slip_sin;
                    w.roll_angle = rec.roll_angle;
                    w.bend_angle = rec.bend_angle;
                    w.energy = rec.energy;
                    w.flags = rec.flags;
                    w.spring_force = w.compression * w.spring_stiffness;
                }
                let rest = self.wheels[i].pos;
                let comp = self.wheels[i].compression;
                if let Some(pf) = self.frames.get_mut(parent_id) {
                    pf.local_pos = Vector3::new(rest.x, rest.y - comp, rest.z);
                }
                self.update_frame(parent_id);
                if let Some(wf) = self.frames.get(frame_id) {
                    self.wheels[i].world_pos = wf.world_pos();
                }
                let radius = self.wheels[i].radius;
                self.wheels[i].contact_pos = self.wheels[i].world_pos.sub(up.scale(radius));
                if (self.wheels[i].flags & WHEELF_DROPPED_OUT) != 0 {
                    self.set_frame_on(frame_id, false);
                }
            }
        }

        true
    }

    fn deactivate_unlink(&mut self) {
        let mut to_unlink = Vec::new();
        for w in &mut self.wheels {
            if (w.next_slaif as usize) < w.slaifs.len() && w.slaifs[w.next_slaif as usize].laying {
                w.slaifs[w.next_slaif as usize].laying = false;
                w.next_slaif = w.next_slaif.saturating_add(1);
                if (w.next_slaif as usize) >= w.slaifs.len() {
                    w.next_slaif = 0;
                }
            }
            for s in &w.slaifs {
                if let Some(m1) = s.model_1 {
                    to_unlink.push(m1);
                }
                if let Some(m2) = s.model_2 {
                    to_unlink.push(m2);
                }
            }
        }
        self.angular_velocity = self.angular_velocity.transform(&self.inv_model_rot_matrix);
        self.velocity = self.velocity.transform(&self.inv_model_rot_matrix);
        for lamp in self.lamps.iter().rev() {
            if let Some(proj) = lamp.projector {
                if (lamp.flags & LIGHTF_SPECIAL_PROJECTOR) == 0 {
                    to_unlink.push(proj);
                    if let Some(pl) = lamp.projector_light {
                        to_unlink.push(pl);
                    }
                }
            }
        }
        for lp in self.light_projectors.iter().rev() {
            to_unlink.push(lp.projector);
            if let Some(l) = lp.light {
                to_unlink.push(l);
            }
        }
        for id in to_unlink {
            self.link_frame(id, None);
        }
        self.dynamic_colls_on = false;
        self.upper_coll_on = false;
        self.sound_off_calls = self.sound_off_calls.saturating_add(1);
    }

    // =========================================================================
    // 30-35. C_Vehicle::SetCallback* (0x004d1ed0 .. 0x004d1f20)
    // =========================================================================

    /// 30. `C_Vehicle::SetCallbackACI` (0x004d1ed0 / RVA 0xd1ed0).
    pub fn set_callback_aci(&mut self, cb: Option<VehCallbackAci>) {
        self.callback_aci = cb;
    }

    /// 31. `C_Vehicle::SetCallbackCC` (0x004d1ee0 / RVA 0xd1ee0).
    pub fn set_callback_cc(&mut self, cb: Option<VehCallbackCc>) {
        self.callback_cc = cb;
    }

    /// 32. `C_Vehicle::SetCallbackCC1` (0x004d1ef0 / RVA 0xd1ef0).
    pub fn set_callback_cc1(&mut self, cb: Option<VehCallbackCc1>) {
        self.callback_cc1 = cb;
    }

    /// 33. `C_Vehicle::SetCallbackAF` (0x004d1f00 / RVA 0xd1f00).
    pub fn set_callback_af(&mut self, cb: Option<VehCallbackAf>) {
        self.callback_af = cb;
    }

    /// 34. `C_Vehicle::SetCallbackWC` (0x004d1f10 / RVA 0xd1f10).
    pub fn set_callback_wc(&mut self, cb: Option<VehCallbackWc>) {
        self.callback_wc = cb;
    }

    /// 35. `C_Vehicle::SetCallbackPD` (0x004d1f20 / RVA 0xd1f20).
    pub fn set_callback_pd(&mut self, cb: Option<VehCallbackPd>) {
        self.callback_pd = cb;
    }
}

// =============================================================================
// Internal helpers
// =============================================================================

fn safe_inv(v: f32) -> f32 {
    if !v.is_finite() || v.abs() < MRG_ZERO {
        0.0
    } else {
        1.0 / v
    }
}

fn safe_div(num: f32, den: f32) -> f32 {
    if !num.is_finite() || !den.is_finite() || den.abs() < MRG_ZERO {
        0.0
    } else {
        num / den
    }
}

fn quantize_axis(val: f32, max_mask: u64) -> u64 {
    if !val.is_finite() || val <= 0.0 {
        return 0;
    }
    let clamped = val.min(max_mask as f32);
    (clamped as u64).min(max_mask)
}

fn parse_c_int(s: &str) -> i32 {
    let trimmed = s.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let mut bytes = trimmed.as_bytes().iter().peekable();
    let mut sign: i64 = 1;
    if let Some(&&b) = bytes.peek() {
        if b == b'-' {
            sign = -1;
            bytes.next();
        } else if b == b'+' {
            bytes.next();
        }
    }
    let mut acc: i64 = 0;
    for &b in bytes {
        if !b.is_ascii_digit() {
            break;
        }
        acc = acc.saturating_mul(10).saturating_add((b - b'0') as i64);
    }
    acc.saturating_mul(sign)
        .clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

fn parse_bracket_vec3(prop: &str) -> Option<Vector3> {
    if prop.len() <= 2 {
        return None;
    }
    let open = prop.find('[')?;
    let rest = &prop[open + 1..];
    let body = match rest.find(']') {
        Some(end) => &rest[..end],
        None => rest,
    };
    let mut vals = [0.0f32; 3];
    for (slot, tok) in vals.iter_mut().zip(body.split_ascii_whitespace()) {
        if let Ok(v) = tok.parse::<f32>() {
            if v.is_finite() {
                *slot = v;
            }
        } else {
            break;
        }
    }
    Some(Vector3::new(vals[0], vals[1], vals[2]))
}

fn extract_axis_kind_and_index<'a>(
    name: &'a [u8],
    base: usize,
    frame_name: &str,
) -> (Option<u8>, &'a str) {
    if base > 0 && base <= name.len() {
        let prefix_matches = frame_name.is_empty()
            || name
                .get(..frame_name.len())
                .is_some_and(|p| p == frame_name.as_bytes());
        if prefix_matches {
            let kind = name[base - 1];
            let tail = std::str::from_utf8(&name[base..]).unwrap_or("");
            return (Some(kind), tail);
        }
    }
    // Fallback for bare names like "AXISL0" without "<frame_name>." prefix.
    if let Ok(s) = std::str::from_utf8(name) {
        if let Some(rest) = s.strip_prefix("AXIS") {
            let bytes = rest.as_bytes();
            if let Some(&first) = bytes.first() {
                let tail = if first.is_ascii() {
                    &rest[1..]
                } else {
                    std::str::from_utf8(&bytes[1..]).unwrap_or("")
                };
                return (Some(first), tail);
            }
        }
    }
    (None, "")
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p = pattern.as_bytes();
    let t = text.as_bytes();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_idx: Option<usize> = None;
    let mut match_idx = 0usize;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == b'?' || p[pi].eq_ignore_ascii_case(&t[ti])) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(si) = star_idx {
            pi = si + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len()
}

fn parse_deform_zone_type(prop: &str) -> Option<u16> {
    if prop.len() <= 11 {
        return None;
    }
    let open = prop.find('[')?;
    let after = &prop[open + 1..];
    let close = after.find(']')?;
    let inner = &after[..close];
    if inner.len() < 10 {
        return None;
    }
    if inner.starts_with("DEFORM BODY") {
        Some(DEFZONE_BODY)
    } else if inner.starts_with("DEFORM BUMPER") {
        Some(DEFZONE_BUMPER)
    } else if inner.starts_with("DEFORM GLASS") {
        Some(DEFZONE_GLASS)
    } else if inner.starts_with("DEFORM LIGHT") {
        Some(DEFZONE_LIGHT)
    } else if inner.starts_with("DEFORM SPZ") {
        Some(DEFZONE_SPZ)
    } else if inner.starts_with("DEFORM MIRROR") {
        Some(DEFZONE_MIRROR)
    } else if inner.starts_with("DEFORM WING") {
        Some(DEFZONE_WING)
    } else if inner.starts_with("DEFORM DOOR") {
        Some(DEFZONE_DOOR)
    } else if inner.starts_with("DEFORM ROOF") {
        Some(DEFZONE_ROOF)
    } else {
        None
    }
}

fn count_deformed_vertices(orig: &[Vector3], cur: &[Vector3]) -> usize {
    let n = orig.len().min(cur.len());
    let mut count = 0usize;
    for i in 0..n {
        let d = cur[i].sub(orig[i]);
        let sq = d.square();
        if sq.is_finite() && sq > 0.0001 {
            count += 1;
        }
    }
    count
}

fn encode_vertex_deltas(orig: &[Vector3], cur: &[Vector3]) -> Vec<u32> {
    let n = orig.len().min(cur.len());
    let mut out = Vec::new();
    for v in 0..n {
        let d = cur[v].sub(orig[v]);
        let sq = d.square();
        if sq.is_finite() && sq > 0.0001 {
            let dx = ((d.x / 0.02) as i32) & 0x3f;
            let dy = ((d.y / 0.02) as i32) & 0x3f;
            let dz = ((d.z / 0.02) as i32) & 0x3f;
            let packed =
                ((v as u32) << 18) | ((dx as u32) << 12) | ((dy as u32) << 6) | (dz as u32);
            out.push(packed);
        }
    }
    out
}

fn decode_vertex_delta(v: u32) -> i32 {
    let mut c = (v & 0x3f) as u8;
    if (c & 0x20) != 0 {
        c |= 0xc0;
    }
    (c as i8) as i32
}

fn apply_vertex_deltas(orig: &[Vector3], dst: &mut [Vector3], deltas: &[u32]) {
    let limit = orig.len().min(dst.len());
    for &word in deltas.iter().rev() {
        let idx = (word >> 18) as usize;
        if idx < limit {
            dst[idx].x = orig[idx].x + decode_vertex_delta(word >> 12) as f32 * 0.02;
            dst[idx].y = orig[idx].y + decode_vertex_delta(word >> 6) as f32 * 0.02;
            dst[idx].z = orig[idx].z + decode_vertex_delta(word) as f32 * 0.02;
        }
    }
}

// =============================================================================
// Packed binary writer & checked parser for `S_VEHICLE_STATE` v9
// =============================================================================

struct ByteWriter<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl<'a> ByteWriter<'a> {
    fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn write_bytes(&mut self, data: &[u8]) {
        if let Some(end) = self.pos.checked_add(data.len()) {
            if end <= self.buf.len() {
                self.buf[self.pos..end].copy_from_slice(data);
                self.pos = end;
            }
        }
    }

    fn write_bool(&mut self, v: bool) {
        self.write_bytes(&[u8::from(v)]);
    }

    fn write_u16(&mut self, v: u16) {
        self.write_bytes(&v.to_le_bytes());
    }

    fn write_i16(&mut self, v: i16) {
        self.write_bytes(&v.to_le_bytes());
    }

    fn write_u32(&mut self, v: u32) {
        self.write_bytes(&v.to_le_bytes());
    }

    fn write_i32(&mut self, v: i32) {
        self.write_bytes(&v.to_le_bytes());
    }

    fn write_f32(&mut self, v: f32) {
        self.write_bytes(&v.to_le_bytes());
    }

    fn write_vec3(&mut self, v: Vector3) {
        self.write_f32(v.x);
        self.write_f32(v.y);
        self.write_f32(v.z);
    }

    fn write_quat(&mut self, q: Quat) {
        self.write_f32(q.s);
        self.write_vec3(q.v);
    }
}

struct ByteReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> ByteReader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    fn read_bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        if end > self.buf.len() {
            return None;
        }
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Some(slice)
    }

    fn read_bool(&mut self) -> Option<bool> {
        Some(self.read_bytes(1)?[0] != 0)
    }

    fn read_u16(&mut self) -> Option<u16> {
        let b = self.read_bytes(2)?;
        Some(u16::from_le_bytes([b[0], b[1]]))
    }

    fn read_i16(&mut self) -> Option<i16> {
        let b = self.read_bytes(2)?;
        Some(i16::from_le_bytes([b[0], b[1]]))
    }

    fn read_u32(&mut self) -> Option<u32> {
        let b = self.read_bytes(4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i32(&mut self) -> Option<i32> {
        let b = self.read_bytes(4)?;
        Some(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_f32(&mut self) -> Option<f32> {
        let b = self.read_bytes(4)?;
        Some(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_vec3(&mut self) -> Option<Vector3> {
        Some(Vector3::new(
            self.read_f32()?,
            self.read_f32()?,
            self.read_f32()?,
        ))
    }

    fn read_quat(&mut self) -> Option<Quat> {
        let s = self.read_f32()?;
        let v = self.read_vec3()?;
        Some(Quat { s, v })
    }
}

struct ParsedLampRecord {
    code: u32,
    flags: u32,
    energy: f32,
}

struct ParsedZoneRecord {
    code: u32,
    flags: i16,
    energy: f32,
    deltas_lod0: Vec<u32>,
    deltas_lod1: Vec<u32>,
}

struct ParsedSeatRecord {
    mass: f32,
    unknown_1c: i32,
    door_angle: f32,
    door_target_angle: f32,
    door_flags: u16,
}

struct ParsedWheelRecord {
    support_force: Vector3,
    ground_normal: Vector3,
    ground_velocity: Vector3,
    roll_dir: Vector3,
    tyre_force: Vector3,
    compression: f32,
    grip_long: f32,
    grip_lat: f32,
    surface: i32,
    material: i32,
    slip_sin: f32,
    roll_angle: f32,
    flags: u32,
    bend_angle: f32,
    energy: f32,
}

struct ParsedVehicleState {
    pos: Vector3,
    rot: Quat,
    velocity: Vector3,
    angular_velocity: Vector3,
    handbrake_lock: bool,
    lock_count: i32,
    damage_flags: i32,
    lights: u32,
    old_lights: i32,
    blink_on_time: f32,
    blink_off_time: f32,
    blink_timer: f32,
    indicator_steer_min: f32,
    flash_period: f32,
    flash_timer: f32,
    unknown_140: i32,
    side_force_max: f32,
    brake_force_max: f32,
    unknown_150: i32,
    steering_linearity: f32,
    clutch_linearity: f32,
    unknown_1a0: i32,
    vehicle_flags: u32,
    rest_timer: i32,
    motor_power_factor: f32,
    motor_energy: f32,
    gearbox_energy: f32,
    traction_control_gear: i32,
    antilock: bool,
    has_driver: bool,
    model_rendered: bool,
    turn_radius: f32,
    min_turn_radius: f32,
    prev_power_forward: f32,
    prev_power_reverse: f32,
    brake_timer: f32,
    center_of_mass: Vector3,
    sounds_enabled: bool,
    handbrake_value: f32,
    inv_inertia: Vector3,
    inside_view: bool,
    inside_sounds: bool,
    reverse_timer: f32,
    engine_load: f32,
    speed_limit: f32,
    analog_steer: bool,
    analog_power: bool,
    analog_brake: bool,
    analog_clutch: bool,
    time_step: f32,
    auto_gearing: bool,
    power_forward_applied: f32,
    power_reverse_applied: f32,
    rotations: f32,
    wheelspin: bool,
    wheel_grip_moment: f32,
    gear: i32,
    wanted_gear: i32,
    step_distance: f32,
    brake_value: f32,
    clutch_engagement: f32,
    clutch_smoothed: f32,
    clutch_value: f32,
    gear_flags: i32,
    engine_stalled: bool,
    mass: f32,
    steer_max: f32,
    steer_target: f32,
    steer: f32,
    steer_diff: f32,
    engine_starting: bool,
    cut_time: f32,
    engine_on: bool,
    tank_fuel: f32,
    wake_request: bool,
    velocity_angle: f32,
    detail_flags: i32,
    old_detail_flags: i32,
    force_sum: Vector3,
    torque_sum: Vector3,
    odometer: f32,
    motor_cut: bool,
    motor_cut_engine_on: bool,
    special_dynamic_colls: bool,
    dynamic_colls_off: bool,
    lamps: Vec<ParsedLampRecord>,
    zones: Vec<ParsedZoneRecord>,
    seats: Vec<ParsedSeatRecord>,
    wheels: Vec<ParsedWheelRecord>,
}

fn checked_count(raw: i32, cap: usize, elem_size: usize, remaining: usize) -> Option<usize> {
    if raw < 0 {
        return None;
    }
    let count = raw as usize;
    if count > cap {
        return None;
    }
    let bytes_needed = count.checked_mul(elem_size)?;
    if bytes_needed > remaining {
        return None;
    }
    Some(count)
}

fn parse_vehicle_state(buf: &[u8]) -> Option<ParsedVehicleState> {
    if buf.len() < VEHICLE_STATE_HEADER_SIZE {
        return None;
    }
    let mut r = ByteReader::new(buf);
    let version = r.read_i32()?;
    if version != VEHICLE_STATE_VERSION {
        return None;
    }
    let _declared_size = r.read_u32()?;
    let pos = r.read_vec3()?;
    let rot = r.read_quat()?;
    let velocity = r.read_vec3()?;
    let angular_velocity = r.read_vec3()?;
    let handbrake_lock = r.read_bool()?;
    let lock_count = r.read_i32()?;
    let damage_flags = r.read_i32()?;
    let lights = r.read_u32()?;
    let old_lights = r.read_i32()?;
    let blink_on_time = r.read_f32()?;
    let blink_off_time = r.read_f32()?;
    let blink_timer = r.read_f32()?;
    let indicator_steer_min = r.read_f32()?;
    let flash_period = r.read_f32()?;
    let flash_timer = r.read_f32()?;
    let unknown_140 = r.read_i32()?;
    let side_force_max = r.read_f32()?;
    let brake_force_max = r.read_f32()?;
    let unknown_150 = r.read_i32()?;
    let steering_linearity = r.read_f32()?;
    let clutch_linearity = r.read_f32()?;
    let unknown_1a0 = r.read_i32()?;
    let vehicle_flags = r.read_u32()?;
    let rest_timer = r.read_i32()?;
    let motor_power_factor = r.read_f32()?;
    let motor_energy = r.read_f32()?;
    let gearbox_energy = r.read_f32()?;
    let traction_control_gear = r.read_i32()?;
    let antilock = r.read_bool()?;
    let has_driver = r.read_bool()?;
    let model_rendered = r.read_bool()?;
    let turn_radius = r.read_f32()?;
    let min_turn_radius = r.read_f32()?;
    let prev_power_forward = r.read_f32()?;
    let prev_power_reverse = r.read_f32()?;
    let brake_timer = r.read_f32()?;
    let center_of_mass = r.read_vec3()?;
    let sounds_enabled = r.read_bool()?;
    let handbrake_value = r.read_f32()?;
    let inv_inertia = r.read_vec3()?;
    let inside_view = r.read_bool()?;
    let inside_sounds = r.read_bool()?;
    let reverse_timer = r.read_f32()?;
    let engine_load = r.read_f32()?;
    let speed_limit = r.read_f32()?;
    let analog_steer = r.read_bool()?;
    let analog_power = r.read_bool()?;
    let analog_brake = r.read_bool()?;
    let analog_clutch = r.read_bool()?;
    let time_step = r.read_f32()?;
    let auto_gearing = r.read_bool()?;
    let power_forward_applied = r.read_f32()?;
    let power_reverse_applied = r.read_f32()?;
    let rotations = r.read_f32()?;
    let wheelspin = r.read_bool()?;
    let wheel_grip_moment = r.read_f32()?;
    let gear = r.read_i32()?;
    let wanted_gear = r.read_i32()?;
    let step_distance = r.read_f32()?;
    let brake_value = r.read_f32()?;
    let clutch_engagement = r.read_f32()?;
    let clutch_smoothed = r.read_f32()?;
    let clutch_value = r.read_f32()?;
    let gear_flags = r.read_i32()?;
    let engine_stalled = r.read_bool()?;
    let mass = r.read_f32()?;
    let steer_max = r.read_f32()?;
    let steer_target = r.read_f32()?;
    let steer = r.read_f32()?;
    let steer_diff = r.read_f32()?;
    let engine_starting = r.read_bool()?;
    let cut_time = r.read_f32()?;
    let engine_on = r.read_bool()?;
    let tank_fuel = r.read_f32()?;
    let wake_request = r.read_bool()?;
    let velocity_angle = r.read_f32()?;
    let detail_flags = r.read_i32()?;
    let old_detail_flags = r.read_i32()?;
    let force_sum = r.read_vec3()?;
    let torque_sum = r.read_vec3()?;
    let odometer = r.read_f32()?;
    let motor_cut = r.read_bool()?;
    let motor_cut_engine_on = r.read_bool()?;
    let special_dynamic_colls = r.read_bool()?;
    let num_lamps_raw = r.read_i32()?;
    let num_zones_raw = r.read_i32()?;
    let num_seats_raw = r.read_i32()?;
    let num_wheels_raw = r.read_i32()?;
    let dynamic_colls_off = r.read_bool()?;

    let num_lamps = checked_count(
        num_lamps_raw,
        MAX_STATE_LAMPS,
        VEHICLE_STATE_LAMP_SIZE,
        r.remaining(),
    )?;
    let mut lamps = Vec::new();
    lamps.try_reserve_exact(num_lamps).ok()?;
    for _ in 0..num_lamps {
        lamps.push(ParsedLampRecord {
            code: r.read_u32()?,
            flags: r.read_u32()?,
            energy: r.read_f32()?,
        });
    }

    let num_zones = checked_count(
        num_zones_raw,
        MAX_STATE_ZONES,
        VEHICLE_STATE_ZONE_SIZE,
        r.remaining(),
    )?;
    let mut zones = Vec::new();
    zones.try_reserve_exact(num_zones).ok()?;
    for _ in 0..num_zones {
        let code = r.read_u32()?;
        let flags = r.read_i16()?;
        let energy = r.read_f32()?;
        let num_lod0_raw = r.read_i32()?;
        let num_lod1_raw = r.read_i32()?;
        let num_lod0 = checked_count(num_lod0_raw, MAX_STATE_ZONE_DELTAS, 4, r.remaining())?;
        let mut deltas_lod0 = Vec::new();
        deltas_lod0.try_reserve_exact(num_lod0).ok()?;
        for _ in 0..num_lod0 {
            deltas_lod0.push(r.read_u32()?);
        }
        let num_lod1 = checked_count(num_lod1_raw, MAX_STATE_ZONE_DELTAS, 4, r.remaining())?;
        let mut deltas_lod1 = Vec::new();
        deltas_lod1.try_reserve_exact(num_lod1).ok()?;
        for _ in 0..num_lod1 {
            deltas_lod1.push(r.read_u32()?);
        }
        zones.push(ParsedZoneRecord {
            code,
            flags,
            energy,
            deltas_lod0,
            deltas_lod1,
        });
    }

    let num_seats = checked_count(
        num_seats_raw,
        MAX_STATE_SEATS,
        VEHICLE_STATE_SEAT_SIZE,
        r.remaining(),
    )?;
    let mut seats = Vec::new();
    seats.try_reserve_exact(num_seats).ok()?;
    for _ in 0..num_seats {
        seats.push(ParsedSeatRecord {
            mass: r.read_f32()?,
            unknown_1c: r.read_i32()?,
            door_angle: r.read_f32()?,
            door_target_angle: r.read_f32()?,
            door_flags: r.read_u16()?,
        });
    }

    let num_wheels = checked_count(
        num_wheels_raw,
        MAX_STATE_WHEELS,
        VEHICLE_STATE_WHEEL_SIZE,
        r.remaining(),
    )?;
    let mut wheels = Vec::new();
    wheels.try_reserve_exact(num_wheels).ok()?;
    for _ in 0..num_wheels {
        wheels.push(ParsedWheelRecord {
            support_force: r.read_vec3()?,
            ground_normal: r.read_vec3()?,
            ground_velocity: r.read_vec3()?,
            roll_dir: r.read_vec3()?,
            tyre_force: r.read_vec3()?,
            compression: r.read_f32()?,
            grip_long: r.read_f32()?,
            grip_lat: r.read_f32()?,
            surface: r.read_i32()?,
            material: r.read_i32()?,
            slip_sin: r.read_f32()?,
            roll_angle: r.read_f32()?,
            flags: r.read_u32()?,
            bend_angle: r.read_f32()?,
            energy: r.read_f32()?,
        });
    }

    Some(ParsedVehicleState {
        pos,
        rot,
        velocity,
        angular_velocity,
        handbrake_lock,
        lock_count,
        damage_flags,
        lights,
        old_lights,
        blink_on_time,
        blink_off_time,
        blink_timer,
        indicator_steer_min,
        flash_period,
        flash_timer,
        unknown_140,
        side_force_max,
        brake_force_max,
        unknown_150,
        steering_linearity,
        clutch_linearity,
        unknown_1a0,
        vehicle_flags,
        rest_timer,
        motor_power_factor,
        motor_energy,
        gearbox_energy,
        traction_control_gear,
        antilock,
        has_driver,
        model_rendered,
        turn_radius,
        min_turn_radius,
        prev_power_forward,
        prev_power_reverse,
        brake_timer,
        center_of_mass,
        sounds_enabled,
        handbrake_value,
        inv_inertia,
        inside_view,
        inside_sounds,
        reverse_timer,
        engine_load,
        speed_limit,
        analog_steer,
        analog_power,
        analog_brake,
        analog_clutch,
        time_step,
        auto_gearing,
        power_forward_applied,
        power_reverse_applied,
        rotations,
        wheelspin,
        wheel_grip_moment,
        gear,
        wanted_gear,
        step_distance,
        brake_value,
        clutch_engagement,
        clutch_smoothed,
        clutch_value,
        gear_flags,
        engine_stalled,
        mass,
        steer_max,
        steer_target,
        steer,
        steer_diff,
        engine_starting,
        cut_time,
        engine_on,
        tank_fuel,
        wake_request,
        velocity_angle,
        detail_flags,
        old_detail_flags,
        force_sum,
        torque_sum,
        odometer,
        motor_cut,
        motor_cut_engine_on,
        special_dynamic_colls,
        dynamic_colls_off,
        lamps,
        zones,
        seats,
        wheels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static WAKE_CALLS: AtomicUsize = AtomicUsize::new(0);
    static WC_CALLS: AtomicUsize = AtomicUsize::new(0);

    fn test_wake_cb(_ctx: u64) {
        WAKE_CALLS.fetch_add(1, Ordering::SeqCst);
    }

    #[allow(clippy::too_many_arguments)]
    fn test_aci_cb(
        _ctx: u64,
        _p: Vector3,
        _d: Vector3,
        _v1: &mut Vector3,
        _v2: &mut Vector3,
        _f1: &mut f32,
        _v3: &mut Vector3,
        _f2: &mut f32,
        _b: &mut bool,
    ) -> bool {
        true
    }

    fn test_cc_cb(_ctx: u64, _o: u64, _v1: Vector3, _v2: Vector3, _v3: Vector3, _f: f32) {}
    fn test_cc1_cb(_ctx: u64, _o: u64, _v1: Vector3, _v2: Vector3, _v3: Vector3) {}
    fn test_af_cb(_ctx: u64, _o: u64, _b: &mut bool) -> bool {
        true
    }
    #[allow(clippy::too_many_arguments)]
    fn test_wc_cb(
        _ctx: u64,
        _i1: Vector3,
        _i2: Vector3,
        _pos: Vector3,
        _rad: f32,
        _vel: Vector3,
        _o: Option<u64>,
        _e: Option<u64>,
        _bh: bool,
    ) {
        WC_CALLS.fetch_add(1, Ordering::SeqCst);
    }
    fn test_pd_cb(_ctx: u64, _idx: i32, _pos: Vector3, _dir: Option<Vector3>) -> bool {
        true
    }

    fn make_four_wheel_vehicle() -> VehicleRuntime {
        let mut v = VehicleRuntime::new("car01");
        let positions = [
            ("DWHL0", "WHL0", Vector3::new(-0.8, 0.35, 1.3)),
            ("DWHR0", "WHR0", Vector3::new(0.8, 0.35, 1.3)),
            ("DWHL1", "WHL1", Vector3::new(-0.8, 0.35, -1.3)),
            ("DWHR1", "WHR1", Vector3::new(0.8, 0.35, -1.3)),
        ];
        for (pname, wname, pos) in positions {
            let pid = v.add_frame(
                format!("car01.{pname}"),
                FrameKind::Dummy,
                Some(v.model_frame),
            );
            v.frames[pid].local_pos = pos;
            v.update_frame(pid);
            let wid = v.add_frame(format!("car01.{wname}"), FrameKind::Visual, Some(pid));
            let mut ws = WheelState::new(format!("car01.{wname}"), wid, pid, 0.35);
            ws.pos = pos;
            v.wheels.push(ws);
        }
        v.num_axles = 2;
        v
    }

    #[test]
    fn test_init_rest_and_get_init() {
        let mut v = make_four_wheel_vehicle();
        let sw = v.add_frame("car01.SWHEEL", FrameKind::Visual, Some(v.model_frame));
        v.frames[sw].set_dir(Vector3::new(0.0, 0.5, 0.866_025_4), 0.0);
        let smoke = v.add_frame("car01.SMOKE_MOTOR", FrameKind::Dummy, v.body_frame);
        v.frames[smoke].local_pos = Vector3::new(0.0, 0.8, 1.5);
        v.update_frame(smoke);

        let strip_ml = v.add_frame("car01.STRIPML0", FrameKind::Visual, Some(v.model_frame));
        v.frames[strip_ml].bbox = BBox {
            min: Vector3::new(0.0, 0.0, -0.5),
            max: Vector3::new(0.0, 0.0, 0.5),
        };
        let strip_fr = v.add_frame("car01.STRIPFR1", FrameKind::Visual, Some(v.model_frame));
        v.frames[strip_fr].bbox = BBox {
            min: Vector3::new(0.0, 0.0, -0.2),
            max: Vector3::new(0.0, 0.0, 0.6),
        };

        let glass_f = v.add_frame("car01.WINDOW0", FrameKind::Visual, Some(v.model_frame));
        v.frames[glass_f].property = "[DEFORM GLASS]".to_string();
        v.frames[glass_f].mesh = Some(MeshObject {
            lods: vec![MeshLod {
                vertices: vec![Vector3::new(0.0, 1.0, 0.0)],
                bbox: BBox::default(),
                material_id: Some(7),
            }],
            bound_volume_updated: false,
        });
        let door_f = v.add_frame("car01.DOOR0", FrameKind::Visual, Some(v.model_frame));
        let mut door = DoorState::new(door_f);
        door.window = Some(glass_f);
        v.door_list.push(door);
        v.seats.push(VehicleSeat {
            door_index: Some(0),
            ..VehicleSeat::default()
        });

        assert!(v.init_rest());
        assert_eq!(v.steering_wheel, Some(sw));
        assert!(v.frames[smoke].deleted);
        assert!((v.smoke_pos.z - 1.5).abs() < 1e-4);
        assert_eq!(v.strips_l.len(), 1);
        assert_eq!(v.strips_l[0].kind, STRIPKIND_MIDDLE);
        assert_eq!(v.strips_l[0].number, 0);
        assert!((v.strips_l[0].length - 1.0).abs() < 1e-4);
        assert_eq!(v.strips_r.len(), 1);
        assert_eq!(v.strips_r[0].kind, STRIPKIND_FRONT);
        assert_eq!(v.strips_r[0].number, 3);
        assert_eq!(v.deform_zones.len(), 1);
        assert_eq!(v.door_list[0].window_zone, 0);
        assert_eq!(v.num_gears, 4);

        assert!(!v.get_init(None));
        let mut out = CarInit::default();
        assert!(v.get_init(Some(&mut out)));
        assert!((out.mass - 1400.0).abs() < 1e-4);
        assert_eq!(out.glass_texture, "2ft19r.bmp");
    }

    #[test]
    fn test_init_axis_middle_left_right_and_single_flags() {
        let mut v = make_four_wheel_vehicle();
        let m0 = v.add_frame("car01.AXIS00", FrameKind::Visual, Some(v.model_frame));
        v.frames[m0].property = "[10 20 30]".to_string();
        let l0 = v.add_frame("car01.AXISL0", FrameKind::Visual, Some(v.model_frame));
        v.frames[l0].property = "[5 0 0]".to_string();
        let r0a = v.add_frame("car01.AXISR0", FrameKind::Visual, Some(v.model_frame));
        v.frames[r0a].property = "[5 0 0]".to_string();
        let r0b = v.add_frame("car01.AXISR0", FrameKind::Visual, Some(v.model_frame));
        v.frames[r0b].property = "[12 0 0]".to_string();
        // Out-of-range axle index should be ignored.
        let _bad = v.add_frame("car01.AXISL9", FrameKind::Visual, Some(v.model_frame));

        v.init_axis();
        assert_eq!(v.middle_axles.len(), 1);
        assert!(v.middle_axles[0].single);
        assert!((v.middle_axles[0].pos.x - 0.1).abs() < 1e-5);
        assert!((v.middle_axles[0].pos.y - 0.2).abs() < 1e-5);
        assert!((v.middle_axles[0].pos.z - 0.3).abs() < 1e-5);

        assert_eq!(v.side_axles.len(), 3);
        let left_axles: Vec<&AxleState> = v.side_axles.iter().filter(|a| a.left).collect();
        let right_axles: Vec<&AxleState> = v.side_axles.iter().filter(|a| !a.left).collect();
        assert_eq!(left_axles.len(), 1);
        assert!(left_axles[0].single);
        assert_eq!(right_axles.len(), 2);
        assert!(right_axles.iter().all(|a| !a.single));
        // Right side x offset is negated.
        assert!(right_axles.iter().all(|a| a.pos.x < 0.0));
    }

    #[test]
    fn test_projectors_and_sector_lighting() {
        let mut v = make_four_wheel_vehicle();
        let lamp_f = v.add_frame("car01.LIGHTLI0", FrameKind::Dummy, Some(v.model_frame));
        v.frames[lamp_f].property = "[headlight.bmp]".to_string();
        let mut light_opt = None;
        let proj = v.create_light_projector(lamp_f, &mut light_opt);
        assert!(proj.is_some());
        assert!(light_opt.is_some());
        let p_id = proj.unwrap();
        let l_id = light_opt.unwrap();
        assert!(!v.frames[p_id].on);
        assert!(!v.frames[l_id].on);
        assert_eq!(
            v.frames[p_id].projector.as_ref().unwrap().mode,
            PROJECTOR_MODE_ADD_FADE
        );
        assert_eq!(
            v.frames[l_id].light.as_ref().unwrap().light_type,
            I3DLIGHT_SPOT
        );

        // Special projector with missing texture fails cleanly.
        let sp_f = v.add_frame("car01.PROJECTOR0", FrameKind::Dummy, Some(v.model_frame));
        v.frames[sp_f].property = "[t1.bmp,missing.bmp,t3.bmp]".to_string();
        v.missing_textures.insert("missing.bmp".to_string());
        let mut sp_light = None;
        assert!(v
            .create_special_light_projector(sp_f, &mut sp_light)
            .is_none());
        assert!(v.light_projectors.is_empty());

        // Special projector with 3 valid textures succeeds.
        v.frames[sp_f].property = "[t1.bmp,t2.bmp,t3.bmp]".to_string();
        let sp_proj = v.create_special_light_projector(sp_f, &mut sp_light);
        assert!(sp_proj.is_some());
        assert_eq!(v.light_projectors.len(), 1);
        let sp_l_id = sp_light.unwrap();

        v.lamps.push(VehicleLamp {
            frame: lamp_f,
            projector: Some(p_id),
            projector_light: Some(l_id),
            ..VehicleLamp::default()
        });
        v.v_light_sector.push(LightSector::new(10));
        v.v_light_sector.push(LightSector::new(20));

        v.add_projector_lights_to_sectors();
        assert_eq!(v.v_light_sector[0].lights, vec![l_id, sp_l_id]);
        assert_eq!(v.v_light_sector[1].lights, vec![l_id, sp_l_id]);

        v.delete_projector_lights_from_sectors();
        assert!(v.v_light_sector[0].lights.is_empty());
        assert!(v.v_light_sector[1].lights.is_empty());
        assert!(v.frames[l_id].parent.is_none());
        assert!(v.frames[sp_l_id].parent.is_none());
    }

    #[test]
    fn test_reset1_and_reset_with_repair() {
        let mut v = make_four_wheel_vehicle();
        assert!(v.init_rest());
        v.frames[v.model_frame].local_pos = Vector3::new(10.0, 2.0, -5.0);
        v.update_frame(v.model_frame);
        v.velocity = Vector3::new(0.0, 0.0, 5.0);
        v.wheels[0].flags |= WHEELF_DAMAGED | WHEELF_SKIDDING | WHEELF_DROPPED_OUT;
        v.motor_energy = 10.0;
        v.set_frame_on(v.wheels[0].frame, false);

        v.reset1();
        assert!((v.model_pos.x - 10.0).abs() < 1e-4);
        assert_eq!(v.wheels[0].flags & WHEELF_DAMAGED, 0);
        assert_eq!(v.wheels[0].flags & WHEELF_SKIDDING, 0);
        assert!(v.wake_request);
        assert!(v.dynamic_colls_on);

        v.reset(12.5, true);
        assert!(v.engine_on);
        assert!((v.speed - 12.5).abs() < 1e-4);
        assert!((v.motor_energy - v.motor_max_energy).abs() < 1e-4);
        assert_eq!(v.wheels[0].flags & WHEELF_DROPPED_OUT, 0);
        assert!(v.frames[v.wheels[0].frame].on);
        assert_eq!(v.puncture_timer, 30_000);

        v.reset(0.0, false);
        assert!(!v.engine_on);
        assert_eq!(v.speed, 0.0);
    }

    #[test]
    fn test_tyres_set_and_close() {
        let mut v = VehicleRuntime::new("car01");
        let input = vec![TyreDef {
            id: 5,
            name: "racing".to_string(),
            surfaces: Some(vec![TyreSurface {
                material: 2,
                curve: [SurfaceCurve::default(); 2],
            }]),
        }];
        assert!(v.set_tyres(&input));
        assert_eq!(v.v_tyre.len(), 2);
        assert_eq!(v.v_tyre[0].id, 0);
        assert_eq!(v.v_tyre[0].name, "user");
        assert!(v.v_tyre[0].surfaces.is_none());
        assert_eq!(v.v_tyre[1].id, 5);
        assert_eq!(v.v_tyre[1].surfaces.as_ref().unwrap().len(), 1);

        v.close_tyres();
        assert!(v.v_tyre.is_empty());
    }

    #[test]
    fn test_forces_collisions_and_rvel_mass_j() {
        let mut v = make_four_wheel_vehicle();
        assert!(v.init_rest());
        v.wake_up = Some(test_wake_cb);
        v.set_callback_wc(Some(test_wc_cb));
        v.update_important_variables();

        let wake_before = WAKE_CALLS.load(Ordering::SeqCst);
        v.external_force(
            Vector3::new(0.0, 0.0, 1400.0),
            Vector3::new(1.0, 0.0, 0.0),
            0,
            Vector3::new(1.0, 1.0, 1.0),
        );
        assert!((v.force_sum.z - 1400.0).abs() < 1e-4);
        assert!(v.torque_sum.magnitude() > 0.0);
        assert!(WAKE_CALLS.load(Ordering::SeqCst) > wake_before);

        let wc_before = WC_CALLS.load(Ordering::SeqCst);
        v.do_collision(
            Some(99),
            28_000.0,
            Vector3::new(0.5, 0.5, 2.0),
            Vector3::new(0.0, 0.0, -1.0),
            Vector3::new(0.0, 0.0, 1.0),
            0.0,
        );
        assert!(v.velocity.z < 0.0);
        assert_eq!(v.deform_events.len(), 1);
        assert!(WC_CALLS.load(Ordering::SeqCst) > wc_before);

        // Static collision against a wall in front (moving forward at +10 m/s, normal = +z -> -n = -z)
        v.velocity = Vector3::new(0.0, 0.0, 10.0);
        v.angular_velocity = Vector3::ZERO;
        v.do_collision_static(
            Vector3::new(0.0, 0.0, 2.0),
            Vector3::new(0.0, 0.0, 1.0),
            Vector3::ZERO,
        );
        assert!(v.velocity.z < 0.0);

        let info = v.get_rvel_mass_j(Vector3::new(0.0, 0.0, 2.0), Vector3::new(1.0, 0.0, 0.0));
        assert!((info.mass - v.mass).abs() < 1e-4);
        assert!((info.rvel.z - (2.0 - v.world_pos.z)).abs() < 1e-4);
    }

    #[test]
    fn test_get_max_moment_by_rot_forward_reverse_and_bounds() {
        let mut v = make_four_wheel_vehicle();
        assert!(v.init_rest());

        // Out of bounds
        assert!(v.get_max_moment_by_rot(100.0, 1, false).is_none());
        assert!(v.get_max_moment_by_rot(5000.0, 1, false).is_none());
        assert!(v.get_max_moment_by_rot(3000.0, 9, false).is_none());
        assert!(v.get_max_moment_by_rot(f32::NAN, 1, false).is_none());

        // Peak plateau at 3000 RPM in neutral (gear 0): exact moment_peak = 240.0
        let m0 = v.get_max_moment_by_rot(3000.0, 0, false).unwrap();
        assert!((m0 - 240.0).abs() < 1e-3);

        // With drag: adds ComputeMoment(rot, 0.0) = -braking
        let m0_drag = v.get_max_moment_by_rot(3000.0, 0, true).unwrap();
        assert!(m0_drag < m0);

        // Gear 1 (ratio 14.0) and reverse gear -1 (reverse_gear_ratio 14.0)
        let m1 = v.get_max_moment_by_rot(3000.0, 1, false).unwrap();
        let mr = v.get_max_moment_by_rot(3000.0, -1, false).unwrap();
        assert!((m1 - 240.0 * 14.0).abs() < 1e-2);
        assert!((mr - m1).abs() < 1e-2);
    }

    #[test]
    fn test_code_pos_decode_pos_and_index_dan_and_zone_lookup() {
        let mut v = VehicleRuntime::new("car01");
        v.vehicle_size_2 = Vector3::new(2.0, 2.0, 4.0);
        v.pivot_pos_2 = Vector3::new(1.0, 0.0, 2.0);

        let orig = Vector3::new(0.25, 1.1, -0.75);
        let packed = v.code_pos(32, orig);
        let unpacked = v.decode_pos(32, packed);
        assert!((unpacked.x - orig.x).abs() < 0.01);
        assert!((unpacked.y - orig.y).abs() < 0.01);
        assert!((unpacked.z - orig.z).abs() < 0.01);

        // Edge case: bits < 3 must not panic
        assert_eq!(v.code_pos(0, orig), 0);
        let _ = v.decode_pos(2, 0);

        // Deform zones & CodeIndexDan / DecodeIndexDan / CodeZonePos / FindZoneByPos
        let z0_f = v.add_frame("car01.FRONT_BUMPER", FrameKind::Visual, Some(v.model_frame));
        v.frames[z0_f].local_pos = Vector3::new(0.0, 0.4, 1.8);
        let z1_f = v.add_frame("car01.LEFT_DOOR", FrameKind::Visual, Some(v.model_frame));
        v.frames[z1_f].local_pos = Vector3::new(-0.9, 0.7, 0.0);
        v.deform_zones.push(DeformZone {
            frame: z0_f,
            zone_type: DEFZONE_BUMPER,
            flags: 0,
            ..DeformZone::default()
        });
        v.deform_zones.push(DeformZone {
            frame: z1_f,
            zone_type: DEFZONE_DOOR,
            flags: DEFZONEF_HIDDEN,
            ..DeformZone::default()
        });

        let hash0 = v.code_index_dan(0);
        let hash1 = v.code_index_dan(1);
        assert_ne!(hash0, hash1);
        assert_eq!(v.decode_index_dan(hash0), 0);
        assert_eq!(v.decode_index_dan(hash1), 1);
        assert_eq!(v.decode_index_dan(u32::MAX), -1);
        assert_eq!(v.code_index_dan(999), u32::MAX);

        let z0_code = v.code_zone_pos(24, 0);
        let z1_code = v.code_zone_pos(24, 1);
        assert_eq!(v.find_zone_by_pos(24, z0_code, 0, false), 0);
        assert_eq!(v.find_zone_by_pos(24, z1_code, DEFZONE_DOOR, false), 1);
        // Hidden zone skipped when visible_only = true
        assert_eq!(v.find_zone_by_pos(24, z1_code, DEFZONE_DOOR, true), -1);
    }

    #[test]
    fn test_doors_body_coll_clear_and_callbacks() {
        let mut v = VehicleRuntime::new("car01");
        let df = v.add_frame("car01.DOOR0", FrameKind::Visual, Some(v.model_frame));
        v.door_list.push(DoorState::new(df));
        v.seats.push(VehicleSeat {
            door_index: Some(0),
            ..VehicleSeat::default()
        });
        v.seats.push(VehicleSeat {
            door_index: None,
            ..VehicleSeat::default()
        });

        v.set_max_door_angle(0, 1.5);
        assert!((v.door_list[0].max_angle - 1.5).abs() < 1e-6);
        let old = v.set_speed_door_open(0, 2.2);
        assert!((old - 1.45).abs() < 1e-6);
        assert!((v.door_list[0].open_speed - 2.2).abs() < 1e-6);
        assert_eq!(v.set_speed_door_open(1, 3.0), 0.0);
        assert_eq!(v.set_speed_door_open(99, 3.0), 0.0);

        // ClearBodyCollAddTrack recursive zeroing
        let mut heads = vec![ColBodyHead {
            add_track: Vector3::new(1.0, 2.0, 3.0),
            emitors: vec![ColBodyEmitor {
                add_track: Vector3::new(4.0, 5.0, 6.0),
                ..ColBodyEmitor::default()
            }],
            children: vec![ColBodyHead {
                add_track: Vector3::new(7.0, 8.0, 9.0),
                ..ColBodyHead::default()
            }],
            ..ColBodyHead::default()
        }];
        VehicleRuntime::clear_body_coll_add_track(&mut heads);
        assert_eq!(heads[0].add_track, Vector3::ZERO);
        assert_eq!(heads[0].emitors[0].add_track, Vector3::ZERO);
        assert_eq!(heads[0].children[0].add_track, Vector3::ZERO);

        // Callbacks
        v.set_callback_aci(Some(test_aci_cb));
        v.set_callback_cc(Some(test_cc_cb));
        v.set_callback_cc1(Some(test_cc1_cb));
        v.set_callback_af(Some(test_af_cb));
        v.set_callback_wc(Some(test_wc_cb));
        v.set_callback_pd(Some(test_pd_cb));
        assert!(v.callback_aci.is_some());
        assert!(v.callback_cc.is_some());
        assert!(v.callback_cc1.is_some());
        assert!(v.callback_af.is_some());
        assert!(v.callback_wc.is_some());
        assert!(v.callback_pd.is_some());
    }

    #[test]
    fn test_save_and_load_vehicle_state_roundtrip_and_corruption_safety() {
        let mut v = make_four_wheel_vehicle();
        let zf = v.add_frame("car01.BODYZONE", FrameKind::Visual, Some(v.model_frame));
        v.frames[zf].property = "[DEFORM BODY]".to_string();
        v.frames[zf].mesh = Some(MeshObject {
            lods: vec![MeshLod {
                vertices: vec![Vector3::new(0.0, 0.0, 0.0), Vector3::new(1.0, 0.5, -0.5)],
                bbox: BBox::default(),
                material_id: None,
            }],
            bound_volume_updated: false,
        });
        let lf = v.add_frame("car01.LIGHTRE0", FrameKind::Dummy, Some(v.model_frame));
        v.frames[lf].local_pos = Vector3::new(-0.6, 0.7, -1.9);
        v.update_frame(lf);
        let df = v.add_frame("car01.DOOR0", FrameKind::Visual, Some(v.model_frame));
        v.door_list.push(DoorState::new(df));
        v.seats.push(VehicleSeat {
            mass: 75.0,
            unknown_1c: 13,
            door_index: Some(0),
            ..VehicleSeat::default()
        });
        assert!(v.init_rest());

        // Mutate state + deform vertex 1
        v.frames[v.model_frame].local_pos = Vector3::new(4.0, 1.0, 8.0);
        v.update_frame(v.model_frame);
        v.update_important_variables();
        v.velocity = Vector3::new(1.0, 0.0, 15.0);
        v.gear = 3;
        v.odometer = 1234.5;
        v.tank_fuel = 32.25;
        v.lamps[0].flags = LIGHTF_BROKEN;
        v.lamps[0].energy = 12.5;
        v.door_list[0].angle = 0.75;
        v.wheels[0].compression = 0.12;
        v.wheels[0].flags |= WHEELF_SKIDDING | WHEELF_PUNCTURED;
        v.deform_zones[0].mesh.lods[0].vertices[1] = Vector3::new(1.10, 0.46, -0.54);

        let expected_size = v.get_vehicle_state_size();
        assert_eq!(
            expected_size as usize,
            VEHICLE_STATE_HEADER_SIZE
                + VEHICLE_STATE_LAMP_SIZE
                + VEHICLE_STATE_ZONE_SIZE
                + 4 // 1 deformed vertex
                + VEHICLE_STATE_SEAT_SIZE
                + 4 * VEHICLE_STATE_WHEEL_SIZE
        );

        // Too-small buffer rejected
        let mut short_buf = vec![0u8; expected_size as usize - 1];
        assert!(!v.save_vehicle_state(&mut short_buf));

        let mut buf = vec![0u8; expected_size as usize];
        assert!(v.save_vehicle_state(&mut buf));

        // Load into fresh state
        v.gear = 1;
        v.odometer = 0.0;
        v.tank_fuel = 0.0;
        v.lamps[0].flags = 0;
        v.door_list[0].angle = 0.0;
        v.deform_zones[0].mesh.lods[0].vertices[1] = Vector3::new(1.0, 0.5, -0.5);

        assert!(v.load_vehicle_state(&buf));
        assert_eq!(v.gear, 3);
        assert!((v.odometer - 1234.5).abs() < 1e-3);
        assert!((v.tank_fuel - 32.25).abs() < 1e-3);
        assert_eq!(v.lamps[0].flags, LIGHTF_BROKEN);
        assert!((v.door_list[0].angle - 0.75).abs() < 1e-4);
        // WHEELF_SKIDDING cleared on save, WHEELF_PUNCTURED preserved
        assert_eq!(v.wheels[0].flags & WHEELF_SKIDDING, 0);
        assert_ne!(v.wheels[0].flags & WHEELF_PUNCTURED, 0);
        let dv = v.deform_zones[0].mesh.lods[0].vertices[1];
        assert!((dv.x - 1.10).abs() < 0.025);
        assert!((dv.y - 0.46).abs() < 0.025);
        assert!((dv.z - (-0.54)).abs() < 0.025);

        // Corrupt version or truncated buffer must leave state untouched
        let saved_odometer = v.odometer;
        let mut bad_ver = buf.clone();
        bad_ver[0..4].copy_from_slice(&99i32.to_le_bytes());
        assert!(!v.load_vehicle_state(&bad_ver));
        assert!(!v.load_vehicle_state(&buf[..VEHICLE_STATE_HEADER_SIZE + 2]));
        assert_eq!(v.odometer, saved_odometer);
    }

    #[test]
    fn test_load_vehicle_state_flips_upside_down_car() {
        let mut v = make_four_wheel_vehicle();
        assert!(v.init_rest());
        // Rotate 180 deg around Z -> model_up becomes (0, -1, 0)
        v.frames[v.model_frame].local_rot = Quat::from_axis_angle(Vector3::new(0.0, 0.0, 1.0), PI);
        v.update_frame(v.model_frame);
        v.update_important_variables();
        assert!(v.model_up.y < -0.9);

        let sz = v.get_vehicle_state_size() as usize;
        let mut buf = vec![0u8; sz];
        assert!(v.save_vehicle_state(&mut buf));
        assert!(v.load_vehicle_state(&buf));
        assert!(v.model_up.y > 0.9);
    }
}
