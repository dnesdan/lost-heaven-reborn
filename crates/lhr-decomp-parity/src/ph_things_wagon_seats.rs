#![forbid(unsafe_code)]
//! Port of `C_PhThing` (16 methods), `C_wagon` (12 methods), and `S_RailSeats`
//! (11 methods) from `Game.exe` (`mafia-re`).
//!
//! Reference sources:
//! - `game/actors/C_PhThings.cpp`, `game/actors/C_PhThings.h`
//! - `game/vehicles/C_wagon.cpp`, `game/vehicles/C_wagon.h`
//! - `game/vehicles/C_railway.cpp`, `game/vehicles/C_railway.h`

use std::f32::consts::{FRAC_PI_2, TAU};
use std::ops::{Add, AddAssign, Mul, MulAssign, Neg, Sub, SubAssign};

// ============================================================================
// Constants (exact Game.exe / mafia-re values)
// ============================================================================

/// Engine zero tolerance (`MRG_ZERO` in `ls3df.h`).
pub const MRG_ZERO: f32 = 1e-8;

/// Denominator clamp in `C_PhThing::CollisionCount` (`C_PhThings.cpp:860`).
const COLLISION_DENOM_MIN: f32 = 1e-6;

/// Actor type identifiers (`C_actor.h`).
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_DETECTOR: i32 = 5;
pub const ACTOR_ENTITY: i32 = 0x1b;
pub const ACTOR_WAGON: i32 = 0x1e;

/// Actor states (`C_actor.h`).
pub const ACTSTATE_ACTIVE: i32 = 0;
pub const ACTSTATE_INACTIVE: i32 = 1;
pub const ACTSTATE_NONE: i32 = 2;

/// Hit types (`C_actor.h`).
pub const HIT_SHOT: i32 = 0;
pub const HIT_STROKE: i32 = 1;
pub const HIT_EXPLOSION: i32 = 2;

/// Actor savegame version and header size (`S_actor_savegame`, 13 bytes).
pub const ACTOR_SAVEGAME_VERSION: u8 = 3;
pub const ACTOR_SAVEGAME_SIZE: usize = 13;

/// Collision flags and types (`g_colls.h`).
pub const DYNCOLL_OBB: u32 = 0x40;
pub const DYNCOLLF_UPPER: u32 = 0x2;
pub const DYNCOLLF_PHTHING: u32 = 0x800;
pub const DYNCOLLF_RAIL: u32 = 0x2000;
pub const COLLHF_DYNAMIC: u32 = 0x40;

/// Water death material (`g_material.h`).
pub const MAT_WATER_DEATH: u16 = 31;

/// Physical thing types (`C_PhThings.h`).
pub const PHTHING_WHEEL: i32 = 1;
pub const PHTHING_BOX: i32 = 2;

/// Box contact point count: 8 corners + 6 face centers (`C_PhThings.h`).
pub const PHTHING_BOX_POINTS: usize = 14;

/// Longest tick accepted by `C_PhThing::AI` and `Update`, in ms.
pub const PHTHING_MAX_TICK: u32 = 83;
/// Duration within 0.2 m before resting, in ms (`C_PhThings.cpp`).
pub const PHTHING_REST_STILL_TIME: u32 = 4000;
/// Duration an actor touched by a box stays in `surr_acts`, in ms.
pub const PHTHING_ACTOR_TIME: i32 = 1000;
/// Minimum interval before restarting a still-playing hit sound, in ms.
pub const PHTHING_HIT_SOUND_TIME: u32 = 150;

/// Defensive cap on physics substeps per `AI` call for pathological `max_step`.
const MAX_PHYSICS_SUBSTEPS: usize = 256;

/// Wagon path and savegame constants (`C_wagon.h`, `C_wagon.cpp`).
pub const WAGON_MAX_NODES: usize = 100;
pub const WAGON_STOP_TIME: u32 = 10000;
pub const WAGON_SAVEGAME_VERSION: u8 = 1;
pub const WAGON_SAVEGAME_SIZE: usize = 0x5f;
/// Defensive upper cap on node count read from a wagon savegame buffer.
pub const WAGON_MAX_SAVE_NODES: usize = 4096;

/// Web path node / connection flags (`pathweb.h`).
pub const WEBF_STOP: u16 = 0x8;
pub const WEBF_ONEWAY: u16 = 0x80;

/// Rail seat states (`C_railway.h`).
pub const RSEAT_FREE: u32 = 0;
pub const RSEAT_RESERVED: u32 = 1;
pub const RSEAT_TAKEN: u32 = 2;
pub const RSEAT_NONE: u32 = 0xffff;

/// Defensive allocation caps for `RailSeats`.
pub const MAX_RAIL_SEAT_ROWS: usize = 4096;
pub const MAX_SEATS_PER_ROW: u32 = 1024;

/// Opaque handle types for safe Rust world integration.
pub type ActorId = u32;
pub type FrameId = u32;
pub type SoundId = u32;
pub type CollId = u32;
pub type PassengerId = u64;

// ============================================================================
// Self-contained Math & Geometry Types (matching LS3DF / I3d_math.h)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Default)]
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
    pub const UNIT_X: Self = Self {
        x: 1.0,
        y: 0.0,
        z: 0.0,
    };
    pub const UNIT_Y: Self = Self {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };
    pub const UNIT_Z: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    };

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn zero(&mut self) {
        self.x = 0.0;
        self.y = 0.0;
        self.z = 0.0;
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    #[inline]
    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    #[inline]
    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    #[inline]
    pub fn magnitude(self) -> f32 {
        let sq = self.square();
        if !sq.is_finite() || sq < MRG_ZERO {
            0.0
        } else if (sq - 1.0).abs() < MRG_ZERO {
            1.0
        } else {
            sq.sqrt()
        }
    }

    #[inline]
    pub fn is_null(self) -> bool {
        let sq = self.square();
        !sq.is_finite() || sq < 1e-16
    }

    /// Exact `S_vector::Normalize` from `I3d_math.h` with NaN/Inf guard.
    #[inline]
    pub fn normalize(&mut self) {
        let sq = self.square();
        if !sq.is_finite() {
            *self = Self::UNIT_Y;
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

    #[inline]
    pub fn normalized(mut self) -> Self {
        self.normalize();
        self
    }

    #[inline]
    pub fn cross(self, rhs: Self) -> Self {
        Self {
            x: self.y * rhs.z - self.z * rhs.y,
            y: self.z * rhs.x - self.x * rhs.z,
            z: self.x * rhs.y - self.y * rhs.x,
        }
    }

    /// Component-wise product (`S_vector::operator*(const S_vector&)`).
    #[inline]
    pub fn mul_component(self, rhs: Self) -> Self {
        Self {
            x: self.x * rhs.x,
            y: self.y * rhs.y,
            z: self.z * rhs.z,
        }
    }

    /// Exact `S_vector::AngleTo` from `I3d_math.cpp`.
    #[inline]
    pub fn angle_to(self, rhs: Self) -> f32 {
        let denom = self.magnitude() * rhs.magnitude();
        if !denom.is_finite() || denom < MRG_ZERO {
            return 0.0;
        }
        let cos_val = (self.dot(rhs) / denom).clamp(-1.0, 1.0);
        if !cos_val.is_finite() {
            return 0.0;
        }
        cos_val.acos()
    }

    /// Row-vector affine product `v * m` (`S_vector::operator*(const S_matrix&)`).
    #[inline]
    pub fn mul_mat4(self, m: &Mat4) -> Self {
        Self {
            x: self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0] + m.m[3][0],
            y: self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1] + m.m[3][1],
            z: self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2] + m.m[3][2],
        }
    }

    /// Rotation-only row-vector product (`S_vector::RotateByMatrix`).
    #[inline]
    pub fn rotate_by_mat4(self, m: &Mat4) -> Self {
        Self {
            x: self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0],
            y: self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1],
            z: self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2],
        }
    }

    #[inline]
    pub fn distance_to_plane(self, plane: &Plane) -> f32 {
        self.dot(plane.normal) + plane.d
    }
}

