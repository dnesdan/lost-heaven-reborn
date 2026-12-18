#![forbid(unsafe_code)]
//! Ported `g_collision` query, dynamic-grid, and curve/sphere collision methods (`Game.exe`)
//! from `mafia-re`.
//!
//! Reference: `mafia-re` `game/collision/g_colls.h`, `game/collision/g_colls.cpp`,
//! `game/collision/g_c_glob.h`, `game/collision/g_c_glob.cpp`, `game/collision/g_c_line.cpp`,
//! `game/collision/g_c_linebs.cpp`, `game/collision/g_c_sph.cpp`, and
//! `game/vehicles/C_railway.cpp` (`Game.exe` SHA-256
//! `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`).
//!
//! All 27 assigned `g_collision` functions:
//! - `0x29c60`  (VA `0x00429c60`) `g_collision::TestSphereSphere` -> [`CollisionQueries::test_sphere_sphere`]
//! - `0x97710`  (VA `0x00497710`) `g_collision::TestSphereCurve` -> [`CollisionQueries::test_sphere_curve`]
//! - `0x1c2880` (VA `0x005c2880`) `g_collision::~g_collision` -> [`CollisionQueries::destroy`]
//! - `0x1c3610` (VA `0x005c3610`) `g_collision::DynOptimizeTick` -> [`CollisionQueries::dyn_optimize_tick`]
//! - `0x1c3da0` (VA `0x005c3da0`) `g_collision::DynWipeOut` -> [`CollisionQueries::dyn_wipe_out`]
//! - `0x1c4fa0` (VA `0x005c4fa0`) `g_collision::g_collision` -> [`CollisionQueries::new`]
//! - `0x1c5580` (VA `0x005c5580`) `g_collision::LineInDynamicsInnerDyn` -> [`CollisionQueries::line_in_dynamics_inner_dyn`]
//! - `0x1c5ec0` (VA `0x005c5ec0`) `g_collision::LineInAABoxInverted` -> [`CollisionQueries::line_in_aa_box_inverted`]
//! - `0x1c6ff0` (VA `0x005c6ff0`) `g_collision::_TestLineVInnerDyn` -> [`CollisionQueries::test_line_v_inner_dyn_core`]
//! - `0x1c74d0` (VA `0x005c74d0`) `g_collision::TestLineHStatic` -> [`CollisionQueries::test_line_h_static`]
//! - `0x1c8440` (VA `0x005c8440`) `g_collision::TestLineHDynamic` -> [`CollisionQueries::test_line_h_dynamic`]
//! - `0x1c8770` (VA `0x005c8770`) `g_collision::_TestLineH` -> [`CollisionQueries::test_line_h_core`]
//! - `0x1c9e70` (VA `0x005c9e70`) `g_collision::LocalityInNonface` -> [`CollisionQueries::locality_in_nonface`]
//! - `0x1ca3a0` (VA `0x005ca3a0`) `g_collision::LocalityInTreeLevel` -> [`CollisionQueries::locality_in_tree_level`]
//! - `0x1ca410` (VA `0x005ca410`) `g_collision::FindStaticCollsInLocality` -> [`CollisionQueries::find_static_colls_in_locality`]
//! - `0x1ca790` (VA `0x005ca790`) `g_collision::FindDynamicCollsInLine` -> [`CollisionQueries::find_dynamic_colls_in_line`]
//! - `0x1cafb0` (VA `0x005cafb0`) `g_collision::SphereInDynamics` -> [`CollisionQueries::sphere_in_dynamics`]
//! - `0x1d4570` (VA `0x005d4570`) `g_collision::_TestSphereSlide` -> [`CollisionQueries::test_sphere_slide_core`]
//! - `0x1d4a00` (VA `0x005d4a00`) `g_collision::TestCurveCurve` -> [`CollisionQueries::test_curve_curve`]
//! - `0x1d4c30` (VA `0x005d4c30`) `g_collision::SphereInVehicle` -> [`CollisionQueries::sphere_in_vehicle`]
//! - `0x1d5490` (VA `0x005d5490`) `g_collision::TestSphereInVehicle` -> [`CollisionQueries::test_sphere_in_vehicle`]
//! - `0x1d5900` (VA `0x005d5900`) `g_collision::GameDone` -> [`CollisionQueries::game_done`]
//! - `0x1d5920` (VA `0x005d5920`) `g_collision::TestLineVInnerDyn` -> [`CollisionQueries::test_line_v_inner_dyn`]
//! - `0x1d5930` (VA `0x005d5930`) `g_collision::TestLineH` -> [`CollisionQueries::test_line_h`]
//! - `0x1d5940` (VA `0x005d5940`) `g_collision::TestSphereB` -> [`CollisionQueries::test_sphere_b`]
//! - `0x1d5960` (VA `0x005d5960`) `g_collision::TestSphereSlide` -> [`CollisionQueries::test_sphere_slide`]
//! - `0x1d59b0` (VA `0x005d59b0`) `g_collision::TestDBox` -> [`CollisionQueries::test_dbox`]

use std::ops::{Add, AddAssign, Mul, MulAssign, Neg, Sub, SubAssign};

// ---------------------------------------------------------------------------
// Constants (`g_colls.h`, `g_c_glob.h`, `g_c_line.cpp`, `g_c_sph.cpp`)
// ---------------------------------------------------------------------------

/// Marginal zero threshold from LS3DF (`ls3df.h:48`).
pub const MRG_ZERO: f32 = 1.0e-8_f32;

/// Maximum grid cell count accepted when initializing grids (anti-OOM cap).
pub const MAX_GRID_CELLS: usize = 1 << 20;

/// Maximum number of slide contacts retained in `_TestSphereSlide` (`g_colls.h:381`).
pub const MAX_SLIDE_CONTACTS: usize = 20;

/// Collision mask flags (`g_colls.h:39-46`).
pub const COLF_ALL: u32 = 0xffff_ffff;
pub const COLF2_PLAYER_ONLY: u32 = 0x0008_0000;
pub const COLF2_SEE_THROUGH: u32 = 0x0010_0000;
pub const COLF2_SHOT_PASS_HALF: u32 = 0x0020_0000;
pub const COLF2_SHOT_PASS: u32 = 0x0040_0000;
pub const COLF2_VEHICLE_ONLY: u32 = 0x0080_0000;

/// Dynamic collision shape types (`g_colls.h:49-75`).
pub const DYNCOLL_OBB: u32 = 0x40;
pub const DYNCOLL_AABB: u32 = 0x41;
pub const DYNCOLL_SPHERE: u32 = 0x42;
pub const DYNCOLL_UPRIGHT_CYLINDER: u32 = 0x43;
pub const DYNCOLL_SPHERE_OUTSIDE: u32 = 0x44;
pub const DYNCOLL_OBB_INSIDE: u32 = 0x45;
pub const DYNCOLL_OBB_SCALED: u32 = 0x46;
pub const DYNCOLL_SCATTER: u32 = 0x47;
pub const DYNCOLL_TRACK: u32 = 0x48;
pub const DYNCOLL_CYLINDER: u32 = 0x84;
pub const DYNCOLL_DYNAMIC: u32 = 0x40;
pub const DYNCOLL_TYPE: u32 = 0xff;

/// Dynamic collision exclusion category flags (`g_colls.h:79-106`).
pub const DYNCOLLF_LOWER: u32 = 0x0000_0001;
pub const DYNCOLLF_UPPER: u32 = 0x0000_0002;
pub const DYNCOLLF_UNKNOWN_4: u32 = 0x0000_0004;
pub const DYNCOLLF_HUMAN: u32 = 0x0000_0100;
pub const DYNCOLLF_VEHICLE: u32 = 0x0000_0200;
pub const DYNCOLLF_BOTTLE: u32 = 0x0000_0400;
pub const DYNCOLLF_PHTHING: u32 = 0x0000_0800;
pub const DYNCOLLF_BOX: u32 = 0x0000_1000;
pub const DYNCOLLF_RAIL: u32 = 0x0000_2000;
pub const DYNCOLLF_TRIGGER: u32 = 0x0000_4000;
pub const DYNCOLLF_UNKNOWN_10000: u32 = 0x0001_0000;
pub const DYNCOLLF_SEAGULL: u32 = 0x0004_0000;
pub const DYNCOLLF_DROPPED: u32 = 0x0008_0000;
pub const DYNCOLLF_DOG_PUMPER: u32 = 0x0010_0000;
pub const DYNCOLLF_TRACK: u32 = 0x0020_0000;

/// Header flags (`g_colls.h:137-146`).
pub const COLLHF_DISABLED: u32 = 0x20;
pub const COLLHF_DYNAMIC: u32 = 0x40;
pub const COLLHF_NONFACE: u32 = 0x80;
pub const COLLHF_MOVING: u32 = 0x0001_0000;
pub const COLLHF_CONTROL_SIGNAL: u32 = 0x0002_0000;

/// Level volume flags & types (`g_c_glob.h:18-63`).
pub const VOLF_DISABLED: u32 = 0x20;
pub const VOLF_NONFACE: u32 = 0x80;
pub const VOLF_REVERSED: u32 = 0x100;
pub const VOLF_COHERENCE: u32 = 0xff;
pub const VOLF_TYPE: u32 = 0xff;
pub const VOLF_MATERIAL_SHIFT: u32 = 24;
pub const VOLF_BELOW_MATERIAL: u32 = 0x00ff_ffff;

pub const VOLTYPE_TRIFACE: u32 = 0x00;
pub const VOLTYPE_XTOBB: u32 = 0x80;
pub const VOLTYPE_AABB: u32 = 0x81;
pub const VOLTYPE_SPHERE: u32 = 0x82;
pub const VOLTYPE_OBB: u32 = 0x83;
pub const VOLTYPE_CYLINDER: u32 = 0x84;

/// Face coherence codes (`g_c_glob.h:34-44`).
pub const COHERENCE_X_LEVEL: u32 = 1;
pub const COHERENCE_X: u32 = 2;
pub const COHERENCE_Y_ALONG_Z: u32 = 3;
pub const COHERENCE_Y_ALONG_X: u32 = 4;
pub const COHERENCE_Y: u32 = 5;
pub const COHERENCE_Z_UPRIGHT: u32 = 6;
pub const COHERENCE_Z: u32 = 7;

const COHERENCE_AXIS_X: u32 = 8;
const COHERENCE_AXIS_Y: u32 = 9;
const COHERENCE_AXIS_Z: u32 = 10;

/// Actor type for `C_scatter` (`C_actor.h`: `ACTOR_SCATTER = 0x20`).
pub const ACTOR_SCATTER: u32 = 0x20;

/// Line grid walk flags (`g_c_glob.h:226-229`).
pub const LINEWALK_POS_Z: u8 = 1;
pub const LINEWALK_POS_X: u8 = 2;
pub const LINEWALK_NEG_Z: u8 = 4;
pub const LINEWALK_NEG_X: u8 = 8;

/// Horizontal line walk octant flags (`g_c_line.cpp:15-17`).
const LINEH_NEG_X: u8 = 1;
const LINEH_NEG_Z: u8 = 2;
const LINEH_NEG_XZ: u8 = LINEH_NEG_X | LINEH_NEG_Z;
const LINEH_ALONG_Z: u8 = 8;
const LINEH_ALONG_Z_NEG_X: u8 = LINEH_ALONG_Z | LINEH_NEG_X;
const LINEH_ALONG_Z_NEG_Z: u8 = LINEH_ALONG_Z | LINEH_NEG_Z;

type BBoxCorners = [Vec3; 8];
type QuadCorners = [Vec3; 4];
type QuadBits = [u32; 4];

/// Face edge bits (`g_c_glob.h:25-28`).
const FACE_EDGE_01: u32 = 1;
const FACE_EDGE_12: u32 = 2;
const FACE_EDGE_20: u32 = 4;
const FACE_EDGES: u32 = FACE_EDGE_01 | FACE_EDGE_12 | FACE_EDGE_20;

/// Oriented box edge and corner bits (`g_c_sph.cpp:25-33`).
const OBB_EDGE_MIN_Z: u32 = 1;
const OBB_EDGE_MAX_X: u32 = 2;
const OBB_EDGE_MAX_Z: u32 = 4;
const OBB_EDGE_MIN_X: u32 = 8;
const OBB_EDGES: u32 = OBB_EDGE_MIN_Z | OBB_EDGE_MAX_X | OBB_EDGE_MAX_Z | OBB_EDGE_MIN_X;
const OBB_CORNER_MIN_MIN: u32 = 1;
const OBB_CORNER_MAX_MIN: u32 = 2;
const OBB_CORNER_MAX_MAX: u32 = 4;
const OBB_CORNER_MIN_MAX: u32 = 8;

/// AABB corner and face-edge mask bits (`g_c_sph.cpp:37-69`).
const AABOX_CORNER_000: u32 = 0x01;
const AABOX_CORNER_001: u32 = 0x02;
const AABOX_CORNER_010: u32 = 0x04;
const AABOX_CORNER_100: u32 = 0x08;
const AABOX_CORNER_110: u32 = 0x10;
const AABOX_CORNER_101: u32 = 0x20;
const AABOX_CORNER_011: u32 = 0x40;
const AABOX_CORNER_111: u32 = 0x80;

const AABOX_FACE_MIN_X: u32 = 0x0000_000f;
const AABOX_FACE_MAX_X: u32 = 0x0000_00f0;
const AABOX_FACE_MAX_Y: u32 = 0x0000_0f00;
const AABOX_FACE_MIN_Y: u32 = 0x0000_f000;
const AABOX_FACE_MIN_Z: u32 = 0x000f_0000;
const AABOX_FACE_MAX_Z: u32 = 0x00f0_0000;
const AABOX_SHARED_MIN_Y: u32 = 0x0081;
const AABOX_SHARED_MAX_Y: u32 = 0x0024;
const AABOX_SHARED_MIN_Z: u32 = 0x1818;
const AABOX_SHARED_MAX_Z: u32 = 0x4242;
const AABOX_EDGE_000_001: u32 = 0x0000_8001;
const AABOX_EDGE_000_010: u32 = 0x0001_0008;
const AABOX_EDGE_000_100: u32 = 0x0008_1000;
const AABOX_EDGE_100_110: u32 = 0x0004_0010;
const AABOX_EDGE_100_101: u32 = 0x0000_2080;
const AABOX_EDGE_001_101: u32 = 0x0010_4000;
const AABOX_EDGE_001_011: u32 = 0x0080_0002;
const AABOX_EDGE_101_111: u32 = 0x0020_0040;
const AABOX_EDGE_010_110: u32 = 0x0002_0800;
const AABOX_EDGE_110_111: u32 = 0x0000_0420;
const AABOX_EDGE_111_011: u32 = 0x0040_0200;
const AABOX_EDGE_011_010: u32 = 0x0000_0104;

// ---------------------------------------------------------------------------
// Math primitives matching `I3d_math.h` / `I3d_math.cpp`
// ---------------------------------------------------------------------------

/// 3D vector (`S_vector`).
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

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub const fn splat(v: f32) -> Self {
        Self { x: v, y: v, z: v }
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    #[inline]
    pub fn dot(self, v: Self) -> f32 {
        self.x * v.x + self.y * v.y + self.z * v.z
    }

    #[inline]
    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    #[inline]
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

    /// Normalizes in place following `S_vector::Normalize` (`I3d_math.h:239-257`).
    #[inline]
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

    #[inline]
    pub fn normalized(mut self) -> Self {
        self.normalize();
        self
    }

    #[inline]
    pub fn cross(self, v: Self) -> Self {
        Self {
            x: self.y * v.z - self.z * v.y,
            y: self.z * v.x - self.x * v.z,
            z: self.x * v.y - self.y * v.x,
        }
    }

    /// Distance from point `self` to infinite line through `p` along `dir` (`I3d_math.h:316-323`).
    #[inline]
    pub fn distance_to_line(self, p: Self, dir: Self) -> f32 {
        let len_sq = dir.square();
        if !len_sq.is_finite() || len_sq < MRG_ZERO {
            return -1.0e16_f32;
        }
        let u = dir.dot(self - p) / len_sq;
        (p + dir * u - self).magnitude()
    }

    /// Row-vector affine point transform `self * m` (`I3d_math.cpp:813-866`).
    #[inline]
    pub fn mul_matrix(self, m: &Mat4) -> Self {
        Self {
            x: self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0] + m.m[3][0],
            y: self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1] + m.m[3][1],
            z: self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2] + m.m[3][2],
        }
    }

    /// Direction transform by upper 3x3 (`I3d_math.cpp:870-906`).
    #[inline]
    pub fn rotate_by_matrix(self, m: &Mat4) -> Self {
        Self {
            x: self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0],
            y: self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1],
            z: self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2],
        }
    }

    /// Direction transform with normalized matrix columns (`I3d_math.cpp:911-956`).
    #[inline]
    pub fn rotate_by_norm_matrix(self, m: &Mat4) -> Self {
        let mut rtn = self.rotate_by_matrix(m);
        let sq0 = m.m[0][0] * m.m[0][0] + m.m[1][0] * m.m[1][0] + m.m[2][0] * m.m[2][0];
        if sq0.is_finite() && sq0 > MRG_ZERO && (sq0 - 1.0).abs() > MRG_ZERO {
            rtn.x /= sq0.sqrt();
        }
        let sq1 = m.m[0][1] * m.m[0][1] + m.m[1][1] * m.m[1][1] + m.m[2][1] * m.m[2][1];
        if sq1.is_finite() && sq1 > MRG_ZERO && (sq1 - 1.0).abs() > MRG_ZERO {
            rtn.y /= sq1.sqrt();
        }
        let sq2 = m.m[0][2] * m.m[0][2] + m.m[1][2] * m.m[1][2] + m.m[2][2] * m.m[2][2];
        if sq2.is_finite() && sq2 > MRG_ZERO && (sq2 - 1.0).abs() > MRG_ZERO {
            rtn.z /= sq2.sqrt();
        }
        rtn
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

/// 4x4 row-major affine matrix (`S_matrix`).
#[derive(Clone, Copy, Debug, PartialEq)]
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
    pub fn translation(t: Vec3) -> Self {
        let mut mat = Self::IDENTITY;
        mat.m[3][0] = t.x;
        mat.m[3][1] = t.y;
        mat.m[3][2] = t.z;
        mat
    }

    #[inline]
    pub fn scale(s: f32) -> Self {
        let mut mat = Self::IDENTITY;
        mat.m[0][0] = s;
        mat.m[1][1] = s;
        mat.m[2][2] = s;
        mat
    }

    /// Mean row scale (`S_matrix::GetUScale`, `I3d_math.cpp:786-789`).
    #[inline]
    pub fn get_uscale(&self) -> f32 {
        let r0 = Vec3::new(self.m[0][0], self.m[0][1], self.m[0][2]).magnitude();
        let r1 = Vec3::new(self.m[1][0], self.m[1][1], self.m[1][2]).magnitude();
        let r2 = Vec3::new(self.m[2][0], self.m[2][1], self.m[2][2]).magnitude();
        (r0 + r1 + r2) / 3.0
    }

    /// Affine inverse (`S_matrix::Inverse`, `I3d_math.cpp:221-249`).
    pub fn inverse(&self) -> Option<Self> {
        let c00 = self.m[1][1] * self.m[2][2] - self.m[2][1] * self.m[1][2];
        let c10 = self.m[2][2] * self.m[1][0] - self.m[2][0] * self.m[1][2];
        let c20 = self.m[2][1] * self.m[1][0] - self.m[1][1] * self.m[2][0];
        let det = self.m[0][0] * c00 - c10 * self.m[0][1] + c20 * self.m[0][2];
        if !det.is_finite() || det.abs() < MRG_ZERO {
            return None;
        }
        let inv = 1.0 / det;
        let mut out = Self::IDENTITY;
        out.m[0][0] = inv * c00;
        out.m[0][1] = -(self.m[2][2] * self.m[0][1] - self.m[2][1] * self.m[0][2]) * inv;
        out.m[0][2] = (self.m[1][2] * self.m[0][1] - self.m[0][2] * self.m[1][1]) * inv;
        out.m[1][0] = -inv * c10;
        out.m[1][1] = (self.m[0][0] * self.m[2][2] - self.m[0][2] * self.m[2][0]) * inv;
        out.m[1][2] = -(self.m[0][0] * self.m[1][2] - self.m[0][2] * self.m[1][0]) * inv;
        out.m[2][0] = inv * c20;
        out.m[2][1] = -(self.m[2][1] * self.m[0][0] - self.m[2][0] * self.m[0][1]) * inv;
        out.m[2][2] = (self.m[1][1] * self.m[0][0] - self.m[1][0] * self.m[0][1]) * inv;
        out.m[3][0] =
            -(self.m[3][0] * out.m[0][0] + self.m[3][1] * out.m[1][0] + self.m[3][2] * out.m[2][0]);
        out.m[3][1] =
            -(self.m[3][0] * out.m[0][1] + self.m[3][1] * out.m[1][1] + self.m[3][2] * out.m[2][1]);
        out.m[3][2] =
            -(self.m[3][0] * out.m[0][2] + self.m[3][1] * out.m[1][2] + self.m[3][2] * out.m[2][2]);
        Some(out)
    }
}

/// Axis-aligned bounding box (`I3D_bbox`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BBox {
    pub min: Vec3,
    pub max: Vec3,
}

impl BBox {
    #[inline]
    pub const fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }
}

/// Bounding sphere (`I3D_bsphere`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BSphere {
    pub pos: Vec3,
    pub radius: f32,
}

impl BSphere {
    #[inline]
    pub const fn new(pos: Vec3, radius: f32) -> Self {
        Self { pos, radius }
    }
}

/// Plane `normal.dot(p) + d = 0` (`S_plane`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Plane {
    pub normal: Vec3,
    pub d: f32,
}

impl Plane {
    #[inline]
    pub const fn new(normal: Vec3, d: f32) -> Self {
        Self { normal, d }
    }

    /// Line-plane intersection (`S_plane::Intersection`, `g_c_sph.cpp:74-82`).
    #[inline]
    pub fn intersection(self, pos: Vec3, dir: Vec3) -> Option<Vec3> {
        let f = self.normal.dot(dir);
        if !f.is_finite() || f.abs() < MRG_ZERO {
            return None;
        }
        let t = -(self.normal.dot(pos) + self.d) / f;
        if !t.is_finite() {
            return None;
        }
        Some(pos + dir * t)
    }
}

// ---------------------------------------------------------------------------
// Collision volume, grid, and parameter structures (`g_colls.h`, `g_c_glob.h`)
// ---------------------------------------------------------------------------

/// Handle to a dynamic collision object owned by [`CollisionQueries`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DynObjId(pub usize);

/// Handle to a pooled dynamic grid cell (`tDynamicPolicko`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DynCellId(pub usize);

/// Reference to a static volume stored inside [`CollisionLevel`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StaticVolumeRef {
    Triface(usize),
    Xtobb(usize),
    Aabb(usize),
    Sphere(usize),
    Obb(usize),
    Cylinder(usize),
}

/// Unified collision hit header reference (`g_collision_header *`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CollisionHit {
    Static(StaticVolumeRef),
    Dynamic(DynObjId),
}

/// A point of a sphere curve (`g_collision::gcol_CurveSphereStruct`, `g_c_glob.h:284-288`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CurveSpherePoint {
    pub pos: Vec3,
    pub t: f32,
}

/// A contact recorded by `_TestSphereSlide` (`S_slide_contact`, `g_colls.h:169-174`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SlideContact {
    pub plane: Plane,
    pub pos: Vec3,
    pub coll: Option<CollisionHit>,
}

/// Event emitted when a line or sphere hits a `DYNCOLL_SCATTER` object owned by `ACTOR_SCATTER`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScatterHitEvent {
    pub object: DynObjId,
    pub dir: Vec3,
}

/// Moving object collision descriptor (`tDynamicCollObject`, `g_colls.h:110-134`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynamicCollObject {
    /// Shape type & header flags (`DYNCOLL_*`, low byte is shape type).
    pub coll_type: u32,
    /// Optional frame identifier.
    pub frame_id: u32,
    /// Category exclusion flags (`DYNCOLLF_*`).
    pub flags: u32,
    /// Dynamic grid cell currently holding this object.
    pub cell: Option<DynCellId>,
    /// Bounding sphere in world space.
    pub bsphere: BSphere,
    /// Radius for `DYNCOLL_UPRIGHT_CYLINDER` / `DYNCOLL_CYLINDER`.
    pub cylinder_radius: f32,
    /// Local (or world for AABB) bounding box.
    pub bbox: BBox,
    /// World transform matrix (for OBB / scaled OBB).
    pub matrix: Mat4,
    /// Inverse world transform matrix.
    pub inv_matrix: Mat4,
    /// Optional owning actor id.
    pub owner_id: u32,
    /// Owning actor type (e.g., `ACTOR_SCATTER`).
    pub owner_type: u32,
}

impl Default for DynamicCollObject {
    fn default() -> Self {
        Self {
            coll_type: 0,
            frame_id: 0,
            flags: 0,
            cell: None,
            bsphere: BSphere::default(),
            cylinder_radius: 0.0,
            bbox: BBox::default(),
            matrix: Mat4::IDENTITY,
            inv_matrix: Mat4::IDENTITY,
            owner_id: 0,
            owner_type: 0,
        }
    }
}

/// Dynamic grid cell (`tDynamicPolicko`, `g_colls.h:178-182`).
#[derive(Clone, Debug, Default)]
pub struct DynamicCell {
    pub x: i32,
    pub y: i32,
    pub objects: Vec<DynObjId>,
    pub alive: bool,
}

/// Dynamic spatial grid (`S_dyn_grid`, `g_colls.h:186-193`).
#[derive(Clone, Debug)]
pub struct DynamicGrid {
    pub min_x: f32,
    pub min_z: f32,
    pub cell_size_x: f32,
    pub cell_size_z: f32,
    pub width: usize,
    pub height: usize,
    pub cells: Vec<Option<DynCellId>>,
}

/// Static triangle face volume (`g_volume_triface`, `g_c_glob.h:71-80`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VolumeTriface {
    pub flags: u32,
    pub vertices: [Vec3; 3],
    pub normal: Vec3,
    pub d: f32,
}

/// Static box with oriented box inside (`g_volume_xtobb`, `g_c_glob.h:85-96`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VolumeXtobb {
    pub flags: u32,
    pub frame_id: u32,
    pub bbox: BBox,
    pub extents: BBox,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
}

/// Static axis-aligned bounding box (`g_volume_aabb`, `g_c_glob.h:98-103`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VolumeAabb {
    pub flags: u32,
    pub frame_id: u32,
    pub bbox: BBox,
}

/// Static sphere (`g_volume_sphere`, `g_c_glob.h:105-111`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VolumeSphere {
    pub flags: u32,
    pub frame_id: u32,
    pub pos: Vec3,
    pub radius: f32,
}

/// Static oriented rectangle/box (`g_volume_obb`, `g_c_glob.h:113-122`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VolumeObb {
    pub flags: u32,
    pub frame_id: u32,
    pub extents: BBox,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
}

/// Static upright cylinder (`g_volume_cylinder`, `g_c_glob.h:124-130`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VolumeCylinder {
    pub flags: u32,
    pub frame_id: u32,
    pub x: f32,
    pub z: f32,
    pub radius: f32,
}

/// Static level grid cell (`tCollTreeLevel`, `g_c_glob.h:133-140`).
#[derive(Clone, Debug, Default)]
pub struct CollTreeCell {
    pub volumes: Vec<StaticVolumeRef>,
    pub max_y: f32,
}

/// Static collision level (`tCollisionLevel`, `g_c_glob.h:146-175`).
#[derive(Clone, Debug)]
pub struct CollisionLevel {
    pub min_x: f32,
    pub min_z: f32,
    pub max_x: f32,
    pub max_z: f32,
    pub cell_size_x: f32,
    pub cell_size_z: f32,
    pub width: usize,
    pub height: usize,
    pub dyn_cell_size: f32,
    pub grid_x: Vec<f32>,
    pub grid_z: Vec<f32>,
    pub cells: Vec<CollTreeCell>,
    pub trifaces: Vec<VolumeTriface>,
    pub xtobbs: Vec<VolumeXtobb>,
    pub aabbs: Vec<VolumeAabb>,
    pub spheres: Vec<VolumeSphere>,
    pub obbs: Vec<VolumeObb>,
    pub cylinders: Vec<VolumeCylinder>,
}

impl CollisionLevel {
    /// Creates an empty level with uniformly spaced `grid_x` / `grid_z` edges.
    pub fn new_uniform(
        min_x: f32,
        min_z: f32,
        max_x: f32,
        max_z: f32,
        width: usize,
        height: usize,
        dyn_cell_size: f32,
    ) -> Option<Self> {
        let cell_count = match width.checked_mul(height) {
            Some(n) if width > 0 && height > 0 && n <= MAX_GRID_CELLS => n,
            _ => return None,
        };
        if !min_x.is_finite()
            || !min_z.is_finite()
            || !max_x.is_finite()
            || !max_z.is_finite()
            || max_x <= min_x
            || max_z <= min_z
        {
            return None;
        }
        let cell_size_x = (max_x - min_x) / width as f32;
        let cell_size_z = (max_z - min_z) / height as f32;
        if !cell_size_x.is_finite()
            || !cell_size_z.is_finite()
            || cell_size_x <= 0.0
            || cell_size_z <= 0.0
        {
            return None;
        }
        let mut grid_x = Vec::with_capacity(width + 1);
        for i in 0..=width {
            grid_x.push(min_x + cell_size_x * i as f32);
        }
        let mut grid_z = Vec::with_capacity(height + 1);
        for i in 0..=height {
            grid_z.push(min_z + cell_size_z * i as f32);
        }
        let mut cells = Vec::with_capacity(cell_count);
        for _ in 0..cell_count {
            cells.push(CollTreeCell {
                volumes: Vec::new(),
                max_y: f32::NEG_INFINITY,
            });
        }
        Some(Self {
            min_x,
            min_z,
            max_x,
            max_z,
            cell_size_x,
            cell_size_z,
            width,
            height,
            dyn_cell_size,
            grid_x,
            grid_z,
            cells,
            trifaces: Vec::new(),
            xtobbs: Vec::new(),
            aabbs: Vec::new(),
            spheres: Vec::new(),
            obbs: Vec::new(),
            cylinders: Vec::new(),
        })
    }

    #[inline]
    pub fn cell_index(&self, x: usize, z: usize) -> Option<usize> {
        if x < self.width && z < self.height {
            z.checked_mul(self.width)?.checked_add(x)
        } else {
            None
        }
    }

    #[inline]
    pub fn get_cell(&self, x: usize, z: usize) -> Option<&CollTreeCell> {
        let idx = self.cell_index(x, z)?;
        self.cells.get(idx)
    }

    #[inline]
    pub fn volume_flags(&self, vol: StaticVolumeRef) -> Option<u32> {
        match vol {
            StaticVolumeRef::Triface(i) => self.trifaces.get(i).map(|v| v.flags),
            StaticVolumeRef::Xtobb(i) => self.xtobbs.get(i).map(|v| v.flags),
            StaticVolumeRef::Aabb(i) => self.aabbs.get(i).map(|v| v.flags),
            StaticVolumeRef::Sphere(i) => self.spheres.get(i).map(|v| v.flags),
            StaticVolumeRef::Obb(i) => self.obbs.get(i).map(|v| v.flags),
            StaticVolumeRef::Cylinder(i) => self.cylinders.get(i).map(|v| v.flags),
        }
    }

    /// Computes face coherence codes (`GrantCoherence`, `g_c_glob.cpp:46-103`).
    pub fn grant_coherence(&mut self) {
        for cell_idx in 0..self.cells.len() {
            let vol_len = self.cells[cell_idx].volumes.len();
            for i in 0..vol_len {
                let StaticVolumeRef::Triface(face_idx) = self.cells[cell_idx].volumes[i] else {
                    continue;
                };
                let Some(f) = self.trifaces.get_mut(face_idx) else {
                    continue;
                };
                if (f.flags & (VOLF_NONFACE | VOLF_DISABLED)) != 0 {
                    continue;
                }
                let nx = f.normal.x.abs();
                let ny = f.normal.y.abs();
                let nz = f.normal.z.abs();
                let axis = if nx > ny {
                    if nz > nx {
                        COHERENCE_AXIS_Z
                    } else {
                        COHERENCE_AXIS_X
                    }
                } else if nz > ny {
                    COHERENCE_AXIS_Z
                } else {
                    COHERENCE_AXIS_Y
                };
                let c = match axis {
                    COHERENCE_AXIS_Z => {
                        if (f.vertices[1].x - f.vertices[0].x).abs() < 1.0e-4_f32 {
                            COHERENCE_Z_UPRIGHT
                        } else {
                            COHERENCE_Z
                        }
                    }
                    COHERENCE_AXIS_Y => {
                        if (f.vertices[1].x - f.vertices[0].x).abs() < 1.0e-4_f32 {
                            COHERENCE_Y_ALONG_Z
                        } else if (f.vertices[1].z - f.vertices[0].z).abs() < 1.0e-4_f32 {
                            COHERENCE_Y_ALONG_X
                        } else {
                            COHERENCE_Y
                        }
                    }
                    _ => {
                        if (f.vertices[1].y - f.vertices[0].y).abs() < 1.0e-4_f32 {
                            COHERENCE_X_LEVEL
                        } else {
                            COHERENCE_X
                        }
                    }
                };
                f.flags = (f.flags & !VOLF_COHERENCE) | c;
            }
        }
    }
}

/// Line test state (`tCLineParam`, `g_c_glob.h:233-252`).
#[derive(Clone, Copy, Debug)]
pub struct LineParam {
    pub from: Vec3,
    pub dir: Vec3,
    pub min_x: f32,
    pub min_z: f32,
    pub max_x: f32,
    pub max_z: f32,
    pub to: Vec3,
    pub flags2: u32,
    pub flags: u32,
    pub t: f32,
    pub dir_sq: f32,
    pub normal: Vec3,
    pub hit: Option<CollisionHit>,
    pub walked: u8,
}

impl Default for LineParam {
    fn default() -> Self {
        Self {
            from: Vec3::ZERO,
            dir: Vec3::ZERO,
            min_x: 0.0,
            min_z: 0.0,
            max_x: 0.0,
            max_z: 0.0,
            to: Vec3::ZERO,
            flags2: VOLF_DISABLED,
            flags: 0,
            t: 1.0,
            dir_sq: 0.0,
            normal: Vec3::ZERO,
            hit: None,
            walked: 0,
        }
    }
}

/// Sphere test state (`tCSphereParam`, `g_c_glob.h:257-280`).
#[derive(Clone, Copy, Debug)]
pub struct SphereParam {
    pub from: Vec3,
    pub dir: Vec3,
    pub radius: f32,
    pub min_x: f32,
    pub min_z: f32,
    pub max_x: f32,
    pub max_z: f32,
    pub to: Vec3,
    pub dir_n: Vec3,
    pub flags2: u32,
    pub flags: u32,
    pub dist_sq: f32,
    pub side: Vec3,
    pub side_d_min: f32,
    pub side_d_max: f32,
    pub pos: Vec3,
    pub normal: Vec3,
    pub hit: Option<CollisionHit>,
}

impl Default for SphereParam {
    fn default() -> Self {
        Self {
            from: Vec3::ZERO,
            dir: Vec3::ZERO,
            radius: 0.0,
            min_x: 0.0,
            min_z: 0.0,
            max_x: 0.0,
            max_z: 0.0,
            to: Vec3::ZERO,
            dir_n: Vec3::new(0.0, 1.0, 0.0),
            flags2: VOLF_DISABLED,
            flags: 0,
            dist_sq: 0.0,
            side: Vec3::new(1.0, 0.0, 0.0),
            side_d_min: 0.0,
            side_d_max: 0.0,
            pos: Vec3::ZERO,
            normal: Vec3::ZERO,
            hit: None,
        }
    }
}

/// Box test state (`tCBoxParam`, `g_c_glob.h:209-222`).
#[derive(Clone, Copy, Debug, Default)]
pub struct BoxParam {
    pub bbox: BBox,
    pub center: Vec3,
    pub center2: Vec3,
    pub radius: f32,
    pub radius2: f32,
    pub flags: u32,
    pub flags2: u32,
}

/// Callback invoked by `TestSphereInVehicle` on dynamic hits (`gcCallback`, `g_colls.h:197`).
pub type NextCollCallback = fn(DynObjId, &mut SphereParam) -> i32;

// ---------------------------------------------------------------------------
// Internal numeric & grid helpers
// ---------------------------------------------------------------------------

#[inline]
fn f32_min(a: f32, b: f32) -> f32 {
    if a < b {
        a
    } else {
        b
    }
}

#[inline]
fn f32_max(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}

#[inline]
fn trunc_i32_safe(v: f32) -> i32 {
    if !v.is_finite() {
        return 0;
    }
    if v >= i32::MAX as f32 {
        i32::MAX
    } else if v <= i32::MIN as f32 {
        i32::MIN
    } else {
        v.trunc() as i32
    }
}

#[inline]
fn clamp_grid_bounds(min_val: i32, max_val: i32, limit: usize) -> (usize, usize) {
    let lim = limit.min(i32::MAX as usize) as i32;
    let lo = min_val.max(0).min(lim);
    let hi = if max_val < 0 { 0 } else { max_val.min(lim) };
    (lo as usize, hi as usize)
}

/// Dynamic grid cell range with `-1` / `+2` padding (`g_c_line.cpp:29-40`, `g_c_sph.cpp:100-111`).
fn dyn_grid_range(
    grid: &DynamicGrid,
    min_x: f32,
    max_x: f32,
    min_z: f32,
    max_z: f32,
) -> Option<(usize, usize, usize, usize)> {
    if !grid.cell_size_x.is_finite()
        || !grid.cell_size_z.is_finite()
        || grid.cell_size_x <= 0.0
        || grid.cell_size_z <= 0.0
        || !min_x.is_finite()
        || !max_x.is_finite()
        || !min_z.is_finite()
        || !max_z.is_finite()
    {
        return None;
    }
    let x0_raw = trunc_i32_safe((min_x - grid.min_x) / grid.cell_size_x - 1.0);
    let x1_raw = trunc_i32_safe((max_x - grid.min_x) / grid.cell_size_x + 2.0);
    let z0_raw = trunc_i32_safe((min_z - grid.min_z) / grid.cell_size_z - 1.0);
    let z1_raw = trunc_i32_safe((max_z - grid.min_z) / grid.cell_size_z + 2.0);
    let (x0, x1) = clamp_grid_bounds(x0_raw, x1_raw, grid.width);
    let (z0, z1) = clamp_grid_bounds(z0_raw, z1_raw, grid.height);
    Some((x0, x1, z0, z1))
}

/// Static level grid cell range (`g_c_line.cpp:659-672`).
fn level_grid_range(
    level: &CollisionLevel,
    min_x: f32,
    max_x: f32,
    min_z: f32,
    max_z: f32,
) -> Option<(usize, usize, usize, usize)> {
    if !level.cell_size_x.is_finite()
        || !level.cell_size_z.is_finite()
        || level.cell_size_x <= 0.0
        || level.cell_size_z <= 0.0
        || !min_x.is_finite()
        || !max_x.is_finite()
        || !min_z.is_finite()
        || !max_z.is_finite()
    {
        return None;
    }
    let fx = 1.0 / level.cell_size_x;
    let fz = 1.0 / level.cell_size_z;
    let x0_raw = trunc_i32_safe((min_x - level.min_x) * fx);
    let x1_raw = trunc_i32_safe((max_x - level.min_x) * fx + 1.0);
    let z0_raw = trunc_i32_safe((min_z - level.min_z) * fz);
    let z1_raw = trunc_i32_safe((max_z - level.min_z) * fz + 1.0);
    let (x0, x1) = clamp_grid_bounds(x0_raw, x1_raw, level.width);
    let (z0, z1) = clamp_grid_bounds(z0_raw, z1_raw, level.height);
    Some((x0, x1, z0, z1))
}

#[inline]
fn get_bbox_corners(bbox: BBox) -> BBoxCorners {
    let mut c = [Vec3::ZERO; 8];
    let mut idx = 0;
    for i in 0..2 {
        for j in 0..2 {
            let x = if i != 0 { bbox.min.x } else { bbox.max.x };
            let y = if j != 0 { bbox.min.y } else { bbox.max.y };
            c[idx] = Vec3::new(x, y, bbox.min.z);
            idx += 1;
            c[idx] = Vec3::new(x, y, bbox.max.z);
            idx += 1;
        }
    }
    c
}

#[inline]
fn widen_minmax(v: f32, min: &mut f32, max: &mut f32) {
    if v < *min {
        *min = v;
    }
    if v > *max {
        *max = v;
    }
}

#[inline]
fn sweep_aabb_overlaps(from: Vec3, dir: Vec3, radius: f32, min: Vec3, max: Vec3) -> bool {
    let to = from + dir;
    let lo = min - Vec3::splat(radius);
    let hi = max + Vec3::splat(radius);
    if to.x > from.x {
        if to.x < lo.x || from.x > hi.x {
            return false;
        }
    } else if from.x < lo.x || to.x > hi.x {
        return false;
    }
    if to.z > from.z {
        if to.z < lo.z || from.z > hi.z {
            return false;
        }
    } else if from.z < lo.z || to.z > hi.z {
        return false;
    }
    if to.y > from.y {
        if to.y < lo.y || from.y > hi.y {
            return false;
        }
    } else if from.y < lo.y || to.y > hi.y {
        return false;
    }
    true
}

#[inline]
fn quad_edge_sign(axis: Vec3, cross_vec: Vec3, a: Vec3, b: Vec3) -> f32 {
    axis.dot(a.cross(b)) + (a - b).dot(cross_vec)
}

// ---------------------------------------------------------------------------
// Main `g_collision` state and query methods
// ---------------------------------------------------------------------------

/// Safe Rust behavioral port of `g_collision` (`g_colls.h:202-418`).
#[derive(Debug)]
pub struct CollisionQueries {
    /// Sliding sphere contacts (`contacts[20]`, `g_colls.h:381`).
    pub contacts: [SlideContact; MAX_SLIDE_CONTACTS],
    /// Number of valid entries in `contacts` (`g_colls.h:382`).
    pub num_contacts: usize,
    /// Loaded static collision level (`level`, `g_colls.h:383`).
    pub level: Option<CollisionLevel>,
    /// Byte size recorded on load (`level_size`, `g_colls.h:384`).
    pub level_size: u32,
    /// Dynamic object spatial grid (`dyn_grid`, `g_colls.h:385`).
    pub dyn_grid: Option<DynamicGrid>,
    /// Pool of dynamic cells referenced by `DynCellId`.
    pub dyn_cells: Vec<DynamicCell>,
    /// Storage for dynamic collision objects referenced by `DynObjId`.
    pub dyn_objects: Vec<DynamicCollObject>,
    /// Recycled empty cells (`free_cells`, `g_colls.h:387`).
    pub free_cells: Vec<DynCellId>,
    /// Cells queued for emptiness check by `DynOptimizeTick` (`dyn_queue`, `g_colls.h:389`).
    pub dyn_queue: Vec<DynCellId>,
    /// Callback consulted by `TestSphereInVehicle` (`next_coll_callback`, `g_colls.h:392`).
    pub next_coll_callback: Option<NextCollCallback>,
    /// Dynamic objects excluded from the next test (`next_coll_owners`, `g_colls.h:394-395`).
    pub next_coll_owners: Vec<DynObjId>,
    /// Whether `SphereInDynamics` notifies `ACTOR_SCATTER` objects (`push_scatter`, `g_colls.h:398`).
    pub push_scatter: bool,
    /// Actor stepping along tracks in `LineInDynamics` (`step_actor`, `g_colls.h:401`).
    pub step_actor: Option<u32>,
    /// Last hit position recorded by `TestSphereInVehicle` (`vehicle_hit_pos`, `g_colls.h:405`).
    pub vehicle_hit_pos: Vec3,
    /// Last static tree cell visited (`last_cell`, `last_x`, `last_z`, `g_colls.h:408-409`).
    pub last_cell: Option<usize>,
    pub last_x: i32,
    pub last_z: i32,
    /// Squared distance of last sphere hit (`lastSphereDistance`, `g_c_sph.cpp:85`).
    pub last_sphere_distance: f32,
    /// Deterministic MSVC-compatible LCG state used for `COLF2_SHOT_PASS_HALF`.
    pub rng_state: u32,
    /// Recorded `DYNCOLL_TRACK` hits passed to `step_actor->cbCollTester`.
    pub track_hits: Vec<(u32, DynObjId)>,
    /// Recorded `DYNCOLL_SCATTER` hits passed to `C_scatter::LineHit`.
    pub scatter_hits: Vec<ScatterHitEvent>,
    /// Last return code from `next_coll_callback` if invoked.
    pub last_callback_result: Option<i32>,
}

impl Default for CollisionQueries {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for CollisionQueries {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl CollisionQueries {
    /// Port of `g_collision::g_collision` (`Game.exe` RVA `0x1c4fa0`, VA `0x005c4fa0`,
    /// `game/collision/g_colls.h:207-210`).
    pub fn new() -> Self {
        Self {
            contacts: [SlideContact::default(); MAX_SLIDE_CONTACTS],
            num_contacts: 0,
            level: None,
            level_size: 0,
            dyn_grid: None,
            dyn_cells: Vec::new(),
            dyn_objects: Vec::new(),
            free_cells: Vec::new(),
            dyn_queue: Vec::new(),
            next_coll_callback: None,
            next_coll_owners: Vec::new(),
            push_scatter: false,
            step_actor: None,
            vehicle_hit_pos: Vec3::ZERO,
            last_cell: None,
            last_x: 0,
            last_z: 0,
            last_sphere_distance: 0.0,
            rng_state: 1,
            track_hits: Vec::new(),
            scatter_hits: Vec::new(),
            last_callback_result: None,
        }
    }

    /// Port of `g_collision::~g_collision` (`Game.exe` RVA `0x1c2880`, VA `0x005c2880`,
    /// `game/collision/g_colls.h:420-422`).
    pub fn destroy(&mut self) {
        self.dyn_wipe_out();
        self.free_cells.clear();
        self.dyn_queue.clear();
        self.dyn_cells.clear();
        self.dyn_objects.clear();
        self.next_coll_owners.clear();
        self.next_coll_callback = None;
        self.level = None;
        self.level_size = 0;
        self.dyn_grid = None;
        self.num_contacts = 0;
        self.step_actor = None;
        self.push_scatter = false;
        self.last_cell = None;
        self.last_x = 0;
        self.last_z = 0;
        self.track_hits.clear();
        self.scatter_hits.clear();
    }

    /// Sets the deterministic RNG seed used for `COLF2_SHOT_PASS_HALF`.
    pub fn set_rng_seed(&mut self, seed: u32) {
        self.rng_state = seed;
    }

    #[inline]
    fn next_rand(&mut self) -> u32 {
        self.rng_state = self.rng_state.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.rng_state >> 16) & 0x7fff
    }

    /// Installs a static collision level and optionally creates the dynamic grid over its bounds.
    pub fn set_level(&mut self, mut level: CollisionLevel, with_dyn: bool) {
        self.step_actor = None;
        self.delete_colls_level();
        level.grant_coherence();
        if with_dyn {
            let dyn_cell = if level.dyn_cell_size.is_finite() && level.dyn_cell_size > 0.0 {
                level.dyn_cell_size
            } else {
                level.cell_size_x.max(1.0)
            };
            let w = trunc_i32_safe((level.max_x - level.min_x) / dyn_cell).max(1) as usize;
            let h = trunc_i32_safe((level.max_z - level.min_z) / dyn_cell).max(1) as usize;
            let _ = self.init_dyn_grid(level.min_x, level.min_z, level.max_x, level.max_z, w, h);
        }
        self.level = Some(level);
    }

    /// Initializes the dynamic spatial grid over `[min_x, max_x] x [min_z, max_z]`.
    pub fn init_dyn_grid(
        &mut self,
        min_x: f32,
        min_z: f32,
        max_x: f32,
        max_z: f32,
        width: usize,
        height: usize,
    ) -> bool {
        let w = width.max(1);
        let h = height.max(1);
        let cell_count = match w.checked_mul(h) {
            Some(n) if n <= MAX_GRID_CELLS => n,
            _ => return false,
        };
        if !min_x.is_finite()
            || !min_z.is_finite()
            || !max_x.is_finite()
            || !max_z.is_finite()
            || max_x <= min_x
            || max_z <= min_z
        {
            return false;
        }
        let cell_size_x = (max_x - min_x) / w as f32;
        let cell_size_z = (max_z - min_z) / h as f32;
        if !cell_size_x.is_finite()
            || !cell_size_z.is_finite()
            || cell_size_x <= 0.0
            || cell_size_z <= 0.0
        {
            return false;
        }
        self.dyn_grid = Some(DynamicGrid {
            min_x,
            min_z,
            cell_size_x,
            cell_size_z,
            width: w,
            height: h,
            cells: vec![None; cell_count],
        });
        self.dyn_cells.clear();
        self.free_cells.clear();
        self.dyn_queue.clear();
        true
    }

    /// Registers a new dynamic collision object and returns its handle.
    pub fn add_dynamic_object(&mut self, obj: DynamicCollObject) -> DynObjId {
        let id = DynObjId(self.dyn_objects.len());
        self.dyn_objects.push(obj);
        id
    }