impl Add for Vec3 {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl AddAssign for Vec3 {
    #[inline]
    fn add_assign(&mut self, rhs: Self) {
        self.x += rhs.x;
        self.y += rhs.y;
        self.z += rhs.z;
    }
}

impl Sub for Vec3 {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl SubAssign for Vec3 {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        self.x -= rhs.x;
        self.y -= rhs.y;
        self.z -= rhs.z;
    }
}

impl Neg for Vec3 {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: f32) -> Self {
        Self::new(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

impl MulAssign<f32> for Vec3 {
    #[inline]
    fn mul_assign(&mut self, rhs: f32) {
        self.x *= rhs;
        self.y *= rhs;
        self.z *= rhs;
    }
}

/// 4x4 row-major affine matrix (`S_matrix` in `I3d_math.h`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4 {
    pub m: [[f32; 4]; 4],
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mat4 {
    pub const IDENTITY: Self = Self {
        m: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };

    #[inline]
    pub fn row(&self, idx: usize) -> Vec3 {
        let r = idx.min(3);
        Vec3::new(self.m[r][0], self.m[r][1], self.m[r][2])
    }

    #[inline]
    pub fn set_row(&mut self, idx: usize, v: Vec3) {
        if idx < 4 {
            self.m[idx][0] = v.x;
            self.m[idx][1] = v.y;
            self.m[idx][2] = v.z;
        }
    }

    #[inline]
    pub fn zero_translation(&mut self) {
        self.m[3][0] = 0.0;
        self.m[3][1] = 0.0;
        self.m[3][2] = 0.0;
    }

    /// Affine matrix inverse (`S_matrix::Inverse` in `I3d_math.cpp`).
    pub fn invert(&mut self) -> bool {
        let mat = *self;
        let c00 = mat.m[1][1] * mat.m[2][2] - mat.m[2][1] * mat.m[1][2];
        let c10 = mat.m[2][2] * mat.m[1][0] - mat.m[2][0] * mat.m[1][2];
        let c20 = mat.m[2][1] * mat.m[1][0] - mat.m[1][1] * mat.m[2][0];
        let det = mat.m[0][0] * c00 - c10 * mat.m[0][1] + c20 * mat.m[0][2];
        if !det.is_finite() || det.abs() < MRG_ZERO {
            *self = Self::IDENTITY;
            return false;
        }
        let inv_det = 1.0 / det;
        self.m[0][0] = inv_det * c00;
        self.m[0][1] = -(mat.m[2][2] * mat.m[0][1] - mat.m[2][1] * mat.m[0][2]) * inv_det;
        self.m[0][2] = (mat.m[1][2] * mat.m[0][1] - mat.m[0][2] * mat.m[1][1]) * inv_det;
        self.m[0][3] = 0.0;

        self.m[1][0] = -inv_det * c10;
        self.m[1][1] = (mat.m[0][0] * mat.m[2][2] - mat.m[0][2] * mat.m[2][0]) * inv_det;
        self.m[1][2] = -(mat.m[0][0] * mat.m[1][2] - mat.m[0][2] * mat.m[1][0]) * inv_det;
        self.m[1][3] = 0.0;

        self.m[2][0] = inv_det * c20;
        self.m[2][1] = -(mat.m[2][1] * mat.m[0][0] - mat.m[2][0] * mat.m[0][1]) * inv_det;
        self.m[2][2] = (mat.m[1][1] * mat.m[0][0] - mat.m[1][0] * mat.m[0][1]) * inv_det;
        self.m[2][3] = 0.0;

        self.m[3][0] =
            -(mat.m[3][0] * self.m[0][0] + mat.m[3][1] * self.m[1][0] + mat.m[3][2] * self.m[2][0]);
        self.m[3][1] =
            -(mat.m[3][0] * self.m[0][1] + mat.m[3][1] * self.m[1][1] + mat.m[3][2] * self.m[2][1]);
        self.m[3][2] =
            -(mat.m[3][0] * self.m[0][2] + mat.m[3][1] * self.m[1][2] + mat.m[3][2] * self.m[2][2]);
        self.m[3][3] = 1.0;
        true
    }

    /// Affine matrix product (`S_matrix::Make` in `I3d_math.cpp`).
    pub fn mul_affine(&self, rhs: &Self) -> Self {
        let mut r = Self::IDENTITY;
        for i in 0..3 {
            for j in 0..3 {
                r.m[i][j] = self.m[i][0] * rhs.m[0][j]
                    + self.m[i][1] * rhs.m[1][j]
                    + self.m[i][2] * rhs.m[2][j];
            }
            r.m[i][3] = 0.0;
        }
        for j in 0..3 {
            r.m[3][j] = self.m[3][0] * rhs.m[0][j]
                + self.m[3][1] * rhs.m[1][j]
                + self.m[3][2] * rhs.m[2][j]
                + rhs.m[3][j];
        }
        r.m[3][3] = 1.0;
        r
    }

    /// Builds an affine matrix from position, forward (`dir`), and up (`dir_y`).
    pub fn from_pos_dir_up(pos: Vec3, dir: Vec3, up: Vec3) -> Self {
        let z = dir.normalized();
        let mut u = up - z * up.dot(z);
        if u.square() < MRG_ZERO {
            u = Vec3::UNIT_Z - z * z.z;
            if u.square() < MRG_ZERO {
                u = Vec3::UNIT_Y - z * z.y;
                if u.square() < MRG_ZERO {
                    u = Vec3::UNIT_Y;
                }
            }
        }
        let y = u.normalized();
        let x = y.cross(z).normalized();
        Self {
            m: [
                [x.x, x.y, x.z, 0.0],
                [y.x, y.y, y.z, 0.0],
                [z.x, z.y, z.z, 0.0],
                [pos.x, pos.y, pos.z, 1.0],
            ],
        }
    }

    /// Builds an affine matrix from position and forward direction (roll = 0).
    pub fn from_pos_dir(pos: Vec3, dir: Vec3) -> Self {
        Self::from_pos_dir_up(pos, dir, Vec3::UNIT_Y)
    }
}

/// Rotation quaternion (`S_quat` in `I3d_math.h`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub s: f32,
    pub v: Vec3,
}

impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat {
    pub const IDENTITY: Self = Self {
        s: 1.0,
        v: Vec3::ZERO,
    };

    /// Exact `S_quat::Make(axis, angle)` from `I3d_math.cpp`.
    pub fn make(axis: Vec3, angle: f32) -> Self {
        if !angle.is_finite() || !axis.is_finite() {
            return Self::IDENTITY;
        }
        let half = angle * 0.5;
        let mut s = half.cos();
        let mut v = axis * half.sin();
        let sq = v.x * v.x + v.y * v.y + v.z * v.z + s * s;
        if !sq.is_finite() || sq < MRG_ZERO {
            return Self::IDENTITY;
        }
        if (sq - 1.0).abs() >= MRG_ZERO {
            let inv = 1.0 / sq.sqrt();
            v *= inv;
            s *= inv;
        }
        Self { s, v }
    }

    /// Exact `S_quat::RotationMatrix` from `I3d_math.cpp`.
    pub fn rotation_matrix(self) -> Mat4 {
        if !self.s.is_finite() || self.s.abs() >= 1.0 {
            return Mat4::IDENTITY;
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
        Mat4 {
            m: [
                [1.0 - (yy + zz), xy - wz, xz + wy, 0.0],
                [xy + wz, 1.0 - (xx + zz), yz - wx, 0.0],
                [xz - wy, yz + wx, 1.0 - (xx + yy), 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }
}

impl Mul for Quat {
    type Output = Self;

    /// Exact `S_quat::operator*` from `I3d_math.h`.
    #[inline]
    fn mul(self, rhs: Self) -> Self {
        Self {
            s: self.s * rhs.s - self.v.dot(rhs.v),
            v: rhs.v * self.s + self.v * rhs.s + self.v.cross(rhs.v),
        }
    }
}

/// Plane equation `normal.dot(p) + d = 0` (`S_plane` in `I3d_math.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Plane {
    pub normal: Vec3,
    pub d: f32,
}

impl Plane {
    pub const fn new(normal: Vec3, d: f32) -> Self {
        Self { normal, d }
    }

    pub fn transform(&self, m: &Mat4) -> Self {
        let n = self.normal.rotate_by_mat4(m);
        let pt = (-self.normal * self.d).mul_mat4(m);
        Self {
            normal: n,
            d: -pt.dot(n),
        }
    }

    /// Line of intersection `(point, direction)` between two non-parallel planes.
    pub fn intersection_line(&self, other: &Self) -> Option<(Vec3, Vec3)> {
        let xdir = self.normal.cross(other.normal);
        let denom = xdir.square();
        if !denom.is_finite() || denom < MRG_ZERO {
            return None;
        }
        let xpt = (other.normal * self.d - self.normal * other.d).cross(xdir) * (-1.0 / denom);
        Some((xpt, xdir.normalized()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BBox {
    pub min: Vec3,
    pub max: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BSphere {
    pub pos: Vec3,
    pub radius: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BVolume {
    pub bbox: BBox,
    pub bsphere: BSphere,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DynamicCollObject {
    pub id: CollId,
    pub coll_type: u32,
    pub frame_id: Option<FrameId>,
    pub flags: u32,
    pub bsphere: BSphere,
    pub bbox: BBox,
    pub owner: Option<ActorId>,
    pub inserted: bool,
}

/// Collision hit header returned by line queries (`g_collision_header`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CollisionHeader {
    pub flags: u32,
    pub material: u16,
    pub owner: Option<ActorId>,
    pub owner_type: i32,
}

/// Result of a collision line test (`TestLineV`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LineHit {
    pub header: CollisionHeader,
    pub hit_pos: Vec3,
    pub normal: Vec3,
}

// ============================================================================
// Part 1: C_PhThing (16 Game.exe functions)
// ============================================================================

/// Surrounding actor tracked while a physical thing contacts it (`S_SURR_ACT`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurrAct {
    pub pos: Vec3,
    pub actor_id: ActorId,
    pub time: i32,
}

/// Box physics initialization parameters (`S_THING_BOX`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThingBoxParams {
    pub weight: f32,
    pub velocity: Vec3,
    pub friction: f32,
}

/// Wheel physics initialization parameters (`S_THING_WHEEL`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThingWheelParams {
    pub radius: f32,
    pub width: f32,
    pub weight: f32,
    pub velocity: Vec3,
    pub friction: f32,
    pub rolling_friction: f32,
}

/// Output of `C_PhThing::GetRVelMassJ` (`0x45fe90`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RVelMassJ {
    pub rel: Vec3,
    pub point_vel: Vec3,
    pub mass: f32,
    pub rot_response: Vec3,
}

/// Contact arguments for `C_PhThing::CollisionCount` (`0x45e510`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CollisionContact {
    pub normal: Vec3,
    pub point: Vec3,
    pub time: f32,
    pub index: u16,
    pub actor_id: Option<ActorId>,
}

/// Hit event parameters for `C_PhThing::Hit` (`0x45f760`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PhHitEvent {
    pub hit_type: i32,
    pub along: Vec3,
    pub point: Vec3,
    pub normal: Vec3,
    pub force: f32,
    pub actor_id: Option<ActorId>,
    pub flags: u32,
    pub frame_id: Option<FrameId>,
}

/// World/scene/collision/sound adapter for `PhThing`.
pub trait PhThingWorld {
    fn frame_matrix(&self, frame_id: FrameId) -> Mat4;
    fn frame_world_pos(&self, frame_id: FrameId) -> Vec3;
    fn frame_set_pos(&mut self, frame_id: FrameId, pos: Vec3);
    fn frame_set_dir1(&mut self, frame_id: FrameId, dir: Vec3, up: Vec3);
    fn frame_update(&mut self, frame_id: FrameId);
    fn set_frame_sector(&mut self, frame_id: FrameId);
    fn actor_world_pos(&self, actor_id: ActorId) -> Vec3;
    fn dyn_update(&mut self, coll: &DynamicCollObject);
    fn dyn_erase(&mut self, coll_id: CollId);
    fn test_line_v(
        &mut self,
        from: Vec3,
        dir: Vec3,
        exclude_coll: CollId,
        flags: u32,
    ) -> Option<LineHit>;
    fn num_materials(&self) -> usize;
    fn sound_is_playing(&self, sound_id: SoundId) -> bool;
    fn sound_set_on(&mut self, sound_id: SoundId, on: bool);
    fn sound_construct_hit(&mut self, sound_id: SoundId, material: u16, hit_sound: i32) -> bool;
    fn sound_set_volume(&mut self, sound_id: SoundId, volume: f32);
    fn sound_set_pos(&mut self, sound_id: SoundId, pos: Vec3);
    fn release_sound(&mut self, sound_id: SoundId);
}

/// Rigid-body box or wheel physical actor (`C_PhThing`, `game/actors/C_PhThings.cpp`).
#[derive(Debug, Clone)]
pub struct PhThing {
    // Base actor fields
    pub act_state: i32,
    pub act_state_changed: bool,
    pub net_direct: bool,
    pub game_done_called: bool,
    pub frame_id: Option<FrameId>,
    pub pos: Vec3,
    pub dir: Vec3,

    // C_PhThing fields
    pub thing_type: i32,
    pub test_all_points: bool,
    pub wake_resets_rest: bool,
    pub has_center_offset: bool,
    pub center_offset: Vec3,
    pub center: Vec3,
    pub rest_pos: Vec3,
    pub still_time: u32,
    pub dir_x: Vec3,
    pub dir_y: Vec3,
    pub coll: DynamicCollObject,
    pub contact_normal: Vec3,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
    pub rot_matrix: Mat4,
    pub inv_rot_matrix: Mat4,
    pub max_step: f32,
    pub weight: f32,
    pub inv_inertia: Vec3,
    pub velocity: Vec3,
    pub rot_velocity: Vec3,
    pub friction: f32,
    pub bounce: f32,
    pub contact_reach: f32,
    pub stiffness: f32,
    pub gravity_force: Vec3,
    pub gravity: f32,
    pub unknown_258: f32,
    pub width: f32,
    pub radius: f32,
    pub rolling_friction: f32,
    pub box_points: [Vec3; PHTHING_BOX_POINTS],
    pub contact_mask: u16,
    pub spring_force: f32,
    pub contact_pos: Vec3,
    pub contact_dist: f32,
    pub rest_time: f32,
    pub rest_limit: f32,
    pub time_scale: f32,
    pub sound: Option<SoundId>,
    pub hit_point: Vec3,
    pub hit_sound: i32,
    pub material: i32,
    pub contact_materials: [u16; PHTHING_BOX_POINTS],
    pub hit_index: u16,
    pub hit_impulse: f32,
    pub hit_sound_time: u32,
    pub hit_sound_restart: bool,
    pub surr_acts: Vec<SurrAct>,
}

impl Default for PhThing {
    fn default() -> Self {
        Self::new()
    }
}

impl PhThing {
    /// Constructor matching `C_PhThing::C_PhThing` (`0x459e90`).
    pub fn new() -> Self {
        Self {
            act_state: ACTSTATE_ACTIVE,
            act_state_changed: false,
            net_direct: false,
            game_done_called: false,
            frame_id: None,
            pos: Vec3::ZERO,
            dir: Vec3::UNIT_Z,
            thing_type: 0,
            test_all_points: false,
            wake_resets_rest: true,
            has_center_offset: false,
            center_offset: Vec3::ZERO,
            center: Vec3::ZERO,
            rest_pos: Vec3::ZERO,
            still_time: 0,
            dir_x: Vec3::UNIT_X,
            dir_y: Vec3::UNIT_Y,
            coll: DynamicCollObject {
                coll_type: DYNCOLL_OBB,
                flags: DYNCOLLF_PHTHING,
                ..DynamicCollObject::default()
            },
            contact_normal: Vec3::UNIT_Y,
            matrix: Mat4::IDENTITY,
            inv_matrix: Mat4::IDENTITY,
            rot_matrix: Mat4::IDENTITY,
            inv_rot_matrix: Mat4::IDENTITY,
            max_step: 0.028,
            weight: 1.0,
            inv_inertia: Vec3::new(1.0, 1.0, 1.0),
            velocity: Vec3::ZERO,
            rot_velocity: Vec3::ZERO,
            friction: 0.45,
            bounce: 1.01,
            contact_reach: 0.04,
            stiffness: 125.0,
            gravity_force: Vec3::new(0.0, -10.0, 0.0),
            gravity: 10.0,
            unknown_258: 4.0,
            width: 0.0,
            radius: 0.0,
            rolling_friction: 0.0,
            box_points: [Vec3::ZERO; PHTHING_BOX_POINTS],
            contact_mask: 0,
            spring_force: 0.0,
            contact_pos: Vec3::ZERO,
            contact_dist: 0.0,
            rest_time: 0.0,
            rest_limit: 0.6,
            time_scale: 1.0,
            sound: None,
            hit_point: Vec3::ZERO,
            hit_sound: -1,
            material: -1,
            contact_materials: [0; PHTHING_BOX_POINTS],
            hit_index: 0,
            hit_impulse: 0.0,
            hit_sound_time: 0,
            hit_sound_restart: true,
            surr_acts: Vec::new(),
        }
    }

    /// Sets the actor state (`C_actor::SetActState`): `ACTSTATE_NONE` is terminal.
    pub fn set_act_state(&mut self, state: i32) {
        if self.act_state == ACTSTATE_NONE || self.act_state == state {
            return;
        }
        self.act_state = state;
        self.act_state_changed = true;
    }

    /// Helper matching `C_PhThing::InitBox` (`0x45ee90`) for setting up box bodies.
    pub fn init_box(&mut self, params: ThingBoxParams, bb: BBox) {
        self.weight = params.weight;
        self.friction = params.friction;
        self.velocity = params.velocity;
        if self.velocity.square() < 0.00001 {
            self.set_act_state(ACTSTATE_INACTIVE);
        }
        let sx = (bb.max.x - bb.min.x).max(0.0);
        let sy = (bb.max.y - bb.min.y).max(0.0);
        let sz = (bb.max.z - bb.min.z).max(0.0);
        self.has_center_offset = true;
        self.center_offset = Vec3::new(
            sx * 0.5 + bb.min.x,
            sy * 0.5 + bb.min.y,
            sz * 0.5 + bb.min.z,
        );
        let a = sx + 0.05;
        let b = sy + 0.05;
        let c = sz + 0.05;
        let w = if self.weight.is_finite() && self.weight.abs() > MRG_ZERO {
            self.weight
        } else {
            1.0
        };
        let cubic = !(a / b > 2.0
            || a / b < 0.5
            || a / c > 2.0
            || a / c < 0.5
            || c / b > 2.0
            || c / b < 0.5);
        if cubic {
            let avg = (c + b + a) / 3.0;
            let k = 1.0 / (avg * avg * w / 3.0);
            self.inv_inertia = Vec3::new(k, k, k);
        } else if a > b && a > c {
            let aa = a * a;
            let k = 1.0 / (aa * w / 3.0);
            let denom = if b > c { b * b } else { c * c };
            self.inv_inertia = Vec3::new(k * (aa / denom), k, k);
        } else if b > c && b >= a {
            let bb2 = b * b;
            let k = 1.0 / (bb2 * w / 3.0);
            let denom = if a > c { a * a } else { c * c };
            self.inv_inertia = Vec3::new(k, k * (bb2 / denom), k);
        } else {
            let cc = c * c;
            let k = 1.0 / (cc * w / 3.0);
            let denom = if b > a { b * b } else { a * a };
            self.inv_inertia = Vec3::new(k, k, k * (cc / denom));
        }
        let mx = sx * 0.5 + bb.min.x;
        let my = sy * 0.5 + bb.min.y;
        let mz = sz * 0.5 + bb.min.z;
        self.box_points = [
            bb.min,
            Vec3::new(bb.min.x, bb.min.y, bb.max.z),
            Vec3::new(bb.max.x, bb.min.y, bb.max.z),
            Vec3::new(bb.max.x, bb.min.y, bb.min.z),
            bb.max,
            Vec3::new(bb.min.x, bb.max.y, bb.min.z),
            Vec3::new(bb.min.x, bb.max.y, bb.max.z),
            Vec3::new(bb.max.x, bb.max.y, bb.min.z),
            Vec3::new(mx, my, bb.min.z),
            Vec3::new(mx, my, bb.max.z),
            Vec3::new(mx, bb.min.y, mz),
            Vec3::new(mx, bb.max.y, mz),
            Vec3::new(bb.min.x, my, mz),
            Vec3::new(bb.max.x, my, mz),
        ];
        self.gravity_force = Vec3::new(0.0, -1.0, 0.0) * (self.weight * self.gravity);
        self.bounce = 1.01;
        self.contact_reach = 0.04;
        self.thing_type = PHTHING_BOX;
        self.stiffness = self.gravity * self.weight * 12.5;
        self.unknown_258 = self.weight * 4.0;
    }

    /// Helper matching `C_PhThing::InitWheel` (`0x45ed30`) for setting up wheels.
    pub fn init_wheel(&mut self, params: ThingWheelParams) {
        self.weight = params.weight;
        self.radius = params.radius;
        self.width = params.width;
        let denom = self.radius * self.radius * self.weight * 0.5;
        let k = if denom.is_finite() && denom.abs() > MRG_ZERO {
            1.0 / denom
        } else {
            1.0
        };
        self.inv_inertia = Vec3::new(k, k, k);
        self.velocity = params.velocity;
        if self.velocity.square() < 1e-5 {
            self.set_act_state(ACTSTATE_INACTIVE);
        }
        self.friction = params.friction;
        self.gravity_force = Vec3::new(0.0, -1.0, 0.0) * (self.weight * self.gravity);
        self.rolling_friction = params.rolling_friction;
        self.contact_reach = 0.03;
        self.bounce = 1.05;
        self.thing_type = PHTHING_WHEEL;
        self.stiffness = self.gravity * self.weight * 37.03704;
    }

    /// Destructor (`C_PhThing::~C_PhThing`, `0x459f90`).
    /// Releases owned tracking buffers and resets lifecycle links.
    pub fn destroy(&mut self) {
        self.surr_acts.clear();
        self.sound = None;
        self.coll.inserted = false;
        self.contact_mask = 0;
        self.hit_impulse = 0.0;
    }

    /// Runs a 1 ms step while at rest to detect touching actors (`C_PhThing::FindActors`, `0x45a560`).
    pub fn find_actors<W: PhThingWorld>(&mut self, world: &mut W) {
        if self.velocity.square() < 0.01 {
            if !self.net_direct {
                self.rest_time = 0.0;
                self.still_time = 0;
                self.ai(1, world);
                self.update(1, world);
            }
            if !self.surr_acts.is_empty() {
                self.rest_time = self.rest_limit + 1.0;
                self.still_time = PHTHING_REST_STILL_TIME + 1;
                self.wake_resets_rest = false;
                self.set_act_state(ACTSTATE_ACTIVE);
            } else {
                self.set_act_state(ACTSTATE_INACTIVE);
            }
        }
    }

    /// Mission teardown (`C_PhThing::GameDone`, `0x45a630`).
    pub fn game_done<W: PhThingWorld>(&mut self, world: &mut W) {
        self.game_done_called = true;
        if let Some(snd) = self.sound.take() {
            world.release_sound(snd);
        }
        world.dyn_erase(self.coll.id);
        self.coll.inserted = false;
        self.surr_acts.clear();
    }

    /// Steps physics by `time` ms in substeps of at most `max_step` (`C_PhThing::AI`, `0x45a690`).
    pub fn ai<W: PhThingWorld>(&mut self, mut time: u32, world: &mut W) {
        if self.rest_time > self.rest_limit {
            return;
        }
        if self.still_time > PHTHING_REST_STILL_TIME {
            return;
        }
        self.time_scale = 1.0;
        if time > PHTHING_MAX_TICK {
            self.time_scale = PHTHING_MAX_TICK as f32 / time as f32;
            time = PHTHING_MAX_TICK;
        } else if time < 1 {
            return;
        }
        let t = time as f32 * 0.001;
        if self.max_step.is_finite() && self.max_step > MRG_ZERO && t > self.max_step {
            let n = ((t / self.max_step) as usize)
                .saturating_add(1)
                .clamp(1, MAX_PHYSICS_SUBSTEPS);
            let dt = t / n as f32;
            for _ in 0..n {
                if self.thing_type == PHTHING_WHEEL {
                    self.move_wheel(dt, world);
                } else {
                    self.move_box(dt, world);
                }
            }
        } else if self.thing_type == PHTHING_WHEEL {
            self.move_wheel(t, world);
        } else {
            self.move_box(t, world);
        }
    }

    /// Post-physics update: rest timers, surrounding actors, frame/collision sync, hit sound
    /// (`C_PhThing::Update`, `0x45a7a0`).
    pub fn update<W: PhThingWorld>(&mut self, mut time: u32, world: &mut W) {
        if time > PHTHING_MAX_TICK {
            time = PHTHING_MAX_TICK;
        } else if time < 1 {
            return;
        }
        let dt = time as f32 * 0.001;
        if !self.net_direct {
            if self.velocity.magnitude() < 0.3 && self.rot_velocity.magnitude() < 0.1 {
                self.rest_time += dt;
            } else {
                self.rest_time = 0.0;
            }
            if (self.pos - self.rest_pos).square() < 0.04 {
                self.still_time = self.still_time.saturating_add(time);
            } else {
                self.still_time = 0;
                self.rest_pos = self.pos;
            }
            if self.rest_time <= self.rest_limit && self.still_time <= PHTHING_REST_STILL_TIME {
                let mut i = self.surr_acts.len();
                while i > 0 {
                    i -= 1;
                    self.surr_acts[i].time = self.surr_acts[i].time.saturating_sub(time as i32);
                    if self.surr_acts[i].time < 0 {
                        self.surr_acts.remove(i);
                    }
                }
            } else if !self.surr_acts.is_empty() {
                let mut i = self.surr_acts.len();
                while i > 0 {
                    i -= 1;
                    let cur_pos = world.actor_world_pos(self.surr_acts[i].actor_id);
                    let d = self.surr_acts[i].pos - cur_pos;
                    if d.square() > 1.6e-5 {
                        self.surr_acts[i].pos = cur_pos;
                        self.rest_time = 0.0;
                        self.still_time = 0;
                        break;
                    }
                }
            } else {
                self.set_act_state(ACTSTATE_INACTIVE);
            }
            if self.velocity.y < -85.0 {
                self.set_act_state(ACTSTATE_NONE);
            }
        }
        if let Some(fid) = self.frame_id {
            world.frame_update(fid);
            world.set_frame_sector(fid);
        }
        self.update_important_variables(world);
        self.coll.bsphere.pos = self.pos;
        world.dyn_update(&self.coll);
        if let Some(snd) = self.sound {
            if self.hit_sound >= 0 {
                self.hit_sound_time = self.hit_sound_time.saturating_add(time);
                let playing = world.sound_is_playing(snd);
                let lo = self.weight * 0.4;
                let hi = self.weight * 5.6;
                let mat = self
                    .contact_materials
                    .get(self.hit_index as usize)
                    .copied()
                    .unwrap_or(0);
                let num_mats = world.num_materials();
                if !(playing && self.hit_sound_time <= PHTHING_HIT_SOUND_TIME)
                    && self.hit_impulse > lo
                    && mat > 0
                    && (mat as usize) < num_mats
                    && (self.hit_sound_restart || !world.sound_is_playing(snd))
                {
                    world.sound_set_on(snd, false);
                    if world.sound_construct_hit(snd, mat, self.hit_sound) {
                        world.sound_set_on(snd, true);
                        let volume = if self.hit_impulse > hi {
                            1.0
                        } else {
                            let span = hi - lo;
                            if span.is_finite() && span.abs() > MRG_ZERO {
                                ((self.hit_impulse - lo) / span * 0.8 + 0.19).clamp(0.0, 1.0)
                            } else {
                                1.0
                            }
                        };
                        world.sound_set_volume(snd, volume);
                        world.sound_set_pos(snd, self.hit_point);
                    }
                    self.hit_sound_time = 0;
                }
            }
        }
        self.hit_impulse = 0.0;
        self.hit_index = 0;
    }

    /// Resets rest counters on wake unless suppressed by `FindActors`
    /// (`C_PhThing::ChangeState`, `0x45adc0`).
    pub fn change_state(&mut self) {
        if self.act_state == ACTSTATE_ACTIVE {
            if self.wake_resets_rest {
                self.rest_time = 0.0;
                self.still_time = 0;
            }
            self.wake_resets_rest = true;
        }
    }

    /// Wheel physics substep (`C_PhThing::MoveWheel`, helper invoked by `AI`).
    pub fn move_wheel<W: PhThingWorld>(&mut self, time: f32, world: &mut W) {
        if !time.is_finite()
            || !self.weight.is_finite()
            || self.weight.abs() < MRG_ZERO
            || !self.radius.is_finite()
            || self.radius.abs() < MRG_ZERO
        {
            return;
        }
        let mut torque = Vec3::ZERO;
        let mut force = Vec3::ZERO;
        let speed = self.velocity.magnitude();
        if self.spring_force > 0.0 {
            let mut drag = (-self.velocity).normalized();
            if speed < 1.0 {
                drag *= speed;
            }
            drag *= (self.rolling_friction / self.radius) * (self.weight * self.gravity);
            force = drag;
            let lever = self.contact_normal * -self.radius;
            torque = drag.cross((self.pos + lever) - self.pos);

            let v = self.velocity - self.rot_velocity.cross(lever);
            let n = v.normalized();
            let mut side = n * (-self.friction * self.weight * self.gravity);
            let s = v.angle_to(Vec3::UNIT_Y).sin();
            if s < 1.0 {
                side *= s;
            }
            let vmag = v.magnitude();
            if vmag < 1.0 {
                side *= vmag;
            }
            force += side;
            torque += side.cross(lever);

            let spring = self.contact_normal * self.spring_force;
            force += spring;
            torque += spring.cross(self.contact_pos - self.pos);
        }
        self.velocity += (force + self.gravity_force) * (time / self.weight);
        let step = self.velocity * time;
        let w = torque
            .mul_mat4(&self.inv_rot_matrix)
            .mul_component(self.inv_inertia)
            .mul_mat4(&self.rot_matrix)
            * time;
        self.rot_velocity += w;

        let old_pos = self.pos;
        let old_dir = self.dir;
        let old_dir_y = self.dir_y;
        let old_dir_x = self.dir_x;
        self.move_count(time, step, world);

        let wm = self
            .frame_id
            .map(|fid| world.frame_matrix(fid))
            .unwrap_or(self.matrix);
        let mut inv = wm;
        inv.invert();

        self.spring_force = 0.0;
        self.contact_dist = self.contact_reach;
        let mut len = step.magnitude();
        len *= step.angle_to(Vec3::new(0.0, -1.0, 0.0)).cos();
        let reach = self.radius + self.radius + self.contact_reach + len;
        let down = Vec3::new(0.0, -1.0, 0.0) * reach;
        let from = old_pos;
        let mut hitpos = Vec3::ZERO;
        let mut car = false;
        if let Some(hit) = world.test_line_v(from, down, self.coll.id, DYNCOLLF_UPPER) {
            let mut normal = hit.normal;
            hitpos = hit.hit_pos;
            let filtered = self.collision_filter(&hit.header, &mut hitpos, &mut normal, &mut car);
            self.contact_normal = normal;
            if let Some(col) = filtered {
                self.contact_materials[0] = col.material;
                if self.contact_normal.angle_to(Vec3::UNIT_Y) > 0.35 {
                    let back = -self.contact_normal;
                    len = step.magnitude() * step.angle_to(back).cos();
                    let down2 = back * (self.contact_reach + self.radius + len);
                    if let Some(hit2) = world.test_line_v(from, down2, self.coll.id, DYNCOLLF_UPPER)
                    {
                        let mut normal2 = hit2.normal;
                        hitpos = hit2.hit_pos;
                        let filtered2 = self.collision_filter(
                            &hit2.header,
                            &mut hitpos,
                            &mut normal2,
                            &mut car,
                        );
                        self.contact_normal = normal2;
                        if filtered2.is_some() {
                            self.contact_dist =
                                (hitpos - old_pos).magnitude() - (len + self.radius);
                        }
                    }
                } else {
                    self.contact_dist = (hitpos - old_pos).magnitude() - (len + self.radius);
                }
            }
        }
        if self.contact_dist < self.contact_reach {
            let wheel_plane = Plane::new(Vec3::UNIT_X, 0.0).transform(&wm);
            let ground_plane = Plane::new(self.contact_normal, -hitpos.dot(self.contact_normal));
            self.contact_pos = self.compute_wheel_contact_pos(&wheel_plane, &ground_plane);
            let c2 = self.contact_pos + self.contact_normal * -self.contact_reach;
            self.contact_dist = c2.distance_to_plane(&ground_plane).max(0.0);
            self.spring_force = (self.contact_reach - self.contact_dist) * self.stiffness;
        }
        if self.contact_dist < 0.0001 && self.contact_normal.dot(self.velocity) < 0.0 {
            self.contact_pos = self.contact_pos.mul_mat4(&inv).mul_mat4(&self.matrix);
            self.dir = old_dir;
            self.dir_y = old_dir_y;
            self.dir_x = old_dir_x;
            self.pos = old_pos;
            if let Some(fid) = self.frame_id {
                world.frame_set_pos(fid, self.pos);
                world.frame_set_dir1(fid, self.dir, self.dir_y);
            }
            let contact = CollisionContact {
                normal: self.contact_normal,
                point: self.contact_pos,
                time,
                index: 0,
                actor_id: None,
            };
            let (mut v, mut rv) = (self.velocity, self.rot_velocity);
            self.collision_count(&mut v, &mut rv, contact);
            self.velocity = v;
            self.rot_velocity = rv;
            self.move_count(time, self.velocity * time, world);
        } else {
            let l2 = step.magnitude();
            let ahead = step.normalized() * (l2 + self.radius);
            let mut p3 = self.pos;
            if let Some(hit) = world.test_line_v(from, ahead, self.coll.id, DYNCOLLF_UPPER) {
                let mut normal = hit.normal;
                hitpos = hit.hit_pos;
                let filtered =
                    self.collision_filter(&hit.header, &mut hitpos, &mut normal, &mut car);
                self.contact_normal = normal;
                if let Some(col) = filtered {
                    self.contact_materials[0] = col.material;
                    let wheel_plane = Plane::new(Vec3::UNIT_X, 0.0).transform(&wm);
                    let ground_plane =
                        Plane::new(self.contact_normal, -hitpos.dot(self.contact_normal));
                    p3 = self.compute_wheel_contact_pos(&wheel_plane, &ground_plane);
                    let c2 = p3 + self.contact_normal * -self.contact_reach;
                    self.contact_dist = c2.distance_to_plane(&ground_plane);
                }
            }
            if self.contact_dist < 0.0001 && self.contact_normal.dot(self.velocity) < 0.0 {
                self.contact_pos = self.contact_pos.mul_mat4(&inv).mul_mat4(&self.matrix);
                p3 = p3.mul_mat4(&inv).mul_mat4(&self.matrix);
                self.dir = old_dir;
                self.dir_y = old_dir_y;
                self.dir_x = old_dir_x;
                self.pos = old_pos;
                if let Some(fid) = self.frame_id {
                    world.frame_set_pos(fid, self.pos);
                    world.frame_set_dir1(fid, self.dir, self.dir_y);
                }
                let contact = CollisionContact {
                    normal: self.contact_normal,
                    point: p3,
                    time,
                    index: 0,
                    actor_id: None,
                };
                let (mut v, mut rv) = (self.velocity, self.rot_velocity);
                self.collision_count(&mut v, &mut rv, contact);
                self.velocity = v;
                self.rot_velocity = rv;
                self.move_count(time, self.velocity * time, world);
            }
        }
        self.matrix = self
            .frame_id
            .map(|fid| world.frame_matrix(fid))
            .unwrap_or(self.matrix);
        self.inv_matrix = self.matrix;
        self.inv_matrix.invert();
        self.rot_matrix = self.matrix;
        self.rot_matrix.zero_translation();
        self.inv_rot_matrix = self.inv_matrix;
        self.inv_rot_matrix.zero_translation();
        self.center = self.pos;
    }

    fn compute_wheel_contact_pos(&self, wheel_plane: &Plane, ground_plane: &Plane) -> Vec3 {
        let mut half = self.width * 0.5;
        if self.contact_normal.dot(self.dir_x) > 0.0 {
            half = -half;
        }
        if let Some((xpt, xdir)) = wheel_plane.intersection_line(ground_plane) {
            let rel = self.pos - xpt;
            let binormal = xdir.cross(rel);
            let radial = binormal.cross(xdir);
            let rim = (-radial).normalized() * self.radius + self.pos;
            self.dir_x * half + rim
        } else {
            self.dir_x * half + self.pos
        }
    }

    /// Box physics substep (`C_PhThing::MoveBox`, `0x45d210`).
    pub fn move_box<W: PhThingWorld>(&mut self, time: f32, world: &mut W) {
        if !time.is_finite() || !self.weight.is_finite() || self.weight.abs() < MRG_ZERO {
            return;
        }
        let t = time / self.weight;
        self.test_all_points = !self.test_all_points;
        self.velocity += self.gravity_force * t;

        let old_pos = self.pos;
        let old_dir = self.dir;
        let old_dir_y = self.dir_y;
        let old_dir_x = self.dir_x;
        let old_center = self.center;
        let mv = self.velocity * time;
        self.move_count(time, mv, world);

        let mut wm = self
            .frame_id
            .map(|fid| world.frame_matrix(fid))
            .unwrap_or(self.matrix);
        self.center = if self.has_center_offset {
            self.center_offset.mul_mat4(&wm)
        } else {
            self.pos
        };

        let mut push = Vec3::ZERO;
        let mut hit_acts: [Option<ActorId>; PHTHING_BOX_POINTS] = [None; PHTHING_BOX_POINTS];
        let mut world_pts = [Vec3::ZERO; PHTHING_BOX_POINTS];
        let mut normals = [Vec3::ZERO; PHTHING_BOX_POINTS];
        let mut hit_pos = [Vec3::ZERO; PHTHING_BOX_POINTS];

        if self.velocity.square() < 1.0 {
            self.test_all_points = true;
        }

        self.contact_mask = 0;
        let mut found = false;
        for i in (0..PHTHING_BOX_POINTS).rev() {
            world_pts[i] = self.box_points[i].mul_mat4(&wm);
            let mut v = world_pts[i] - old_center;
            if !(v.dot(self.velocity) > 0.0 || self.test_all_points) {
                continue;
            }
            let n = v.normalized();
            v += n * 0.3;
            let Some(hit) = world.test_line_v(old_center, v, self.coll.id, DYNCOLLF_UPPER) else {
                continue;
            };
            hit_pos[i] = hit.hit_pos;
            let mut normal = hit.normal;
            let mut car = false;
            let filtered =
                self.collision_filter(&hit.header, &mut hit_pos[i], &mut normal, &mut car);
            self.contact_normal = normal;
            let Some(col) = filtered else {
                continue;
            };
            if (col.flags & COLLHF_DYNAMIC) != 0 {
                hit_acts[i] = col.owner;
            }
            if car {
                hit_acts[i] = None;
            }
            self.contact_materials[i] = col.material;
            self.contact_dist =
                world_pts[i].dot(self.contact_normal) - hit_pos[i].dot(self.contact_normal);
            if self.contact_dist <= 0.0 {
                normals[i] = self.contact_normal;
                found = true;
                self.contact_mask |= 1u16 << i;
            }
        }

        if found {
            if self.velocity.square() > 0.6 {
                found = false;
            }
            let mut count = 0.0f32;
            for i in (0..PHTHING_BOX_POINTS).rev() {
                if (self.contact_mask & (1u16 << i)) == 0 {
                    continue;
                }
                let r = world_pts[i] - self.center;
                let rel = self.velocity - self.rot_velocity.cross(r);
                if rel.dot(normals[i]) < 0.0 {
                    if !found {
                        self.pos = old_pos;
                        self.dir_y = old_dir_y;
                        self.dir = old_dir;
                        self.dir_x = old_dir_x;
                        found = true;
                    }
                    let contact = CollisionContact {
                        normal: normals[i],
                        point: world_pts[i],
                        time,
                        index: i as u16,
                        actor_id: hit_acts[i],
                    };
                    let (mut v, mut rv) = (self.velocity, self.rot_velocity);
                    self.collision_count(&mut v, &mut rv, contact);
                    self.velocity = v;
                    self.rot_velocity = rv;
                    count += 1.0;
                }
                if let Some(a) = hit_acts[i] {
                    let mut existing = false;
                    for s in self.surr_acts.iter_mut().rev() {
                        if s.actor_id == a {
                            s.time = PHTHING_ACTOR_TIME;
                            existing = true;
                            break;
                        }
                    }
                    if !existing {
                        self.surr_acts.push(SurrAct {
                            pos: world.actor_world_pos(a),
                            actor_id: a,
                            time: PHTHING_ACTOR_TIME,
                        });
                    }
                }
            }
            if count > 0.5 {
                self.move_count(time, self.velocity * time, world);
            }
            wm = self
                .frame_id
                .map(|fid| world.frame_matrix(fid))
                .unwrap_or(self.matrix);
            for i in (0..PHTHING_BOX_POINTS).rev() {
                if (self.contact_mask & (1u16 << i)) == 0 {
                    continue;
                }
                world_pts[i] = self.box_points[i].mul_mat4(&wm);
                self.contact_dist = normals[i].dot(world_pts[i]) - normals[i].dot(hit_pos[i]);
                if self.contact_dist <= 0.0 {
                    let d = -self.contact_dist;
                    let p = normals[i] * d;
                    if hit_acts[i].is_none() && p.square() > push.square() {
                        push = p;
                    }
                }
            }
        }

        self.pos += push;
        if let Some(fid) = self.frame_id {
            world.frame_set_pos(fid, self.pos);
            world.frame_update(fid);
            self.matrix = world.frame_matrix(fid);
        }
        self.inv_matrix = self.matrix;
        self.inv_matrix.invert();
        self.rot_matrix = self.matrix;
        self.rot_matrix.zero_translation();
        self.inv_rot_matrix = self.inv_matrix;
        self.inv_rot_matrix.zero_translation();
        self.center = if self.has_center_offset {
            self.center_offset.mul_mat4(&self.matrix)
        } else {
            self.pos
        };
    }

    /// Rotates orientation by `rot_velocity * time` about local axes and translates by `mv`
    /// (`C_PhThing::MoveCount`, `0x45ddb0`).
    pub fn move_count<W: PhThingWorld>(&mut self, time: f32, mv: Vec3, world: &mut W) {
        if !time.is_finite() || !mv.is_finite() {
            return;
        }
        let mut m = self.inv_matrix;
        m.zero_translation();
        let w = (self.rot_velocity * time).mul_mat4(&m);
        let qx = Quat::make(self.dir_x, w.x);
        let qy = Quat::make(self.dir_y, w.y);
        let qz = Quat::make(self.dir, w.z);
        let acc = qx * qy * qz;
        let rm = acc.rotation_matrix();
        self.dir = self.dir.mul_mat4(&rm);
        self.dir_y = self.dir_y.mul_mat4(&rm);
        if self.has_center_offset {
            let mut m1 = Mat4::IDENTITY;
            m1.set_row(3, -self.center);
            let mut m2 = Mat4::IDENTITY;
            m2.set_row(3, self.center);
            let rm_about = m1.mul_affine(&rm).mul_affine(&m2);
            self.pos = self.pos.mul_mat4(&rm_about);
        }
        self.dir_x = self.dir_y.cross(self.dir);
        self.dir_y = self.dir.cross(self.dir_x);
        self.dir_x.normalize();
        self.dir_y.normalize();
        self.dir.normalize();
        self.pos += mv;
        if let Some(fid) = self.frame_id {
            world.frame_set_pos(fid, self.pos);
            world.frame_set_dir1(fid, self.dir, self.dir_y);
        }
    }

    /// Contact impulse and sliding friction response (`C_PhThing::CollisionCount`, `0x45e510`).
    pub fn collision_count(
        &mut self,
        vel: &mut Vec3,
        rot_vel: &mut Vec3,
        contact: CollisionContact,
    ) {
        if !self.weight.is_finite() || self.weight.abs() < MRG_ZERO {
            return;
        }
        let inv_w = 1.0 / self.weight;
        let r = contact.point - self.center;
        let rel = self.velocity - self.rot_velocity.cross(r);
        let a_norm = r
            .cross(contact.normal)
            .mul_mat4(&self.inv_rot_matrix)
            .mul_component(self.inv_inertia)
            .mul_mat4(&self.rot_matrix);
        let vn = rel.dot(contact.normal);
        if vn < 0.0 {
            let e = (-self.bounce) * vn;
            let mut d = a_norm.cross(r).dot(contact.normal) + inv_w;
            if !d.is_finite() || d.abs() < COLLISION_DENOM_MIN {
                d = COLLISION_DENOM_MIN;
            }
            let j = e / d;
            let imp = contact.normal * j;
            *vel += imp * inv_w;
            let a_imp = r
                .cross(imp)
                .mul_mat4(&self.inv_rot_matrix)
                .mul_component(self.inv_inertia)
                .mul_mat4(&self.rot_matrix);
            *rot_vel -= a_imp;
            let mag = imp.magnitude();
            if mag > self.hit_impulse {
                self.hit_impulse = mag;
                self.hit_index = contact.index;
                self.hit_point = contact.point;
            }
            let mut tang = rel.normalized();
            tang = tang.cross(contact.normal).cross(contact.normal);
            tang.normalize();
            let mut fr = mag * self.friction * rel.angle_to(contact.normal).sin();
            let cap = self.gravity * self.friction * self.weight * 3.0;
            if fr > cap {
                fr = cap;
            }
            tang *= fr;
            *vel += tang * inv_w;
            let a_fr = tang
                .cross(r)
                .mul_mat4(&self.inv_rot_matrix)
                .mul_component(self.inv_inertia)
                .mul_mat4(&self.rot_matrix);
            *rot_vel += a_fr;
        }
    }

    /// Actor-on-thing collision impulse (`C_PhThing::Collision`, `0x45f520`).
    pub fn collision(
        &mut self,
        _actor_id: Option<ActorId>,
        point: Vec3,
        vel: Vec3,
        _v3: Vec3,
        _f: f32,
        _frame_id: Option<FrameId>,
    ) -> bool {
        self.set_act_state(ACTSTATE_ACTIVE);
        self.still_time = 0;
        self.rest_time = 0.0;
        if !self.weight.is_finite() || self.weight.abs() < MRG_ZERO {
            return true;
        }
        let rel = point - self.center;
        let impuls = vel * 1.1;
        let inv_weight = 1.0 / self.weight;
        self.velocity += impuls * inv_weight;
        let torque = rel
            .cross(impuls)
            .mul_mat4(&self.inv_rot_matrix)
            .mul_component(self.inv_inertia)
            .mul_mat4(&self.rot_matrix);
        self.rot_velocity -= torque;
        let speed = vel.magnitude();
        if self.material >= 0 && speed > self.hit_impulse {
            self.hit_index = 0;
            self.hit_impulse = speed;
            self.contact_materials[0] = (self.material as u32).min(u16::MAX as u32) as u16;
            self.hit_point = point;
        }
        true
    }

    /// Weapon/explosion/stroke hit impulse (`C_PhThing::Hit`, `0x45f760`).
    pub fn hit(&mut self, event: PhHitEvent) -> bool {
        self.set_act_state(ACTSTATE_ACTIVE);
        self.still_time = 0;
        self.rest_time = 0.0;
        match event.hit_type {
            HIT_SHOT => {
                let impuls = event.along.normalized() * (event.force * 0.5);
                self.external_impuls(impuls, event.point);
            }
            HIT_EXPLOSION => {
                let impuls = (self.center - event.point).normalized() * event.force;
                let mut p = self.center;
                if self.dir_y.dot(impuls) > 0.0 {
                    p += self.dir_y * 0.025;
                } else {
                    p -= self.dir_y * 0.025;
                }
                if event.along.dot(impuls) > 0.0 {
                    p -= event.along * 0.06;
                } else {
                    p += event.along * 0.06;
                }
                if self.dir_x.dot(impuls) > 0.0 {
                    p -= self.dir_x * 0.04;
                } else {
                    p += self.dir_x * 0.04;
                }
                self.external_impuls(impuls, p);
                return true;
            }
            HIT_STROKE => {
                let impuls = event.along.normalized() * (event.force * 2.0);
                self.external_impuls(impuls, event.point);
            }
            _ => {}
        }
        true
    }

    /// Computes relative lever arm, point velocity, mass, and angular response
    /// (`C_PhThing::GetRVelMassJ`, `0x45fe90`).
    pub fn get_r_vel_mass_j(&self, point: Vec3, axis: Vec3) -> RVelMassJ {
        let rel = point - self.center;
        let point_vel = self.velocity - self.rot_velocity.cross(rel);
        let rot_response = rel
            .cross(axis)
            .mul_mat4(&self.inv_rot_matrix)
            .mul_component(self.inv_inertia)
            .mul_mat4(&self.rot_matrix);
        RVelMassJ {
            rel,
            point_vel,
            mass: self.weight,
            rot_response,
        }
    }

    /// Applies an external world-space impulse at `point` (`C_PhThing::ExternalImpuls`, `0x460000`).
    pub fn external_impuls(&mut self, impuls: Vec3, point: Vec3) {
        self.set_act_state(ACTSTATE_ACTIVE);
        self.still_time = 0;
        self.rest_time = 0.0;
        if !self.weight.is_finite() || self.weight.abs() < MRG_ZERO {
            return;
        }
        let r = point - self.center;
        self.velocity += impuls * (1.0 / self.weight);
        let t = r
            .cross(impuls)
            .mul_mat4(&self.inv_rot_matrix)
            .mul_component(self.inv_inertia)
            .mul_mat4(&self.rot_matrix);
        self.rot_velocity -= t;
    }

    /// Removes all entries for `actor_id` from `surr_acts` via swap-remove
    /// (`C_PhThing::InvalidateActor`, `0x460140`).
    pub fn invalidate_actor(&mut self, actor_id: ActorId) {
        let mut i = self.surr_acts.len();
        while i > 0 {
            i -= 1;
            if self.surr_acts[i].actor_id == actor_id {
                self.surr_acts.swap_remove(i);
            }
        }
    }

    /// Filters line test hits: marks dynamic car collisions and rejects `MAT_WATER_DEATH`
    /// (`C_PhThing::CollisionFilter`, `0x4601f0`).
    pub fn collision_filter(
        &self,
        col: &CollisionHeader,
        _point: &mut Vec3,
        _normal: &mut Vec3,
        car: &mut bool,
    ) -> Option<CollisionHeader> {
        if (col.flags & COLLHF_DYNAMIC) != 0 && col.owner.is_some() {
            *car = col.owner_type == ACTOR_CAR;
        }
        if col.material == MAT_WATER_DEATH {
            None
        } else {
            Some(*col)
        }
    }

    /// Refreshes matrices, inverses, center, pos, and axes from the frame
    /// (`C_PhThing::UpdateImportantVariables`, `0x460220`).
    pub fn update_important_variables<W: PhThingWorld>(&mut self, world: &W) {
        let Some(fid) = self.frame_id else {
            return;
        };
        self.matrix = world.frame_matrix(fid);
        self.inv_matrix = self.matrix;
        self.inv_matrix.invert();
        self.rot_matrix = self.matrix;
        self.rot_matrix.zero_translation();
        self.inv_rot_matrix = self.inv_matrix;
        self.inv_rot_matrix.zero_translation();
        let world_pos = world.frame_world_pos(fid);
        self.center = if self.has_center_offset {
            self.center_offset.mul_mat4(&self.matrix)
        } else {
            world_pos
        };
        self.pos = world_pos;
        self.dir_x = self.matrix.row(0);
        self.dir_y = self.matrix.row(1);
        self.dir = self.matrix.row(2);
    }
}

// ============================================================================
// Part 2: C_wagon (12 Game.exe functions)
// ============================================================================

/// Directed edge of a path web node (`C_web_connection`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WebConnection {
    pub node: u16,
    pub flags: u16,
    pub distance: f32,
}

/// Path web checkpoint node (`C_web_node`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WebNode {
    pub pos: Vec3,
    pub flags: u16,
    pub id: u16,
    pub conns: Vec<WebConnection>,
}

/// Path web graph (`C_web_path`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WebPath {
    pub nodes: Vec<WebNode>,
}

/// Actor metadata returned by GUID lookup during `C_wagon::SaveGameLoad`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorRef {
    pub guid: i32,
    pub actor_type: i32,
}