    /// Port of `g_collision::DynInsert` (`g_c_glob.cpp:341-371`).
    pub fn dyn_insert(&mut self, obj_id: DynObjId) {
        let Some(grid) = self.dyn_grid.as_ref() else {
            return;
        };
        let Some(obj) = self.dyn_objects.get(obj_id.0) else {
            return;
        };
        if obj.cell.is_some() {
            return;
        }
        if !grid.cell_size_x.is_finite()
            || !grid.cell_size_z.is_finite()
            || grid.cell_size_x <= 0.0
            || grid.cell_size_z <= 0.0
            || !obj.bsphere.pos.is_finite()
        {
            return;
        }
        let mut x = trunc_i32_safe((obj.bsphere.pos.x - grid.min_x) / grid.cell_size_x);
        let mut y = trunc_i32_safe((obj.bsphere.pos.z - grid.min_z) / grid.cell_size_z);
        if x < 0 {
            x = 0;
        }
        if y < 0 {
            y = 0;
        }
        let x_u = (x as usize).min(grid.width.saturating_sub(1));
        let y_u = (y as usize).min(grid.height.saturating_sub(1));
        let slot = x_u + y_u * grid.width;

        let cell_id = match grid.cells.get(slot).copied().flatten() {
            Some(existing) => existing,
            None => {
                let cid = if let Some(reused) = self.free_cells.pop() {
                    if let Some(c) = self.dyn_cells.get_mut(reused.0) {
                        c.x = x_u as i32;
                        c.y = y_u as i32;
                        c.alive = true;
                    }
                    reused
                } else {
                    let cid = DynCellId(self.dyn_cells.len());
                    self.dyn_cells.push(DynamicCell {
                        x: x_u as i32,
                        y: y_u as i32,
                        objects: Vec::with_capacity(8),
                        alive: true,
                    });
                    cid
                };
                if let Some(g) = self.dyn_grid.as_mut() {
                    if let Some(entry) = g.cells.get_mut(slot) {
                        *entry = Some(cid);
                    }
                }
                cid
            }
        };
        if let Some(cell) = self.dyn_cells.get_mut(cell_id.0) {
            cell.objects.push(obj_id);
        }
        if let Some(o) = self.dyn_objects.get_mut(obj_id.0) {
            o.cell = Some(cell_id);
        }
    }

    /// Port of `g_collision::DynErase` (`g_c_glob.cpp:375-391`).
    pub fn dyn_erase(&mut self, obj_id: DynObjId) {
        if self.dyn_grid.is_none() {
            return;
        }
        let Some(cell_id) = self.dyn_objects.get(obj_id.0).and_then(|o| o.cell) else {
            return;
        };
        if let Some(cell) = self.dyn_cells.get_mut(cell_id.0) {
            if let Some(pos) = cell.objects.iter().position(|&id| id == obj_id) {
                cell.objects.remove(pos);
                if cell.objects.is_empty() {
                    self.dyn_queue.push(cell_id);
                }
            }
        }
        if let Some(obj) = self.dyn_objects.get_mut(obj_id.0) {
            obj.cell = None;
        }
    }

    /// Port of `g_collision::DynSetNextCollOwner` (`g_c_glob.cpp:443-454`).
    pub fn dyn_set_next_coll_owner(
        &mut self,
        obj: Option<DynObjId>,
        callback: Option<NextCollCallback>,
    ) {
        self.next_coll_owners.clear();
        if let Some(id) = obj {
            self.next_coll_owners.push(id);
        }
        self.next_coll_callback = callback;
    }

    /// Port of `g_collision::DynSetNextCollOwnerMult` (`g_c_glob.cpp:458-466`).
    pub fn dyn_set_next_coll_owner_mult(
        &mut self,
        objs: &[DynObjId],
        callback: Option<NextCollCallback>,
    ) {
        self.next_coll_owners.clear();
        self.next_coll_owners.extend_from_slice(objs);
        self.next_coll_callback = callback;
    }

    /// Port of `g_collision::DeleteCollsLevel` (`g_c_glob.cpp:23-40`).
    pub fn delete_colls_level(&mut self) {
        self.level = None;
        if self.dyn_grid.is_some() {
            self.dyn_grid = None;
            self.free_cells.clear();
            self.dyn_queue.clear();
        }
    }

    /// Port of `g_collision::DynOptimizeTick` (`Game.exe` RVA `0x1c3610`, VA `0x005c3610`,
    /// `game/collision/g_c_glob.cpp:324-336`).
    pub fn dyn_optimize_tick(&mut self) {
        while let Some(cell_id) = self.dyn_queue.pop() {
            let Some(cell) = self.dyn_cells.get_mut(cell_id.0) else {
                continue;
            };
            if cell.alive && cell.objects.is_empty() {
                cell.alive = false;
                let x = cell.x;
                let y = cell.y;
                if let Some(grid) = self.dyn_grid.as_mut() {
                    if x >= 0 && y >= 0 {
                        let xu = x as usize;
                        let yu = y as usize;
                        if xu < grid.width && yu < grid.height {
                            if let Some(slot) = grid.cells.get_mut(xu + yu * grid.width) {
                                *slot = None;
                            }
                        }
                    }
                }
                self.free_cells.push(cell_id);
            }
        }
    }

    /// Port of `g_collision::DynWipeOut` (`Game.exe` RVA `0x1c3da0`, VA `0x005c3da0`,
    /// `game/collision/g_c_glob.cpp:471-519`).
    pub fn dyn_wipe_out(&mut self) {
        let Some(grid) = self.dyn_grid.as_mut() else {
            return;
        };
        let width = grid.width;
        let height = grid.height;
        for y in 0..height {
            for x in 0..width {
                let slot = x + y * width;
                if let Some(cell_id) = grid.cells.get(slot).copied().flatten() {
                    if let Some(cell) = self.dyn_cells.get_mut(cell_id.0) {
                        if !cell.objects.is_empty() {
                            for &obj_id in &cell.objects {
                                if let Some(obj) = self.dyn_objects.get_mut(obj_id.0) {
                                    obj.cell = None;
                                }
                            }
                            cell.objects.clear();
                            self.dyn_queue.push(cell_id);
                            grid.cells[slot] = None;
                        }
                    }
                }
            }
        }
        let mut unique_cells: Vec<DynCellId> = Vec::new();
        for &cid in &self.free_cells {
            if !unique_cells.contains(&cid) {
                unique_cells.push(cid);
            }
        }
        self.free_cells.clear();
        for &cid in &self.dyn_queue {
            if !unique_cells.contains(&cid) {
                unique_cells.push(cid);
            }
        }
        self.dyn_queue.clear();
        for cid in unique_cells {
            if let Some(cell) = self.dyn_cells.get_mut(cid.0) {
                cell.objects.clear();
                cell.alive = false;
            }
        }
    }

    /// Port of `g_collision::GameDone` (`Game.exe` RVA `0x1d5900`, VA `0x005d5900`,
    /// `game/collision/g_colls.cpp:27-31`).
    pub fn game_done(&mut self) {
        self.dyn_wipe_out();
        self.delete_colls_level();
    }

    #[inline]
    fn is_excluded_owner(&self, obj_id: DynObjId) -> bool {
        self.next_coll_owners.iter().rev().any(|&id| id == obj_id)
    }

    fn hit_header_flags(&self, hit: CollisionHit) -> u32 {
        match hit {
            CollisionHit::Dynamic(id) => self.dyn_objects.get(id.0).map_or(0, |o| o.coll_type),
            CollisionHit::Static(vol) => self
                .level
                .as_ref()
                .and_then(|l| l.volume_flags(vol))
                .unwrap_or(0),
        }
    }

    // -----------------------------------------------------------------------
    // Sphere-sphere and curve intersection tests
    // -----------------------------------------------------------------------

    /// Port of `g_collision::TestSphereSphere` (`Game.exe` RVA `0x29c60`, VA `0x00429c60`,
    /// `game/collision/g_colls.h:328-351`).
    pub fn test_sphere_sphere(p0: Vec3, d0: Vec3, r0: f32, p1: Vec3, d1: Vec3, r1: f32) -> f32 {
        let dp = p1 - p0;
        let dv = d1 - d0;
        let r = r0 + r1;
        if !dp.is_finite() || !dv.is_finite() || !r.is_finite() {
            return -1.0;
        }
        let dp_sq = dp.dot(dp);
        if dp_sq <= r * r {
            return 0.0;
        }
        let a = dv.dot(dv);
        if !a.is_finite() || a <= 0.0 {
            return -1.0;
        }
        let b = 2.0 * dv.dot(dp);
        let c = dp_sq - r * r;
        let disc = b * b - 4.0 * a * c;
        if !disc.is_finite() {
            return -1.0;
        }
        if disc < 0.0 {
            return disc;
        }
        let s = disc.sqrt();
        let denom = 2.0 * a;
        if denom == 0.0 || !denom.is_finite() {
            return -1.0;
        }
        let inv = 1.0 / denom;
        let t1 = (-b + s) * inv;
        let t2 = (-b - s) * inv;
        if t1 < t2 {
            t1
        } else {
            t2
        }
    }

    /// Port of `g_collision::TestSphereCurve` (`Game.exe` RVA `0x97710`, VA `0x00497710`,
    /// `game/vehicles/C_railway.cpp:4662-4685`).
    pub fn test_sphere_curve(
        pos: Vec3,
        dir: Vec3,
        r0: f32,
        curve: &[CurveSpherePoint],
        r1: f32,
    ) -> f32 {
        let mut best = 1000.0_f32;
        if curve.len() >= 2 {
            for pair in curve.windows(2) {
                let a = pair[0];
                let a1 = pair[1];
                let dt = a1.t - a.t;
                if !dt.is_finite() {
                    continue;
                }
                let t_seg = Self::test_sphere_sphere(
                    pos + dir * a.t,
                    dir * dt,
                    r0,
                    a.pos,
                    a1.pos - a.pos,
                    r1,
                );
                let t = t_seg * dt + a.t;
                if t.is_finite() && t >= 0.0 {
                    if t < best {
                        best = t;
                    } else {
                        break;
                    }
                }
            }
        }
        best
    }

    /// Port of `g_collision::TestCurveCurve` (`Game.exe` RVA `0x1d4a00`, VA `0x005d4a00`,
    /// `game/collision/g_c_sph.cpp:1568-1611`).
    pub fn test_curve_curve(
        c0: &[CurveSpherePoint],
        r0: f32,
        c1: &[CurveSpherePoint],
        r1: f32,
    ) -> f32 {
        let mut best = f32::MAX;
        if c0.len() < 2 || c1.len() < 2 {
            return best;
        }
        let mut i0 = 0usize;
        let mut i1 = 0usize;
        while i0 + 1 < c0.len() && i1 + 1 < c1.len() {
            let a = c0[i0];
            let a1 = c0[i0 + 1];
            let b = c1[i1];
            let b1 = c1[i1 + 1];
            let dt0 = a1.t - a.t;
            let dt1 = b1.t - b.t;
            if dt0.is_finite() && dt1.is_finite() && dt0.abs() > MRG_ZERO && dt1.abs() > MRG_ZERO {
                let f0 = 1.0 / dt0;
                let f1 = 1.0 / dt1;
                let mut d0 = a1.pos - a.pos;
                d0 *= f0;
                let mut d1 = b1.pos - b.pos;
                d1 *= f1;
                let p0 = a.pos - d0 * a.t;
                let p1 = b.pos - d1 * b.t;
                let t = Self::test_sphere_sphere(p0, d0, r0, p1, d1, r1);
                if t.is_finite() && t >= a.t && t >= b.t {
                    if t <= a1.t && t <= b1.t {
                        if t < best {
                            best = t;
                        } else {
                            break;
                        }
                    } else if t > best {
                        break;
                    }
                }
            }
            if a1.t < b1.t {
                i0 += 1;
            } else {
                i1 += 1;
            }
        }
        best
    }

    // -----------------------------------------------------------------------
    // Line queries (`g_c_line.cpp`, `g_colls.cpp`)
    // -----------------------------------------------------------------------

    /// Port of `g_collision::LineInAABox` (`g_c_line.cpp:256-324`).
    pub fn line_in_aa_box(min: Vec3, max: Vec3, p: &mut LineParam) -> bool {
        let dy = p.dir.y;
        if dy.is_finite() && dy.abs() > MRG_ZERO {
            let t = if dy > 0.0 {
                (min.y - p.from.y) / dy
            } else {
                (max.y - p.from.y) / dy
            };
            if t > 1.0 {
                return false;
            }
            if t < p.t && t > 0.0 {
                let v = p.from + p.dir * t;
                if v.x >= min.x && v.x <= max.x && v.z >= min.z && v.z <= max.z {
                    p.normal = if dy > 0.0 {
                        Vec3::new(0.0, 1.0, 0.0)
                    } else {
                        Vec3::new(0.0, -1.0, 0.0)
                    };
                    p.t = t;
                    return true;
                }
            }
        }
        let dx = p.dir.x;
        if dx.is_finite() && dx.abs() > MRG_ZERO {
            let t = if dx > 0.0 {
                (min.x - p.from.x) / dx
            } else {
                (max.x - p.from.x) / dx
            };
            if t > 1.0 {
                return false;
            }
            if t < p.t && t > 0.0 {
                let v = p.from + p.dir * t;
                if v.y >= min.y && v.y <= max.y && v.z >= min.z && v.z <= max.z {
                    p.normal = if dx > 0.0 {
                        Vec3::new(1.0, 0.0, 0.0)
                    } else {
                        Vec3::new(-1.0, 0.0, 0.0)
                    };
                    p.t = t;
                    return true;
                }
            }
        }
        let dz = p.dir.z;
        if dz.is_finite() && dz.abs() > MRG_ZERO {
            let t = if dz > 0.0 {
                (min.z - p.from.z) / dz
            } else {
                (max.z - p.from.z) / dz
            };
            if t > 1.0 || t >= p.t {
                return false;
            }
            if t > 0.0 {
                let v = p.from + p.dir * t;
                if v.y >= min.y && v.y <= max.y && v.x >= min.x && v.x <= max.x {
                    p.normal = if dz > 0.0 {
                        Vec3::new(0.0, 0.0, 1.0)
                    } else {
                        Vec3::new(0.0, 0.0, -1.0)
                    };
                    p.t = t;
                    return true;
                }
            }
        }
        false
    }

    /// Port of `g_collision::LineInAABoxInverted` (`Game.exe` RVA `0x1c5ec0`, VA `0x005c5ec0`,
    /// `game/collision/g_c_line.cpp:331-382`).
    pub fn line_in_aa_box_inverted(min: Vec3, max: Vec3, p: &mut LineParam) -> bool {
        let dy = p.dir.y;
        if dy.is_finite() && dy.abs() > MRG_ZERO {
            let t = if dy < 0.0 {
                (min.y - p.from.y) / dy
            } else {
                (max.y - p.from.y) / dy
            };
            if t.is_finite() && t < p.t && t > 0.0 {
                p.normal = if dy > 0.0 {
                    Vec3::new(0.0, 1.0, 0.0)
                } else {
                    Vec3::new(0.0, -1.0, 0.0)
                };
                p.t = t;
                return true;
            }
        }
        let dx = p.dir.x;
        if dx.is_finite() && dx.abs() > MRG_ZERO {
            let t = if dx < 0.0 {
                (min.x - p.from.x) / dx
            } else {
                (max.x - p.from.x) / dx
            };
            if t.is_finite() && t < p.t && t > 0.0 {
                p.normal = if dx > 0.0 {
                    Vec3::new(1.0, 0.0, 0.0)
                } else {
                    Vec3::new(-1.0, 0.0, 0.0)
                };
                p.t = t;
                return true;
            }
        }
        let dz = p.dir.z;
        if dz.is_finite() && dz.abs() > MRG_ZERO {
            let t = if dz < 0.0 {
                (min.z - p.from.z) / dz
            } else {
                (max.z - p.from.z) / dz
            };
            if t.is_finite() && t < p.t && t > 0.0 {
                p.normal = if dz > 0.0 {
                    Vec3::new(0.0, 0.0, 1.0)
                } else {
                    Vec3::new(0.0, 0.0, -1.0)
                };
                p.t = t;
                return true;
            }
        }
        false
    }