/// Spring oscillation segment input for `C_wagon::SpringProcess`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SpringSegment {
    pub front: Vec3,
    pub back: Vec3,
}

/// Spring oscillation output for `C_wagon::SpringProcess`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SpringPose {
    pub pos: Vec3,
    pub dir: Vec3,
}

/// World/scene/collision/sound adapter for `Wagon`.
pub trait WagonWorld {
    fn get_actor_by_guid(&self, guid: i32) -> Option<ActorRef>;
    fn frame_matrix(&self, frame_id: FrameId) -> Mat4;
    fn frame_hr_bound_volume(&self, frame_id: FrameId) -> BVolume;
    fn frame_set_on(&mut self, frame_id: FrameId, on: bool);
    fn frame_set_pos(&mut self, frame_id: FrameId, pos: Vec3);
    fn frame_set_dir(&mut self, frame_id: FrameId, dir: Vec3, roll: f32);
    fn frame_update(&mut self, frame_id: FrameId);
    fn frame_unlink(&mut self, frame_id: FrameId);
    fn frame_release(&mut self, frame_id: FrameId);
    fn sound_unlink(&mut self, sound_id: SoundId);
    fn sound_set_on(&mut self, sound_id: SoundId, on: bool);
    fn release_sound(&mut self, sound_id: SoundId);
    fn dyn_update(&mut self, coll: &DynamicCollObject);
    fn dyn_erase(&mut self, coll_id: CollId);
}

/// Elevated railway scripted train (`C_wagon`, `game/vehicles/C_wagon.cpp`).
#[derive(Debug, Clone)]
pub struct Wagon {
    // Base actor fields
    pub actor_type: i32,
    pub act_state: i32,
    pub act_state_changed: bool,
    pub number: i32,
    pub alive: bool,
    pub dead: bool,
    pub game_done_called: bool,
    pub frame_id: Option<FrameId>,
    pub pos: Vec3,
    pub dir: Vec3,

    // C_wagon fields
    pub node_dir: Vec3,
    pub back_nodes: Vec<u32>,
    pub back_dist: f32,
    pub front_pos: Vec3,
    pub back_pos: Vec3,
    pub forward_nodes: Vec<u32>,
    pub wagon_angles: Vec<f32>,
    pub wagon_pos: Vec<Vec3>,
    pub wagon_dirs: Vec<Vec3>,
    pub wagon_frames: Vec<Option<FrameId>>,
    pub pos_deltas: Vec<Vec3>,
    pub dir_deltas: Vec<Vec3>,
    pub safe_speed: f32,
    pub drive_speed: f32,
    pub stopped: bool,
    pub stop_time: u32,
    pub coll: DynamicCollObject,
    pub coll_matrix: Mat4,
    pub found_next: bool,
    pub wheel_frames: Vec<FrameId>,
    pub inv_wheel_radius: f32,
    pub num_wagons: i32,
    pub vehicle_length: f32,
    pub wagon_length: f32,
    pub max_speed: f32,
    pub acceleration: f32,
    pub sound: Option<SoundId>,
    pub event_program_actor: Option<ActorRef>,
    pub event_id: i32,
    pub deactivate_count: i32,
    pub blocker: Option<ActorRef>,
}

impl Default for Wagon {
    fn default() -> Self {
        Self::new()
    }
}

impl Wagon {
    /// Constructor (`C_wagon::C_wagon`, `0x4f1b50`).
    pub fn new() -> Self {
        Self {
            actor_type: ACTOR_WAGON,
            act_state: ACTSTATE_ACTIVE,
            act_state_changed: false,
            number: -1,
            alive: true,
            dead: false,
            game_done_called: false,
            frame_id: None,
            pos: Vec3::ZERO,
            dir: Vec3::UNIT_Z,
            node_dir: Vec3::ZERO,
            back_nodes: Vec::new(),
            back_dist: 39.4,
            front_pos: Vec3::ZERO,
            back_pos: Vec3::ZERO,
            forward_nodes: Vec::new(),
            wagon_angles: Vec::new(),
            wagon_pos: Vec::new(),
            wagon_dirs: Vec::new(),
            wagon_frames: Vec::new(),
            pos_deltas: Vec::new(),
            dir_deltas: Vec::new(),
            safe_speed: 5.0,
            drive_speed: 0.0,
            stopped: false,
            stop_time: 0,
            coll: DynamicCollObject {
                coll_type: DYNCOLL_OBB,
                flags: DYNCOLLF_RAIL,
                ..DynamicCollObject::default()
            },
            coll_matrix: Mat4::IDENTITY,
            found_next: true,
            wheel_frames: Vec::new(),
            inv_wheel_radius: 1.0,
            num_wagons: 0,
            vehicle_length: 5.2,
            wagon_length: 9.4,
            max_speed: 5.0,
            acceleration: 0.5,
            sound: None,
            event_program_actor: None,
            event_id: 0,
            deactivate_count: 0,
            blocker: None,
        }
    }

    /// Destructor (`C_wagon::~C_wagon`, `0x4f1c20`).
    pub fn destroy(&mut self) {
        self.wheel_frames.clear();
        self.forward_nodes.clear();
        self.back_nodes.clear();
        self.wagon_frames.clear();
        self.wagon_pos.clear();
        self.wagon_dirs.clear();
        self.wagon_angles.clear();
        self.pos_deltas.clear();
        self.dir_deltas.clear();
        self.sound = None;
        self.blocker = None;
        self.event_program_actor = None;
    }

    /// MSVC scalar deleting destructor (`C_wagon::\`scalar deleting destructor'\``, `0x4f1c00`).
    /// Runs `destroy()`, then drops the value when `(delete_flag & 1) != 0`.
    pub fn scalar_deleting_destructor(mut self, delete_flag: u32) -> Option<Self> {
        self.destroy();
        if (delete_flag & 1) != 0 {
            None
        } else {
            Some(self)
        }
    }

    /// Sets actor state (`C_actor::SetActState`).
    pub fn set_act_state(&mut self, state: i32) {
        if self.act_state == ACTSTATE_NONE || self.act_state == state {
            return;
        }
        self.act_state = state;
        self.act_state_changed = true;
    }

    /// Returns the ID of the current target path node `back_nodes[0]`, or 0 if none
    /// (`C_wagon::GetLastNode`, `0x47b710`).
    pub fn get_last_node(&self, web_path: &WebPath) -> i32 {
        if let Some(&idx) = self.back_nodes.first() {
            if let Some(node) = web_path.nodes.get(idx as usize) {
                return node.id as i32;
            }
        }
        0
    }

    /// Companion serializer matching `C_actor::SaveGameSave` + `C_wagon::SaveGameSave`
    /// (`S_actor_savegame` 13 bytes + `S_wagon_savegame` 95 bytes + node arrays).
    pub fn save_game_save(&self, frame_on: bool) -> Vec<u8> {
        let n_fwd = self.forward_nodes.len().min(u16::MAX as usize);
        let n_back = self.back_nodes.len().min(u16::MAX as usize);
        let total = ACTOR_SAVEGAME_SIZE + WAGON_SAVEGAME_SIZE + (n_fwd + n_back) * 4;
        let mut out = Vec::with_capacity(total);

        // S_actor_savegame (13 bytes)
        out.push(ACTOR_SAVEGAME_VERSION);
        out.push(self.act_state as u8);
        out.extend_from_slice(&self.number.to_le_bytes());
        out.push(u8::from(self.alive));
        out.push(u8::from(self.dead));
        out.push(u8::from(frame_on));
        out.extend_from_slice(&0i32.to_le_bytes()); // num_models

        // S_wagon_savegame (0x5f = 95 bytes)
        out.push(WAGON_SAVEGAME_VERSION);
        push_vec3(&mut out, self.pos);
        push_vec3(&mut out, self.dir);
        push_vec3(&mut out, self.front_pos);
        push_vec3(&mut out, self.back_pos);
        out.extend_from_slice(&self.safe_speed.to_le_bytes());
        out.extend_from_slice(&self.drive_speed.to_le_bytes());
        out.push(u8::from(self.stopped));
        out.extend_from_slice(&self.stop_time.to_le_bytes());
        out.push(u8::from(self.found_next));
        out.extend_from_slice(&self.deactivate_count.to_le_bytes());
        let blocker_num = self.blocker.map_or(-1, |a| a.guid);
        out.extend_from_slice(&blocker_num.to_le_bytes());
        let event_num = self.event_program_actor.map_or(-1, |a| a.guid);
        out.extend_from_slice(&event_num.to_le_bytes());
        out.extend_from_slice(&self.event_id.to_le_bytes());
        out.extend_from_slice(&(n_fwd as u16).to_le_bytes());
        out.extend_from_slice(&(n_back as u16).to_le_bytes());
        push_vec3(&mut out, self.node_dir);

        for &nid in &self.forward_nodes[..n_fwd] {
            out.extend_from_slice(&nid.to_le_bytes());
        }
        for &nid in &self.back_nodes[..n_back] {
            out.extend_from_slice(&nid.to_le_bytes());
        }
        out
    }