    /// Port of `g_collision::LineInDynamics` (`g_c_line.cpp:26-128`).
    pub fn line_in_dynamics(&mut self, p: &mut LineParam) -> bool {
        let Some(grid) = self.dyn_grid.as_ref() else {
            return false;
        };
        let Some((x0, x1, z0, z1)) = dyn_grid_range(grid, p.min_x, p.max_x, p.min_z, p.max_z)
        else {
            return false;
        };
        let width = grid.width;
        let mut hit = false;
        for z in z0..z1 {
            for x in x0..x1 {
                let Some(cell_id) = self
                    .dyn_grid
                    .as_ref()
                    .and_then(|g| g.cells.get(x + z * width).copied().flatten())
                else {
                    continue;
                };
                let obj_count = self.dyn_cells.get(cell_id.0).map_or(0, |c| c.objects.len());
                for oi in 0..obj_count {
                    let obj_id = self.dyn_cells[cell_id.0].objects[oi];
                    let Some(obj) = self.dyn_objects.get(obj_id.0).copied() else {
                        continue;
                    };
                    if (obj.flags & p.flags) != 0 || self.is_excluded_owner(obj_id) {
                        continue;
                    }
                    let bs = obj.bsphere;
                    if bs.pos.distance_to_line(p.from, p.dir) > bs.radius {
                        continue;
                    }
                    if bs.pos.x + bs.radius < p.min_x
                        || bs.pos.x - bs.radius > p.max_x
                        || bs.pos.z + bs.radius < p.min_z
                        || bs.pos.z - bs.radius > p.max_z
                    {
                        continue;
                    }
                    match obj.coll_type & DYNCOLL_TYPE {
                        DYNCOLL_TRACK => {
                            if let Some(actor) = self.step_actor {
                                self.track_hits.push((actor, obj_id));
                            }
                        }
                        DYNCOLL_SPHERE | DYNCOLL_SPHERE_OUTSIDE => {
                            if !p.dir_sq.is_finite() || p.dir_sq <= 0.0 {
                                continue;
                            }
                            let d = bs.pos - p.from;
                            let b = d.dot(p.dir);
                            let r = bs.radius;
                            let disc = b * b - (d.square() - r * r) * p.dir_sq;
                            if !disc.is_finite() || disc < 0.0 {
                                continue;
                            }
                            let t = (b - disc.sqrt()) / p.dir_sq;
                            if !t.is_finite() || t < 0.0 || t >= p.t {
                                continue;
                            }
                            p.normal = bs.pos - (p.from + p.dir * t);
                            p.t = t;
                            p.hit = Some(CollisionHit::Dynamic(obj_id));
                            hit = true;
                        }
                        DYNCOLL_AABB => {
                            if Self::line_in_aa_box(obj.bbox.min, obj.bbox.max, p) {
                                p.hit = Some(CollisionHit::Dynamic(obj_id));
                                hit = true;
                            }
                        }
                        DYNCOLL_OBB => {
                            let mut lp = *p;
                            lp.from = lp.from.mul_matrix(&obj.inv_matrix);
                            lp.to = lp.to.mul_matrix(&obj.inv_matrix);
                            lp.dir = lp.to - lp.from;
                            if Self::line_in_aa_box(obj.bbox.min, obj.bbox.max, &mut lp) {
                                p.t = lp.t;
                                p.normal = lp.normal.rotate_by_matrix(&obj.matrix);
                                p.hit = Some(CollisionHit::Dynamic(obj_id));
                                hit = true;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        hit
    }

    /// Port of `g_collision::LineInDynamicsInnerDyn` (`Game.exe` RVA `0x1c5580`, VA `0x005c5580`,
    /// `game/collision/g_c_line.cpp:134-248`).
    pub fn line_in_dynamics_inner_dyn(&mut self, p: &mut LineParam) -> bool {
        let Some(grid) = self.dyn_grid.as_ref() else {
            return false;
        };
        let Some((x0, x1, z0, z1)) = dyn_grid_range(grid, p.min_x, p.max_x, p.min_z, p.max_z)
        else {
            return false;
        };
        let width = grid.width;
        let mut hit = false;
        for z in z0..z1 {
            for x in x0..x1 {
                let Some(cell_id) = self
                    .dyn_grid
                    .as_ref()
                    .and_then(|g| g.cells.get(x + z * width).copied().flatten())
                else {
                    continue;
                };
                let obj_count = self.dyn_cells.get(cell_id.0).map_or(0, |c| c.objects.len());
                for oi in 0..obj_count {
                    let obj_id = self.dyn_cells[cell_id.0].objects[oi];
                    let Some(obj) = self.dyn_objects.get(obj_id.0).copied() else {
                        continue;
                    };
                    if (obj.flags & p.flags) != 0 || self.is_excluded_owner(obj_id) {
                        continue;
                    }
                    let bs = obj.bsphere;
                    if bs.pos.distance_to_line(p.from, p.dir) > bs.radius {
                        continue;
                    }
                    if bs.pos.x + bs.radius < p.min_x
                        || bs.pos.x - bs.radius > p.max_x
                        || bs.pos.z + bs.radius < p.min_z
                        || bs.pos.z - bs.radius > p.max_z
                    {
                        continue;
                    }
                    match obj.coll_type & DYNCOLL_TYPE {
                        DYNCOLL_SCATTER => {
                            if obj.owner_type == ACTOR_SCATTER {
                                self.scatter_hits.push(ScatterHitEvent {
                                    object: obj_id,
                                    dir: p.dir,
                                });
                            }
                        }
                        DYNCOLL_SPHERE | DYNCOLL_SPHERE_OUTSIDE => {
                            let d = bs.pos - p.from;
                            let r2 = bs.radius * bs.radius;
                            let sq = d.square();
                            if sq < r2 {
                                p.normal = bs.pos - p.from;
                                p.t = 0.0;
                                p.hit = Some(CollisionHit::Dynamic(obj_id));
                                hit = true;
                                continue;
                            }
                            if !p.dir_sq.is_finite() || p.dir_sq <= 0.0 {
                                continue;
                            }
                            let b = d.dot(p.dir);
                            let disc = b * b - (sq - r2) * p.dir_sq;
                            if !disc.is_finite() || disc < 0.0 {
                                continue;
                            }
                            let t = (b - disc.sqrt()) / p.dir_sq;
                            if !t.is_finite() || t < 0.0 || t >= p.t {
                                continue;
                            }
                            p.normal = bs.pos - (p.from + p.dir * t);
                            p.t = t;
                            p.hit = Some(CollisionHit::Dynamic(obj_id));
                            hit = true;
                        }
                        DYNCOLL_AABB => {
                            if Self::line_in_aa_box(obj.bbox.min, obj.bbox.max, p) {
                                p.hit = Some(CollisionHit::Dynamic(obj_id));
                                hit = true;
                            }
                        }
                        DYNCOLL_OBB => {
                            let mut lp = *p;
                            lp.from = lp.from.mul_matrix(&obj.inv_matrix);
                            lp.to = lp.to.mul_matrix(&obj.inv_matrix);
                            lp.dir = lp.to - lp.from;
                            if Self::line_in_aa_box(obj.bbox.min, obj.bbox.max, &mut lp) {
                                p.t = lp.t;
                                p.normal = lp.normal.rotate_by_matrix(&obj.matrix);
                                p.hit = Some(CollisionHit::Dynamic(obj_id));
                                hit = true;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        hit
    }

    /// Port of `g_collision::LineInNonface` (`g_c_line.cpp:393-500`).
    fn line_in_nonface(level: &CollisionLevel, vol: StaticVolumeRef, p: &mut LineParam) -> bool {
        match vol {
            StaticVolumeRef::Cylinder(idx) => {
                let Some(cyl) = level.cylinders.get(idx) else {
                    return false;
                };
                let c = Vec3::new(cyl.x, 0.0, cyl.z);
                let a = Vec3::new(c.x - p.from.x, 0.0, c.z - p.from.z);
                let mut d = p.dir;
                d.y = 0.0;
                let len = d.magnitude();
                if !len.is_finite() || len.abs() < MRG_ZERO {
                    return false;
                }
                let inv = 1.0 / len;
                d *= inv;
                let dot = a.dot(d);
                let disc = cyl.radius * cyl.radius - (a.square() - dot * dot);
                if !disc.is_finite() || disc < 0.0 {
                    return false;
                }
                let t = (dot - disc.sqrt()) * inv;
                if !t.is_finite() || t < 0.0 || t >= p.t {
                    return false;
                }
                let pos = p.from + p.dir * t;
                p.normal = Vec3::new(cyl.x, 0.0, cyl.z) - pos;
                p.normal.y = 0.0;
                p.t = t;
                p.hit = Some(CollisionHit::Static(vol));
                true
            }
            StaticVolumeRef::Obb(idx) => {
                let Some(obb) = level.obbs.get(idx) else {
                    return false;
                };
                let mut lp = *p;
                lp.from = lp.from.mul_matrix(&obb.inv_matrix);
                lp.to = lp.to.mul_matrix(&obb.inv_matrix);
                lp.dir = lp.to - lp.from;
                if lp.dir.y.is_finite() && lp.dir.y.abs() > MRG_ZERO {
                    let t = -lp.from.y / lp.dir.y;
                    if t.is_finite() && t < p.t && t > 0.0 {
                        let v = lp.from + lp.dir * t;
                        if v.x >= obb.extents.min.x
                            && v.x <= obb.extents.max.x
                            && v.z >= obb.extents.min.z
                            && v.z <= obb.extents.max.z
                        {
                            p.t = t;
                            let axis = if lp.dir.y > 0.0 {
                                Vec3::new(0.0, 1.0, 0.0)
                            } else {
                                Vec3::new(0.0, -1.0, 0.0)
                            };
                            p.normal = axis.rotate_by_matrix(&obb.matrix);
                            p.hit = Some(CollisionHit::Static(vol));
                            return true;
                        }
                    }
                }
                false
            }
            StaticVolumeRef::Xtobb(idx) => {
                let Some(box_vol) = level.xtobbs.get(idx) else {
                    return false;
                };
                let mut lp = *p;
                lp.from = lp.from.mul_matrix(&box_vol.inv_matrix);
                lp.to = lp.to.mul_matrix(&box_vol.inv_matrix);
                lp.dir = lp.to - lp.from;
                if Self::line_in_aa_box(box_vol.extents.min, box_vol.extents.max, &mut lp) {
                    p.t = lp.t;
                    p.normal = lp.normal.rotate_by_matrix(&box_vol.matrix);
                    p.hit = Some(CollisionHit::Static(vol));
                    return true;
                }
                false
            }
            StaticVolumeRef::Aabb(idx) => {
                let Some(box_vol) = level.aabbs.get(idx) else {
                    return false;
                };
                if Self::line_in_aa_box(box_vol.bbox.min, box_vol.bbox.max, p) {
                    p.hit = Some(CollisionHit::Static(vol));
                    return true;
                }
                false
            }
            StaticVolumeRef::Sphere(idx) => {
                let Some(sph) = level.spheres.get(idx) else {
                    return false;
                };
                if !p.dir_sq.is_finite() || p.dir_sq <= 0.0 {
                    return false;
                }
                let a = sph.pos - p.from;
                let dot = a.dot(p.dir);
                let disc = dot * dot - (a.square() - sph.radius * sph.radius) * p.dir_sq;
                if !disc.is_finite() || disc < 0.0 {
                    return false;
                }
                let t = (dot - disc.sqrt()) / p.dir_sq;
                if !t.is_finite() || t < 0.0 || t >= p.t {
                    return false;
                }
                let pos = p.from + p.dir * t;
                p.normal = sph.pos - pos;
                p.t = t;
                p.hit = Some(CollisionHit::Static(vol));
                true
            }
            StaticVolumeRef::Triface(_) => false,
        }
    }

    /// Port of `g_collision::LineInTreeLevel` (`g_c_line.cpp:507-631`).
    fn line_in_tree_level(level: &CollisionLevel, cell_idx: usize, p: &mut LineParam) -> bool {
        let Some(cell) = level.cells.get(cell_idx) else {
            return false;
        };
        let mut hit = false;
        for &vol in &cell.volumes {
            let Some(flags) = level.volume_flags(vol) else {
                continue;
            };
            if (p.flags2 & flags) != 0 {
                continue;
            }
            if (flags & (VOLF_NONFACE | VOLF_DISABLED)) != 0 {
                hit |= Self::line_in_nonface(level, vol, p);
                continue;
            }
            let StaticVolumeRef::Triface(face_idx) = vol else {
                continue;
            };
            let Some(f) = level.trifaces.get(face_idx) else {
                continue;
            };
            if f.vertices[2].x < p.min_x {
                continue;
            }
            if f.vertices[0].x > p.max_x {
                break;
            }
            let mut min_z = f.vertices[0].z;
            let mut max_z = min_z;
            let z2 = f.vertices[2].z;
            if z2 < min_z {
                min_z = z2;
            } else if z2 > max_z {
                max_z = z2;
            }
            let z1 = f.vertices[1].z;
            if z1 < min_z {
                min_z = z1;
            } else if z1 > max_z {
                max_z = z1;
            }
            if min_z > p.max_z || max_z < p.min_z {
                continue;
            }
            let d = f.normal.dot(p.dir);
            if !d.is_finite() || d < MRG_ZERO {
                continue;
            }
            let t = -(f.normal.dot(p.from) + f.d) / d;
            if !t.is_finite() || t < 0.0 || p.t <= t {
                continue;
            }
            let pt = p.from + p.dir * t;
            let a = f.vertices[0];
            let b = f.vertices[1];
            let c = f.vertices[2];
            let px = pt.x - a.x;
            let pz = pt.z - a.z;
            let py = pt.y - a.y;
            let e1x = b.x - a.x;
            let e2x = c.x - a.x;
            let e1z = b.z - a.z;
            let e2z = c.z - a.z;
            let e1y = b.y - a.y;
            let e2y = c.y - a.y;
            let inside = match f.flags & VOLF_COHERENCE {
                COHERENCE_X_LEVEL => {
                    if e2y.abs() < MRG_ZERO || e1z.abs() < MRG_ZERO {
                        false
                    } else {
                        let u = py / e2y;
                        if (0.0..=1.0).contains(&u) {
                            let v = (pz - u * e2z) / e1z;
                            v >= 0.0 && u + v <= 1.0
                        } else {
                            false
                        }
                    }
                }
                COHERENCE_X => {
                    let det = e1y * e2z - e2y * e1z;
                    if det.abs() < MRG_ZERO || e1y.abs() < MRG_ZERO {
                        false
                    } else {
                        let u = (e1y * pz - e1z * py) / det;
                        if (0.0..=1.0).contains(&u) {
                            let v = (py - u * e2y) / e1y;
                            v >= 0.0 && u + v <= 1.0
                        } else {
                            false
                        }
                    }
                }
                COHERENCE_Y_ALONG_Z => {
                    if e2x.abs() < MRG_ZERO || e1z.abs() < MRG_ZERO {
                        false
                    } else {
                        let u = px / e2x;
                        if (0.0..=1.0).contains(&u) {
                            let v = (pz - u * e2z) / e1z;
                            v >= 0.0 && u + v <= 1.0
                        } else {
                            false
                        }
                    }
                }
                COHERENCE_Y_ALONG_X => {
                    if e2z.abs() < MRG_ZERO || e1x.abs() < MRG_ZERO {
                        false
                    } else {
                        let u = pz / e2z;
                        if (0.0..=1.0).contains(&u) {
                            let v = (px - u * e2x) / e1x;
                            v >= 0.0 && u + v <= 1.0
                        } else {
                            false
                        }
                    }
                }
                COHERENCE_Y => {
                    let det = e2z * e1x - e1z * e2x;
                    if det.abs() < MRG_ZERO || e1x.abs() < MRG_ZERO {
                        false
                    } else {
                        let u = (e1x * pz - e1z * px) / det;
                        if (0.0..=1.0).contains(&u) {
                            let v = (px - u * e2x) / e1x;
                            v >= 0.0 && u + v <= 1.0
                        } else {
                            false
                        }
                    }
                }
                COHERENCE_Z_UPRIGHT => {
                    if e2x.abs() < MRG_ZERO || e1y.abs() < MRG_ZERO {
                        false
                    } else {
                        let u = px / e2x;
                        if (0.0..=1.0).contains(&u) {
                            let v = (py - u * e2y) / e1y;
                            v >= 0.0 && u + v <= 1.0
                        } else {
                            false
                        }
                    }
                }
                COHERENCE_Z => {
                    let det = e2y * e1x - e1y * e2x;
                    if det.abs() < MRG_ZERO || e1x.abs() < MRG_ZERO {
                        false
                    } else {
                        let u = (e1x * py - e1y * px) / det;
                        if (0.0..=1.0).contains(&u) {
                            let v = (px - u * e2x) / e1x;
                            v >= 0.0 && u + v <= 1.0
                        } else {
                            false
                        }
                    }
                }
                _ => false,
            };
            if !inside {
                continue;
            }
            p.t = t;
            p.normal = f.normal;
            p.hit = Some(CollisionHit::Static(vol));
            hit = true;
        }
        hit
    }

    /// Port of `g_collision::_TestLineV` (`g_c_line.cpp:638-698`).
    pub fn test_line_v_core(
        &mut self,
        from: Vec3,
        dir: Vec3,
        pos: Option<&mut Vec3>,
        normal: Option<&mut Vec3>,
        flags: u32,
        flags2: u32,
    ) -> Option<CollisionHit> {
        if self.level.is_none() || !from.is_finite() || !dir.is_finite() {
            return None;
        }
        let to = from + dir;
        let mut p = LineParam {
            from,
            dir,
            to,
            flags2: flags2 | VOLF_DISABLED,
            t: 1.0,
            flags,
            min_x: f32_min(from.x, to.x),
            min_z: f32_min(from.z, to.z),
            max_x: f32_max(from.x, to.x),
            max_z: f32_max(from.z, to.z),
            dir_sq: dir.square(),
            normal: Vec3::ZERO,
            hit: None,
            walked: 0,
        };
        let min_y = f32_min(from.y, to.y);
        if flags != COLF_ALL && self.dyn_grid.is_some() {
            self.line_in_dynamics(&mut p);
        }
        let mut last_x = self.last_x;
        let mut last_z = self.last_z;
        let mut last_cell = self.last_cell;
        if let Some(level) = self.level.as_ref() {
            if let Some((x0, x1, z0, z1)) =
                level_grid_range(level, p.min_x, p.max_x, p.min_z, p.max_z)
            {
                for z in z0..z1 {
                    for x in x0..x1 {
                        let cell_idx = x + z * level.width;
                        if let Some(cell) = level.cells.get(cell_idx) {
                            if cell.max_y >= min_y {
                                Self::line_in_tree_level(level, cell_idx, &mut p);
                            }
                            last_x = x as i32;
                            last_z = z as i32;
                            last_cell = Some(cell_idx);
                        }
                        p.walked |= LINEWALK_POS_X;
                    }
                    p.walked |= LINEWALK_POS_Z;
                }
            }
        }
        self.last_x = last_x;
        self.last_z = last_z;
        self.last_cell = last_cell;
        let hit = p.hit?;
        if let Some(out_pos) = pos {
            *out_pos = from + dir * p.t;
        }
        if let Some(out_norm) = normal {
            *out_norm = (-p.normal).normalized();
        }
        Some(hit)
    }

    /// Port of `g_collision::_TestLineVInnerDyn` (`Game.exe` RVA `0x1c6ff0`, VA `0x005c6ff0`,
    /// `game/collision/g_c_line.cpp:702-762`).
    pub fn test_line_v_inner_dyn_core(
        &mut self,
        from: Vec3,
        dir: Vec3,
        pos: Option<&mut Vec3>,
        normal: Option<&mut Vec3>,
        flags: u32,
        flags2: u32,
    ) -> Option<CollisionHit> {
        if self.level.is_none() || !from.is_finite() || !dir.is_finite() {
            return None;
        }
        let to = from + dir;
        let mut p = LineParam {
            from,
            dir,
            to,
            flags2: flags2 | VOLF_DISABLED,
            t: 1.0,
            flags,
            min_x: f32_min(from.x, to.x),
            min_z: f32_min(from.z, to.z),
            max_x: f32_max(from.x, to.x),
            max_z: f32_max(from.z, to.z),
            dir_sq: dir.square(),
            normal: Vec3::ZERO,
            hit: None,
            walked: 0,
        };
        let min_y = f32_min(from.y, to.y);
        if flags != COLF_ALL && self.dyn_grid.is_some() {
            self.line_in_dynamics_inner_dyn(&mut p);
        }
        let mut last_x = self.last_x;
        let mut last_z = self.last_z;
        let mut last_cell = self.last_cell;
        if let Some(level) = self.level.as_ref() {
            if let Some((x0, x1, z0, z1)) =
                level_grid_range(level, p.min_x, p.max_x, p.min_z, p.max_z)
            {
                for z in z0..z1 {
                    for x in x0..x1 {
                        let cell_idx = x + z * level.width;
                        if let Some(cell) = level.cells.get(cell_idx) {
                            if cell.max_y >= min_y {
                                Self::line_in_tree_level(level, cell_idx, &mut p);
                            }
                            last_x = x as i32;
                            last_z = z as i32;
                            last_cell = Some(cell_idx);
                        }
                        p.walked |= LINEWALK_POS_X;
                    }
                    p.walked |= LINEWALK_POS_Z;
                }
            }
        }
        self.last_x = last_x;
        self.last_z = last_z;
        self.last_cell = last_cell;
        let hit = p.hit?;
        if let Some(out_pos) = pos {
            *out_pos = from + dir * p.t;
        }
        if let Some(out_norm) = normal {
            *out_norm = (-p.normal).normalized();
        }
        Some(hit)
    }

    /// Port of `g_collision::TestLineVInnerDyn` (`Game.exe` RVA `0x1d5920`, VA `0x005d5920`,
    /// `game/collision/g_colls.cpp:42-46`).
    pub fn test_line_v_inner_dyn(
        &mut self,
        from: Vec3,
        dir: Vec3,
        pos: Option<&mut Vec3>,
        normal: Option<&mut Vec3>,
        flags: u32,
        flags2: u32,
    ) -> Option<CollisionHit> {
        self.test_line_v_inner_dyn_core(from, dir, pos, normal, flags, flags2)
    }

    /// Walks level grid cells in octant order for `TestLineHStatic` and `_TestLineH`.
    fn walk_level_grid_horizontal(
        level: &CollisionLevel,
        p: &mut LineParam,
        min_y: f32,
        track_prev: bool,
    ) {
        let from = p.from;
        let dir = p.dir;
        let Some((x0, x1, z0, z1)) = level_grid_range(level, p.min_x, p.max_x, p.min_z, p.max_z)
        else {
            return;
        };
        if x0 >= x1 || z0 >= z1 {
            return;
        }
        if level.grid_x.len() <= level.width || level.grid_z.len() <= level.height {
            return;
        }
        let mut octant: u8 = 0;
        if dir.x.abs() < dir.z.abs() {
            octant = LINEH_ALONG_Z;
        }
        if dir.x < 0.0 {
            octant |= LINEH_NEG_X;
        }
        if dir.z < 0.0 {
            octant |= LINEH_NEG_Z;
        }

        let compute_row_range = |gx_lo: f32, gx_hi: f32| -> (usize, usize) {
            if dir.x.abs() < MRG_ZERO {
                return (z0, z1);
            }
            let r0 = trunc_i32_safe(
                (((gx_lo - from.x) / dir.x) * dir.z + from.z - level.min_z) / level.cell_size_z,
            );
            let r1 = trunc_i32_safe(
                (((gx_hi - from.x) / dir.x) * dir.z + from.z - level.min_z) / level.cell_size_z
                    + 1.0,
            );
            let lo = (r0.max(z0 as i32)).min(z1 as i32).max(0) as usize;
            let hi = (r1.min(z1 as i32)).max(0) as usize;
            (lo, hi)
        };

        let compute_col_range = |gz_lo: f32, gz_hi: f32| -> (usize, usize) {
            if dir.z.abs() < MRG_ZERO {
                return (x0, x1);
            }
            let c0 = trunc_i32_safe(
                (((gz_lo - from.z) / dir.z) * dir.x + from.x - level.min_x) / level.cell_size_x,
            );
            let c1 = trunc_i32_safe(
                (((gz_hi - from.z) / dir.z) * dir.x + from.x - level.min_x) / level.cell_size_x
                    + 1.0,
            );
            let lo = (c0.max(x0 as i32)).min(x1 as i32).max(0) as usize;
            let hi = (c1.min(x1 as i32)).max(0) as usize;
            (lo, hi)
        };

        match octant {
            0 => {
                for x in x0..x1 {
                    let (row0, row1) = compute_row_range(level.grid_x[x], level.grid_x[x + 1]);
                    p.walked &= !LINEWALK_POS_Z;
                    for z in row0..row1 {
                        let cell_idx = x + z * level.width;
                        if level.cells[cell_idx].max_y >= min_y {
                            Self::line_in_tree_level(level, cell_idx, p);
                        }
                        p.walked |= LINEWALK_POS_Z;
                    }
                    if level.grid_x[x + 1] >= from.x + dir.x * p.t {
                        break;
                    }
                    p.walked |= LINEWALK_POS_X;
                }
            }
            LINEH_NEG_Z => {
                for x in x0..x1 {
                    let (row0, row1) = compute_row_range(level.grid_x[x + 1], level.grid_x[x]);
                    p.walked &= !LINEWALK_POS_Z;
                    for z in row0..row1 {
                        let cell_idx = x + z * level.width;
                        if level.cells[cell_idx].max_y >= min_y {
                            Self::line_in_tree_level(level, cell_idx, p);
                        }
                        p.walked |= LINEWALK_POS_Z;
                    }
                    if level.grid_x[x + 1] >= from.x + dir.x * p.t {
                        break;
                    }
                    p.walked |= LINEWALK_POS_X;
                }
            }
            LINEH_NEG_X => {
                for x in (x0..x1).rev() {
                    let (row0, row1) = compute_row_range(level.grid_x[x + 1], level.grid_x[x]);
                    p.walked &= !LINEWALK_POS_Z;
                    for z in row0..row1 {
                        let cell_idx = x + z * level.width;
                        if level.cells[cell_idx].max_y >= min_y {
                            Self::line_in_tree_level(level, cell_idx, p);
                        }
                        p.walked |= LINEWALK_POS_Z;
                    }
                    if level.grid_x[x] <= from.x + dir.x * p.t {
                        break;
                    }
                    p.walked |= LINEWALK_NEG_X;
                }
            }
            LINEH_NEG_XZ => {
                for x in (x0..x1).rev() {
                    let (row0, row1) = compute_row_range(level.grid_x[x], level.grid_x[x + 1]);
                    p.walked &= !LINEWALK_POS_Z;
                    for z in row0..row1 {
                        let cell_idx = x + z * level.width;
                        if level.cells[cell_idx].max_y >= min_y {
                            Self::line_in_tree_level(level, cell_idx, p);
                        }
                        p.walked |= LINEWALK_POS_Z;
                    }
                    if level.grid_x[x] <= from.x + dir.x * p.t {
                        break;
                    }
                    p.walked |= LINEWALK_NEG_X;
                }
            }
            LINEH_ALONG_Z => {
                for z in z0..z1 {
                    let (col0, col1) = compute_col_range(level.grid_z[z], level.grid_z[z + 1]);
                    p.walked &= !LINEWALK_POS_X;
                    for x in col0..col1 {
                        let cell_idx = x + z * level.width;
                        if level.cells[cell_idx].max_y >= min_y {
                            Self::line_in_tree_level(level, cell_idx, p);
                        }
                        p.walked |= LINEWALK_POS_X;
                    }
                    if level.grid_z[z + 1] >= from.z + dir.z * p.t {
                        break;
                    }
                    p.walked |= LINEWALK_POS_Z;
                }
            }
            LINEH_ALONG_Z_NEG_X => {
                for z in z0..z1 {
                    let (col0, col1) = compute_col_range(level.grid_z[z + 1], level.grid_z[z]);
                    p.walked &= !LINEWALK_POS_X;
                    for x in col0..col1 {
                        let cell_idx = x + z * level.width;
                        if level.cells[cell_idx].max_y >= min_y {
                            Self::line_in_tree_level(level, cell_idx, p);
                        }
                        p.walked |= LINEWALK_POS_X;
                    }
                    if level.grid_z[z + 1] >= from.z + dir.z * p.t {
                        break;
                    }
                    p.walked |= LINEWALK_POS_Z;
                }
            }
            LINEH_ALONG_Z_NEG_Z => {
                let mut prev = x1.saturating_add(1);
                for z in (z0..z1).rev() {
                    let (col0, col1) = compute_col_range(level.grid_z[z + 1], level.grid_z[z]);
                    p.walked &= !LINEWALK_POS_X;
                    for x in col0..col1 {
                        if track_prev && x >= prev {
                            p.walked &= !LINEWALK_NEG_Z;
                        }
                        let cell_idx = x + z * level.width;
                        if level.cells[cell_idx].max_y >= min_y {
                            Self::line_in_tree_level(level, cell_idx, p);
                        }
                        p.walked |= LINEWALK_POS_X;
                    }
                    if level.grid_z[z + 1] <= from.z + dir.z * p.t {
                        break;
                    }
                    prev = col1;
                    p.walked |= LINEWALK_NEG_Z;
                }
            }
            _ => {
                // LINEH_ALONG_Z | LINEH_NEG_X | LINEH_NEG_Z
                let mut prev = x0;
                for z in (z0..z1).rev() {
                    let (col0, col1) = compute_col_range(level.grid_z[z], level.grid_z[z + 1]);
                    if track_prev {
                        p.walked &= !LINEWALK_NEG_X;
                        for x in (col0..col1).rev() {
                            if x < prev {
                                p.walked &= !LINEWALK_NEG_Z;
                            }
                            let cell_idx = x + z * level.width;
                            if level.cells[cell_idx].max_y >= min_y {
                                Self::line_in_tree_level(level, cell_idx, p);
                            }
                            p.walked |= LINEWALK_NEG_X;
                        }
                    } else {
                        p.walked &= !LINEWALK_POS_X;
                        for x in col0..col1 {
                            let cell_idx = x + z * level.width;
                            if level.cells[cell_idx].max_y >= min_y {
                                Self::line_in_tree_level(level, cell_idx, p);
                            }
                            p.walked |= LINEWALK_POS_X;
                        }
                    }
                    if level.grid_z[z + 1] <= from.z + dir.z * p.t {
                        break;
                    }
                    prev = col0;
                    p.walked |= LINEWALK_NEG_Z;
                }
            }
        }
    }

    /// Port of `g_collision::TestLineHStatic` (`Game.exe` RVA `0x1c74d0`, VA `0x005c74d0`,
    /// `game/collision/g_c_line.cpp:772-1014`).
    pub fn test_line_h_static(
        &mut self,
        from: Vec3,
        dir: Vec3,
        pos: Option<&mut Vec3>,
        normal: Option<&mut Vec3>,
        flags2: u32,
    ) -> Option<CollisionHit> {
        if !from.is_finite() || !dir.is_finite() {
            return None;
        }
        if dir.x.abs() + dir.z.abs() < MRG_ZERO {
            return self.test_line_v_core(from, dir, pos, normal, COLF_ALL, flags2);
        }
        self.level.as_ref()?;
        let mut eff_flags2 = flags2 | VOLF_DISABLED;
        if (flags2 & COLF2_SHOT_PASS_HALF) != 0 && (self.next_rand() & 8) != 0 {
            eff_flags2 ^= COLF2_SHOT_PASS_HALF;
        }
        let to = from + dir;
        let mut p = LineParam {
            from,
            dir,
            to,
            flags2: eff_flags2,
            flags: COLF_ALL,
            t: 1.0,
            min_x: f32_min(from.x, to.x),
            min_z: f32_min(from.z, to.z),
            max_x: f32_max(from.x, to.x),
            max_z: f32_max(from.z, to.z),
            dir_sq: dir.square(),
            normal: Vec3::ZERO,
            hit: None,
            walked: 0,
        };
        let min_y = f32_min(from.y, to.y);
        if let Some(level) = self.level.as_ref() {
            Self::walk_level_grid_horizontal(level, &mut p, min_y, false);
        }
        let hit = p.hit?;
        if let Some(out_pos) = pos {
            *out_pos = from + dir * p.t;
        }
        if let Some(out_norm) = normal {
            *out_norm = (-p.normal).normalized();
        }
        Some(hit)
    }

    /// Port of `g_collision::TestLineHDynamic` (`Game.exe` RVA `0x1c8440`, VA `0x005c8440`,
    /// `game/collision/g_c_line.cpp:1020-1047`).
    pub fn test_line_h_dynamic(
        &mut self,
        from: Vec3,
        dir: Vec3,
        pos: Option<&mut Vec3>,
        normal: Option<&mut Vec3>,
        flags: u32,
    ) -> Option<DynObjId> {
        if self.dyn_grid.is_none() || !from.is_finite() || !dir.is_finite() {
            return None;
        }
        let to = from + dir;
        let mut p = LineParam {
            from,
            dir,
            to,
            flags2: VOLF_DISABLED,
            flags,
            t: 1.0,
            min_x: f32_min(from.x, to.x),
            min_z: f32_min(from.z, to.z),
            max_x: f32_max(from.x, to.x),
            max_z: f32_max(from.z, to.z),
            dir_sq: dir.square(),
            normal: Vec3::ZERO,
            hit: None,
            walked: 0,
        };
        if !self.line_in_dynamics_inner_dyn(&mut p) {
            return None;
        }
        if let Some(out_pos) = pos {
            *out_pos = from + dir * p.t;
        }
        if let Some(out_norm) = normal {
            *out_norm = (-p.normal).normalized();
        }
        match p.hit {
            Some(CollisionHit::Dynamic(id)) => Some(id),
            _ => None,
        }
    }

    /// Port of `g_collision::_TestLineH` (`Game.exe` RVA `0x1c8770`, VA `0x005c8770`,
    /// `game/collision/g_c_line.cpp:1056-1312`).
    pub fn test_line_h_core(
        &mut self,
        from: Vec3,
        dir: Vec3,
        pos: Option<&mut Vec3>,
        normal: Option<&mut Vec3>,
        flags: u32,
        flags2: u32,
    ) -> Option<CollisionHit> {
        if !from.is_finite() || !dir.is_finite() {
            return None;
        }
        if dir.x.abs() + dir.z.abs() < MRG_ZERO {
            return self.test_line_v_core(from, dir, pos, normal, flags, flags2);
        }
        self.level.as_ref()?;
        let to = from + dir;
        let mut p = LineParam {
            from,
            dir,
            to,
            flags2: flags2 | VOLF_DISABLED,
            flags,
            t: 1.0,
            min_x: f32_min(from.x, to.x),
            min_z: f32_min(from.z, to.z),
            max_x: f32_max(from.x, to.x),
            max_z: f32_max(from.z, to.z),
            dir_sq: dir.square(),
            normal: Vec3::ZERO,
            hit: None,
            walked: 0,
        };
        let min_y = f32_min(from.y, to.y);
        if flags != COLF_ALL && self.dyn_grid.is_some() && self.line_in_dynamics(&mut p) {
            p.to = from + dir * p.t;
            p.min_x = f32_min(from.x, p.to.x);
            p.min_z = f32_min(from.z, p.to.z);
            p.max_x = f32_max(from.x, p.to.x);
            p.max_z = f32_max(from.z, p.to.z);
        }
        if let Some(level) = self.level.as_ref() {
            Self::walk_level_grid_horizontal(level, &mut p, min_y, true);
        }
        let hit = p.hit?;
        if let Some(out_pos) = pos {
            *out_pos = from + dir * p.t;
        }
        if let Some(out_norm) = normal {
            *out_norm = (-p.normal).normalized();
        }
        Some(hit)
    }

    /// Port of `g_collision::TestLineH` (`Game.exe` RVA `0x1d5930`, VA `0x005d5930`,
    /// `game/collision/g_colls.cpp:50-54`).
    pub fn test_line_h(
        &mut self,
        from: Vec3,
        dir: Vec3,
        pos: Option<&mut Vec3>,
        normal: Option<&mut Vec3>,
        flags: u32,
        flags2: u32,
    ) -> Option<CollisionHit> {
        self.test_line_h_core(from, dir, pos, normal, flags, flags2)
    }

    // -----------------------------------------------------------------------
    // Locality & dynamic line collection queries (`g_c_linebs.cpp`)
    // -----------------------------------------------------------------------

    /// Port of `g_collision::LocalityInNonface` (`Game.exe` RVA `0x1c9e70`, VA `0x005c9e70`,
    /// `game/collision/g_c_linebs.cpp:16-72`).
    pub fn locality_in_nonface(
        level: &CollisionLevel,
        vol: StaticVolumeRef,
        pos: Vec3,
        _min: Vec3,
        _max: Vec3,
        radius: f32,
        colls: &mut Vec<CollisionHit>,
    ) {
        if !pos.is_finite() || !radius.is_finite() {
            return;
        }
        let within = match vol {
            StaticVolumeRef::Obb(idx) => {
                let Some(obb) = level.obbs.get(idx) else {
                    return;
                };
                let half = (obb.extents.max - obb.extents.min) * 0.5;
                let center = ((obb.extents.min + obb.extents.max) * 0.5).mul_matrix(&obb.matrix);
                let r = half.magnitude() + radius;
                (pos - center).square() <= r * r
            }
            StaticVolumeRef::Xtobb(idx) => {
                let Some(box_vol) = level.xtobbs.get(idx) else {
                    return;
                };
                let half = (box_vol.extents.max - box_vol.extents.min) * 0.5;
                let center =
                    ((box_vol.extents.min + box_vol.extents.max) * 0.5).mul_matrix(&box_vol.matrix);
                let r = half.magnitude() + radius;
                (pos - center).square() <= r * r
            }
            StaticVolumeRef::Aabb(idx) => {
                let Some(box_vol) = level.aabbs.get(idx) else {
                    return;
                };
                let half = (box_vol.bbox.max - box_vol.bbox.min) * 0.5;
                let center = (box_vol.bbox.min + box_vol.bbox.max) * 0.5;
                let r = half.magnitude() + radius;
                (pos - center).square() <= r * r
            }
            _ => false,
        };
        if within {
            let hit = CollisionHit::Static(vol);
            if !colls.contains(&hit) {
                colls.push(hit);
            }
        }
    }

    /// Port of `g_collision::LocalityInTreeLevel` (`Game.exe` RVA `0x1ca3a0`, VA `0x005ca3a0`,
    /// `game/collision/g_c_linebs.cpp:77-95`).
    #[allow(clippy::too_many_arguments)]
    pub fn locality_in_tree_level(
        level: &CollisionLevel,
        cell_idx: usize,
        pos: Vec3,
        min: Vec3,
        max: Vec3,
        radius: f32,
        mat_min: u32,
        mat_max: u32,
        colls: &mut Vec<CollisionHit>,
    ) {
        let Some(cell) = level.cells.get(cell_idx) else {
            return;
        };
        for &vol in &cell.volumes {
            let Some(flags) = level.volume_flags(vol) else {
                continue;
            };
            if (flags & (VOLF_NONFACE | VOLF_DISABLED)) == 0 {
                continue;
            }
            if (flags & VOLF_DISABLED) != 0 {
                continue;
            }
            if flags < mat_min || flags > mat_max {
                continue;
            }
            Self::locality_in_nonface(level, vol, pos, min, max, radius, colls);
        }
    }

    /// Port of `g_collision::FindStaticCollsInLocality` (`Game.exe` RVA `0x1ca410`, VA `0x005ca410`,
    /// `game/collision/g_c_linebs.cpp:103-137`).
    pub fn find_static_colls_in_locality(
        &self,
        pos: Vec3,
        radius: f32,
        mat_min: u32,
        mat_max: u32,
        colls: &mut Vec<CollisionHit>,
    ) {
        colls.clear();
        let Some(level) = self.level.as_ref() else {
            return;
        };
        if !pos.is_finite() || !radius.is_finite() {
            return;
        }
        let mat_min_shifted = mat_min.wrapping_shl(VOLF_MATERIAL_SHIFT);
        let mat_max_shifted = mat_max.wrapping_shl(VOLF_MATERIAL_SHIFT) | VOLF_BELOW_MATERIAL;
        let v_min = pos - Vec3::splat(radius);
        let v_max = pos + Vec3::splat(radius);
        let Some((x0, x1, z0, z1)) = level_grid_range(level, v_min.x, v_max.x, v_min.z, v_max.z)
        else {
            return;
        };
        for z in z0..z1 {
            for x in x0..x1 {
                let Some(cell_idx) = level.cell_index(x, z) else {
                    continue;
                };
                if level.cells[cell_idx].max_y >= v_min.y {
                    Self::locality_in_tree_level(
                        level,
                        cell_idx,
                        pos,
                        v_min,
                        v_max,
                        radius,
                        mat_min_shifted,
                        mat_max_shifted,
                        colls,
                    );
                }
            }
        }
    }

    /// Port of `g_collision::FindDynamicCollsInLine` (`Game.exe` RVA `0x1ca790`, VA `0x005ca790`,
    /// `game/collision/g_c_linebs.cpp:182-285`).
    pub fn find_dynamic_colls_in_line(
        &self,
        from: Vec3,
        dir: Vec3,
        colls: &mut Vec<CollisionHit>,
        flags: u32,
    ) -> u32 {
        colls.clear();
        let Some(grid) = self.dyn_grid.as_ref() else {
            return 0;
        };
        if !from.is_finite() || !dir.is_finite() {
            return 0;
        }
        let to = from + dir;
        let mut p = LineParam {
            from,
            dir,
            to,
            flags2: VOLF_DISABLED,
            flags,
            t: 1.0,
            min_x: f32_min(from.x, to.x),
            min_z: f32_min(from.z, to.z),
            max_x: f32_max(from.x, to.x),
            max_z: f32_max(from.z, to.z),
            dir_sq: dir.square(),
            normal: Vec3::ZERO,
            hit: None,
            walked: 0,
        };
        let Some((x0, x1, z0, z1)) = dyn_grid_range(grid, p.min_x, p.max_x, p.min_z, p.max_z)
        else {
            return 0;
        };
        for z in z0..z1 {
            for x in x0..x1 {
                let Some(cell_id) = grid.cells.get(x + z * grid.width).copied().flatten() else {
                    continue;
                };
                let Some(cell) = self.dyn_cells.get(cell_id.0) else {
                    continue;
                };
                for &obj_id in &cell.objects {
                    let Some(obj) = self.dyn_objects.get(obj_id.0) else {
                        continue;
                    };
                    p.t = 1.0;
                    if (obj.flags & p.flags) != 0 || self.is_excluded_owner(obj_id) {
                        continue;
                    }
                    let bs = obj.bsphere;
                    if bs.pos.distance_to_line(p.from, p.dir) > bs.radius {
                        continue;
                    }
                    if bs.pos.x + bs.radius < p.min_x
                        || bs.pos.x - bs.radius > p.max_x
                        || bs.pos.z + bs.radius < p.min_z
                        || bs.pos.z - bs.radius > p.max_z
                    {
                        continue;
                    }
                    match obj.coll_type & DYNCOLL_TYPE {
                        DYNCOLL_SPHERE | DYNCOLL_SPHERE_OUTSIDE => {
                            if !p.dir_sq.is_finite() || p.dir_sq <= 0.0 {
                                continue;
                            }
                            let d = bs.pos - p.from;
                            let b = d.dot(p.dir);
                            let r = bs.radius;
                            let disc = b * b - (d.square() - r * r) * p.dir_sq;
                            if !disc.is_finite() || disc < 0.0 {
                                continue;
                            }
                            let t = (b - disc.sqrt()) / p.dir_sq;
                            if !t.is_finite() || t < 0.0 || t >= p.t {
                                continue;
                            }
                            colls.push(CollisionHit::Dynamic(obj_id));
                        }
                        DYNCOLL_AABB => {
                            if Self::line_in_aa_box(obj.bbox.min, obj.bbox.max, &mut p) {
                                colls.push(CollisionHit::Dynamic(obj_id));
                            }
                        }
                        DYNCOLL_OBB => {
                            let mut lp = p;
                            lp.from = lp.from.mul_matrix(&obj.inv_matrix);
                            lp.to = lp.to.mul_matrix(&obj.inv_matrix);
                            lp.dir = lp.to - lp.from;
                            if Self::line_in_aa_box(obj.bbox.min, obj.bbox.max, &mut lp) {
                                colls.push(CollisionHit::Dynamic(obj_id));
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        colls.len() as u32
    }

    // -----------------------------------------------------------------------
    // Sphere queries (`g_c_sph.cpp`, `g_colls.cpp`)
    // -----------------------------------------------------------------------

    /// Port of `g_collision::SphereInEdge` (`g_c_sph.cpp:320-383`).
    pub fn sphere_in_edge(
        v0: Vec3,
        v1: Vec3,
        p: &mut SphereParam,
        vertex: &mut u32,
        vertex0: u32,
        vertex1: u32,
    ) -> bool {
        let from = p.from;
        let dir = p.dir_n;
        let radius = p.radius;
        let a = v0 - from;
        let edge = v1 - v0;
        let n = edge.cross(dir);
        let n_sq = n.dot(n);
        if !n_sq.is_finite() || n_sq.abs() <= MRG_ZERO {
            return false;
        }
        let dot1 = dir.cross(a).dot(edge);
        let edge_sq = edge.dot(edge);
        if !edge_sq.is_finite() || edge_sq <= MRG_ZERO {
            return false;
        }
        let disc = (n_sq * radius * radius - dot1 * dot1) * edge_sq;
        if !disc.is_finite() || disc < 0.0 {
            return false;
        }
        let dot2 = edge.cross(a).dot(n);
        let sq = disc.sqrt();
        if dot2 < -sq {
            return false;
        }
        let t = (dot2 - sq) / n_sq;
        if !t.is_finite() || t < -radius {
            return false;
        }
        let ea = edge.dot(a);
        let ed = edge.dot(dir);
        let s = (t * ed - ea) / edge_sq;
        if s < 0.0 {
            *vertex = vertex0;
            return false;
        }
        if s > 1.0 {
            *vertex = vertex1;
            return false;
        }
        if t < 0.0 {
            if ea > 0.0 {
                *vertex = vertex0;
                return false;
            }
            if edge.dot(v1 - from) < 0.0 {
                *vertex = vertex1;
                return false;
            }
            let pe = edge * s + v0;
            let pos = p.from + p.dir_n * t;
            let normal = pe - pos;
            if t < -normal.dot(dir) {
                return false;
            }
            p.normal = normal;
            p.dist_sq = -1.0;
            p.pos = pos;
            return true;
        }
        let t_sq = t * t;
        if t_sq >= p.dist_sq {
            return false;
        }
        let pe = edge * s + v0;
        p.dist_sq = t_sq;
        p.pos = p.from + p.dir_n * t;
        p.normal = pe - p.pos;
        true
    }

    /// Port of `g_collision::SphereInFace` (`g_c_sph.cpp:400-527`).
    fn sphere_in_face(level: &CollisionLevel, vol: StaticVolumeRef, p: &mut SphereParam) -> bool {
        let StaticVolumeRef::Triface(idx) = vol else {
            return false;
        };
        let Some(f) = level.trifaces.get(idx) else {
            return false;
        };
        let mut side = if (f.flags & VOLF_REVERSED) != 0 {
            FACE_EDGES
        } else {
            0
        };
        if f.normal.dot(p.dir_n) < 0.0 {
            return false;
        }
        let rn = f.normal * p.radius;
        let q = f.vertices[0] - rn;
        let d = -q.dot(f.normal);
        let dist = f.normal.dot(p.from) + f.d;
        if dist > 0.0 {
            return false;
        }
        if dist > -p.radius {
            let c = f.normal.cross(p.from);
            let s0 = f.normal.dot(f.vertices[0].cross(f.vertices[1]))
                + (f.vertices[0] - f.vertices[1]).dot(c);
            let s1 = f.normal.dot(f.vertices[1].cross(f.vertices[2]))
                + (f.vertices[1] - f.vertices[2]).dot(c);
            let s2 = f.normal.dot(f.vertices[2].cross(f.vertices[0]))
                + (f.vertices[2] - f.vertices[0]).dot(c);
            if (side == 0 && s0 <= 0.0 && s1 <= 0.0 && s2 <= 0.0)
                || (side == FACE_EDGES && s0 >= 0.0 && s1 >= 0.0 && s2 >= 0.0)
            {
                p.dist_sq = 0.0;
                p.pos = p.from + f.normal * (-dist - p.radius);
                p.normal = f.normal;
                p.hit = Some(CollisionHit::Static(vol));
                return true;
            }
        }
        let c = p.dir.cross(p.from + f.normal * p.radius);
        if f.vertices[0].cross(f.vertices[1]).dot(p.dir) + (f.vertices[0] - f.vertices[1]).dot(c)
            > 0.0
        {
            side ^= FACE_EDGE_01;
        }
        if f.vertices[1].cross(f.vertices[2]).dot(p.dir) + (f.vertices[1] - f.vertices[2]).dot(c)
            > 0.0
        {
            side ^= FACE_EDGE_12;
        }
        if f.vertices[2].cross(f.vertices[0]).dot(p.dir) + (f.vertices[2] - f.vertices[0]).dot(c)
            > 0.0
        {
            side ^= FACE_EDGE_20;
        }
        let denom = f.normal.dot(p.dir);
        if !denom.is_finite() || denom.abs() < MRG_ZERO {
            return false;
        }
        let t = -(f.normal.dot(p.from) + d) / denom;
        if !t.is_finite() {
            return false;
        }
        let hp = p.from + p.dir * t;
        if side == 0 {
            if t < 0.0 {
                return false;
            }
            let dist_sq = (hp - p.from).square();
            if dist_sq >= p.dist_sq {
                return false;
            }
            p.dist_sq = dist_sq;
            p.pos = hp;
            p.normal = f.normal;
            p.hit = Some(CollisionHit::Static(vol));
            return true;
        }
        let mut vertex = 0u32;
        if (side & FACE_EDGE_20) != 0
            && Self::sphere_in_edge(
                f.vertices[2],
                f.vertices[0],
                p,
                &mut vertex,
                FACE_EDGE_01,
                FACE_EDGE_12,
            )
        {
            p.hit = Some(CollisionHit::Static(vol));
            return true;
        }
        if (side & FACE_EDGE_12) != 0
            && Self::sphere_in_edge(
                f.vertices[1],
                f.vertices[2],
                p,
                &mut vertex,
                FACE_EDGE_20,
                FACE_EDGE_01,
            )
        {
            p.hit = Some(CollisionHit::Static(vol));
            return true;
        }
        if (side & FACE_EDGE_01) != 0
            && Self::sphere_in_edge(
                f.vertices[0],
                f.vertices[1],
                p,
                &mut vertex,
                FACE_EDGE_12,
                FACE_EDGE_20,
            )
        {
            p.hit = Some(CollisionHit::Static(vol));
            return true;
        }
        let corner = match vertex {
            FACE_EDGE_01 => f.vertices[2],
            FACE_EDGE_12 => f.vertices[0],
            FACE_EDGE_20 => f.vertices[1],
            _ => return false,
        };
        let a = corner - p.from;
        let dot = a.dot(p.dir_n);
        let disc = p.radius * p.radius - (a.dot(a) - dot * dot);
        if !disc.is_finite() || disc < 0.0 {
            return false;
        }
        let tv = dot - disc.sqrt();
        let tv_sq = tv * tv;
        if !tv_sq.is_finite() || tv_sq >= p.dist_sq {
            return false;
        }
        p.pos = p.from + p.dir_n * tv;
        p.normal = corner - p.pos;
        p.dist_sq = tv_sq;
        p.hit = Some(CollisionHit::Static(vol));
        true
    }

    /// Tests a single AABB face in `SphereInAABox`, returning `Some(true)` on immediate hit,
    /// or updating `mask` with crossed edge bits.
    #[allow(clippy::too_many_arguments)]
    fn sphere_in_aabox_face(
        p: &mut SphereParam,
        normal: Vec3,
        anchor: Vec3,
        corners: QuadCorners,
        edge_bits: QuadBits,
        face_mask: u32,
        direct_coord: Option<(f32, f32, f32)>,
        mask: &mut u32,
    ) -> bool {
        let d = (p.from - anchor).dot(normal);
        if d <= 0.0 && d > -p.radius {
            let nf = normal.cross(p.from);
            let s0 = quad_edge_sign(normal, nf, corners[0], corners[1]);
            let s1 = quad_edge_sign(normal, nf, corners[1], corners[2]);
            let s2 = quad_edge_sign(normal, nf, corners[2], corners[3]);
            let s3 = quad_edge_sign(normal, nf, corners[3], corners[0]);
            if s0 <= 0.0 && s1 <= 0.0 && s2 <= 0.0 && s3 <= 0.0 {
                p.dist_sq = 0.0;
                p.pos = p.from + normal * (-d - p.radius);
                p.normal = normal;
                return true;
            }
        }
        let nf = p.dir.cross(p.from + normal * p.radius);
        for i in 0..4 {
            let a = corners[i];
            let b = corners[(i + 1) & 3];
            if quad_edge_sign(p.dir, nf, a, b) > 0.0 {
                *mask |= edge_bits[i];
            }
        }
        if (*mask & face_mask) == 0 {
            if let Some((dir_c, from_c, plane_c)) = direct_coord {
                if dir_c >= MRG_ZERO {
                    let t = (from_c + (p.radius - plane_c)) * (-1.0 / dir_c);
                    if t.is_finite() && t >= 0.0 {
                        let pos = p.from + p.dir * t;
                        let sq = (pos - p.from).square();
                        if sq < p.dist_sq {
                            p.dist_sq = sq;
                            p.pos = pos;
                            p.normal = normal;
                            return true;
                        }
                    }
                }
            } else {
                let dn = normal.dot(p.dir);
                if dn.is_finite() && dn.abs() >= MRG_ZERO {
                    let pd = -normal.dot(anchor - normal * p.radius);
                    let t = (pd + normal.dot(p.from)) * (-1.0 / dn);
                    if t.is_finite() && t >= 0.0 {
                        let pos = p.from + p.dir * t;
                        let sq = (pos - p.from).square();
                        if sq < p.dist_sq {
                            p.dist_sq = sq;
                            p.pos = pos;
                            p.normal = normal;
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    /// Port of `g_collision::SphereInAABox` (`g_c_sph.cpp:539-995`).
    pub fn sphere_in_aa_box(min: Vec3, max: Vec3, p: &mut SphereParam) -> bool {
        if !sweep_aabb_overlaps(p.from, p.dir, p.radius, min, max) {
            return false;
        }
        let c000 = min;
        let c001 = Vec3::new(min.x, min.y, max.z);
        let c010 = Vec3::new(min.x, max.y, min.z);
        let c100 = Vec3::new(max.x, min.y, min.z);
        let c110 = Vec3::new(max.x, max.y, min.z);
        let c101 = Vec3::new(max.x, min.y, max.z);
        let c011 = Vec3::new(min.x, max.y, max.z);
        let c111 = max;

        let mut mask = 0u32;
        if p.dir_n.x >= 0.0 {
            if Self::sphere_in_aabox_face(
                p,
                Vec3::new(1.0, 0.0, 0.0),
                min,
                [c000, c001, c011, c010],
                [0x1, 0x2, 0x4, 0x8],
                AABOX_FACE_MIN_X,
                Some((p.dir.x, p.from.x, min.x)),
                &mut mask,
            ) {
                return true;
            }
        } else if Self::sphere_in_aabox_face(
            p,
            Vec3::new(-1.0, 0.0, 0.0),
            max,
            [c100, c110, c111, c101],
            [0x10, 0x20, 0x40, 0x80],
            AABOX_FACE_MAX_X,
            None,
            &mut mask,
        ) {
            return true;
        }

        if p.dir_n.y >= 0.0 {
            if (mask & AABOX_SHARED_MIN_Y) != 0
                && Self::sphere_in_aabox_face(
                    p,
                    Vec3::new(0.0, 1.0, 0.0),
                    min,
                    [c000, c100, c101, c001],
                    [0x1000, 0x2000, 0x4000, 0x8000],
                    AABOX_FACE_MIN_Y,
                    Some((p.dir.y, p.from.y, min.y)),
                    &mut mask,
                )
            {
                return true;
            }
        } else if (mask & AABOX_SHARED_MAX_Y) != 0
            && Self::sphere_in_aabox_face(
                p,
                Vec3::new(0.0, -1.0, 0.0),
                max,
                [c010, c011, c111, c110],
                [0x100, 0x200, 0x400, 0x800],
                AABOX_FACE_MAX_Y,
                None,
                &mut mask,
            )
        {
            return true;
        }

        if p.dir_n.z >= 0.0 {
            if (mask & AABOX_SHARED_MIN_Z) != 0
                && Self::sphere_in_aabox_face(
                    p,
                    Vec3::new(0.0, 0.0, 1.0),
                    min,
                    [c000, c010, c110, c100],
                    [0x1_0000, 0x2_0000, 0x4_0000, 0x8_0000],
                    AABOX_FACE_MIN_Z,
                    None,
                    &mut mask,
                )
            {
                return true;
            }
        } else if (mask & AABOX_SHARED_MAX_Z) != 0
            && Self::sphere_in_aabox_face(
                p,
                Vec3::new(0.0, 0.0, -1.0),
                max,
                [c001, c101, c111, c011],
                [0x10_0000, 0x20_0000, 0x40_0000, 0x80_0000],
                AABOX_FACE_MAX_Z,
                None,
                &mut mask,
            )
        {
            return true;
        }

        let mut vertex = 0u32;
        let edges: [(u32, Vec3, Vec3, u32, u32); 12] = [
            (
                AABOX_EDGE_000_001,
                c000,
                c001,
                AABOX_CORNER_000,
                AABOX_CORNER_001,
            ),
            (
                AABOX_EDGE_000_010,
                c000,
                c010,
                AABOX_CORNER_000,
                AABOX_CORNER_010,
            ),
            (
                AABOX_EDGE_000_100,
                c000,
                c100,
                AABOX_CORNER_000,
                AABOX_CORNER_100,
            ),
            (
                AABOX_EDGE_100_110,
                c100,
                c110,
                AABOX_CORNER_100,
                AABOX_CORNER_110,
            ),
            (
                AABOX_EDGE_100_101,
                c100,
                c101,
                AABOX_CORNER_100,
                AABOX_CORNER_101,
            ),
            (
                AABOX_EDGE_001_101,
                c001,
                c101,
                AABOX_CORNER_001,
                AABOX_CORNER_101,
            ),
            (
                AABOX_EDGE_001_011,
                c001,
                c011,
                AABOX_CORNER_001,
                AABOX_CORNER_011,
            ),
            (
                AABOX_EDGE_101_111,
                c101,
                c111,
                AABOX_CORNER_101,
                AABOX_CORNER_111,
            ),
            (
                AABOX_EDGE_010_110,
                c010,
                c110,
                AABOX_CORNER_010,
                AABOX_CORNER_110,
            ),
            (
                AABOX_EDGE_110_111,
                c110,
                c111,
                AABOX_CORNER_110,
                AABOX_CORNER_111,
            ),
            (
                AABOX_EDGE_111_011,
                c111,
                c011,
                AABOX_CORNER_111,
                AABOX_CORNER_011,
            ),
            (
                AABOX_EDGE_011_010,
                c011,
                c010,
                AABOX_CORNER_011,
                AABOX_CORNER_010,
            ),
        ];
        for (edge_mask, a, b, v0, v1) in edges {
            if (mask & edge_mask) != 0 && Self::sphere_in_edge(a, b, p, &mut vertex, v0, v1) {
                return true;
            }
        }
        let corner = match vertex {
            AABOX_CORNER_000 => c000,
            AABOX_CORNER_001 => c001,
            AABOX_CORNER_010 => c010,
            AABOX_CORNER_100 => c100,
            AABOX_CORNER_110 => c110,
            AABOX_CORNER_101 => c101,
            AABOX_CORNER_011 => c011,
            AABOX_CORNER_111 => c111,
            _ => return false,
        };
        let e = corner - p.from;
        let a = e.dot(p.dir_n);
        if a < 0.0 {
            return false;
        }
        let disc = p.radius * p.radius - (e.dot(e) - a * a);
        if !disc.is_finite() || disc < 0.0 {
            return false;
        }
        let t = a - disc.sqrt();
        let sq = t * t;
        if !sq.is_finite() || sq >= p.dist_sq {
            return false;
        }
        p.pos = p.from + p.dir_n * t;
        p.normal = corner - p.pos;
        p.dist_sq = sq;
        true
    }

    /// Port of `g_collision::SphereInNonface` (`g_c_sph.cpp:1023-1346`).
    fn sphere_in_nonface(
        level: &CollisionLevel,
        vol: StaticVolumeRef,
        p: &mut SphereParam,
    ) -> bool {
        match vol {
            StaticVolumeRef::Cylinder(idx) => {
                let Some(cyl) = level.cylinders.get(idx) else {
                    return false;
                };
                let c = Vec3::new(cyl.x, 0.0, cyl.z);
                let a = Vec3::new(c.x - p.from.x, 0.0, c.z - p.from.z);
                let mut d = p.dir_n;
                d.y = 0.0;
                let len = d.magnitude();
                if !len.is_finite() || len.abs() < MRG_ZERO {
                    return false;
                }
                let inv = 1.0 / len;
                d *= inv;
                let dot = a.dot(d);
                if dot <= 0.0 {
                    return false;
                }
                let r = cyl.radius + p.radius;
                let disc = r * r - (a.dot(a) - dot * dot);
                if !disc.is_finite() || disc <= 0.0 {
                    return false;
                }
                let t = (dot - disc.sqrt()) * inv;
                if !t.is_finite() || t < -p.radius {
                    return false;
                }
                if t >= 0.0 && t * t >= p.dist_sq {
                    return false;
                }
                p.pos = p.from + p.dir_n * t;
                p.normal = Vec3::new(cyl.x, 0.0, cyl.z) - p.pos;
                p.normal.y = 0.0;
                p.dist_sq = t * t;
                p.hit = Some(CollisionHit::Static(vol));
                true
            }
            StaticVolumeRef::Obb(idx) => {
                let Some(obb) = level.obbs.get(idx) else {
                    return false;
                };
                let mut sp = *p;
                sp.from = sp.from.mul_matrix(&obb.inv_matrix);
                sp.to = sp.to.mul_matrix(&obb.inv_matrix);
                sp.dir = sp.to - sp.from;
                let bbox = obb.extents;
                if !sweep_aabb_overlaps(sp.from, sp.dir, p.radius, bbox.min, bbox.max) {
                    return false;
                }
                let mut vertex = 0u32;
                let mut flags = 0u32;
                sp.dir_n = sp.dir.normalized();
                let c_mm = Vec3::new(bbox.min.x, 0.0, bbox.min.z);
                let c_xm = Vec3::new(bbox.max.x, 0.0, bbox.min.z);
                let c_xx = Vec3::new(bbox.max.x, 0.0, bbox.max.z);
                let c_mx = Vec3::new(bbox.min.x, 0.0, bbox.max.z);

                if sp.dir.y.abs() < MRG_ZERO {
                    if sp.from.y.abs() < sp.radius {
                        if sp.dir.x > 0.0 {
                            flags |= OBB_EDGE_MIN_Z;
                        }
                        if sp.dir.z < 0.0 {
                            flags |= OBB_EDGE_MAX_X;
                        }
                        if sp.dir.x < 0.0 {
                            flags |= OBB_EDGE_MAX_Z;
                        }
                        if sp.dir.z > 0.0 {
                            flags |= OBB_EDGE_MIN_X;
                        }
                    }
                } else if sp.dir_n.y >= 0.0 {
                    let n = Vec3::new(0.0, 1.0, 0.0);
                    let dist = (sp.from - c_mm).dot(n);
                    if dist <= 0.0 && dist > -sp.radius {
                        let nxp = n.cross(sp.from);
                        let d0 = quad_edge_sign(n, nxp, c_mm, c_xm);
                        let d1 = quad_edge_sign(n, nxp, c_xm, c_xx);
                        let d2 = quad_edge_sign(n, nxp, c_xx, c_mx);
                        let d3 = quad_edge_sign(n, nxp, c_mx, c_mm);
                        if d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0 {
                            p.dist_sq = 0.0;
                            p.pos = (sp.from + n * (-dist - sp.radius)).mul_matrix(&obb.matrix);
                            p.normal = n.rotate_by_matrix(&obb.matrix);
                            p.hit = Some(CollisionHit::Static(vol));
                            return true;
                        }
                    }
                    let q = sp.from + n * sp.radius;
                    if sp.dir_n.y.abs() >= MRG_ZERO {
                        let x = q.x - q.y * sp.dir_n.x / sp.dir_n.y;
                        let z = q.z - q.y * sp.dir_n.z / sp.dir_n.y;
                        if x < bbox.min.x {
                            flags |= OBB_EDGE_MIN_X;
                        }
                        if x > bbox.max.x {
                            flags |= OBB_EDGE_MAX_X;
                        }
                        if z < bbox.min.z {
                            flags |= OBB_EDGE_MIN_Z;
                        }
                        if z > bbox.max.z {
                            flags |= OBB_EDGE_MAX_Z;
                        }
                    }
                    if (flags & OBB_EDGES) == 0 && sp.dir.y.abs() >= MRG_ZERO {
                        let t = (sp.from.y + sp.radius) * (-1.0 / sp.dir.y);
                        if t.is_finite() && t >= 0.0 {
                            let hit = sp.from + sp.dir * t;
                            let sq = (hit - sp.from).square();
                            if sq < sp.dist_sq {
                                p.dist_sq = sq;
                                p.pos = hit.mul_matrix(&obb.matrix);
                                p.normal = n.rotate_by_matrix(&obb.matrix);
                                p.hit = Some(CollisionHit::Static(vol));
                                return true;
                            }
                        }
                    }
                } else {
                    let n = Vec3::new(0.0, -1.0, 0.0);
                    let dist = (sp.from - c_mm).dot(n);
                    if dist <= 0.0 && dist > -sp.radius {
                        let nxp = n.cross(sp.from);
                        let d0 = quad_edge_sign(n, nxp, c_mm, c_mx);
                        let d1 = quad_edge_sign(n, nxp, c_mx, c_xx);
                        let d2 = quad_edge_sign(n, nxp, c_xx, c_xm);
                        let d3 = quad_edge_sign(n, nxp, c_xm, c_mm);
                        if d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0 {
                            p.dist_sq = 0.0;
                            p.pos = (sp.from + n * (-dist - sp.radius)).mul_matrix(&obb.matrix);
                            p.normal = n.rotate_by_matrix(&obb.matrix);
                            p.hit = Some(CollisionHit::Static(vol));
                            return true;
                        }
                    }
                    let q = sp.from + n * sp.radius;
                    let m = sp.dir.cross(q);
                    if quad_edge_sign(sp.dir, m, c_mm, c_mx) > 0.0 {
                        flags |= OBB_EDGE_MIN_X;
                    }
                    if quad_edge_sign(sp.dir, m, c_mx, c_xx) > 0.0 {
                        flags |= OBB_EDGE_MAX_Z;
                    }
                    if quad_edge_sign(sp.dir, m, c_xx, c_xm) > 0.0 {
                        flags |= OBB_EDGE_MAX_X;
                    }
                    if quad_edge_sign(sp.dir, m, c_xm, c_mm) > 0.0 {
                        flags |= OBB_EDGE_MIN_Z;
                    }
                    if (flags & OBB_EDGES) == 0 {
                        let dn = sp.dir.dot(n);
                        if dn.is_finite() && dn.abs() >= MRG_ZERO {
                            let d = -n.dot(c_xx - n * sp.radius);
                            let t = -(n.dot(sp.from) + d) / dn;
                            if t.is_finite() && t >= 0.0 {
                                let hit = sp.from + sp.dir * t;
                                let sq = (hit - sp.from).square();
                                if sq < sp.dist_sq {
                                    p.dist_sq = sq;
                                    p.pos = hit.mul_matrix(&obb.matrix);
                                    p.normal = n.rotate_by_matrix(&obb.matrix);
                                    p.hit = Some(CollisionHit::Static(vol));
                                    return true;
                                }
                            }
                        }
                    }
                }

                let obb_edges = [
                    (
                        OBB_EDGE_MIN_Z,
                        c_mm,
                        c_xm,
                        OBB_CORNER_MIN_MIN,
                        OBB_CORNER_MAX_MIN,
                    ),
                    (
                        OBB_EDGE_MAX_X,
                        c_xm,
                        c_xx,
                        OBB_CORNER_MAX_MIN,
                        OBB_CORNER_MAX_MAX,
                    ),
                    (
                        OBB_EDGE_MAX_Z,
                        c_xx,
                        c_mx,
                        OBB_CORNER_MAX_MAX,
                        OBB_CORNER_MIN_MAX,
                    ),
                    (
                        OBB_EDGE_MIN_X,
                        c_mx,
                        c_mm,
                        OBB_CORNER_MIN_MAX,
                        OBB_CORNER_MIN_MIN,
                    ),
                ];
                for (bit, a, b, v0, v1) in obb_edges {
                    if (flags & bit) != 0
                        && Self::sphere_in_edge(a, b, &mut sp, &mut vertex, v0, v1)
                    {
                        p.pos = sp.pos.mul_matrix(&obb.matrix);
                        p.dist_sq = sp.dist_sq;
                        p.normal = sp.normal.rotate_by_matrix(&obb.matrix);
                        p.hit = Some(CollisionHit::Static(vol));
                        return true;
                    }
                }
                if vertex != 0 {
                    let corner = match vertex {
                        OBB_CORNER_MIN_MIN => c_mm,
                        OBB_CORNER_MAX_MIN => c_xm,
                        OBB_CORNER_MAX_MAX => c_xx,
                        OBB_CORNER_MIN_MAX => c_mx,
                        _ => return false,
                    };
                    let d = corner - sp.from;
                    let dot = d.dot(sp.dir_n);
                    if dot <= 0.0 {
                        return false;
                    }
                    let disc = sp.radius * sp.radius - (d.dot(d) - dot * dot);
                    if !disc.is_finite() || disc < 0.0 {
                        return false;
                    }
                    let t = dot - disc.sqrt();
                    let t_sq = t * t;
                    if !t_sq.is_finite() || t_sq >= sp.dist_sq {
                        return false;
                    }
                    let hit_local = sp.from + sp.dir_n * t;
                    p.dist_sq = t_sq;
                    p.normal = (corner - hit_local).rotate_by_matrix(&obb.matrix);
                    p.pos = hit_local.mul_matrix(&obb.matrix);
                    p.hit = Some(CollisionHit::Static(vol));
                    return true;
                }
                false
            }
            StaticVolumeRef::Sphere(idx) => {
                let Some(sph) = level.spheres.get(idx) else {
                    return false;
                };
                let a = sph.pos - p.from;
                let dot = a.dot(p.dir_n);
                if dot <= 0.0 {
                    return false;
                }
                let r = sph.radius + p.radius;
                let disc = r * r - (a.dot(a) - dot * dot);
                if !disc.is_finite() || disc < 0.0 {
                    return false;
                }
                let t = dot - disc.sqrt();
                if !t.is_finite() || t < -p.radius {
                    return false;
                }
                if t >= 0.0 && t * t >= p.dist_sq {
                    return false;
                }
                p.pos = p.from + p.dir_n * t;
                p.normal = sph.pos - p.pos;
                p.dist_sq = t * t;
                p.hit = Some(CollisionHit::Static(vol));
                true
            }
            StaticVolumeRef::Aabb(idx) => {
                let Some(box_vol) = level.aabbs.get(idx) else {
                    return false;
                };
                if Self::sphere_in_aa_box(box_vol.bbox.min, box_vol.bbox.max, p) {
                    p.hit = Some(CollisionHit::Static(vol));
                    return true;
                }
                false
            }
            StaticVolumeRef::Xtobb(idx) => {
                let Some(box_vol) = level.xtobbs.get(idx) else {
                    return false;
                };
                let mut sp = *p;
                sp.from = sp.from.mul_matrix(&box_vol.inv_matrix);
                sp.to = sp.to.mul_matrix(&box_vol.inv_matrix);
                sp.dir = sp.to - sp.from;
                sp.dir_n = sp.dir.normalized();
                if Self::sphere_in_aa_box(box_vol.extents.min, box_vol.extents.max, &mut sp) {
                    p.pos = sp.pos.mul_matrix(&box_vol.matrix);
                    p.dist_sq = sp.dist_sq;
                    p.normal = sp.normal.rotate_by_matrix(&box_vol.matrix);
                    p.hit = Some(CollisionHit::Static(vol));
                    return true;
                }
                false
            }
            StaticVolumeRef::Triface(_) => false,
        }
    }

    /// Port of `g_collision::SphereInTreeLevel` (`g_c_sph.cpp:1352-1391`).
    fn sphere_in_tree_level(level: &CollisionLevel, cell_idx: usize, p: &mut SphereParam) -> bool {
        let Some(cell) = level.cells.get(cell_idx) else {
            return false;
        };
        let mut hit = false;
        for &vol in &cell.volumes {
            let Some(flags) = level.volume_flags(vol) else {
                continue;
            };
            if (flags & p.flags2) != 0 {
                continue;
            }
            if (flags & (VOLF_NONFACE | VOLF_DISABLED)) != 0 {
                hit |= Self::sphere_in_nonface(level, vol, p);
                continue;
            }
            let StaticVolumeRef::Triface(face_idx) = vol else {
                continue;
            };
            let Some(f) = level.trifaces.get(face_idx) else {
                continue;
            };
            if f.vertices[2].x < p.min_x {
                continue;
            }
            if f.vertices[0].x > p.max_x {
                break;
            }
            let mut min_z = f.vertices[0].z;
            let mut max_z = min_z;
            let z2 = f.vertices[2].z;
            if z2 < min_z {
                min_z = z2;
            } else if z2 > max_z {
                max_z = z2;
            }
            let z1 = f.vertices[1].z;
            if z1 < min_z {
                min_z = z1;
            } else if z1 > max_z {
                max_z = z1;
            }
            if min_z > p.max_z || max_z < p.min_z {
                continue;
            }
            hit |= Self::sphere_in_face(level, vol, p);
        }
        hit
    }

    /// Port of `g_collision::SphereInDynamics` (`Game.exe` RVA `0x1cafb0`, VA `0x005cafb0`,
    /// `game/collision/g_c_sph.cpp:95-309`).
    pub fn sphere_in_dynamics(&mut self, p: &mut SphereParam) -> bool {
        let Some(grid) = self.dyn_grid.as_ref() else {
            return false;
        };
        let Some((x0, x1, z0, z1)) = dyn_grid_range(grid, p.min_x, p.max_x, p.min_z, p.max_z)
        else {
            return false;
        };
        let width = grid.width;
        let mut hit = false;
        for z in z0..z1 {
            for x in x0..x1 {
                let Some(cell_id) = self
                    .dyn_grid
                    .as_ref()
                    .and_then(|g| g.cells.get(x + z * width).copied().flatten())
                else {
                    continue;
                };
                let obj_count = self.dyn_cells.get(cell_id.0).map_or(0, |c| c.objects.len());
                for oi in 0..obj_count {
                    let obj_id = self.dyn_cells[cell_id.0].objects[oi];
                    if self.is_excluded_owner(obj_id) {
                        continue;
                    }
                    let Some(obj) = self.dyn_objects.get(obj_id.0).copied() else {
                        continue;
                    };
                    if (obj.flags & p.flags) != 0 {
                        continue;
                    }
                    let bs = obj.bsphere;
                    if bs.pos.distance_to_line(p.from, p.dir) > p.radius + bs.radius {
                        continue;
                    }
                    if bs.pos.x + bs.radius < p.min_x
                        || bs.pos.x - bs.radius > p.max_x
                        || bs.pos.z + bs.radius < p.min_z
                        || bs.pos.z - bs.radius > p.max_z
                    {
                        continue;
                    }
                    match obj.coll_type & DYNCOLL_TYPE {
                        DYNCOLL_SCATTER => {
                            if self.push_scatter && obj.owner_type == ACTOR_SCATTER {
                                self.scatter_hits.push(ScatterHitEvent {
                                    object: obj_id,
                                    dir: p.dir,
                                });
                            }
                        }
                        DYNCOLL_SPHERE => {
                            let mut d = bs.pos - p.from;
                            let sq = d.square();
                            let r = p.radius + bs.radius;
                            let b = d.dot(p.dir_n);
                            if b <= 0.0 {
                                continue;
                            }
                            let r2 = r * r;
                            if sq < r2 {
                                d.y = 0.0;
                                let m = d.magnitude();
                                if m >= MRG_ZERO {
                                    p.pos = bs.pos - d * (r / m);
                                    p.pos.y = p.from.y;
                                    p.normal = d;
                                    if p.normal.y < 0.01 {
                                        p.normal.y = 0.01;
                                    }
                                    p.dist_sq = 0.0;
                                    p.hit = Some(CollisionHit::Dynamic(obj_id));
                                    hit = true;
                                    continue;
                                }
                            }
                            let disc = r2 - (sq - b * b);
                            if !disc.is_finite() || disc < 0.0 {
                                continue;
                            }
                            let t = b - disc.sqrt();
                            if !t.is_finite() || t < -p.radius {
                                continue;
                            }
                            let t2 = t * t;
                            if t2 >= p.dist_sq {
                                continue;
                            }
                            p.pos = p.from + p.dir_n * t;
                            p.normal = bs.pos - p.pos;
                            if p.normal.y < 0.0 {
                                p.normal.y = 0.0;
                            }
                            p.dist_sq = t2;
                            p.hit = Some(CollisionHit::Dynamic(obj_id));
                            hit = true;
                        }
                        DYNCOLL_SPHERE_OUTSIDE => {
                            let d = bs.pos - p.from;
                            let b = d.dot(p.dir_n);
                            if b <= 0.0 {
                                continue;
                            }
                            let r = p.radius + bs.radius;
                            let disc = r * r - (d.square() - b * b);
                            if !disc.is_finite() || disc < 0.0 {
                                continue;
                            }
                            let t = b - disc.sqrt();
                            if !t.is_finite() || t < -p.radius {
                                continue;
                            }
                            let t2 = t * t;
                            if t2 >= p.dist_sq {
                                continue;
                            }
                            p.pos = p.from + p.dir_n * t;
                            p.normal = bs.pos - p.pos;
                            p.dist_sq = t2;
                            p.hit = Some(CollisionHit::Dynamic(obj_id));
                            hit = true;
                        }
                        DYNCOLL_AABB => {
                            if Self::sphere_in_aa_box(obj.bbox.min, obj.bbox.max, p) {
                                hit = true;
                                p.hit = Some(CollisionHit::Dynamic(obj_id));
                            }
                        }
                        DYNCOLL_OBB => {
                            let mut sp = *p;
                            sp.from = sp.from.mul_matrix(&obj.inv_matrix);
                            sp.to = sp.to.mul_matrix(&obj.inv_matrix);
                            sp.dir = sp.to - sp.from;
                            sp.dir_n = sp.dir.normalized();
                            if Self::sphere_in_aa_box(obj.bbox.min, obj.bbox.max, &mut sp) {
                                p.pos = sp.pos.mul_matrix(&obj.matrix);
                                p.dist_sq = sp.dist_sq;
                                p.normal = sp.normal.rotate_by_matrix(&obj.matrix);
                                hit = true;
                                p.hit = Some(CollisionHit::Dynamic(obj_id));
                            }
                        }
                        DYNCOLL_OBB_SCALED => {
                            let mut sp = *p;
                            sp.from = sp.from.mul_matrix(&obj.inv_matrix);
                            sp.to = sp.to.mul_matrix(&obj.inv_matrix);
                            sp.radius *= obj.inv_matrix.get_uscale();
                            sp.dir = sp.to - sp.from;
                            sp.dir_n = sp.dir.normalized();
                            if Self::sphere_in_aa_box(obj.bbox.min, obj.bbox.max, &mut sp) {
                                p.pos = sp.pos.mul_matrix(&obj.matrix);
                                p.dist_sq = sp.dist_sq;
                                p.normal = sp.normal.rotate_by_norm_matrix(&obj.matrix);
                                hit = true;
                                p.hit = Some(CollisionHit::Dynamic(obj_id));
                            }
                        }
                        DYNCOLL_UPRIGHT_CYLINDER => {
                            let mut c = bs.pos - p.from;
                            c.y = 0.0;
                            let mut n = p.dir_n;
                            n.y = 0.0;
                            let m = n.magnitude();
                            if !m.is_finite() || m.abs() < MRG_ZERO {
                                return false;
                            }
                            let f = 1.0 / m;
                            n *= f;
                            let b = c.dot(n);
                            if b <= 0.0 {
                                continue;
                            }
                            let r = obj.cylinder_radius + p.radius;
                            let disc = r * r - (c.square() - b * b);
                            if !disc.is_finite() || disc <= 0.0 {
                                return false;
                            }
                            let t = (b - disc.sqrt()) * f;
                            if !t.is_finite() || t < -p.radius {
                                return false;
                            }
                            let t2 = t * t;
                            if t2 >= p.dist_sq {
                                return false;
                            }
                            p.pos = p.from + p.dir_n * t;
                            p.normal = bs.pos - p.pos;
                            p.normal.y = 0.0;
                            p.dist_sq = t2;
                            hit = true;
                            p.hit = Some(CollisionHit::Dynamic(obj_id));
                        }
                        _ => {}
                    }
                }
            }
        }
        hit
    }

    /// Port of `g_collision::_TestSphereB` (`g_c_sph.cpp:1398-1503`).
    #[allow(clippy::too_many_arguments)]
    pub fn test_sphere_b_core(
        &mut self,
        from: Vec3,
        dir: Vec3,
        radius: f32,
        pos: Option<&mut Vec3>,
        normal: Option<&mut Vec3>,
        flags: u32,
        flags2: u32,
    ) -> Option<CollisionHit> {
        if self.level.is_none() || !from.is_finite() || !dir.is_finite() || !radius.is_finite() {
            return None;
        }
        let to = from + dir;
        let mut p = SphereParam {
            from,
            dir,
            dir_n: dir.normalized(),
            to,
            radius,
            flags,
            flags2: flags2 | VOLF_DISABLED,
            min_x: f32_min(from.x, to.x) - radius,
            min_z: f32_min(from.z, to.z) - radius,
            max_x: radius + f32_max(from.x, to.x),
            max_z: radius + f32_max(from.z, to.z),
            dist_sq: dir.square(),
            side: Vec3::new(1.0, 0.0, 0.0),
            side_d_min: 0.0,
            side_d_max: 0.0,
            pos: Vec3::ZERO,
            normal: Vec3::ZERO,
            hit: None,
        };
        let mut hit = false;
        if flags != COLF_ALL && self.dyn_grid.is_some() && self.sphere_in_dynamics(&mut p) {
            let end = p.pos;
            p.dir = end - p.from;
            p.dir_n = p.dir.normalized();
            p.to = end;
            p.min_x = f32_min(from.x, p.to.x) - radius;
            p.min_z = f32_min(from.z, p.to.z) - radius;
            p.max_x = radius + f32_max(from.x, p.to.x);
            p.max_z = radius + f32_max(from.z, p.to.z);
            p.dist_sq = p.dir.square();
            hit = true;
        }
        if flags2 != COLF_ALL {
            let min_y = f32_min(from.y, p.to.y) - radius;
            p.side = Vec3::new(0.0, 1.0, 0.0).cross(p.dir_n);
            if p.side.square() < 0.001_f32 {
                p.side = Vec3::new(1.0, 0.0, 0.0);
            }
            p.side.normalize();
            let d0 = -p.side.dot(from + p.side * radius);
            let d1 = -p.side.dot(from - p.side * radius);
            if d0 > d1 {
                p.side_d_min = d1;
                p.side_d_max = d0;
            } else {
                p.side_d_min = d0;
                p.side_d_max = d1;
            }
            let mut last_x = self.last_x;
            let mut last_z = self.last_z;
            let mut last_cell = self.last_cell;
            if let Some(level) = self.level.as_ref() {
                if let Some((x0, x1, z0, z1)) =
                    level_grid_range(level, p.min_x, p.max_x, p.min_z, p.max_z)
                {
                    for z in z0..z1 {
                        for x in x0..x1 {
                            let cell_idx = x + z * level.width;
                            if let Some(cell) = level.cells.get(cell_idx) {
                                if cell.max_y >= min_y {
                                    hit |= Self::sphere_in_tree_level(level, cell_idx, &mut p);
                                }
                                last_x = x as i32;
                                last_z = z as i32;
                                last_cell = Some(cell_idx);
                            }
                        }
                    }
                }
            }
            self.last_x = last_x;
            self.last_z = last_z;
            self.last_cell = last_cell;
        }
        if !hit {
            return None;
        }
        self.last_sphere_distance = p.dist_sq;
        p.normal.normalize();
        if let Some(out_pos) = pos {
            *out_pos = p.pos;
        }
        if let Some(out_norm) = normal {
            *out_norm = -p.normal;
        }
        p.hit
    }

    /// Port of `g_collision::TestSphereB` (`Game.exe` RVA `0x1d5940`, VA `0x005d5940`,
    /// `game/collision/g_colls.cpp:58-62`).
    #[allow(clippy::too_many_arguments)]
    pub fn test_sphere_b(
        &mut self,
        from: Vec3,
        dir: Vec3,
        radius: f32,
        pos: Option<&mut Vec3>,
        normal: Option<&mut Vec3>,
        flags: u32,
        flags2: u32,
    ) -> Option<CollisionHit> {
        self.test_sphere_b_core(from, dir, radius, pos, normal, flags, flags2)
    }

    /// Port of `g_collision::_TestSphereSlide` (`Game.exe` RVA `0x1d4570`, VA `0x005d4570`,
    /// `game/collision/g_c_sph.cpp:1515-1561`).
    #[allow(clippy::too_many_arguments)]
    pub fn test_sphere_slide_core(
        &mut self,
        from: Vec3,
        dir: Vec3,
        radius: f32,
        pos: &mut Vec3,
        normal: Option<&mut Vec3>,
        flags: u32,
        flags2: u32,
    ) -> Option<CollisionHit> {
        let mut n = Vec3::new(0.0, 1.0, 0.0);
        let mut f = from + Vec3::new(0.0, 0.01, 0.0);
        let mut d = dir - Vec3::new(0.0, 0.02, 0.0);
        let mut ret: Option<CollisionHit> = None;
        self.num_contacts = 0;

        for _ in 0..10 {
            let mut hp = Vec3::ZERO;
            let Some(hit) =
                self.test_sphere_b_core(f, d, radius, Some(&mut hp), Some(&mut n), flags, flags2)
            else {
                break;
            };
            ret = Some(hit);
            let dist = -n.dot(hp);
            let pl = Plane::new(n, dist);
            let dst = pl.intersection(f + d, n).unwrap_or(f + d);
            f = hp;
            d = dst - hp;
            for j in 0..self.num_contacts {
                let cp = self.contacts[j].plane;
                let dd = cp.normal.dot(d);
                if !dd.is_finite() || dd.abs() < MRG_ZERO {
                    continue;
                }
                let t = -(hp.dot(cp.normal) + cp.d) / dd;
                if t.is_finite() && t > 0.0 && t < 1.0 {
                    d = d * t * 0.95;
                }
            }
            if self.num_contacts < MAX_SLIDE_CONTACTS {
                let coll = if (self.hit_header_flags(hit) & COLLHF_DYNAMIC) != 0 {
                    Some(hit)
                } else {
                    None
                };
                self.contacts[self.num_contacts] = SlideContact {
                    plane: Plane::new(n, dist),
                    pos: hp,
                    coll,
                };
                self.num_contacts += 1;
            }
        }
        *pos = f + d;
        if let Some(out_n) = normal {
            *out_n = n;
        }
        ret
    }

    /// Port of `g_collision::TestSphereSlide` (`Game.exe` RVA `0x1d5960`, VA `0x005d5960`,
    /// `game/collision/g_colls.cpp:68-76`).
    pub fn test_sphere_slide(
        &mut self,
        from: Vec3,
        dir: Vec3,
        radius: f32,
    ) -> (Option<CollisionHit>, &[SlideContact]) {
        let mut pos = Vec3::ZERO;
        let mut normal = Vec3::ZERO;
        let ret = self.test_sphere_slide_core(from, dir, radius, &mut pos, Some(&mut normal), 0, 0);
        (ret, &self.contacts[..self.num_contacts])
    }

    /// Port of `g_collision::SphereInVehicle` (`Game.exe` RVA `0x1d4c30`, VA `0x005d4c30`,
    /// `game/collision/g_c_sph.cpp:1619-1747`).
    pub fn sphere_in_vehicle(&self, colls: &[DynObjId], p: &mut SphereParam) -> bool {
        let mut hit = false;
        for &obj_id in colls {
            let Some(obj) = self.dyn_objects.get(obj_id.0) else {
                continue;
            };
            if (obj.flags & p.flags) != 0 || self.is_excluded_owner(obj_id) {
                continue;
            }
            match obj.coll_type & DYNCOLL_TYPE {
                DYNCOLL_SPHERE => {
                    let bs = obj.bsphere;
                    let d = bs.pos - p.from;
                    let mut t = d.dot(p.dir_n);
                    let r = bs.radius + p.radius;
                    let disc = r * r - (d.square() - t * t);
                    if !disc.is_finite() || disc < 0.0 {
                        continue;
                    }
                    t -= disc.sqrt();
                    if !t.is_finite() || t < -p.radius || t * t >= p.dist_sq {
                        continue;
                    }
                    p.pos = p.from + p.dir_n * t;
                    p.normal = bs.pos - p.pos;
                    if p.normal.y < 0.0 {
                        p.normal.y = 0.0;
                    }
                    p.hit = Some(CollisionHit::Dynamic(obj_id));
                    p.dist_sq = t * t;
                    hit = true;
                }
                DYNCOLL_SPHERE_OUTSIDE => {
                    let bs = obj.bsphere;
                    let d = bs.pos - p.from;
                    let mut t = d.dot(p.dir_n);
                    let r = bs.radius + p.radius;
                    let disc = r * r - (d.square() - t * t);
                    if !disc.is_finite() || disc < 0.0 {
                        continue;
                    }
                    t -= disc.sqrt();
                    if !t.is_finite() || t < -p.radius || t * t >= p.dist_sq {
                        continue;
                    }
                    hit = true;
                    p.pos = p.from + p.dir_n * t;
                    p.normal = bs.pos - p.pos;
                    p.hit = Some(CollisionHit::Dynamic(obj_id));
                    p.dist_sq = t * t;
                }
                DYNCOLL_AABB => {
                    if Self::sphere_in_aa_box(obj.bbox.min, obj.bbox.max, p) {
                        p.hit = Some(CollisionHit::Dynamic(obj_id));
                        hit = true;
                    }
                }
                DYNCOLL_OBB => {
                    let mut sp = *p;
                    sp.from = sp.from.mul_matrix(&obj.inv_matrix);
                    sp.to = sp.to.mul_matrix(&obj.inv_matrix);
                    sp.dir = sp.to - sp.from;
                    sp.dir_n = sp.dir.normalized();
                    if Self::sphere_in_aa_box(obj.bbox.min, obj.bbox.max, &mut sp) {
                        p.pos = sp.pos.mul_matrix(&obj.matrix);
                        p.dist_sq = sp.dist_sq;
                        p.normal = sp.normal.rotate_by_matrix(&obj.matrix);
                        hit = true;
                        p.hit = Some(CollisionHit::Dynamic(obj_id));
                    }
                }
                DYNCOLL_CYLINDER => {
                    let bs = obj.bsphere;
                    let mut d = bs.pos - p.from;
                    d.y = 0.0;
                    let mut n = p.dir_n;
                    n.y = 0.0;
                    let len = n.magnitude();
                    if !len.is_finite() || len.abs() < MRG_ZERO {
                        return false;
                    }
                    let inv = 1.0 / len;
                    n *= inv;
                    let b = d.dot(n);
                    let r = obj.cylinder_radius + p.radius;
                    let disc = r * r - (d.square() - b * b);
                    if !disc.is_finite() || disc <= 0.0 {
                        return false;
                    }
                    let t = (b - disc.sqrt()) * inv;
                    if !t.is_finite() || t < -p.radius || t * t >= p.dist_sq {
                        return false;
                    }
                    p.pos = p.from + p.dir_n * t;
                    p.normal = bs.pos - p.pos;
                    p.hit = Some(CollisionHit::Dynamic(obj_id));
                    p.dist_sq = t * t;
                    p.normal.y = 0.0;
                    return true;
                }
                _ => {}
            }
        }
        hit
    }

    /// Port of `g_collision::TestSphereInVehicle` (`Game.exe` RVA `0x1d5490`, VA `0x005d5490`,
    /// `game/collision/g_c_sph.cpp:1755-1781`).
    #[allow(clippy::too_many_arguments)]
    pub fn test_sphere_in_vehicle(
        &mut self,
        colls: &[DynObjId],
        from: Vec3,
        dir: Vec3,
        radius: f32,
        pos: Option<&mut Vec3>,
        normal: Option<&mut Vec3>,
        flags: u32,
        flags2: u32,
    ) -> Option<CollisionHit> {
        if !from.is_finite() || !dir.is_finite() || !radius.is_finite() {
            return None;
        }
        let mut p = SphereParam {
            from,
            dir,
            dir_n: dir.normalized(),
            to: from + dir,
            radius,
            flags,
            flags2,
            dist_sq: dir.square(),
            ..SphereParam::default()
        };
        if !self.sphere_in_vehicle(colls, &mut p) {
            return None;
        }
        self.last_sphere_distance = p.dist_sq;
        p.normal.normalize();
        if let (Some(cb), Some(CollisionHit::Dynamic(obj_id))) = (self.next_coll_callback, p.hit) {
            if let Some(obj) = self.dyn_objects.get(obj_id.0) {
                if (obj.coll_type & DYNCOLL_DYNAMIC) != 0 {
                    self.last_callback_result = Some(cb(obj_id, &mut p));
                }
            }
        }
        self.vehicle_hit_pos = p.pos;
        if let Some(out_pos) = pos {
            *out_pos = p.pos;
        }
        if let Some(out_norm) = normal {
            *out_norm = -p.normal;
        }
        p.hit
    }

    // -----------------------------------------------------------------------
    // Dynamic/static box sweep (`_TestDBox` / `TestDBox`, `g_c_glob.cpp`, `g_colls.cpp`)
    // -----------------------------------------------------------------------

    /// Port of `g_collision::BoxInDynamic` (`g_c_glob.cpp:548-622`).
    fn box_in_dynamic(&self, p: &BoxParam) -> bool {
        let Some(grid) = self.dyn_grid.as_ref() else {
            return false;
        };
        let Some((x0, x1, z0, z1)) =
            dyn_grid_range(grid, p.bbox.min.x, p.bbox.max.x, p.bbox.min.z, p.bbox.max.z)
        else {
            return false;
        };
        for z in z0..z1 {
            for x in x0..x1 {
                let Some(cell_id) = grid.cells.get(x + z * grid.width).copied().flatten() else {
                    continue;
                };
                let Some(cell) = self.dyn_cells.get(cell_id.0) else {
                    continue;
                };
                for &obj_id in &cell.objects {
                    let Some(obj) = self.dyn_objects.get(obj_id.0) else {
                        continue;
                    };
                    if (obj.flags & p.flags) != 0 || self.is_excluded_owner(obj_id) {
                        continue;
                    }
                    match obj.coll_type & DYNCOLL_TYPE {
                        DYNCOLL_AABB => {
                            let bb = obj.bbox;
                            if bb.min.x > p.bbox.max.x
                                || bb.min.y > p.bbox.max.y
                                || bb.min.z > p.bbox.max.z
                                || bb.max.x < p.bbox.min.x
                                || bb.max.y < p.bbox.min.y
                                || bb.max.z < p.bbox.min.z
                            {
                                continue;
                            }
                            return true;
                        }
                        DYNCOLL_OBB | DYNCOLL_SPHERE | DYNCOLL_SPHERE_OUTSIDE => {
                            let bs = obj.bsphere;
                            let d = p.center - bs.pos;
                            let r = bs.radius + p.radius;
                            if d.square() > r * r {
                                continue;
                            }
                            return true;
                        }
                        _ => {}
                    }
                }
            }
        }
        false
    }

    /// Port of `g_collision::BoxInNonFace` (`g_c_glob.cpp:627-671`).
    fn box_in_nonface(level: &CollisionLevel, vol: StaticVolumeRef, p: &BoxParam) -> bool {
        match vol {
            StaticVolumeRef::Xtobb(idx) => {
                let Some(v) = level.xtobbs.get(idx) else {
                    return false;
                };
                v.bbox.min.x < p.bbox.max.x
                    && v.bbox.max.x > p.bbox.min.x
                    && v.bbox.min.z < p.bbox.max.z
                    && v.bbox.max.z > p.bbox.min.z
                    && v.bbox.min.y < p.bbox.max.y
                    && v.bbox.max.y > p.bbox.min.y
            }
            StaticVolumeRef::Aabb(idx) => {
                let Some(v) = level.aabbs.get(idx) else {
                    return false;
                };
                v.bbox.min.x < p.bbox.max.x
                    && v.bbox.max.x > p.bbox.min.x
                    && v.bbox.min.z < p.bbox.max.z
                    && v.bbox.max.z > p.bbox.min.z
                    && v.bbox.min.y < p.bbox.max.y
                    && v.bbox.max.y > p.bbox.min.y
            }
            StaticVolumeRef::Obb(idx) => {
                let Some(obb) = level.obbs.get(idx) else {
                    return false;
                };
                let c = p.center.mul_matrix(&obb.inv_matrix);
                let r = p.radius;
                c.x + r > obb.extents.min.x
                    && c.x - r < obb.extents.max.x
                    && c.z + r > obb.extents.min.z
                    && c.z - r < obb.extents.max.z
                    && c.y + r > 0.0
                    && c.y - r < 0.0
            }
            StaticVolumeRef::Cylinder(idx) => {
                let Some(cyl) = level.cylinders.get(idx) else {
                    return false;
                };
                let d = Vec3::new(cyl.x, p.center.y, cyl.z) - p.center;
                let r = cyl.radius + p.radius;
                d.square() < r * r
            }
            StaticVolumeRef::Sphere(idx) => {
                let Some(sph) = level.spheres.get(idx) else {
                    return false;
                };
                let d = sph.pos - p.center;
                let r = sph.radius + p.radius;
                d.square() < r * r
            }
            StaticVolumeRef::Triface(_) => false,
        }
    }

    /// Port of `g_collision::BoxInTreeLevel` (`g_c_glob.cpp:676-728`).
    fn box_in_tree_level(level: &CollisionLevel, cell_idx: usize, p: &BoxParam) -> bool {
        let Some(cell) = level.cells.get(cell_idx) else {
            return false;
        };
        for &vol in &cell.volumes {
            let Some(flags) = level.volume_flags(vol) else {
                continue;
            };
            if (flags & (VOLF_NONFACE | VOLF_DISABLED)) != 0 {
                if (flags & VOLF_DISABLED) == 0 && Self::box_in_nonface(level, vol, p) {
                    return true;
                }
                continue;
            }
            let StaticVolumeRef::Triface(face_idx) = vol else {
                continue;
            };
            let Some(f) = level.trifaces.get(face_idx) else {
                continue;
            };
            if f.vertices[2].x < p.bbox.min.x {
                continue;
            }
            if f.vertices[0].x > p.bbox.max.x {
                return false;
            }
            let mut lo = f.vertices[0].y;
            let mut hi = lo;
            widen_minmax(f.vertices[2].y, &mut lo, &mut hi);
            widen_minmax(f.vertices[1].y, &mut lo, &mut hi);
            if lo > p.bbox.max.y || hi < p.bbox.min.y {
                continue;
            }
            lo = f.vertices[0].z;
            hi = lo;
            widen_minmax(f.vertices[2].z, &mut lo, &mut hi);
            widen_minmax(f.vertices[1].z, &mut lo, &mut hi);
            if lo > p.bbox.max.z || hi < p.bbox.min.z {
                continue;
            }
            let d = (p.center2 - f.vertices[0]).dot(f.normal).abs();
            if d * d > p.radius2 {
                continue;
            }
            return true;
        }
        false
    }

    /// Port of `g_collision::_TestDBox` (`g_c_glob.cpp:752-822`).
    #[allow(clippy::too_many_arguments)]
    pub fn test_dbox_core(
        &self,
        bbox: BBox,
        m0: &Mat4,
        m1: &Mat4,
        dir: Vec3,
        v1: Vec3,
        v2: Vec3,
        flags: u32,
        flags2: u32,
    ) -> bool {
        let Some(level) = self.level.as_ref() else {
            return false;
        };
        if !bbox.min.is_finite()
            || !bbox.max.is_finite()
            || !dir.is_finite()
            || !v1.is_finite()
            || !v2.is_finite()
        {
            return false;
        }
        let corners0 = get_bbox_corners(bbox);
        let first = corners0[0].mul_matrix(m0);
        let mut combined = BBox::new(first, first);
        for c in &corners0[1..] {
            let w = c.mul_matrix(m0);
            widen_minmax(w.x, &mut combined.min.x, &mut combined.max.x);
            widen_minmax(w.z, &mut combined.min.z, &mut combined.max.z);
            widen_minmax(w.y, &mut combined.min.y, &mut combined.max.y);
        }
        let mut last_corner = Vec3::ZERO;
        for c in &corners0 {
            let w = c.mul_matrix(m1);
            widen_minmax(w.x, &mut combined.min.x, &mut combined.max.x);
            widen_minmax(w.z, &mut combined.min.z, &mut combined.max.z);
            widen_minmax(w.y, &mut combined.min.y, &mut combined.max.y);
            last_corner = w;
        }
        let center = ((bbox.max + bbox.min) * 0.5).mul_matrix(m1);
        let radius = (center - last_corner).square();
        let center2 = center + v2 * 20.0;
        let radius2 = (center2 - last_corner).square();
        let p = BoxParam {
            bbox: combined,
            center,
            center2,
            radius,
            radius2,
            flags,
            flags2,
        };
        if flags != COLF_ALL && self.box_in_dynamic(&p) {
            return true;
        }
        if flags2 == COLF_ALL {
            return false;
        }
        let Some((x0, x1, z0, z1)) = level_grid_range(
            level,
            p.bbox.min.x,
            p.bbox.max.x,
            p.bbox.min.z,
            p.bbox.max.z,
        ) else {
            return false;
        };
        let mut hit = false;
        for z in z0..z1 {
            for x in x0..x1 {
                let cell_idx = x + z * level.width;
                if let Some(cell) = level.cells.get(cell_idx) {
                    if cell.max_y > p.bbox.min.y {
                        hit |= Self::box_in_tree_level(level, cell_idx, &p);
                    }
                }
            }
        }
        hit
    }

    /// Port of `g_collision::TestDBox` (`Game.exe` RVA `0x1d59b0`, VA `0x005d59b0`,
    /// `game/collision/g_colls.cpp:80-84`).
    #[allow(clippy::too_many_arguments)]
    pub fn test_dbox(
        &self,
        bbox: BBox,
        m0: &Mat4,
        m1: &Mat4,
        dir: Vec3,
        v1: Vec3,
        v2: Vec3,
        flags: u32,
        flags2: u32,
    ) -> bool {
        self.test_dbox_core(bbox, m0, m1, dir, v1, v2, flags, flags2)
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI32, Ordering};

    fn make_simple_level() -> CollisionLevel {
        CollisionLevel::new_uniform(0.0, 0.0, 40.0, 40.0, 4, 4, 10.0).expect("valid level")
    }

    fn make_dyn_sphere(pos: Vec3, radius: f32, flags: u32) -> DynamicCollObject {
        DynamicCollObject {
            coll_type: DYNCOLL_SPHERE,
            flags,
            bsphere: BSphere::new(pos, radius),
            ..DynamicCollObject::default()
        }
    }

    fn make_dyn_aabb(min: Vec3, max: Vec3, flags: u32) -> DynamicCollObject {
        let center = (min + max) * 0.5;
        let radius = ((max - min) * 0.5).magnitude();
        DynamicCollObject {
            coll_type: DYNCOLL_AABB,
            flags,
            bsphere: BSphere::new(center, radius),
            bbox: BBox::new(min, max),
            ..DynamicCollObject::default()
        }
    }

    #[test]
    fn test_new_destroy_and_game_done() {
        let mut cq = CollisionQueries::new();
        assert!(cq.level.is_none());
        assert!(cq.dyn_grid.is_none());
        assert_eq!(cq.num_contacts, 0);

        let level = make_simple_level();
        cq.set_level(level, true);
        assert!(cq.level.is_some());
        assert!(cq.dyn_grid.is_some());

        let obj = cq.add_dynamic_object(make_dyn_sphere(Vec3::new(5.0, 1.0, 5.0), 1.0, 0));
        cq.dyn_insert(obj);
        assert!(cq.dyn_objects[obj.0].cell.is_some());

        cq.game_done();
        assert!(cq.level.is_none());
        assert!(cq.dyn_grid.is_none());
        assert!(cq.free_cells.is_empty());
        assert!(cq.dyn_queue.is_empty());
        assert!(cq.dyn_objects[obj.0].cell.is_none());

        cq.destroy();
        assert!(cq.dyn_objects.is_empty());
        assert!(cq.dyn_cells.is_empty());
    }

    #[test]
    fn test_dyn_optimize_tick_and_wipe_out() {
        let mut cq = CollisionQueries::new();
        assert!(cq.init_dyn_grid(0.0, 0.0, 40.0, 40.0, 4, 4));

        let id1 = cq.add_dynamic_object(make_dyn_sphere(Vec3::new(5.0, 0.0, 5.0), 1.0, 0));
        let id2 = cq.add_dynamic_object(make_dyn_sphere(Vec3::new(15.0, 0.0, 5.0), 1.0, 0));
        cq.dyn_insert(id1);
        cq.dyn_insert(id2);
        let cell1 = cq.dyn_objects[id1.0].cell.expect("cell1");

        cq.dyn_erase(id1);
        assert_eq!(cq.dyn_queue.len(), 1);
        cq.dyn_optimize_tick();
        assert!(cq.dyn_queue.is_empty());
        assert_eq!(cq.free_cells, vec![cell1]);

        // Re-inserting reuses the recycled cell from free_cells.
        let id3 = cq.add_dynamic_object(make_dyn_sphere(Vec3::new(25.0, 0.0, 25.0), 1.0, 0));
        cq.dyn_insert(id3);
        assert_eq!(cq.dyn_objects[id3.0].cell, Some(cell1));
        assert!(cq.free_cells.is_empty());

        cq.dyn_wipe_out();
        assert!(cq.free_cells.is_empty());
        assert!(cq.dyn_queue.is_empty());
        assert!(cq.dyn_objects[id2.0].cell.is_none());
        assert!(cq.dyn_objects[id3.0].cell.is_none());
    }

    #[test]
    fn test_sphere_sphere_cases() {
        // Already overlapping -> 0.0
        let t_overlap = CollisionQueries::test_sphere_sphere(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            1.0,
            Vec3::new(1.5, 0.0, 0.0),
            Vec3::ZERO,
            1.0,
        );
        assert_eq!(t_overlap, 0.0);

        // Zero relative velocity and separated -> -1.0
        let t_static = CollisionQueries::test_sphere_sphere(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            0.5,
            Vec3::new(5.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            0.5,
        );
        assert_eq!(t_static, -1.0);

        // Head-on approach: distance 10, combined radius 2, relative speed 4 -> hit at t = 2.0
        let t_hit = CollisionQueries::test_sphere_sphere(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
            1.0,
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::new(-2.0, 0.0, 0.0),
            1.0,
        );
        assert!((t_hit - 2.0).abs() < 1e-5, "t_hit={t_hit}");

        // Parallel miss -> negative discriminant
        let t_miss = CollisionQueries::test_sphere_sphere(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            0.5,
            Vec3::new(0.0, 5.0, 0.0),
            Vec3::ZERO,
            0.5,
        );
        assert!(t_miss < 0.0);

        // Non-finite input guard
        let t_nan = CollisionQueries::test_sphere_sphere(
            Vec3::new(f32::NAN, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            1.0,
            Vec3::ZERO,
            Vec3::ZERO,
            1.0,
        );
        assert_eq!(t_nan, -1.0);
    }

    #[test]
    fn test_sphere_curve_and_curve_curve() {
        let curve0 = vec![
            CurveSpherePoint {
                pos: Vec3::new(0.0, 0.0, 0.0),
                t: 0.0,
            },
            CurveSpherePoint {
                pos: Vec3::new(10.0, 0.0, 0.0),
                t: 2.0,
            },
        ];
        let curve1 = vec![
            CurveSpherePoint {
                pos: Vec3::new(10.0, 0.0, 0.0),
                t: 0.0,
            },
            CurveSpherePoint {
                pos: Vec3::new(0.0, 0.0, 0.0),
                t: 2.0,
            },
        ];

        // Opposite velocities of 5 u/s, initial distance 10, combined radius 2 -> collide at t = 0.8
        let t_cc = CollisionQueries::test_curve_curve(&curve0, 1.0, &curve1, 1.0);
        assert!((t_cc - 0.8).abs() < 1e-4, "t_cc={t_cc}");

        // Short curve returns FLT_MAX / 1000.0
        assert_eq!(
            CollisionQueries::test_curve_curve(&curve0[..1], 1.0, &curve1, 1.0),
            f32::MAX
        );
        assert_eq!(
            CollisionQueries::test_sphere_curve(
                Vec3::ZERO,
                Vec3::new(1.0, 0.0, 0.0),
                1.0,
                &curve0[..1],
                1.0
            ),
            1000.0
        );

        // Sphere at (10, 0, 0) moving (-5, 0, 0) against curve0 -> meets at t = 0.8
        let t_sc = CollisionQueries::test_sphere_curve(
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::new(-5.0, 0.0, 0.0),
            1.0,
            &curve0,
            1.0,
        );
        assert!((t_sc - 0.8).abs() < 1e-4, "t_sc={t_sc}");
    }

    #[test]
    fn test_line_in_aa_box_inverted() {
        let min = Vec3::new(-2.0, -2.0, -2.0);
        let max = Vec3::new(2.0, 2.0, 2.0);

        // Moving upward along +Y exits max.y at t = 0.5
        let mut p = LineParam {
            from: Vec3::new(0.0, 0.0, 0.0),
            dir: Vec3::new(0.0, 4.0, 0.0),
            t: 1.0,
            ..LineParam::default()
        };
        assert!(CollisionQueries::line_in_aa_box_inverted(min, max, &mut p));
        assert!((p.t - 0.5).abs() < 1e-5);
        assert_eq!(p.normal, Vec3::new(0.0, 1.0, 0.0));

        // Horizontal along -X exits min.x at t = 0.25
        let mut px = LineParam {
            from: Vec3::new(0.0, 0.0, 0.0),
            dir: Vec3::new(-8.0, 0.0, 0.0),
            t: 1.0,
            ..LineParam::default()
        };
        assert!(CollisionQueries::line_in_aa_box_inverted(min, max, &mut px));
        assert!((px.t - 0.25).abs() < 1e-5);
        assert_eq!(px.normal, Vec3::new(-1.0, 0.0, 0.0));

        // Zero direction -> false
        let mut pz = LineParam {
            from: Vec3::ZERO,
            dir: Vec3::ZERO,
            t: 1.0,
            ..LineParam::default()
        };
        assert!(!CollisionQueries::line_in_aa_box_inverted(
            min, max, &mut pz
        ));
    }

    #[test]
    fn test_line_in_dynamics_inner_dyn_and_test_line_h_dynamic() {
        let mut cq = CollisionQueries::new();
        cq.set_level(make_simple_level(), true);

        let sph_id = cq.add_dynamic_object(make_dyn_sphere(Vec3::new(10.0, 2.0, 10.0), 2.0, 0));
        cq.dyn_insert(sph_id);

        // Scatter object owned by ACTOR_SCATTER
        let scatter_id = cq.add_dynamic_object(DynamicCollObject {
            coll_type: DYNCOLL_SCATTER,
            bsphere: BSphere::new(Vec3::new(5.0, 2.0, 10.0), 1.5),
            owner_type: ACTOR_SCATTER,
            ..DynamicCollObject::default()
        });
        cq.dyn_insert(scatter_id);

        // Ray starting inside sphere hits at t = 0.0 via InnerDyn
        let mut hit_pos = Vec3::ZERO;
        let mut hit_norm = Vec3::ZERO;
        let hit = cq.test_line_v_inner_dyn(
            Vec3::new(9.5, 2.0, 10.0),
            Vec3::new(5.0, 0.0, 0.0),
            Some(&mut hit_pos),
            Some(&mut hit_norm),
            0,
            0,
        );
        assert_eq!(hit, Some(CollisionHit::Dynamic(sph_id)));
        assert!((hit_pos.x - 9.5).abs() < 1e-5);

        // TestLineHDynamic hits sphere from outside and records scatter event
        let dyn_hit = cq.test_line_h_dynamic(
            Vec3::new(2.0, 2.0, 10.0),
            Vec3::new(12.0, 0.0, 0.0),
            Some(&mut hit_pos),
            Some(&mut hit_norm),
            0,
        );
        assert_eq!(dyn_hit, Some(sph_id));
        assert!((hit_pos.x - 8.0).abs() < 1e-4);
        assert!((hit_norm.x + 1.0).abs() < 1e-4);
        assert_eq!(cq.scatter_hits.len(), 1);
        assert_eq!(cq.scatter_hits[0].object, scatter_id);

        // Excluding owner skips sphere
        cq.dyn_set_next_coll_owner(Some(sph_id), None);
        let skipped = cq.test_line_h_dynamic(
            Vec3::new(2.0, 2.0, 10.0),
            Vec3::new(12.0, 0.0, 0.0),
            None,
            None,
            0,
        );
        assert!(skipped.is_none());
    }

    #[test]
    fn test_line_h_static_and_test_line_h_all_octants_and_shot_pass_half() {
        let mut level = make_simple_level();
        // Place an AABB in cell (2, 2) covering x=[22, 26], y=[0, 5], z=[22, 26]
        let box_idx = level.aabbs.len();
        level.aabbs.push(VolumeAabb {
            flags: VOLTYPE_AABB | COLF2_SHOT_PASS_HALF,
            frame_id: 1,
            bbox: BBox::new(Vec3::new(22.0, 0.0, 22.0), Vec3::new(26.0, 5.0, 26.0)),
        });
        let cidx = level.cell_index(2, 2).unwrap();
        level.cells[cidx]
            .volumes
            .push(StaticVolumeRef::Aabb(box_idx));
        level.cells[cidx].max_y = 5.0;

        let mut cq = CollisionQueries::new();
        cq.set_level(level, true);

        // Approach from all 8 octants toward center (24, 2, 24)
        let starts = [
            Vec3::new(4.0, 2.0, 18.0),  // +X, +Z, |dx|>|dz|
            Vec3::new(4.0, 2.0, 30.0),  // +X, -Z, |dx|>|dz|
            Vec3::new(39.0, 2.0, 18.0), // -X, +Z, |dx|>|dz|
            Vec3::new(39.0, 2.0, 30.0), // -X, -Z, |dx|>|dz|
            Vec3::new(18.0, 2.0, 4.0),  // +X, +Z, |dz|>|dx|
            Vec3::new(30.0, 2.0, 4.0),  // -X, +Z, |dz|>|dx|
            Vec3::new(18.0, 2.0, 39.0), // +X, -Z, |dz|>|dx|
            Vec3::new(30.0, 2.0, 39.0), // -X, -Z, |dz|>|dx|
        ];
        for start in starts {
            let dir = Vec3::new(24.0, 2.0, 24.0) - start;
            let mut pos = Vec3::ZERO;
            let hit = cq.test_line_h_static(start, dir, Some(&mut pos), None, 0);
            assert_eq!(
                hit,
                Some(CollisionHit::Static(StaticVolumeRef::Aabb(box_idx)))
            );

            let hit2 = cq.test_line_h(start, dir, Some(&mut pos), None, COLF_ALL, 0);
            assert_eq!(
                hit2,
                Some(CollisionHit::Static(StaticVolumeRef::Aabb(box_idx)))
            );
        }

        // Verify COLF2_SHOT_PASS_HALF toggles deterministically across seeds
        let mut saw_hit = false;
        let mut saw_miss = false;
        for seed in 0..32u32 {
            cq.set_rng_seed(seed);
            let h = cq.test_line_h_static(
                Vec3::new(4.0, 2.0, 24.0),
                Vec3::new(30.0, 0.0, 0.0),
                None,
                None,
                COLF2_SHOT_PASS_HALF,
            );
            if h.is_some() {
                saw_hit = true;
            } else {
                saw_miss = true;
            }
        }
        assert!(saw_hit && saw_miss);
    }

    #[test]
    fn test_find_static_colls_in_locality_and_find_dynamic_colls_in_line() {
        let mut level = make_simple_level();
        // Material 5 AABB and Material 12 OBB in cell (1, 1)
        let aabb_idx = level.aabbs.len();
        level.aabbs.push(VolumeAabb {
            flags: (5u32 << VOLF_MATERIAL_SHIFT) | VOLTYPE_AABB,
            frame_id: 1,
            bbox: BBox::new(Vec3::new(12.0, 0.0, 12.0), Vec3::new(14.0, 2.0, 14.0)),
        });
        let obb_idx = level.obbs.len();
        level.obbs.push(VolumeObb {
            flags: (12u32 << VOLF_MATERIAL_SHIFT) | VOLTYPE_OBB,
            frame_id: 2,
            extents: BBox::new(Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 0.0, 1.0)),
            matrix: Mat4::translation(Vec3::new(15.0, 1.0, 15.0)),
            inv_matrix: Mat4::translation(Vec3::new(-15.0, -1.0, -15.0)),
        });
        let cidx = level.cell_index(1, 1).unwrap();
        level.cells[cidx]
            .volumes
            .push(StaticVolumeRef::Aabb(aabb_idx));
        level.cells[cidx]
            .volumes
            .push(StaticVolumeRef::Obb(obb_idx));
        level.cells[cidx].max_y = 2.0;

        let mut cq = CollisionQueries::new();
        cq.set_level(level, true);

        let mut found = Vec::new();
        cq.find_static_colls_in_locality(Vec3::new(13.0, 1.0, 13.0), 4.0, 4, 8, &mut found);
        assert_eq!(
            found,
            vec![CollisionHit::Static(StaticVolumeRef::Aabb(aabb_idx))]
        );

        cq.find_static_colls_in_locality(Vec3::new(13.0, 1.0, 13.0), 4.0, 1, 20, &mut found);
        assert_eq!(found.len(), 2);

        // Multiple dynamic objects along one line all collected by FindDynamicCollsInLine
        let d1 = cq.add_dynamic_object(make_dyn_sphere(Vec3::new(10.0, 1.0, 10.0), 1.0, 0));
        let d2 = cq.add_dynamic_object(make_dyn_aabb(
            Vec3::new(18.0, 0.0, 9.0),
            Vec3::new(20.0, 2.0, 11.0),
            0,
        ));
        let d3 = cq.add_dynamic_object(make_dyn_sphere(
            Vec3::new(15.0, 1.0, 10.0),
            1.0,
            DYNCOLLF_TRIGGER,
        ));
        cq.dyn_insert(d1);
        cq.dyn_insert(d2);
        cq.dyn_insert(d3);

        let mut dyn_found = Vec::new();
        let count = cq.find_dynamic_colls_in_line(
            Vec3::new(2.0, 1.0, 10.0),
            Vec3::new(25.0, 0.0, 0.0),
            &mut dyn_found,
            DYNCOLLF_TRIGGER,
        );
        assert_eq!(count, 2);
        assert!(dyn_found.contains(&CollisionHit::Dynamic(d1)));
        assert!(dyn_found.contains(&CollisionHit::Dynamic(d2)));
        assert!(!dyn_found.contains(&CollisionHit::Dynamic(d3)));
    }

    #[test]
    fn test_sphere_b_dynamics_and_slide() {
        let mut level = make_simple_level();
        // Horizontal ground triangle at y = 0 covering [0, 20] x [0, 20], normal = (0, -1, 0)
        // (normal points into solid, so downward move has dir.dot(normal) > 0)
        let face_idx = level.trifaces.len();
        level.trifaces.push(VolumeTriface {
            flags: 0,
            vertices: [
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(0.0, 0.0, 20.0),
                Vec3::new(20.0, 0.0, 0.0),
            ],
            normal: Vec3::new(0.0, -1.0, 0.0),
            d: 0.0,
        });
        let cidx = level.cell_index(0, 0).unwrap();
        level.cells[cidx]
            .volumes
            .push(StaticVolumeRef::Triface(face_idx));
        level.cells[cidx].max_y = 0.0;

        let mut cq = CollisionQueries::new();
        cq.set_level(level, true);

        // Moving sphere downward hits the floor at y = radius = 0.5
        let mut pos = Vec3::ZERO;
        let mut norm = Vec3::ZERO;
        let hit = cq.test_sphere_b(
            Vec3::new(3.0, 2.0, 3.0),
            Vec3::new(0.0, -4.0, 0.0),
            0.5,
            Some(&mut pos),
            Some(&mut norm),
            0,
            0,
        );
        assert_eq!(
            hit,
            Some(CollisionHit::Static(StaticVolumeRef::Triface(face_idx)))
        );
        assert!((pos.y - 0.5).abs() < 1e-4, "pos={pos:?}");
        assert!((norm.y - 1.0).abs() < 1e-4, "norm={norm:?}");

        // TestSphereSlide along diagonal downward move hits floor and slides horizontally
        let (slide_hit, contacts) =
            cq.test_sphere_slide(Vec3::new(3.0, 1.0, 3.0), Vec3::new(2.0, -2.0, 0.0), 0.5);
        assert!(slide_hit.is_some());
        assert!(!contacts.is_empty());
        assert!(contacts[0].coll.is_none()); // static floor does not have COLLHF_DYNAMIC

        // Dynamic sphere hit in SphereInDynamics + push_scatter
        cq.push_scatter = true;
        let scat = cq.add_dynamic_object(DynamicCollObject {
            coll_type: DYNCOLL_SCATTER,
            bsphere: BSphere::new(Vec3::new(15.0, 5.0, 5.0), 1.0),
            owner_type: ACTOR_SCATTER,
            ..DynamicCollObject::default()
        });
        let dyn_sph = cq.add_dynamic_object(make_dyn_sphere(Vec3::new(18.0, 5.0, 5.0), 1.0, 0));
        cq.dyn_insert(scat);
        cq.dyn_insert(dyn_sph);

        let dhit = cq.test_sphere_b(
            Vec3::new(12.0, 5.0, 5.0),
            Vec3::new(10.0, 0.0, 0.0),
            0.5,
            Some(&mut pos),
            Some(&mut norm),
            0,
            0,
        );
        assert_eq!(dhit, Some(CollisionHit::Dynamic(dyn_sph)));
        assert!((pos.x - 16.5).abs() < 1e-4, "pos={pos:?}");
        assert_eq!(cq.scatter_hits.len(), 1);
    }

    static CB_COUNT: AtomicI32 = AtomicI32::new(0);

    fn vehicle_test_cb(_obj: DynObjId, _p: &mut SphereParam) -> i32 {
        CB_COUNT.fetch_add(1, Ordering::SeqCst) + 1
    }

    #[test]
    fn test_sphere_in_vehicle_and_callback() {
        CB_COUNT.store(0, Ordering::SeqCst);
        let mut cq = CollisionQueries::new();
        let sph = cq.add_dynamic_object(make_dyn_sphere(Vec3::new(5.0, 1.0, 0.0), 1.0, 0));
        let cyl = cq.add_dynamic_object(DynamicCollObject {
            coll_type: DYNCOLL_CYLINDER,
            bsphere: BSphere::new(Vec3::new(0.0, 0.0, 8.0), 1.0),
            cylinder_radius: 1.0,
            ..DynamicCollObject::default()
        });
        let colls = vec![sph];

        cq.dyn_set_next_coll_owner(None, Some(vehicle_test_cb));
        let mut pos = Vec3::ZERO;
        let mut norm = Vec3::ZERO;
        let hit = cq.test_sphere_in_vehicle(
            &colls,
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(10.0, 0.0, 0.0),
            0.5,
            Some(&mut pos),
            Some(&mut norm),
            0,
            0,
        );
        assert_eq!(hit, Some(CollisionHit::Dynamic(sph)));
        assert!((pos.x - 3.5).abs() < 1e-4, "pos={pos:?}");
        assert_eq!(CB_COUNT.load(Ordering::SeqCst), 1);
        assert_eq!(cq.last_callback_result, Some(1));
        assert_eq!(cq.vehicle_hit_pos, pos);

        // Cylinder (0x84) does not have DYNCOLL_DYNAMIC (0x40), so callback is not invoked
        let cyl_colls = vec![cyl];
        let hit_cyl = cq.test_sphere_in_vehicle(
            &cyl_colls,
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 12.0),
            0.5,
            Some(&mut pos),
            Some(&mut norm),
            0,
            0,
        );
        assert_eq!(hit_cyl, Some(CollisionHit::Dynamic(cyl)));
        assert!((pos.z - 6.5).abs() < 1e-4, "pos={pos:?}");
        assert_eq!(CB_COUNT.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn test_dbox_static_and_dynamic() {
        let mut level = make_simple_level();
        let aabb_idx = level.aabbs.len();
        level.aabbs.push(VolumeAabb {
            flags: VOLTYPE_AABB,
            frame_id: 7,
            bbox: BBox::new(Vec3::new(10.0, 0.0, 10.0), Vec3::new(14.0, 4.0, 14.0)),
        });
        let cidx = level.cell_index(1, 1).unwrap();
        level.cells[cidx]
            .volumes
            .push(StaticVolumeRef::Aabb(aabb_idx));
        level.cells[cidx].max_y = 4.0;

        let mut cq = CollisionQueries::new();
        cq.set_level(level, true);

        let unit = BBox::new(Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0));
        let m0 = Mat4::translation(Vec3::new(5.0, 2.0, 12.0));
        let m1_hit = Mat4::translation(Vec3::new(11.0, 2.0, 12.0));
        let m1_miss = Mat4::translation(Vec3::new(2.0, 2.0, 2.0));

        assert!(cq.test_dbox(
            unit,
            &m0,
            &m1_hit,
            Vec3::new(6.0, 0.0, 0.0),
            Vec3::ZERO,
            Vec3::ZERO,
            COLF_ALL,
            0,
        ));
        assert!(!cq.test_dbox(
            unit,
            &m0,
            &m1_miss,
            Vec3::new(-3.0, 0.0, -10.0),
            Vec3::ZERO,
            Vec3::ZERO,
            COLF_ALL,
            0,
        ));

        // Dynamic sphere hit with flags2 == COLF_ALL (skips static level)
        let dyn_s = cq.add_dynamic_object(make_dyn_sphere(Vec3::new(2.5, 2.0, 2.0), 1.0, 0));
        cq.dyn_insert(dyn_s);
        assert!(cq.test_dbox(
            unit,
            &m0,
            &m1_miss,
            Vec3::new(-3.0, 0.0, -10.0),
            Vec3::ZERO,
            Vec3::ZERO,
            0,
            COLF_ALL,
        ));
    }

    #[test]
    fn test_sphere_in_dynamics_all_shapes_and_inside_pushout() {
        let mut cq = CollisionQueries::new();
        cq.set_level(make_simple_level(), true);

        // Started inside a DYNCOLL_SPHERE:
        // - SphereInDynamics pushes out horizontally to x = 7.0 with dist_sq = 0.0
        // - _TestSphereB then recomputes dist_sq = (end - from).square() = 2.25
        let inside_sph = cq.add_dynamic_object(make_dyn_sphere(Vec3::new(10.0, 1.0, 10.0), 2.0, 0));
        cq.dyn_insert(inside_sph);
        let mut sp = SphereParam {
            from: Vec3::new(8.5, 1.0, 10.0),
            dir: Vec3::new(4.0, 0.0, 0.0),
            dir_n: Vec3::new(1.0, 0.0, 0.0),
            to: Vec3::new(12.5, 1.0, 10.0),
            radius: 1.0,
            min_x: 7.5,
            max_x: 13.5,
            min_z: 9.0,
            max_z: 11.0,
            dist_sq: 16.0,
            ..SphereParam::default()
        };
        assert!(cq.sphere_in_dynamics(&mut sp));
        assert_eq!(sp.hit, Some(CollisionHit::Dynamic(inside_sph)));
        assert_eq!(sp.dist_sq, 0.0);
        assert!((sp.pos.x - 7.0).abs() < 1e-4, "sp.pos={:?}", sp.pos);

        let mut pos = Vec3::ZERO;
        let mut norm = Vec3::ZERO;
        let hit = cq.test_sphere_b(
            Vec3::new(8.5, 1.0, 10.0),
            Vec3::new(4.0, 0.0, 0.0),
            1.0,
            Some(&mut pos),
            Some(&mut norm),
            0,
            COLF_ALL,
        );
        assert_eq!(hit, Some(CollisionHit::Dynamic(inside_sph)));
        assert!((cq.last_sphere_distance - 2.25).abs() < 1e-4);
        assert!((pos.x - 7.0).abs() < 1e-4, "pos={pos:?}");

        // Scaled OBB and upright cylinder in dynamic grid
        cq.dyn_erase(inside_sph);
        cq.dyn_optimize_tick();

        let mat = Mat4::scale(2.0);
        let inv = mat.inverse().expect("invertible");
        let scaled_obb = cq.add_dynamic_object(DynamicCollObject {
            coll_type: DYNCOLL_OBB_SCALED,
            bsphere: BSphere::new(Vec3::new(0.0, 0.0, 0.0), 6.0),
            bbox: BBox::new(Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0)),
            matrix: mat,
            inv_matrix: inv,
            ..DynamicCollObject::default()
        });
        cq.dyn_insert(scaled_obb);
        let obb_hit = cq.test_sphere_b(
            Vec3::new(-5.0, 0.0, 0.0),
            Vec3::new(6.0, 0.0, 0.0),
            0.5,
            Some(&mut pos),
            Some(&mut norm),
            0,
            COLF_ALL,
        );
        assert_eq!(obb_hit, Some(CollisionHit::Dynamic(scaled_obb)));

        // Upright cylinder dynamic object
        let cyl = cq.add_dynamic_object(DynamicCollObject {
            coll_type: DYNCOLL_UPRIGHT_CYLINDER,
            bsphere: BSphere::new(Vec3::new(25.0, 2.0, 25.0), 2.0),
            cylinder_radius: 1.5,
            ..DynamicCollObject::default()
        });
        cq.dyn_insert(cyl);
        let cyl_hit = cq.test_sphere_b(
            Vec3::new(20.0, 2.0, 25.0),
            Vec3::new(8.0, 0.0, 0.0),
            0.5,
            Some(&mut pos),
            Some(&mut norm),
            0,
            COLF_ALL,
        );
        assert_eq!(cyl_hit, Some(CollisionHit::Dynamic(cyl)));
        assert!((pos.x - 23.0).abs() < 1e-4, "pos={pos:?}");
    }

    #[test]
    fn test_line_h_dynamic_shortening_and_static_triface_coherence() {
        let mut level = make_simple_level();
        // Vertical wall face at x = 20 facing -X (normal = (+1, 0, 0) into solid)
        let f_idx = level.trifaces.len();
        level.trifaces.push(VolumeTriface {
            flags: 0,
            vertices: [
                Vec3::new(20.0, 0.0, 10.0),
                Vec3::new(20.0, 0.0, 20.0),
                Vec3::new(20.0, 10.0, 15.0),
            ],
            normal: Vec3::new(1.0, 0.0, 0.0),
            d: -20.0,
        });
        let cidx = level.cell_index(2, 1).unwrap();
        level.cells[cidx]
            .volumes
            .push(StaticVolumeRef::Triface(f_idx));
        level.cells[cidx].max_y = 10.0;

        let mut cq = CollisionQueries::new();
        cq.set_level(level, true);

        // Static wall hit via TestLineHStatic
        let mut pos = Vec3::ZERO;
        let mut norm = Vec3::ZERO;
        let wall_hit = cq.test_line_h_static(
            Vec3::new(5.0, 3.0, 15.0),
            Vec3::new(20.0, 0.0, 0.0),
            Some(&mut pos),
            Some(&mut norm),
            0,
        );
        assert_eq!(
            wall_hit,
            Some(CollisionHit::Static(StaticVolumeRef::Triface(f_idx)))
        );
        assert!((pos.x - 20.0).abs() < 1e-4);
        assert!((norm.x + 1.0).abs() < 1e-4);

        // Dynamic sphere placed closer at x = 12 shortens _TestLineH before wall
        let closer = cq.add_dynamic_object(make_dyn_sphere(Vec3::new(12.0, 3.0, 15.0), 1.0, 0));
        cq.dyn_insert(closer);
        let dyn_hit = cq.test_line_h(
            Vec3::new(5.0, 3.0, 15.0),
            Vec3::new(20.0, 0.0, 0.0),
            Some(&mut pos),
            Some(&mut norm),
            0,
            0,
        );
        assert_eq!(dyn_hit, Some(CollisionHit::Dynamic(closer)));
        assert!((pos.x - 11.0).abs() < 1e-4);

        // Slide against dynamic sphere records coll == Some(Dynamic(closer))
        let (slide_hit, contacts) =
            cq.test_sphere_slide(Vec3::new(8.0, 3.0, 15.0), Vec3::new(8.0, 0.0, 0.0), 0.5);
        assert_eq!(slide_hit, Some(CollisionHit::Dynamic(closer)));
        assert!(!contacts.is_empty());
        assert_eq!(contacts[0].coll, Some(CollisionHit::Dynamic(closer)));
    }
}