    /// Reads `S_actor_savegame` + `S_wagon_savegame` + forward/back node arrays with
    /// atomic staging and bounds checks (`C_wagon::SaveGameLoad`, `0x4f1eb0`).
    pub fn save_game_load<W: WagonWorld>(
        &mut self,
        buf: &[u8],
        cursor: &mut usize,
        world: &mut W,
    ) -> bool {
        let start = *cursor;
        if start > buf.len() {
            return false;
        }
        let mut pos = start;

        // Parse S_actor_savegame (13 bytes)
        if buf.len().saturating_sub(pos) < ACTOR_SAVEGAME_SIZE {
            return false;
        }
        let actor_ver = buf[pos];
        if actor_ver != ACTOR_SAVEGAME_VERSION {
            return false;
        }
        let actor_state = buf[pos + 1] as i32;
        let actor_number = read_i32_le(buf, pos + 2);
        let actor_alive = buf[pos + 6] != 0;
        let actor_dead = buf[pos + 7] != 0;
        let actor_frame_on = buf[pos + 8] != 0;
        let actor_num_models = read_i32_le(buf, pos + 9);
        pos += ACTOR_SAVEGAME_SIZE;

        // Wagons never save attached car models; reject negative or unexpected counts safely.
        if actor_num_models != 0 {
            return false;
        }

        // Parse S_wagon_savegame (95 bytes)
        if buf.len().saturating_sub(pos) < WAGON_SAVEGAME_SIZE {
            return false;
        }
        let wagon_ver = buf[pos];
        if wagon_ver != WAGON_SAVEGAME_VERSION {
            return false;
        }
        let w_pos = read_vec3_le(buf, pos + 0x01);
        let w_dir = read_vec3_le(buf, pos + 0x0d);
        let w_front_pos = read_vec3_le(buf, pos + 0x19);
        let w_back_pos = read_vec3_le(buf, pos + 0x25);
        let w_safe_speed = read_f32_le(buf, pos + 0x31);
        let w_drive_speed = read_f32_le(buf, pos + 0x35);
        let w_stopped = buf[pos + 0x39] != 0;
        let w_stop_time = read_u32_le(buf, pos + 0x3a);
        let w_found_next = buf[pos + 0x3e] != 0;
        let w_deactivate_count = read_i32_le(buf, pos + 0x3f);
        let w_blocker_num = read_i32_le(buf, pos + 0x43);
        let w_event_actor_num = read_i32_le(buf, pos + 0x47);
        let w_event_id = read_i32_le(buf, pos + 0x4b);
        let num_forward = read_u16_le(buf, pos + 0x4f) as usize;
        let num_back = read_u16_le(buf, pos + 0x51) as usize;
        let w_node_dir = read_vec3_le(buf, pos + 0x53);
        pos += WAGON_SAVEGAME_SIZE;

        // Reject non-finite floating-point state atomically before mutating self
        if !w_pos.is_finite()
            || !w_dir.is_finite()
            || !w_front_pos.is_finite()
            || !w_back_pos.is_finite()
            || !w_safe_speed.is_finite()
            || !w_drive_speed.is_finite()
            || !w_node_dir.is_finite()
        {
            return false;
        }

        // Pre-check upper cap and remaining bytes before allocating
        if num_forward > WAGON_MAX_SAVE_NODES || num_back > WAGON_MAX_SAVE_NODES {
            return false;
        }
        let Some(node_bytes) = num_forward
            .checked_add(num_back)
            .and_then(|n| n.checked_mul(4))
        else {
            return false;
        };
        if buf.len().saturating_sub(pos) < node_bytes {
            return false;
        }

        let mut staged_forward = Vec::with_capacity(num_forward);
        for _ in 0..num_forward {
            staged_forward.push(read_u32_le(buf, pos));
            pos += 4;
        }
        let mut staged_back = Vec::with_capacity(num_back);
        for _ in 0..num_back {
            staged_back.push(read_u32_le(buf, pos));
            pos += 4;
        }

        // All validation passed; atomically commit staged state and advance cursor.
        self.number = actor_number;
        self.dead = actor_dead;
        self.alive = actor_alive;
        if let Some(fid) = self.frame_id {
            world.frame_set_on(fid, actor_frame_on);
        }
        self.set_act_state(actor_state);

        self.pos = w_pos;
        self.dir = w_dir;
        self.deactivate_count = w_deactivate_count;
        self.stopped = w_stopped;
        self.found_next = w_found_next;
        self.back_pos = w_back_pos;
        self.front_pos = w_front_pos;
        self.stop_time = w_stop_time;
        self.drive_speed = w_drive_speed;
        self.safe_speed = w_safe_speed;

        self.blocker = world
            .get_actor_by_guid(w_blocker_num)
            .filter(|a| a.actor_type == ACTOR_WAGON);
        self.event_id = w_event_id;
        self.event_program_actor = world
            .get_actor_by_guid(w_event_actor_num)
            .filter(|a| a.actor_type == ACTOR_DETECTOR || a.actor_type == ACTOR_ENTITY);

        self.node_dir = w_node_dir;
        self.forward_nodes = staged_forward;
        self.back_nodes = staged_back;
        *cursor = pos;

        if let Some(fid) = self.frame_id {
            world.frame_set_pos(fid, self.pos);
            world.frame_set_dir(fid, self.dir, 0.0);
            world.frame_update(fid);
            let m = world.frame_matrix(fid);
            self.coll_matrix = m;
            self.coll_matrix.invert();
            let bvol = world.frame_hr_bound_volume(fid);
            self.coll.bsphere.pos = bvol.bsphere.pos.mul_mat4(&m);
            world.dyn_update(&self.coll);
        }
        true
    }

    /// Extends `back_nodes` backward along `WEBF_ONEWAY` connections up to 100 nodes
    /// or 3 nodes farther than `back_dist` (`C_wagon::CreateBackVector`, `0x4f22d0`).
    pub fn create_back_vector(&mut self, pos: Vec3, web_path: &WebPath) {
        if self.back_nodes.is_empty() {
            return;
        }
        let mut count: u32 = 0;
        while self.back_nodes.len() < WAGON_MAX_NODES {
            let last_idx = self.back_nodes[self.back_nodes.len() - 1] as usize;
            let Some(node) = web_path.nodes.get(last_idx) else {
                return;
            };
            let prev_node = if self.back_nodes.len() >= 2 {
                Some(self.back_nodes[self.back_nodes.len() - 2])
            } else {
                None
            };
            let mut found = false;
            for conn in node.conns.iter().rev() {
                if (conn.flags & WEBF_ONEWAY) != 0 {
                    let target = conn.node as u32;
                    if prev_node == Some(target) {
                        continue;
                    }
                    found = true;
                    self.back_nodes.push(target);
                    break;
                }
            }
            if !found {
                return;
            }
            let new_last = self.back_nodes[self.back_nodes.len() - 1] as usize;
            let Some(new_node) = web_path.nodes.get(new_last) else {
                return;
            };
            let dist = (new_node.pos - pos).magnitude();
            let limit = self.back_dist;
            if dist > limit {
                count += 1;
            }
            if count > 2 {
                break;
            }
        }
    }

    /// Extends `forward_nodes` from `index` along non-oneway connections until total length
    /// passes `dist` or 100 nodes are reached (`C_wagon::CreateForwardVector`, `0x4f24c0`).
    pub fn create_forward_vector(&mut self, index: u32, dist: f32, web_path: &WebPath) {
        let mut total = 0.0f32;
        let n = self.forward_nodes.len();
        if n > 0 {
            if let Some(first) = web_path.nodes.get(self.forward_nodes[0] as usize) {
                let mut prev = first.pos;
                for &nid in &self.forward_nodes[1..] {
                    let Some(cur_node) = web_path.nodes.get(nid as usize) else {
                        break;
                    };
                    prev -= cur_node.pos;
                    total += prev.magnitude();
                    prev = cur_node.pos;
                }
            }
        }
        if !dist.is_finite() {
            return;
        }
        if total <= dist {
            let mut cur_idx = if n > 0 {
                self.forward_nodes[n - 1]
            } else {
                index
            };
            while self.forward_nodes.len() < WAGON_MAX_NODES && total <= dist {
                let Some(node) = web_path.nodes.get(cur_idx as usize) else {
                    self.found_next = false;
                    break;
                };
                let prev = node.pos;
                self.found_next = false;
                let prev_node = if self.forward_nodes.len() >= 2 {
                    Some(self.forward_nodes[self.forward_nodes.len() - 2])
                } else {
                    None
                };
                for conn in node.conns.iter().rev() {
                    if (conn.flags & WEBF_ONEWAY) == 0 {
                        let target = conn.node as u32;
                        if prev_node == Some(target) {
                            continue;
                        }
                        self.found_next = true;
                        self.forward_nodes.push(target);
                        cur_idx = target;
                        break;
                    }
                }
                if !self.found_next {
                    break;
                }
                let Some(next_node) = web_path.nodes.get(cur_idx as usize) else {
                    break;
                };
                total += (prev - next_node.pos).magnitude();
            }
        }
    }

    /// Whether path node `index` carries `WEBF_STOP` (`C_wagon::IsStopPoint`).
    pub fn is_stop_point(index: u32, web_path: &WebPath) -> bool {
        web_path
            .nodes
            .get(index as usize)
            .is_some_and(|n| (n.flags & WEBF_STOP) != 0)
    }

    /// Distance along the path ahead to the next stop node, or `-1.0` if none
    /// (`C_wagon::MustStop`, `0x4f28f0`).
    pub fn must_stop(&self, web_path: &WebPath) -> f32 {
        if let Some(&first_idx) = self.back_nodes.first() {
            let Some(first_node) = web_path.nodes.get(first_idx as usize) else {
                return -1.0;
            };
            let mut dist = (self.front_pos - first_node.pos).magnitude();
            let mut prev = first_node.pos;
            if Self::is_stop_point(first_idx, web_path) {
                return dist;
            }
            for &nid in &self.forward_nodes {
                let Some(node) = web_path.nodes.get(nid as usize) else {
                    break;
                };
                dist += (prev - node.pos).magnitude();
                if Self::is_stop_point(nid, web_path) {
                    return dist;
                }
                prev = node.pos;
            }
        }
        -1.0
    }

    /// Finds the point at distance `dist` behind `pos` along `back_nodes` starting from
    /// `*index`, advancing `*index` when crossing segments (`C_wagon::FindBackPos`, `0x4f2b50`).
    pub fn find_back_pos(
        &self,
        pos: Vec3,
        dist: f32,
        index: &mut usize,
        web_path: &WebPath,
    ) -> Vec3 {
        let size = self.back_nodes.len();
        if size == 0 || !dist.is_finite() {
            return pos;
        }
        let start = (*index).min(size - 1);
        let mut i = start;
        let mut d = Vec3::ZERO;
        while i < size {
            let Some(node) = web_path.nodes.get(self.back_nodes[i] as usize) else {
                return pos;
            };
            d = node.pos - pos;
            if d.magnitude() > dist + 0.001 {
                break;
            }
            i += 1;
        }
        if i >= size {
            i = size - 1;
        }
        if i == start {
            d.normalize();
            pos + d * dist
        } else {
            let Some(prev_node) = web_path.nodes.get(self.back_nodes[i - 1] as usize) else {
                return pos;
            };
            let Some(curr_node) = web_path.nodes.get(self.back_nodes[i] as usize) else {
                return pos;
            };
            let a = prev_node.pos - pos;
            let b = curr_node.pos - pos;
            let c = curr_node.pos - prev_node.pos;
            let len_a = a.magnitude();
            let len_b = b.magnitude();
            let delta = len_b - len_a;
            if !delta.is_finite() || delta < MRG_ZERO {
                curr_node.pos
            } else {
                let v = c * ((dist - len_a) / delta);
                *index = i;
                prev_node.pos + v
            }
        }
    }

    /// Advances the carriage spring sway angle and computes the swayed center/direction
    /// (`C_wagon::SpringProcess`, `0x4f3110`).
    pub fn spring_process<W: WagonWorld>(
        &mut self,
        time: u32,
        index: usize,
        pose: &mut SpringPose,
        segment: SpringSegment,
        world: &W,
    ) {
        if !self.drive_speed.is_finite()
            || self.drive_speed < MRG_ZERO
            || !self.max_speed.is_finite()
            || self.max_speed.abs() < MRG_ZERO
        {
            return;
        }
        if index >= self.wagon_angles.len() {
            return;
        }
        let frm = if index == 0 {
            self.frame_id
        } else {
            self.wagon_frames.get(index - 1).copied().flatten()
        };
        let Some(fid) = frm else {
            return;
        };
        let mut m = world.frame_matrix(fid);
        m.zero_translation();
        let k = if self.max_speed.is_finite()
            && self.max_speed.abs() > MRG_ZERO
            && self.drive_speed.is_finite()
        {
            let ratio = self.drive_speed / self.max_speed;
            if ratio.is_finite() {
                ratio
            } else {
                0.0
            }
        } else {
            0.0
        };
        if !self.wagon_angles[index].is_finite() {
            self.wagon_angles[index] = 0.0;
        }
        if k.abs() > MRG_ZERO {
            let delta = (time as f32) * (12.0 * k / 1000.0);
            if delta.is_finite() {
                let updated = self.wagon_angles[index] + delta;
                if updated.is_finite() {
                    self.wagon_angles[index] = updated;
                }
            }
        }
        if self.wagon_angles[index] < 0.0 || self.wagon_angles[index] >= TAU {
            self.wagon_angles[index] = self.wagon_angles[index].rem_euclid(TAU);
        }
        let v = Vec3::UNIT_X.mul_mat4(&m);
        let s = (self.wagon_angles[index] + FRAC_PI_2).sin();
        let sway_scale = s * 0.01 * k;
        let sway = if sway_scale.is_finite() {
            v * sway_scale
        } else {
            Vec3::ZERO
        };
        let front = segment.front + sway;
        let back = segment.back - sway;
        pose.dir = front - back;
        pose.pos = back + pose.dir * 0.5;
        pose.dir.normalize();
    }

    /// Mission teardown: clears paths, releases sound/carriages, erases collision
    /// (`C_wagon::GameDone`, `0x4f5bc0`).
    pub fn game_done<W: WagonWorld>(&mut self, world: &mut W) {
        self.back_nodes.clear();
        self.forward_nodes.clear();
        if let Some(snd) = self.sound.take() {
            world.sound_unlink(snd);
            world.sound_set_on(snd, false);
            world.release_sound(snd);
        }
        if !self.wagon_frames.is_empty() {
            for fid in self.wagon_frames.drain(..).flatten() {
                world.frame_unlink(fid);
                world.frame_release(fid);
            }
            self.wagon_pos.clear();
            self.wagon_dirs.clear();
            self.wagon_angles.clear();
            self.pos_deltas.clear();
            self.dir_deltas.clear();
        }
        self.game_done_called = true;
        world.dyn_erase(self.coll.id);
        self.coll.inserted = false;
    }

    /// Recomputes forward paths for all active wagons after a turnout switch
    /// (`C_wagon::RecompileNewPath`, `0x4f5d10`).
    pub fn recompile_new_path(wagons: &mut [Wagon], web_path: &WebPath) {
        for wagon in wagons.iter_mut().rev() {
            if wagon.actor_type == ACTOR_WAGON {
                wagon.forward_nodes.clear();
                if let Some(&first_node) = wagon.back_nodes.first() {
                    let brake_dist =
                        if wagon.acceleration.is_finite() && wagon.acceleration.abs() > MRG_ZERO {
                            (wagon.drive_speed * wagon.drive_speed) / (2.0 * wagon.acceleration)
                        } else {
                            0.0
                        };
                    wagon.create_forward_vector(first_node, brake_dist, web_path);
                }
            }
        }
    }
}

fn push_vec3(out: &mut Vec<u8>, v: Vec3) {
    out.extend_from_slice(&v.x.to_le_bytes());
    out.extend_from_slice(&v.y.to_le_bytes());
    out.extend_from_slice(&v.z.to_le_bytes());
}

fn read_u16_le(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

fn read_u32_le(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn read_i32_le(buf: &[u8], off: usize) -> i32 {
    i32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn read_f32_le(buf: &[u8], off: usize) -> f32 {
    f32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn read_vec3_le(buf: &[u8], off: usize) -> Vec3 {
    Vec3::new(
        read_f32_le(buf, off),
        read_f32_le(buf, off + 4),
        read_f32_le(buf, off + 8),
    )
}

// ============================================================================
// Part 3: S_RailSeats (11 Game.exe functions)
// ============================================================================

/// A single row of seats inside a rail vehicle (`rail_seat_row`, `C_railway.h`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RailSeatRow {
    pub start: Vec3,
    pub end: Vec3,
    pub dir: Vec3,
    pub first_seat: u32,
    pub num_seats: u32,
    pub wagon: u32,
    pub state: Vec<u32>,
    pub who: Vec<Option<PassengerId>>,
}

impl RailSeatRow {
    pub fn from_endpoints(start: Vec3, end: Vec3) -> Self {
        Self {
            start,
            end,
            ..Self::default()
        }
    }

    #[inline]
    fn seat_slot(&self, seat: u32) -> Option<usize> {
        if seat < self.first_seat {
            return None;
        }
        let s = (seat - self.first_seat) as usize;
        let len = (self.num_seats as usize)
            .min(self.state.len())
            .min(self.who.len());
        if s < len {
            Some(s)
        } else {
            None
        }
    }
}

/// Seat table for a tram/metro and its wagons (`S_RailSeats`, `game/vehicles/C_railway.cpp`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RailSeats {
    pub rows: Vec<RailSeatRow>,
    /// Round-robin spread counter (was `static uint counter` in `S_RailSeats::FindFreeSeat`).
    pub counter: u32,
}

impl RailSeats {
    pub fn new() -> Self {
        Self::default()
    }

    /// Finds the first free seat in `wagon`, cycling from `counter`; when `pos` is given,
    /// restricts to the same side of the plane `z = dist`. Returns `RSEAT_NONE` (`0xffff`)
    /// if none (`S_RailSeats::FindFreeSeat`, `0x4826c0`).
    pub fn find_free_seat(&mut self, wagon: u32, pos: Option<Vec3>, dist: f32) -> u32 {
        let num_rows = self.rows.len();
        if num_rows == 0 {
            return RSEAT_NONE;
        }
        for i in 0..num_rows {
            let r = (self.counter as usize).wrapping_add(i) % num_rows;
            let seat_count = (self.rows[r].num_seats as usize)
                .min(self.rows[r].state.len())
                .min(self.rows[r].who.len());
            if seat_count == 0 {
                continue;
            }
            for j in 0..seat_count {
                let s = (self.counter as usize).wrapping_add(j) % seat_count;
                if self.rows[r].state[s] == RSEAT_FREE && self.rows[r].wagon == wagon {
                    let seat = self.rows[r].first_seat.wrapping_add(s as u32);
                    let side_ok = match pos {
                        None => true,
                        Some(p) => {
                            let sz = self.get_seat_pos(seat).z;
                            (p.z < dist && sz < dist) || (p.z > dist && sz > dist)
                        }
                    };
                    if side_ok {
                        self.counter = self.counter.wrapping_add(1);
                        return seat;
                    }
                }
            }
        }
        RSEAT_NONE
    }

    /// Number of free seats in `wagon`, or across all wagons when `wagon == -1`
    /// (`S_RailSeats::NumFreeSeats`, `0x482810`).
    pub fn num_free_seats(&self, wagon: i32) -> i32 {
        let mut n: i32 = 0;
        for row in &self.rows {
            let wagon_matches = wagon == -1 || (wagon >= 0 && row.wagon == wagon as u32);
            if !wagon_matches {
                continue;
            }
            let len = (row.num_seats as usize).min(row.state.len());
            for &st in &row.state[..len] {
                if st == RSEAT_FREE {
                    n = n.saturating_add(1);
                }
            }
        }
        n
    }

    /// Local position of `seat` (1 unit per seat along its row from `start`), or zero
    /// (`S_RailSeats::GetSeatPos`, `0x482850`).
    pub fn get_seat_pos(&self, seat: u32) -> Vec3 {
        for row in &self.rows {
            if seat >= row.first_seat && (seat - row.first_seat) < row.num_seats {
                let s = seat - row.first_seat;
                let mut n = row.end - row.start;
                n.normalize();
                return row.start + n * (s as f32);
            }
        }
        Vec3::ZERO
    }

    /// Facing direction of `seat`, or zero if not found (`S_RailSeats::GetSeatDir`, `0x482a70`).
    pub fn get_seat_dir(&self, seat: u32) -> Vec3 {
        for row in &self.rows {
            if seat >= row.first_seat && (seat - row.first_seat) < row.num_seats {
                return row.dir;
            }
        }
        Vec3::ZERO
    }

    /// Passenger `who` vacates a seat they reserved or took (`S_RailSeats::EmptySeat`, `0x482ae0`).
    pub fn empty_seat(&mut self, seat: u32, who: Option<PassengerId>) -> bool {
        for row in &mut self.rows {
            if let Some(s) = row.seat_slot(seat) {
                if row.who[s] == who {
                    row.state[s] = RSEAT_FREE;
                    row.who[s] = None;
                    return true;
                }
            }
        }
        false
    }

    /// Passenger `who` reserves a free seat (`S_RailSeats::ReserveSeat`, `0x482b70`).
    pub fn reserve_seat(&mut self, seat: u32, who: Option<PassengerId>) -> bool {
        for row in &mut self.rows {
            if let Some(s) = row.seat_slot(seat) {
                if row.state[s] == RSEAT_FREE {
                    row.state[s] = RSEAT_RESERVED;
                    row.who[s] = who;
                    return true;
                }
            }
        }
        false
    }

    /// Passenger `who` sits down on `seat` (`S_RailSeats::FullSeat`, `0x482bf0`).
    pub fn full_seat(&mut self, seat: u32, who: Option<PassengerId>) -> bool {
        for row in &mut self.rows {
            if let Some(s) = row.seat_slot(seat) {
                if row.who[s] == who {
                    match row.state[s] {
                        RSEAT_FREE => {
                            row.who[s] = who;
                            row.state[s] = RSEAT_TAKEN;
                            return true;
                        }
                        RSEAT_RESERVED => {
                            if row.who[s] != who {
                                return false;
                            }
                            row.state[s] = RSEAT_TAKEN;
                            return true;
                        }
                        RSEAT_TAKEN => {
                            return row.who[s] == who;
                        }
                        _ => {}
                    }
                }
            }
        }
        false
    }

    /// Appends a row definition (`S_RailSeats::AddRow`, `0x482ce0`).
    pub fn add_row(&mut self, row: RailSeatRow) {
        if self.rows.len() < MAX_RAIL_SEAT_ROWS {
            self.rows.push(row);
        }
    }

    /// Repeats existing rows for `wagons` carriages (wagon 0's rows first, then wagon 1, ...)
    /// (`S_RailSeats::Duplicate`, `0x482d60`).
    pub fn duplicate(&mut self, wagons: u32) {
        if wagons == 0 || self.rows.is_empty() {
            self.rows.clear();
            return;
        }
        let base_len = self.rows.len();
        let Some(total) = base_len.checked_mul(wagons as usize) else {
            return;
        };
        if total > MAX_RAIL_SEAT_ROWS {
            return;
        }
        let mut new_rows = Vec::with_capacity(total);
        for _ in 0..wagons {
            for row in &self.rows {
                new_rows.push(row.clone());
            }
        }
        self.rows = new_rows;
    }

    /// Duplicates rows for `num_wagons + 1` carriages and lays out seats, facing directions,
    /// wagon indices, and free states (`S_RailSeats::Init`, `0x482e20`).
    pub fn init(&mut self, num_wagons: u32) {
        let rows_per_wagon = self.rows.len();
        if rows_per_wagon == 0 {
            return;
        }
        let total_wagons = num_wagons.saturating_add(1);
        self.duplicate(total_wagons);
        let mut seat: u32 = 0;
        for (i, row) in self.rows.iter_mut().enumerate() {
            let d = row.end - row.start;
            let len = d.magnitude();
            let mut n = d;
            n.normalize();
            let wagon = (i / rows_per_wagon) as u32;
            let mut across = n.cross(Vec3::UNIT_Y);
            across.normalize();
            let side = -across.dot(row.start);
            if side + across.dot(Vec3::ZERO) < 0.0 {
                across *= -1.0;
            }
            row.wagon = wagon;
            row.dir = across;
            row.first_seat = seat;
            let mut count = if len.is_finite() && len > 0.0 {
                (len as u32).min(MAX_SEATS_PER_ROW)
            } else {
                0
            };
            if count == 0 {
                count = 1;
            }
            row.num_seats = count;
            row.state = vec![RSEAT_FREE; count as usize];
            row.who = vec![None; count as usize];
            seat = seat.saturating_add(count);
        }
    }

    /// Frees all seat arrays and rows (`S_RailSeats::Destroy`, `0x483290`).
    pub fn destroy(&mut self) {
        for row in &mut self.rows {
            row.state.clear();
            row.who.clear();
            row.num_seats = 0;
        }
        self.rows.clear();
        self.counter = 0;
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct MockPhWorld {
        frames: HashMap<FrameId, (Vec3, Vec3, Vec3, Mat4)>,
        actor_positions: HashMap<ActorId, Vec3>,
        floor_y: Option<f32>,
        floor_material: u16,
        floor_owner: Option<(ActorId, i32)>,
        num_materials: usize,
        sound_playing: bool,
        sound_on: bool,
        sound_volume: f32,
        sound_pos: Vec3,
        sound_hits: Vec<(u16, i32)>,
        released_sounds: Vec<SoundId>,
        erased_colls: Vec<CollId>,
        updated_colls: usize,
        sector_updates: usize,
    }

    impl MockPhWorld {
        fn new() -> Self {
            let mut frames = HashMap::new();
            frames.insert(1, (Vec3::ZERO, Vec3::UNIT_Z, Vec3::UNIT_Y, Mat4::IDENTITY));
            Self {
                frames,
                actor_positions: HashMap::new(),
                floor_y: None,
                floor_material: 1,
                floor_owner: None,
                num_materials: 64,
                sound_playing: false,
                sound_on: false,
                sound_volume: 0.0,
                sound_pos: Vec3::ZERO,
                sound_hits: Vec::new(),
                released_sounds: Vec::new(),
                erased_colls: Vec::new(),
                updated_colls: 0,
                sector_updates: 0,
            }
        }

        fn set_frame_pos(&mut self, fid: FrameId, pos: Vec3) {
            let entry =
                self.frames
                    .entry(fid)
                    .or_insert((pos, Vec3::UNIT_Z, Vec3::UNIT_Y, Mat4::IDENTITY));
            entry.0 = pos;
            entry.3 = Mat4::from_pos_dir_up(entry.0, entry.1, entry.2);
        }
    }

    impl PhThingWorld for MockPhWorld {
        fn frame_matrix(&self, frame_id: FrameId) -> Mat4 {
            self.frames.get(&frame_id).map_or(Mat4::IDENTITY, |f| f.3)
        }

        fn frame_world_pos(&self, frame_id: FrameId) -> Vec3 {
            self.frames.get(&frame_id).map_or(Vec3::ZERO, |f| f.0)
        }

        fn frame_set_pos(&mut self, frame_id: FrameId, pos: Vec3) {
            self.set_frame_pos(frame_id, pos);
        }

        fn frame_set_dir1(&mut self, frame_id: FrameId, dir: Vec3, up: Vec3) {
            let entry =
                self.frames
                    .entry(frame_id)
                    .or_insert((Vec3::ZERO, dir, up, Mat4::IDENTITY));
            entry.1 = dir;
            entry.2 = up;
            entry.3 = Mat4::from_pos_dir_up(entry.0, entry.1, entry.2);
        }

        fn frame_update(&mut self, frame_id: FrameId) {
            if let Some(f) = self.frames.get_mut(&frame_id) {
                f.3 = Mat4::from_pos_dir_up(f.0, f.1, f.2);
            }
        }

        fn set_frame_sector(&mut self, _frame_id: FrameId) {
            self.sector_updates += 1;
        }

        fn actor_world_pos(&self, actor_id: ActorId) -> Vec3 {
            self.actor_positions
                .get(&actor_id)
                .copied()
                .unwrap_or(Vec3::ZERO)
        }

        fn dyn_update(&mut self, _coll: &DynamicCollObject) {
            self.updated_colls += 1;
        }

        fn dyn_erase(&mut self, coll_id: CollId) {
            self.erased_colls.push(coll_id);
        }

        fn test_line_v(
            &mut self,
            from: Vec3,
            dir: Vec3,
            _exclude_coll: CollId,
            _flags: u32,
        ) -> Option<LineHit> {
            let fy = self.floor_y?;
            let end_y = from.y + dir.y;
            if from.y >= fy && end_y <= fy && dir.y.abs() > MRG_ZERO {
                let t = ((fy - from.y) / dir.y).clamp(0.0, 1.0);
                let hit_pos = from + dir * t;
                let (flags, owner, owner_type) = match self.floor_owner {
                    Some((id, ty)) => (COLLHF_DYNAMIC, Some(id), ty),
                    None => (0, None, 0),
                };
                return Some(LineHit {
                    header: CollisionHeader {
                        flags,
                        material: self.floor_material,
                        owner,
                        owner_type,
                    },
                    hit_pos,
                    normal: Vec3::UNIT_Y,
                });
            }
            None
        }

        fn num_materials(&self) -> usize {
            self.num_materials
        }

        fn sound_is_playing(&self, _sound_id: SoundId) -> bool {
            self.sound_playing
        }

        fn sound_set_on(&mut self, _sound_id: SoundId, on: bool) {
            self.sound_on = on;
            self.sound_playing = on;
        }

        fn sound_construct_hit(
            &mut self,
            _sound_id: SoundId,
            material: u16,
            hit_sound: i32,
        ) -> bool {
            self.sound_hits.push((material, hit_sound));
            true
        }

        fn sound_set_volume(&mut self, _sound_id: SoundId, volume: f32) {
            self.sound_volume = volume;
        }

        fn sound_set_pos(&mut self, _sound_id: SoundId, pos: Vec3) {
            self.sound_pos = pos;
        }

        fn release_sound(&mut self, sound_id: SoundId) {
            self.released_sounds.push(sound_id);
        }
    }

    struct MockWagonWorld {
        actors: HashMap<i32, ActorRef>,
        frames: HashMap<FrameId, (Vec3, Vec3, Mat4, bool)>,
        bvol: BVolume,
        unlinked_frames: Vec<FrameId>,
        released_frames: Vec<FrameId>,
        released_sounds: Vec<SoundId>,
        erased_colls: Vec<CollId>,
        updated_colls: Vec<Vec3>,
    }

    impl MockWagonWorld {
        fn new() -> Self {
            let mut frames = HashMap::new();
            frames.insert(10, (Vec3::ZERO, Vec3::UNIT_Z, Mat4::IDENTITY, true));
            Self {
                actors: HashMap::new(),
                frames,
                bvol: BVolume {
                    bbox: BBox {
                        min: Vec3::new(-1.0, 0.0, -2.0),
                        max: Vec3::new(1.0, 2.0, 2.0),
                    },
                    bsphere: BSphere {
                        pos: Vec3::new(0.0, 1.0, 0.0),
                        radius: 2.5,
                    },
                },
                unlinked_frames: Vec::new(),
                released_frames: Vec::new(),
                released_sounds: Vec::new(),
                erased_colls: Vec::new(),
                updated_colls: Vec::new(),
            }
        }
    }

    impl WagonWorld for MockWagonWorld {
        fn get_actor_by_guid(&self, guid: i32) -> Option<ActorRef> {
            self.actors.get(&guid).copied()
        }

        fn frame_matrix(&self, frame_id: FrameId) -> Mat4 {
            self.frames.get(&frame_id).map_or(Mat4::IDENTITY, |f| f.2)
        }

        fn frame_hr_bound_volume(&self, _frame_id: FrameId) -> BVolume {
            self.bvol
        }

        fn frame_set_on(&mut self, frame_id: FrameId, on: bool) {
            if let Some(f) = self.frames.get_mut(&frame_id) {
                f.3 = on;
            }
        }

        fn frame_set_pos(&mut self, frame_id: FrameId, pos: Vec3) {
            let f =
                self.frames
                    .entry(frame_id)
                    .or_insert((pos, Vec3::UNIT_Z, Mat4::IDENTITY, true));
            f.0 = pos;
        }

        fn frame_set_dir(&mut self, frame_id: FrameId, dir: Vec3, _roll: f32) {
            let f = self
                .frames
                .entry(frame_id)
                .or_insert((Vec3::ZERO, dir, Mat4::IDENTITY, true));
            f.1 = dir;
        }

        fn frame_update(&mut self, frame_id: FrameId) {
            if let Some(f) = self.frames.get_mut(&frame_id) {
                f.2 = Mat4::from_pos_dir(f.0, f.1);
            }
        }

        fn frame_unlink(&mut self, frame_id: FrameId) {
            self.unlinked_frames.push(frame_id);
        }

        fn frame_release(&mut self, frame_id: FrameId) {
            self.released_frames.push(frame_id);
        }

        fn sound_unlink(&mut self, _sound_id: SoundId) {}
        fn sound_set_on(&mut self, _sound_id: SoundId, _on: bool) {}

        fn release_sound(&mut self, sound_id: SoundId) {
            self.released_sounds.push(sound_id);
        }

        fn dyn_update(&mut self, coll: &DynamicCollObject) {
            self.updated_colls.push(coll.bsphere.pos);
        }

        fn dyn_erase(&mut self, coll_id: CollId) {
            self.erased_colls.push(coll_id);
        }
    }

    fn make_linear_rail_web(count: usize, spacing: f32, stop_index: Option<usize>) -> WebPath {
        let mut nodes = Vec::with_capacity(count);
        for i in 0..count {
            let mut conns = Vec::new();
            if i + 1 < count {
                // Forward connection (no WEBF_ONEWAY)
                conns.push(WebConnection {
                    node: (i + 1) as u16,
                    flags: 0,
                    distance: spacing,
                });
            }
            if i > 0 {
                // Backward connection (WEBF_ONEWAY)
                conns.push(WebConnection {
                    node: (i - 1) as u16,
                    flags: WEBF_ONEWAY,
                    distance: spacing,
                });
            }
            let flags = if stop_index == Some(i) { WEBF_STOP } else { 0 };
            nodes.push(WebNode {
                pos: Vec3::new(0.0, 0.0, i as f32 * spacing),
                flags,
                id: (100 + i) as u16,
                conns,
            });
        }
        WebPath { nodes }
    }

    // ------------------------------------------------------------------------
    // C_PhThing tests (all 16 functions)
    // ------------------------------------------------------------------------

    #[test]
    fn phthing_external_impuls_get_r_vel_mass_j_and_collision() {
        let mut t = PhThing::new();
        t.weight = 4.0;
        t.center = Vec3::new(0.0, 1.0, 0.0);
        t.inv_inertia = Vec3::new(0.5, 0.5, 0.5);
        t.material = 7;

        t.external_impuls(Vec3::new(4.0, 0.0, 0.0), Vec3::new(0.0, 2.0, 0.0));
        assert!((t.velocity.x - 1.0).abs() < 1e-5);
        assert!(t.rot_velocity.z > 0.0); // r=(0,1,0) x (4,0,0) = (0,0,-4) => rot_vel -= -2 = +2
        assert!((t.rot_velocity.z - 2.0).abs() < 1e-5);

        let info = t.get_r_vel_mass_j(Vec3::new(0.0, 2.0, 0.0), Vec3::UNIT_X);
        assert_eq!(info.rel, Vec3::new(0.0, 1.0, 0.0));
        assert!((info.mass - 4.0).abs() < 1e-6);
        // rot_vel x rel = (0,0,2) x (0,1,0) = (-2,0,0), so point_vel.x = 1 - (-2) = 3
        assert!((info.point_vel.x - 3.0).abs() < 1e-5);
        assert!((info.rot_response.z + 0.5).abs() < 1e-5);

        let ok = t.collision(
            Some(99),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 10.0, 0.0),
            Vec3::UNIT_Y,
            1.0,
            None,
        );
        assert!(ok);
        assert_eq!(t.hit_index, 0);
        assert!((t.hit_impulse - 10.0).abs() < 1e-5);
        assert_eq!(t.contact_materials[0], 7);
        assert!((t.velocity.y - 2.75).abs() < 1e-5); // 10 * 1.1 / 4 = 2.75
    }

    #[test]
    fn phthing_hit_shot_stroke_and_explosion() {
        let mut t = PhThing::new();
        t.weight = 2.0;
        t.center = Vec3::new(1.0, 1.0, 1.0);
        t.act_state = ACTSTATE_INACTIVE;

        assert!(t.hit(PhHitEvent {
            hit_type: HIT_SHOT,
            along: Vec3::new(0.0, 0.0, 10.0),
            point: t.center,
            force: 8.0,
            ..PhHitEvent::default()
        }));
        assert_eq!(t.act_state, ACTSTATE_ACTIVE);
        assert!((t.velocity.z - 2.0).abs() < 1e-5); // 8 * 0.5 / 2 = 2

        assert!(t.hit(PhHitEvent {
            hit_type: HIT_STROKE,
            along: Vec3::UNIT_X,
            point: t.center,
            force: 3.0,
            ..PhHitEvent::default()
        }));
        assert!((t.velocity.x - 3.0).abs() < 1e-5); // 3 * 2.0 / 2 = 3

        let mut t2 = PhThing::new();
        t2.weight = 2.0;
        t2.center = Vec3::new(0.0, 2.0, 0.0);
        assert!(t2.hit(PhHitEvent {
            hit_type: HIT_EXPLOSION,
            along: Vec3::UNIT_Z,
            point: Vec3::ZERO,
            force: 10.0,
            ..PhHitEvent::default()
        }));
        assert!((t2.velocity.y - 5.0).abs() < 1e-5);
        // Offset point produces non-zero spin
        assert!(t2.rot_velocity.magnitude() > 0.0);
    }

    #[test]
    fn phthing_hit_and_collision_count_vc6_parity() {
        // 1. HIT_EXPLOSION exact off-center spin offsets for BOTH dot > 0 and dot <= 0 signs.
        // Setup: identity matrices, inv_inertia = (1, 1, 1), weight = 2.0,
        // dir_x = (1,0,0), dir_y = (0,1,0), v1 (along) = (0,0,1).
        // Case A: impulse along (+1, +1, +1)/sqrt(3) * 10 => all three dots > 0:
        //   r = +0.025 * dir_y - 0.06 * v1 - 0.04 * dir_x = (-0.04, 0.025, -0.06)
        let mut t_pos = PhThing::new();
        t_pos.weight = 2.0;
        t_pos.center = Vec3::new(1.0, 1.0, 1.0);
        t_pos.inv_inertia = Vec3::new(1.0, 1.0, 1.0);
        t_pos.still_time = 1234;
        t_pos.rest_time = 0.5;
        t_pos.act_state = ACTSTATE_INACTIVE;
        assert!(t_pos.hit(PhHitEvent {
            hit_type: HIT_EXPLOSION,
            along: Vec3::UNIT_Z,
            point: Vec3::ZERO,
            force: 10.0,
            ..PhHitEvent::default()
        }));
        assert_eq!(t_pos.act_state, ACTSTATE_ACTIVE);
        assert_eq!(t_pos.still_time, 0);
        assert_eq!(t_pos.rest_time, 0.0);
        let imp_pos = Vec3::new(1.0, 1.0, 1.0).normalized() * 10.0;
        let expected_vel_pos = imp_pos * 0.5;
        let r_pos = Vec3::new(-0.04, 0.025, -0.06);
        let expected_rot_pos = -(r_pos.cross(imp_pos));
        assert!((t_pos.velocity - expected_vel_pos).magnitude() < 1e-5);
        assert!((t_pos.rot_velocity - expected_rot_pos).magnitude() < 1e-5);

        // Case B: impulse along (-1, -1, -1)/sqrt(3) * 10 => all three dots <= 0:
        //   r = -0.025 * dir_y + 0.06 * v1 + 0.04 * dir_x = (+0.04, -0.025, +0.06)
        let mut t_neg = PhThing::new();
        t_neg.weight = 2.0;
        t_neg.center = Vec3::new(-1.0, -1.0, -1.0);
        t_neg.inv_inertia = Vec3::new(1.0, 1.0, 1.0);
        assert!(t_neg.hit(PhHitEvent {
            hit_type: HIT_EXPLOSION,
            along: Vec3::UNIT_Z,
            point: Vec3::ZERO,
            force: 10.0,
            ..PhHitEvent::default()
        }));
        let imp_neg = Vec3::new(-1.0, -1.0, -1.0).normalized() * 10.0;
        let r_neg = Vec3::new(0.04, -0.025, 0.06);
        let expected_rot_neg = -(r_neg.cross(imp_neg));
        assert!((t_neg.velocity - imp_neg * 0.5).magnitude() < 1e-5);
        assert!((t_neg.rot_velocity - expected_rot_neg).magnitude() < 1e-5);

        // Case C: small non-zero direction (sq = 5e-7, between 1e-8 and 1e-6) must
        // normalize accurately under LS3DF MRG_ZERO = 1e-8f.
        let mut t_small = PhThing::new();
        t_small.weight = 1.0;
        assert!(t_small.hit(PhHitEvent {
            hit_type: HIT_SHOT,
            along: Vec3::new(0.0005, 0.0005, 0.0),
            point: Vec3::ZERO,
            force: 4.0,
            ..PhHitEvent::default()
        }));
        let expected_diag = (2.0_f32).sqrt(); // 4.0 * 0.5 / sqrt(2)
        assert!((t_small.velocity.x - expected_diag).abs() < 1e-5);
        assert!((t_small.velocity.y - expected_diag).abs() < 1e-5);

        // Case D: unknown hit type wakes actor & resets timers without applying impulse.
        let mut t_unk = PhThing::new();
        t_unk.act_state = ACTSTATE_INACTIVE;
        t_unk.still_time = 99;
        t_unk.rest_time = 0.4;
        assert!(t_unk.hit(PhHitEvent {
            hit_type: 99,
            along: Vec3::UNIT_X,
            point: Vec3::ZERO,
            force: 100.0,
            ..PhHitEvent::default()
        }));
        assert_eq!(t_unk.act_state, ACTSTATE_ACTIVE);
        assert_eq!(t_unk.still_time, 0);
        assert_eq!(t_unk.rest_time, 0.0);
        assert_eq!(t_unk.velocity, Vec3::ZERO);

        // 2. CollisionCount: separating contact (vn >= 0) is a no-op.
        let mut t_sep = PhThing::new();
        t_sep.weight = 2.0;
        t_sep.velocity = Vec3::new(1.0, 2.0, 0.0);
        let mut vel = t_sep.velocity;
        let mut rvel = Vec3::ZERO;
        t_sep.collision_count(
            &mut vel,
            &mut rvel,
            CollisionContact {
                normal: Vec3::UNIT_Y,
                point: Vec3::new(0.0, -0.5, 0.0),
                time: 0.016,
                index: 2,
                actor_id: None,
            },
        );
        assert_eq!(vel, t_sep.velocity);
        assert_eq!(rvel, Vec3::ZERO);
        assert_eq!(t_sep.hit_impulse, 0.0);

        // 3. CollisionCount: denominator |d| < 1e-6 clamped to 1e-6 (C_PhThings.cpp:860)
        // and friction cap gravity * friction * weight * 3.0.
        let mut t_clamp = PhThing::new();
        t_clamp.weight = 1e8; // inv_w = 1e-8 < 1e-6
        t_clamp.inv_inertia = Vec3::ZERO; // rotational term = 0 => d = 1e-8 -> clamped to 1e-6
        t_clamp.bounce = 1.0;
        t_clamp.friction = 0.0;
        t_clamp.velocity = Vec3::new(0.0, -2.0, 0.0);
        let mut vel_c = t_clamp.velocity;
        let mut rvel_c = Vec3::ZERO;
        t_clamp.collision_count(
            &mut vel_c,
            &mut rvel_c,
            CollisionContact {
                normal: Vec3::UNIT_Y,
                point: Vec3::ZERO,
                time: 0.016,
                index: 1,
                actor_id: None,
            },
        );
        // e = 2.0, d = 1e-6 => j = 2e6, vel.y += 2e6 * 1e-8 = 0.02 => -1.98
        assert!((t_clamp.hit_impulse - 2e6).abs() < 1.0);
        assert!((vel_c.y - (-1.98)).abs() < 1e-5);

        // 4. CollisionCount: friction cap `gravity * friction * weight * 3.0`.
        let mut t_cap = PhThing::new();
        t_cap.weight = 1.0;
        t_cap.gravity = 10.0;
        t_cap.inv_inertia = Vec3::ZERO;
        t_cap.bounce = 1.0;
        t_cap.friction = 0.5; // cap = 10 * 0.5 * 1 * 3 = 15.0
        t_cap.velocity = Vec3::new(100.0, -100.0, 0.0); // mag = 100, uncapped fr = 100 * 0.5 * sin(135deg) = 35.355 > 15
        let mut vel_f = t_cap.velocity;
        let mut rvel_f = Vec3::ZERO;
        t_cap.collision_count(
            &mut vel_f,
            &mut rvel_f,
            CollisionContact {
                normal: Vec3::UNIT_Y,
                point: Vec3::ZERO,
                time: 0.016,
                index: 4,
                actor_id: None,
            },
        );
        // Tangential slide is along (-1, 0, 0) scaled by cap=15.0 => vel_f.x = 100 - 15 = 85
        assert!((vel_f.x - 85.0).abs() < 1e-4);
        assert!((vel_f.y - 0.0).abs() < 1e-4);
    }

    #[test]
    fn phthing_collision_count_and_filter() {
        let mut t = PhThing::new();
        t.weight = 2.0;
        t.bounce = 1.01;
        t.friction = 0.5;
        t.velocity = Vec3::new(2.0, -5.0, 0.0);
        let mut vel = t.velocity;
        let mut rvel = t.rot_velocity;

        t.collision_count(
            &mut vel,
            &mut rvel,
            CollisionContact {
                normal: Vec3::UNIT_Y,
                point: Vec3::new(0.0, -0.5, 0.0),
                time: 0.02,
                index: 3,
                actor_id: None,
            },
        );
        assert!(vel.y > 0.0);
        assert!(vel.x < 2.0); // friction slowed tangential x motion
        assert_eq!(t.hit_index, 3);
        assert!(t.hit_impulse > 0.0);

        let mut pt = Vec3::ZERO;
        let mut nm = Vec3::UNIT_Y;
        let mut is_car = false;
        let car_hdr = CollisionHeader {
            flags: COLLHF_DYNAMIC,
            material: 5,
            owner: Some(12),
            owner_type: ACTOR_CAR,
        };
        assert!(t
            .collision_filter(&car_hdr, &mut pt, &mut nm, &mut is_car)
            .is_some());
        assert!(is_car);

        let water_hdr = CollisionHeader {
            flags: 0,
            material: MAT_WATER_DEATH,
            owner: None,
            owner_type: 0,
        };
        assert!(t
            .collision_filter(&water_hdr, &mut pt, &mut nm, &mut is_car)
            .is_none());
    }

    #[test]
    fn phthing_ai_move_box_move_count_update_and_hit_sound() {
        let mut world = MockPhWorld::new();
        world.floor_y = Some(0.0);
        world.floor_material = 3;
        world.set_frame_pos(1, Vec3::new(0.0, 0.45, 0.0));

        let mut t = PhThing::new();
        t.frame_id = Some(1);
        t.sound = Some(77);
        t.hit_sound = 0;
        t.coll.id = 55;
        t.init_box(
            ThingBoxParams {
                weight: 2.0,
                velocity: Vec3::new(0.0, -4.0, 0.0),
                friction: 0.4,
            },
            BBox {
                min: Vec3::new(-0.5, -0.5, -0.5),
                max: Vec3::new(0.5, 0.5, 0.5),
            },
        );
        t.update_important_variables(&world);

        // AI with > 83ms clamps time_scale and substeps by max_step
        t.ai(166, &mut world);
        assert!((t.time_scale - 0.5).abs() < 1e-5);
        assert!(t.hit_impulse > 0.0);

        // Update triggers hit sound and updates collision + sector
        t.update(20, &mut world);
        assert_eq!(world.sound_hits, vec![(3, 0)]);
        assert!(world.sound_on);
        assert!(world.sound_volume >= 0.19 && world.sound_volume <= 1.0);
        assert_eq!(world.sector_updates, 1);
        assert_eq!(world.updated_colls, 1);
        assert!((t.hit_impulse).abs() < 1e-6);
    }

    #[test]
    fn phthing_find_actors_change_state_invalidate_game_done_and_destroy() {
        let mut world = MockPhWorld::new();
        world.floor_y = Some(0.0);
        world.floor_owner = Some((42, ACTOR_DETECTOR));
        world.actor_positions.insert(42, Vec3::new(0.0, 0.0, 0.0));
        world.set_frame_pos(1, Vec3::new(0.0, 0.49, 0.0));

        let mut t = PhThing::new();
        t.frame_id = Some(1);
        t.sound = Some(10);
        t.coll.id = 88;
        t.coll.inserted = true;
        t.init_box(
            ThingBoxParams {
                weight: 1.0,
                velocity: Vec3::ZERO,
                friction: 0.45,
            },
            BBox {
                min: Vec3::new(-0.5, -0.5, -0.5),
                max: Vec3::new(0.5, 0.5, 0.5),
            },
        );
        t.act_state = ACTSTATE_INACTIVE;
        t.update_important_variables(&world);

        // FindActors steps 1ms, detects actor 42, stays active with wake_resets_rest=false
        t.find_actors(&mut world);
        assert_eq!(t.act_state, ACTSTATE_ACTIVE);
        assert!(!t.wake_resets_rest);
        assert_eq!(t.surr_acts.len(), 1);
        assert_eq!(t.surr_acts[0].actor_id, 42);

        // ChangeState first call keeps rest timers because wake_resets_rest was false
        let saved_rest = t.rest_time;
        t.change_state();
        assert!((t.rest_time - saved_rest).abs() < 1e-6);
        assert!(t.wake_resets_rest);

        // Second ChangeState resets rest timers
        t.change_state();
        assert!((t.rest_time).abs() < 1e-6);
        assert_eq!(t.still_time, 0);

        // InvalidateActor removes actor 42
        t.invalidate_actor(42);
        assert!(t.surr_acts.is_empty());

        // GameDone releases sound and erases collision
        t.game_done(&mut world);
        assert!(t.game_done_called);
        assert_eq!(world.released_sounds, vec![10]);
        assert_eq!(world.erased_colls, vec![88]);
        assert!(!t.coll.inserted);

        // Destroy clears remaining state cleanly
        t.surr_acts.push(SurrAct {
            pos: Vec3::ZERO,
            actor_id: 7,
            time: 500,
        });
        t.destroy();
        assert!(t.surr_acts.is_empty());
    }

    #[test]
    fn phthing_update_wakes_when_surr_actor_moves_and_falls_to_none() {
        let mut world = MockPhWorld::new();
        world.actor_positions.insert(5, Vec3::new(1.0, 0.0, 0.0));

        let mut t = PhThing::new();
        t.frame_id = Some(1);
        t.rest_time = 2.0;
        t.still_time = 5000;
        t.surr_acts.push(SurrAct {
            pos: Vec3::ZERO,
            actor_id: 5,
            time: 1000,
        });
        t.update(16, &mut world);
        assert!((t.rest_time).abs() < 1e-6);
        assert_eq!(t.still_time, 0);

        // Extreme downward velocity puts actor into ACTSTATE_NONE
        t.velocity.y = -90.0;
        t.update(16, &mut world);
        assert_eq!(t.act_state, ACTSTATE_NONE);
    }

    #[test]
    fn phthing_guards_zero_weight_and_nan() {
        let mut world = MockPhWorld::new();
        let mut t = PhThing::new();
        t.weight = 0.0;
        t.external_impuls(Vec3::UNIT_X, Vec3::ZERO);
        assert!(t.velocity.is_finite());
        t.move_box(f32::NAN, &mut world);
        t.move_count(f32::INFINITY, Vec3::new(f32::NAN, 0.0, 0.0), &mut world);
        assert!(t.pos.is_finite());
    }

    // ------------------------------------------------------------------------
    // C_wagon tests (all 12 functions)
    // ------------------------------------------------------------------------

    #[test]
    fn wagon_ctor_dtor_and_scalar_deleting_destructor() {
        let w = Wagon::new();
        assert_eq!(w.actor_type, ACTOR_WAGON);
        assert_eq!(w.num_wagons, 0);
        assert!((w.wagon_length - 9.4).abs() < 1e-6);
        assert!((w.vehicle_length - 5.2).abs() < 1e-6);
        assert!((w.max_speed - 5.0).abs() < 1e-6);
        assert!((w.acceleration - 0.5).abs() < 1e-6);

        let mut w2 = w.clone();
        w2.back_nodes.push(1);
        w2.forward_nodes.push(2);
        w2.destroy();
        assert!(w2.back_nodes.is_empty());
        assert!(w2.forward_nodes.is_empty());

        let kept = w.clone().scalar_deleting_destructor(0);
        assert!(kept.is_some());
        let deleted = w.scalar_deleting_destructor(1);
        assert!(deleted.is_none());
    }

    #[test]
    fn wagon_path_vectors_last_node_must_stop_find_back_pos_and_recompile() {
        let web = make_linear_rail_web(12, 5.0, Some(8));
        let mut w = Wagon::new();
        assert_eq!(w.get_last_node(&web), 0);

        w.back_dist = 12.0;
        w.back_nodes.push(5);
        assert_eq!(w.get_last_node(&web), 105);

        // CreateBackVector walks backward along WEBF_ONEWAY edges (5 -> 4 -> 3 -> 2 -> 1 -> 0)
        w.create_back_vector(Vec3::new(0.0, 0.0, 25.0), &web);
        assert!(w.back_nodes.len() >= 5);
        assert_eq!(w.back_nodes[0], 5);
        assert_eq!(w.back_nodes[1], 4);

        // CreateForwardVector walks forward from node 5 until length > 20.0
        w.create_forward_vector(5, 20.0, &web);
        assert_eq!(w.forward_nodes, vec![6, 7, 8, 9, 10]);
        assert!(w.found_next);

        // MustStop finds stop at node 8: from front_pos (z=22) to node 5 (z=25) = 3,
        // plus 5->6 (5), 6->7 (5), 7->8 (5) = 18.0
        w.front_pos = Vec3::new(0.0, 0.0, 22.0);
        let d_stop = w.must_stop(&web);
        assert!((d_stop - 18.0).abs() < 1e-4);

        // FindBackPos at dist 7.5 behind z=25 along back_nodes [5(25), 4(20), 3(15), ...]
        let mut idx = 0usize;
        let bp = w.find_back_pos(Vec3::new(0.0, 0.0, 25.0), 7.5, &mut idx, &web);
        assert!((bp.z - 17.5).abs() < 1e-4);
        assert_eq!(idx, 2);

        // RecompileNewPath recomputes forward_nodes for braking distance v^2 / (2a)
        w.drive_speed = 4.0; // brake_dist = 16 / (2 * 0.5) = 16.0 => 4 edges (20m)
        let mut fleet = vec![w];
        Wagon::recompile_new_path(&mut fleet, &web);
        assert_eq!(fleet[0].forward_nodes, vec![6, 7, 8, 9]);
    }

    #[test]
    fn wagon_spring_process_and_game_done() {
        let mut world = MockWagonWorld::new();
        let mut w = Wagon::new();
        w.frame_id = Some(10);
        w.sound = Some(33);
        w.coll.id = 44;
        w.coll.inserted = true;
        w.drive_speed = 5.0;
        w.max_speed = 5.0;
        w.wagon_angles = vec![0.0, 0.0];
        w.wagon_frames = vec![Some(11)];
        w.wagon_pos = vec![Vec3::ZERO];
        w.wagon_dirs = vec![Vec3::UNIT_Z];
        w.pos_deltas = vec![Vec3::ZERO, Vec3::ZERO];
        w.dir_deltas = vec![Vec3::ZERO, Vec3::ZERO];

        let mut pose = SpringPose::default();
        w.spring_process(
            100,
            0,
            &mut pose,
            SpringSegment {
                front: Vec3::new(0.0, 0.0, 2.6),
                back: Vec3::new(0.0, 0.0, -2.6),
            },
            &world,
        );
        // Midpoint stays at z=0, x=0 (symmetric opposite sway on front/back), dir normalized
        assert!(pose.pos.magnitude() < 1e-5);
        assert!((pose.dir.magnitude() - 1.0).abs() < 1e-5);
        assert!(w.wagon_angles[0] > 0.0 && w.wagon_angles[0] < TAU);

        // Huge time wraps cleanly via rem_euclid
        w.spring_process(
            10_000,
            0,
            &mut pose,
            SpringSegment {
                front: Vec3::new(0.0, 0.0, 2.6),
                back: Vec3::new(0.0, 0.0, -2.6),
            },
            &world,
        );
        assert!(w.wagon_angles[0] >= 0.0 && w.wagon_angles[0] <= TAU);

        w.game_done(&mut world);
        assert!(w.game_done_called);
        assert_eq!(world.released_sounds, vec![33]);
        assert_eq!(world.unlinked_frames, vec![11]);
        assert_eq!(world.released_frames, vec![11]);
        assert_eq!(world.erased_colls, vec![44]);
        assert!(w.wagon_frames.is_empty());
    }

    #[test]
    fn wagon_save_game_load_roundtrip_and_atomic_rejection() {
        let mut world = MockWagonWorld::new();
        world.actors.insert(
            701,
            ActorRef {
                guid: 701,
                actor_type: ACTOR_WAGON,
            },
        );
        world.actors.insert(
            702,
            ActorRef {
                guid: 702,
                actor_type: ACTOR_DETECTOR,
            },
        );
        world.actors.insert(
            703,
            ActorRef {
                guid: 703,
                actor_type: ACTOR_CAR, // wrong type for blocker & event_program
            },
        );

        let mut src = Wagon::new();
        src.number = 42;
        src.pos = Vec3::new(10.0, 5.0, -3.0);
        src.dir = Vec3::new(0.0, 0.0, 1.0);
        src.front_pos = Vec3::new(10.0, 5.0, -0.4);
        src.back_pos = Vec3::new(10.0, 5.0, -5.6);
        src.safe_speed = 3.5;
        src.drive_speed = 2.25;
        src.stopped = true;
        src.stop_time = 1234;
        src.found_next = false;
        src.deactivate_count = 1;
        src.blocker = Some(ActorRef {
            guid: 701,
            actor_type: ACTOR_WAGON,
        });
        src.event_program_actor = Some(ActorRef {
            guid: 702,
            actor_type: ACTOR_DETECTOR,
        });
        src.event_id = 99;
        src.node_dir = Vec3::new(0.0, 0.0, 1.0);
        src.forward_nodes = vec![10, 11, 12];
        src.back_nodes = vec![9, 8];

        let bytes = src.save_game_save(true);
        assert_eq!(
            bytes.len(),
            ACTOR_SAVEGAME_SIZE + WAGON_SAVEGAME_SIZE + 5 * 4
        );

        let mut dst = Wagon::new();
        dst.frame_id = Some(10);
        let mut cursor = 0usize;
        assert!(dst.save_game_load(&bytes, &mut cursor, &mut world));
        assert_eq!(cursor, bytes.len());
        assert_eq!(dst.number, 42);
        assert_eq!(dst.pos, src.pos);
        assert_eq!(dst.front_pos, src.front_pos);
        assert_eq!(dst.back_pos, src.back_pos);
        assert!((dst.drive_speed - 2.25).abs() < 1e-6);
        assert!(dst.stopped);
        assert_eq!(dst.stop_time, 1234);
        assert_eq!(dst.blocker, src.blocker);
        assert_eq!(dst.event_program_actor, src.event_program_actor);
        assert_eq!(dst.event_id, 99);
        assert_eq!(dst.forward_nodes, vec![10, 11, 12]);
        assert_eq!(dst.back_nodes, vec![9, 8]);
        assert_eq!(world.updated_colls.len(), 1);

        // Truncated buffer fails atomically without mutating destination or cursor
        let mut dst2 = Wagon::new();
        dst2.number = 555;
        let mut bad_cursor = 0usize;
        assert!(!dst2.save_game_load(&bytes[..bytes.len() - 4], &mut bad_cursor, &mut world));
        assert_eq!(bad_cursor, 0);
        assert_eq!(dst2.number, 555);

        // Wrong wagon version fails atomically
        let mut bad_ver = bytes.clone();
        bad_ver[ACTOR_SAVEGAME_SIZE] = 99;
        assert!(!dst2.save_game_load(&bad_ver, &mut bad_cursor, &mut world));
        assert_eq!(bad_cursor, 0);
        assert_eq!(dst2.number, 555);
    }

    // ------------------------------------------------------------------------
    // S_RailSeats tests (all 11 functions)
    // ------------------------------------------------------------------------

    #[test]
    fn rail_seats_full_lifecycle_all_11_methods() {
        let mut seats = RailSeats::new();
        // Two rows in the base carriage (left side x = -1, right side x = +1, length 3 each)
        seats.add_row(RailSeatRow::from_endpoints(
            Vec3::new(-1.0, 0.5, -1.5),
            Vec3::new(-1.0, 0.5, 1.5),
        ));
        seats.add_row(RailSeatRow::from_endpoints(
            Vec3::new(1.0, 0.5, -1.5),
            Vec3::new(1.0, 0.5, 1.5),
        ));
        assert_eq!(seats.rows.len(), 2);

        // Init with 1 trailing carriage => 2 wagons * 2 rows = 4 rows, 3 seats each = 12 seats
        seats.init(1);
        assert_eq!(seats.rows.len(), 4);
        assert_eq!(seats.num_free_seats(-1), 12);
        assert_eq!(seats.num_free_seats(0), 6);
        assert_eq!(seats.num_free_seats(1), 6);

        // Facing directions point inward toward the aisle (origin)
        assert!(seats.get_seat_dir(0).x > 0.9);
        assert!(seats.get_seat_dir(3).x < -0.9);
        assert_eq!(seats.get_seat_dir(999), Vec3::ZERO);

        // Seat positions advance by 1 unit along +z
        let p0 = seats.get_seat_pos(0);
        let p1 = seats.get_seat_pos(1);
        let p2 = seats.get_seat_pos(2);
        assert!((p0.z - (-1.5)).abs() < 1e-5);
        assert!((p1.z - (-0.5)).abs() < 1e-5);
        assert!((p2.z - 0.5).abs() < 1e-5);
        assert_eq!(seats.get_seat_pos(999), Vec3::ZERO);

        // FindFreeSeat respects plane z = dist when pos is provided
        let seat_front = seats.find_free_seat(0, Some(Vec3::new(0.0, 0.0, 1.0)), 0.0);
        assert_ne!(seat_front, RSEAT_NONE);
        assert!(seats.get_seat_pos(seat_front).z > 0.0);

        let p_id = Some(1001u64);
        let other_id = Some(2002u64);
        assert!(seats.reserve_seat(seat_front, p_id));
        assert!(!seats.reserve_seat(seat_front, other_id)); // already reserved
        assert_eq!(seats.num_free_seats(0), 5);

        // FullSeat rejects wrong passenger, accepts reserving passenger, is idempotent
        assert!(!seats.full_seat(seat_front, other_id));
        assert!(seats.full_seat(seat_front, p_id));
        assert!(seats.full_seat(seat_front, p_id));

        // EmptySeat rejects wrong passenger, succeeds for owner
        assert!(!seats.empty_seat(seat_front, other_id));
        assert!(seats.empty_seat(seat_front, p_id));
        assert_eq!(seats.num_free_seats(0), 6);

        // Duplicate standalone test
        let mut dup = RailSeats::new();
        dup.add_row(RailSeatRow::from_endpoints(Vec3::ZERO, Vec3::UNIT_Z));
        dup.duplicate(3);
        assert_eq!(dup.rows.len(), 3);

        // Destroy clears everything
        seats.destroy();
        assert!(seats.rows.is_empty());
        assert_eq!(seats.num_free_seats(-1), 0);
        assert_eq!(seats.find_free_seat(0, None, 0.0), RSEAT_NONE);
    }

    #[test]
    fn rail_seats_short_row_gets_one_seat_and_negative_wagon_guard() {
        let mut seats = RailSeats::new();
        seats.add_row(RailSeatRow::from_endpoints(
            Vec3::new(0.5, 0.0, 0.0),
            Vec3::new(0.5, 0.0, 0.2),
        ));
        seats.init(0);
        assert_eq!(seats.rows[0].num_seats, 1);
        assert_eq!(seats.num_free_seats(-2), 0);
        assert_eq!(seats.num_free_seats(-1), 1);
        assert_eq!(seats.find_free_seat(0, None, 0.0), 0);
        // FullSeat on RSEAT_FREE with who=None transitions to RSEAT_TAKEN
        assert!(seats.full_seat(0, None));
        assert_eq!(seats.num_free_seats(0), 0);
    }

    #[test]
    fn wagon_save_game_load_rejects_non_finite_and_spring_process_sanitizes_k() {
        let mut world = MockWagonWorld::new();
        let mut src = Wagon::new();
        src.frame_id = Some(10);
        src.number = 42;
        src.pos = Vec3::new(1.0, 2.0, 3.0);
        src.dir = Vec3::UNIT_Z;
        src.front_pos = Vec3::new(1.0, 2.0, 6.0);
        src.back_pos = Vec3::new(1.0, 2.0, 0.0);
        src.safe_speed = 8.0;
        src.drive_speed = 5.0;
        src.node_dir = Vec3::UNIT_Z;
        let bytes = src.save_game_save(true);

        // Corrupt w_pos.x (ACTOR_SAVEGAME_SIZE + 1) to NaN -> rejected atomically
        let mut bad_nan = bytes.clone();
        bad_nan[ACTOR_SAVEGAME_SIZE + 0x01..ACTOR_SAVEGAME_SIZE + 0x05]
            .copy_from_slice(&f32::NAN.to_le_bytes());
        let mut dst = Wagon::new();
        dst.number = 999;
        let mut cursor = 0usize;
        assert!(!dst.save_game_load(&bad_nan, &mut cursor, &mut world));
        assert_eq!(cursor, 0);
        assert_eq!(dst.number, 999);

        // Corrupt w_drive_speed (ACTOR_SAVEGAME_SIZE + 0x35) to +inf -> rejected atomically
        let mut bad_inf = bytes.clone();
        bad_inf[ACTOR_SAVEGAME_SIZE + 0x35..ACTOR_SAVEGAME_SIZE + 0x39]
            .copy_from_slice(&f32::INFINITY.to_le_bytes());
        assert!(!dst.save_game_load(&bad_inf, &mut cursor, &mut world));
        assert_eq!(cursor, 0);
        assert_eq!(dst.number, 999);

        // spring_process with negative max_speed (negative k) wraps angle into [0, TAU)
        let mut w = Wagon::new();
        w.frame_id = Some(10);
        w.max_speed = -10.0;
        w.drive_speed = 5.0;
        w.wagon_angles.push(0.1);
        let seg = SpringSegment {
            front: Vec3::new(0.0, 0.0, 5.0),
            back: Vec3::new(0.0, 0.0, -5.0),
        };
        let mut pose = SpringPose::default();
        w.spring_process(1000, 0, &mut pose, seg, &world);
        assert!(w.wagon_angles[0].is_finite());
        assert!(w.wagon_angles[0] >= 0.0 && w.wagon_angles[0] < TAU);
        assert!(pose.pos.is_finite() && pose.dir.is_finite());

        // spring_process with overflow-producing drive_speed / max_speed stays finite
        w.max_speed = 1e-6;
        w.drive_speed = f32::MAX;
        w.spring_process(1000, 0, &mut pose, seg, &world);
        assert!(w.wagon_angles[0].is_finite());
        assert!(w.wagon_angles[0] >= 0.0 && w.wagon_angles[0] < TAU);
        assert!(pose.pos.is_finite() && pose.dir.is_finite());
    }
}
