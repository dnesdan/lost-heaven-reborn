#![forbid(unsafe_code)]
//! Remaining Game.exe AI Roads/Web/History Part B (Game.exe) - ported from mafia-re.
//!
//! Covers 43 Game.exe functions across six subsystems:
//! - `check_seg` / `check_seg_clusters` (`game/ai/jp_ai_segments.cpp`)
//! - `C_web_node` (`game/ai/pathweb.cpp`, `game/ai/pathweb.h`)
//! - `C_roads` / `S_vector2::Intersection` (`game/ai/road_web.cpp`, `game/ai/road_web.h`)
//! - `C_car_ex` (`game/vehicles/C_car_ex.cpp`, `game/vehicles/C_car_ex.h`)
//! - `C_rail_generator` (`game/vehicles/C_rail_generator.cpp`, `game/vehicles/C_rail_generator.h`)
//! - `S_rail_human` (`game/vehicles/C_railway.cpp`, `game/vehicles/C_railway.h`)

use std::ops::{Add, Sub};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Marginal zero threshold used by LS3DF / Game.exe (`MRG_ZERO`).
pub const MRG_ZERO: f32 = 1e-8;
/// IEEE-754 bit pattern of `MRG_ZERO` (`MRG_ZERO_BITMASK` = `0x322bcc77`).
pub const MRG_ZERO_BITMASK: u32 = 0x322b_cc77;
/// Single-precision PI matching `I3d_math.h` (`#define PI 3.1415927f`).
pub const MAFIA_PI: f32 = std::f32::consts::PI;

// check_seg type / special flags (game/ai/jp_ai_segments.h)
pub const CHECK_SEG_UNKNOWN_1: u32 = 1;
pub const CHECK_SEG_UNKNOWN_2: u32 = 2;
pub const CHECK_SEG_UNKNOWN_4: u32 = 4;
pub const CHECK_SEG_UNKNOWN_8: u32 = 8;
pub const CHECK_SPECIAL_ACTOR: u32 = CHECK_SEG_UNKNOWN_1;
pub const CHECK_SPECIAL_CORNER: u32 = CHECK_SEG_UNKNOWN_2;

/// Expected 16-byte header for `clusters.seg` (case-insensitive NUL-terminated match).
pub const AISEG_HEADER: &[u8] = b"AISEG-V1.1-JIPO";

/// Hard defensive caps for binary `clusters.seg` deserialization.
pub const MAX_CHECK_SEGMENTS: usize = 65_536;
pub const MAX_CHECK_SEG_INDEXES: usize = 65_536;
pub const MAX_CHECK_SEG_SPECIALS: usize = 6;
const MIN_CHECK_SEG_RECORD_BYTES: usize = 24;

// C_web_node / C_web_path constants (game/ai/pathweb.h)
pub const WEB_NODES_MAGIC: u32 = 0x01ab_cedf;
pub const WEB_NONE: u16 = 0xffff;
pub const WEBF_PEDESTRIAN: u16 = 0x1;
pub const WEBF_WALK_AREA: u16 = 0x2;
pub const WEBF_RAIL: u16 = 0x4;
pub const WEBF_STOP: u16 = 0x8;
pub const WEBF_PASSAGE: u16 = 0x10;
pub const WEBF_SELECTED: u16 = 0x40;
pub const WEBF_ONEWAY: u16 = 0x80;
pub const WEBF_CROSSING: u16 = 0x200;
pub const WEBF_SEMAPHORE: u16 = 0x800;
pub const WEBF_SEMA_SEARCHED: u16 = 0x1000;
pub const WEBF_BLOCKED: u16 = 0x4000;
pub const WEB_NODES_ANY: u16 = 0xffff;

// C_roads constants (game/ai/road_web.h)
pub const ROAD_CROSSING_CONNS: usize = 4;
pub const ROAD_LANES: usize = 4;
pub const ROAD_NODE_CONNS: usize = 2;
pub const LANE_NONE: u8 = 0;
pub const LANE_INNER: u8 = 1;
pub const LANE_TRAFFIC: u8 = 2;
pub const LANE_SIDE: u8 = 3;
pub const NEARNODE_INDEX: u16 = 0x7fff;
pub const NEARNODE_FLAG: u16 = 0x8000;
pub const NEARNODE_NONE: u16 = 0xffff;
pub const ROAD_VERSION: i32 = 2;

/// Maximum graph traversal steps for road / rail loops to prevent cycles.
pub const MAX_GRAPH_WALK_DEPTH: usize = 65_536;

// S_rail_human state constants (game/vehicles/C_railway.h)
pub const RH_CHOOSE_ENTRY: i32 = 0;
pub const RH_TO_ENTRY: i32 = 1;
pub const RH_TURN_TO_DOOR: i32 = 2;
pub const RH_BOARD_ANIM: i32 = 3;
pub const RH_WALK_IN: i32 = 4;
pub const RH_LINK: i32 = 5;
pub const RH_FIND_SEAT: i32 = 6;
pub const RH_TO_SEAT: i32 = 7;
pub const RH_SIT_DOWN: i32 = 8;
pub const RH_SITTING: i32 = 9;
pub const RH_STAND_UP: i32 = 10;
pub const RH_TO_EXIT: i32 = 11;
pub const RH_TURN_TO_EXIT: i32 = 12;
pub const RH_ALIGHT_ANIM: i32 = 13;
pub const RH_WALK_OUT: i32 = 14;
pub const RH_UNLINK: i32 = 15;
pub const RH_WALK_AWAY: i32 = 16;
pub const RH_DYING: i32 = 17;
pub const RH_DEAD: i32 = 18;
pub const RH_DRIVER: i32 = 19;
pub const RH_DRIVER_DEAD: i32 = 20;
pub const RH_SCARED_SITTING: i32 = 21;
pub const RH_PANIC: i32 = 22;

// S_rail_human animation indices (game/vehicles/C_railway.h)
pub const RANIM_BREATH: i32 = 0;
pub const RANIM_WALK: i32 = 1;
pub const RANIM_SALINA_NASTUP: i32 = 2;
pub const RANIM_SALINA_VYSTUP: i32 = 3;
pub const RANIM_SED: i32 = 4;
pub const RANIM_RIGHT: i32 = 5;
pub const RANIM_LEFT: i32 = 6;
pub const RANIM_SMRT_STOJ: i32 = 7;
pub const RANIM_SMRT_ZIDLE: i32 = 12;
pub const RANIM_SALINDRIVER: i32 = 14;
pub const RANIM_SED_PANIKA: i32 = 15;
pub const RANIM_PANIKA_STOJ: i32 = 17;
pub const RANIM_STROJ_TRAM_SMRT: i32 = 23;
pub const RANIM_ZEN_SALSEZ: i32 = 25;

// S_rail_human flags & collision / animation constants
pub const RAILHF_POOLED: i32 = 0x1;
pub const RAILHF_FREE: i32 = 0x2;
pub const ANIMTICK_END: u32 = 1;
pub const DYNCOLL_DYNAMIC: u32 = 0x40;
pub const DYNCOLLF_LOWER: u32 = 0x1;

// ---------------------------------------------------------------------------
// Math Primitives (I3d_math.h / C_actor.cpp)
// ---------------------------------------------------------------------------

/// `IsAbsMrgZero` from `ls3df.h`: true when `|f| < MRG_ZERO` (bit-level check).
#[inline]
pub fn is_abs_mrg_zero(f: f32) -> bool {
    if !f.is_finite() {
        return false;
    }
    f.abs().to_bits() < MRG_ZERO_BITMASK
}

/// `IsMrgZeroLess` from `ls3df.h`: true when `f < MRG_ZERO`.
#[inline]
pub fn is_mrg_zero_less(f: f32) -> bool {
    f.is_finite() && f < MRG_ZERO
}

/// 2D vector (`S_vector2`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    #[inline]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    #[inline]
    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y
    }

    #[inline]
    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y
    }

    /// Port of `S_vector2::Intersection` (`Game.exe` RVA `0xaf150`, `game/ai/road_web.h`).
    ///
    /// Computes the intersection point of the line through `p1` along `d1` and the line
    /// through `p2` along `d2`. Returns `false` (leaving `self` unchanged) if the lines
    /// are parallel or any coordinate is non-finite.
    pub fn intersection(&mut self, p1: Vec2, d1: Vec2, p2: Vec2, d2: Vec2) -> bool {
        if !p1.is_finite() || !d1.is_finite() || !p2.is_finite() || !d2.is_finite() {
            return false;
        }
        let cross = d1.x * d2.y - d1.y * d2.x;
        if !cross.is_finite() || is_abs_mrg_zero(cross) {
            return false;
        }
        let t = ((p1.y - p2.y) * d2.x - (p1.x - p2.x) * d2.y) / cross;
        if !t.is_finite() {
            return false;
        }
        let nx = p1.x + d1.x * t;
        let ny = p1.y + d1.y * t;
        if !nx.is_finite() || !ny.is_finite() {
            return false;
        }
        self.x = nx;
        self.y = ny;
        true
    }
}

/// 3D vector (`S_vector`).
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

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    #[inline]
    pub fn scale(self, s: f32) -> Self {
        Self {
            x: self.x * s,
            y: self.y * s,
            z: self.z * s,
        }
    }

    #[inline]
    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    #[inline]
    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    /// Port of `S_vector::Magnitude` (`I3d_math.h`).
    #[inline]
    pub fn magnitude(self) -> f32 {
        let sq = self.square();
        if !sq.is_finite() || is_mrg_zero_less(sq) {
            return 0.0;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }

    /// Port of `S_vector::Normalize` (`I3d_math.h`).
    pub fn normalize(&mut self) {
        let sq = self.square();
        if !sq.is_finite() {
            *self = Self::ZERO;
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

    /// Port of `S_vector::AngleTo` (`I3d_math.cpp`).
    pub fn angle_to(self, other: Self) -> f32 {
        let f = self.magnitude() * other.magnitude();
        if !f.is_finite() || f < MRG_ZERO {
            return 0.0;
        }
        let acos_val = (self.dot(other) / f).clamp(-1.0, 1.0);
        acos_val.acos()
    }

    /// Port of `S_vector::operator*(const S_matrix &)` (`I3d_math.cpp`).
    pub fn transform_by_matrix(self, mat: &Mat4) -> Self {
        Self {
            x: self.x * mat.m[0][0] + self.y * mat.m[1][0] + self.z * mat.m[2][0] + mat.m[3][0],
            y: self.x * mat.m[0][1] + self.y * mat.m[1][1] + self.z * mat.m[2][1] + mat.m[3][1],
            z: self.x * mat.m[0][2] + self.y * mat.m[1][2] + self.z * mat.m[2][2] + mat.m[3][2],
        }
    }

    /// Port of `S_vector::RotateByMatrix(const S_matrix &)` (`I3d_math.cpp`).
    pub fn rotate_by_matrix(self, mat: &Mat4) -> Self {
        Self {
            x: self.x * mat.m[0][0] + self.y * mat.m[1][0] + self.z * mat.m[2][0],
            y: self.x * mat.m[0][1] + self.y * mat.m[1][1] + self.z * mat.m[2][1],
            z: self.x * mat.m[0][2] + self.y * mat.m[1][2] + self.z * mat.m[2][2],
        }
    }
}

impl Add for Vec3 {
    type Output = Self;

    #[inline]
    fn add(self, other: Self) -> Self {
        Self {
            x: self.x + other.x,
            y: self.y + other.y,
            z: self.z + other.z,
        }
    }
}

impl Sub for Vec3 {
    type Output = Self;

    #[inline]
    fn sub(self, other: Self) -> Self {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
            z: self.z - other.z,
        }
    }
}

/// Quaternion (`S_quat`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub s: f32,
    pub v: Vec3,
}

impl Default for Quat {
    fn default() -> Self {
        Self {
            s: 1.0,
            v: Vec3::ZERO,
        }
    }
}

/// 4x4 row-major affine matrix (`S_matrix`).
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

    /// Port of `S_matrix::Inverse` (`I3d_math.cpp`): affine inverse, or identity if singular.
    pub fn inverse_of(mat: &Self) -> (Self, bool) {
        let mut out = Self::IDENTITY;
        let m00 = mat.m[1][1] * mat.m[2][2] - mat.m[2][1] * mat.m[1][2];
        let m10 = mat.m[2][2] * mat.m[1][0] - mat.m[2][0] * mat.m[1][2];
        let m20 = mat.m[2][1] * mat.m[1][0] - mat.m[1][1] * mat.m[2][0];
        let det = mat.m[0][0] * m00 - m10 * mat.m[0][1] + m20 * mat.m[0][2];
        if !det.is_finite() || det.abs() < MRG_ZERO {
            return (Self::IDENTITY, false);
        }
        let inv_det = 1.0 / det;
        out.m[0][0] = inv_det * m00;
        out.m[0][1] = -(mat.m[2][2] * mat.m[0][1] - mat.m[2][1] * mat.m[0][2]) * inv_det;
        out.m[0][2] = (mat.m[1][2] * mat.m[0][1] - mat.m[0][2] * mat.m[1][1]) * inv_det;
        out.m[0][3] = 0.0;
        out.m[1][0] = -inv_det * m10;
        out.m[1][1] = (mat.m[0][0] * mat.m[2][2] - mat.m[0][2] * mat.m[2][0]) * inv_det;
        out.m[1][2] = -(mat.m[0][0] * mat.m[1][2] - mat.m[0][2] * mat.m[1][0]) * inv_det;
        out.m[1][3] = 0.0;
        out.m[2][0] = inv_det * m20;
        out.m[2][1] = -(mat.m[2][1] * mat.m[0][0] - mat.m[2][0] * mat.m[0][1]) * inv_det;
        out.m[2][2] = (mat.m[1][1] * mat.m[0][0] - mat.m[1][0] * mat.m[0][1]) * inv_det;
        out.m[2][3] = 0.0;
        out.m[3][0] =
            -(mat.m[3][0] * out.m[0][0] + mat.m[3][1] * out.m[1][0] + mat.m[3][2] * out.m[2][0]);
        out.m[3][1] =
            -(mat.m[3][0] * out.m[0][1] + mat.m[3][1] * out.m[1][1] + mat.m[3][2] * out.m[2][1]);
        out.m[3][2] =
            -(mat.m[3][0] * out.m[0][2] + mat.m[3][1] * out.m[1][2] + mat.m[3][2] * out.m[2][2]);
        out.m[3][3] = 1.0;
        (out, true)
    }

    pub fn invert(&mut self) -> bool {
        let (inv, ok) = Self::inverse_of(self);
        *self = inv;
        ok
    }
}

/// Port of `AngleTo2` (`game/actors/C_actor.cpp`): difference of atan2s wrapped into `[-PI, PI]`.
pub fn angle_to_2(a: Vec2, b: Vec2) -> f32 {
    if !a.is_finite() || !b.is_finite() {
        return 0.0;
    }
    let aa = a.y.atan2(a.x);
    let ab = b.y.atan2(b.x);
    let mut angle = ab - aa;
    if angle < -MAFIA_PI {
        angle += MAFIA_PI * 2.0;
    }
    if angle > MAFIA_PI {
        angle -= MAFIA_PI * 2.0;
    }
    angle
}

/// Port of `RotateDir` (`game/actors/C_actor.cpp`): rotates about Y, flattens Y to 0, normalizes.
pub fn rotate_dir(v: &mut Vec3, angle: f32) {
    if !v.is_finite() || !angle.is_finite() {
        return;
    }
    let mut mat = Mat4::IDENTITY;
    let s = angle.sin();
    let c = angle.cos();
    mat.m[0][0] = c;
    mat.m[2][2] = c;
    mat.m[0][2] = s;
    mat.m[2][0] = -s;
    *v = v.rotate_by_matrix(&mat);
    v.y = 0.0;
    v.normalize();
}

// ---------------------------------------------------------------------------
// Binary Reader Helper (defensive, bounds-checked, finite-checked)
// ---------------------------------------------------------------------------

struct ByteReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> ByteReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(len)?;
        if end > self.data.len() {
            return None;
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Some(slice)
    }

    fn read_u32(&mut self) -> Option<u32> {
        let b = self.read_bytes(4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i32(&mut self) -> Option<i32> {
        let b = self.read_bytes(4)?;
        Some(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_f32_finite(&mut self) -> Option<f32> {
        let b = self.read_bytes(4)?;
        let val = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        if val.is_finite() {
            Some(val)
        } else {
            None
        }
    }

    fn read_vec2(&mut self) -> Option<Vec2> {
        let x = self.read_f32_finite()?;
        let y = self.read_f32_finite()?;
        Some(Vec2::new(x, y))
    }

    fn read_vec3(&mut self) -> Option<Vec3> {
        let x = self.read_f32_finite()?;
        let y = self.read_f32_finite()?;
        let z = self.read_f32_finite()?;
        Some(Vec3::new(x, y, z))
    }
}

/// Case-insensitive comparison of a NUL-terminated ASCII C string inside `raw` against `expected`.
fn cstr_eq_ignore_ascii_case(raw: &[u8], expected: &[u8]) -> bool {
    let nul_pos = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    raw[..nul_pos].eq_ignore_ascii_case(expected)
}

// ===========================================================================
// Group 1: check_seg / check_seg_clusters (game/ai/jp_ai_segments.cpp)
// ===========================================================================

/// Payload for segment type `CHECK_SEG_UNKNOWN_1` (`check_seg_data_1`, 40 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CheckSegData1 {
    pub unknown_0: Vec3,
    pub unknown_c: Vec3,
    pub unknown_18: Vec3,
    pub unknown_24: i32,
}

/// Payload for segment type `CHECK_SEG_UNKNOWN_2` (`check_seg_data_2`, 52 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CheckSegData2 {
    pub dirs: [Vec3; 4],
    pub unknown_30: i32,
}

/// Payload for segment type `CHECK_SEG_UNKNOWN_4` (`check_seg_data_4`, 16 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CheckSegData4 {
    pub dir: Vec3,
    pub unknown_c: i32,
}

/// Typed segment payload replacing `void *data` in `check_seg`.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum CheckSegData {
    #[default]
    None,
    Type1(CheckSegData1),
    Type2(CheckSegData2),
    Type4(CheckSegData4),
}

/// Special type 1 (`check_seg_special_1`, 56 bytes on disk).
#[derive(Debug, Clone, PartialEq)]
pub struct CheckSegSpecial1 {
    pub pos: Vec3,
    pub name: [u8; 32],
    pub actor_id: Option<u32>,
    pub radius: f32,
    pub unknown_34: i32,
}

impl Default for CheckSegSpecial1 {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            name: [0u8; 32],
            actor_id: None,
            radius: 0.0,
            unknown_34: 0,
        }
    }
}

/// Special type 2 (`ai_seg_corner`, 56 bytes on disk).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AiSegCorner {
    pub pos: Vec3,
    pub edges: [Vec2; 2],
    pub across: Vec2,
    pub radius: f32,
    pub angle: f32,
    pub flags: i32,
    pub use_time: u32,
    pub user_id: Option<u32>,
}

/// Special type 4 (`check_seg_special_4`, 24 bytes on disk).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CheckSegSpecial4 {
    pub pos: Vec3,
    pub unknown_c: i32,
    pub radius: f32,
    pub unknown_14: i32,
}

/// Special type 8 (`check_seg_special_8`, 44 bytes on disk).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckSegSpecial8 {
    pub pos: Vec3,
    pub unknown_c: [u8; 24],
    pub radius: f32,
    pub unknown_28: i32,
}

impl Default for CheckSegSpecial8 {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            unknown_c: [0u8; 24],
            radius: 0.0,
            unknown_28: 0,
        }
    }
}

/// Typed special entry replacing `void **specials` in `check_seg`.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum CheckSegSpecial {
    #[default]
    Empty,
    Actor(CheckSegSpecial1),
    Corner(AiSegCorner),
    Unknown4(CheckSegSpecial4),
    Unknown8(CheckSegSpecial8),
}

/// AI check segment (`check_seg`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CheckSeg {
    pub pos: Vec3,
    pub indexes: Vec<u32>,
    pub flags: u32,
    pub radius: f32,
    pub data: CheckSegData,
    pub specials: Vec<CheckSegSpecial>,
}

impl CheckSeg {
    #[inline]
    pub fn num_specials(&self) -> u32 {
        self.flags >> 28
    }

    #[inline]
    pub fn num_indexes(&self) -> usize {
        self.indexes.len()
    }

    #[inline]
    pub fn add_index(&mut self, index: u32) {
        self.indexes.push(index);
    }

    /// Port of `check_seg::GetType` (`Game.exe` RVA `0x13e520`, `game/ai/jp_ai_segments.cpp`).
    ///
    /// Returns the low 4-bit segment type and a reference to its associated data payload.
    pub fn get_type(&self) -> (u32, &CheckSegData) {
        (self.flags & 0xf, &self.data)
    }

    /// Port of `check_seg::GetSpecial` (`Game.exe` RVA `0x13e540`, `game/ai/jp_ai_segments.cpp`).
    ///
    /// Extracts the 4-bit special type for slot `index` from `flags` and returns it alongside
    /// the special entry (or `None` if `index` is out of range).
    pub fn get_special(&self, index: u32) -> (u32, Option<&CheckSegSpecial>) {
        let shift = index.saturating_mul(4).saturating_add(4);
        let spec_type = if shift < 32 {
            (self.flags >> shift) & 0xf
        } else {
            0
        };
        (spec_type, self.specials.get(index as usize))
    }

    /// Port of `check_seg::isInSpecial` (`Game.exe` RVA `0x13e570`, `game/ai/jp_ai_segments.cpp`).
    ///
    /// Tests whether `pos` lies within the sphere `(special.pos, special.radius)` of any
    /// special attached to this segment.
    pub fn is_in_special(&self, pos: Vec3) -> bool {
        if !pos.is_finite() {
            return false;
        }
        let count = self.num_specials();
        for i in 0..count {
            let (spec_type, spec_opt) = self.get_special(i);
            let Some(spec) = spec_opt else {
                continue;
            };
            let Some((s_pos, s_radius)) = (match (spec_type, spec) {
                (CHECK_SPECIAL_ACTOR, CheckSegSpecial::Actor(s)) => Some((s.pos, s.radius)),
                (CHECK_SPECIAL_CORNER, CheckSegSpecial::Corner(s)) => Some((s.pos, s.radius)),
                (CHECK_SEG_UNKNOWN_4, CheckSegSpecial::Unknown4(s)) => Some((s.pos, s.radius)),
                (CHECK_SEG_UNKNOWN_8, CheckSegSpecial::Unknown8(s)) => Some((s.pos, s.radius)),
                _ => None,
            }) else {
                continue;
            };
            if s_pos.is_finite()
                && s_radius.is_finite()
                && (s_pos - pos).square() <= s_radius * s_radius
            {
                return true;
            }
        }
        false
    }
}

/// Cluster of four segments (`check_seg_cluster`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CheckSegCluster {
    pub segs: [CheckSeg; 4],
}

/// Collection of segment clusters (`check_seg_clusters`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CheckSegClusters {
    pub clusters: Vec<CheckSegCluster>,
}

impl CheckSegClusters {
    /// Port of `check_seg_clusters::GetSegment` (`Game.exe` RVA `0x13e660`,
    /// `game/ai/jp_ai_segments.cpp`).
    ///
    /// Returns the segment at `index` (`cluster = index / 4`, `slot = index % 4`), or `None`
    /// if past the end or the slot is free (`flags == 0`).
    pub fn get_segment(&self, index: u32) -> Option<&CheckSeg> {
        let cluster_idx = (index / 4) as usize;
        let slot_idx = (index % 4) as usize;
        let cluster = self.clusters.get(cluster_idx)?;
        let seg = &cluster.segs[slot_idx];
        if seg.flags == 0 {
            return None;
        }
        Some(seg)
    }

    /// Port of `check_seg_clusters::NumSegments` (`Game.exe` RVA `0x13e6a0`,
    /// `game/ai/jp_ai_segments.cpp`).
    ///
    /// Counts occupied segments across all clusters: `(num_clusters - 1) * 4` plus the
    /// number of slots with non-zero `flags` in the final cluster.
    pub fn num_segments(&self) -> u32 {
        let num_clusters = self.clusters.len();
        if num_clusters == 0 {
            return 0;
        }
        let mut num = ((num_clusters - 1) as u32).saturating_mul(4);
        let last = &self.clusters[num_clusters - 1];
        for i in 0..4 {
            if last.segs[i].flags != 0 {
                num = num.saturating_add(1);
            }
        }
        num
    }

    /// Port of `check_seg_clusters::AddSegment` (`Game.exe` RVA `0x13e6e0`,
    /// `game/ai/jp_ai_segments.cpp`).
    ///
    /// Moves `seg` into the last cluster's first free slot (`flags == 0`), growing by one
    /// cluster if the last cluster is full, and clears `seg` afterwards.
    pub fn add_segment(&mut self, seg: &mut CheckSeg) {
        if self.clusters.is_empty() {
            self.init();
        }
        let last_idx = self.clusters.len() - 1;
        let mut free_slot = None;
        for i in 0..4 {
            if self.clusters[last_idx].segs[i].flags == 0 {
                free_slot = Some(i);
                break;
            }
        }

        let dst: &mut CheckSeg = if let Some(slot) = free_slot {
            &mut self.clusters[last_idx].segs[slot]
        } else {
            self.clusters.push(CheckSegCluster::default());
            let new_idx = self.clusters.len() - 1;
            for i in 1..4 {
                let s = &mut self.clusters[new_idx].segs[i];
                s.flags = 0;
                s.data = CheckSegData::None;
                s.specials.clear();
                s.indexes.clear();
            }
            &mut self.clusters[new_idx].segs[0]
        };

        dst.pos = seg.pos;
        dst.radius = seg.radius;
        dst.flags = seg.flags;
        dst.data = std::mem::take(&mut seg.data);
        dst.specials = std::mem::take(&mut seg.specials);
        dst.indexes.clear();
        for &idx in &seg.indexes {
            dst.add_index(idx);
        }

        seg.flags = 0;
        seg.data = CheckSegData::None;
        seg.specials.clear();
        seg.indexes.clear();
    }

    /// Port of `check_seg_clusters::Init` (`Game.exe` RVA `0x13ea40`,
    /// `game/ai/jp_ai_segments.cpp`).
    ///
    /// Allocates a single cluster with all 4 segment slots reset to empty.
    pub fn init(&mut self) {
        self.clusters = vec![CheckSegCluster::default()];
        for seg in &mut self.clusters[0].segs {
            seg.flags = 0;
            seg.data = CheckSegData::None;
            seg.specials.clear();
            seg.indexes.clear();
        }
    }

    /// Port of `check_seg_clusters::Clear` (`Game.exe` RVA `0x13eb00`,
    /// `game/ai/jp_ai_segments.cpp`).
    ///
    /// Releases all segment data, specials, indexes, and clusters.
    pub fn clear(&mut self) {
        for cluster in &mut self.clusters {
            for seg in &mut cluster.segs {
                seg.data = CheckSegData::None;
                seg.specials.clear();
                seg.flags = 0;
                seg.indexes.clear();
            }
        }
        self.clusters.clear();
    }

    /// Port of `check_seg_clusters::Load` (`Game.exe` RVA `0x13ec30`,
    /// `game/ai/jp_ai_segments.cpp`).
    ///
    /// Parses a binary `clusters.seg` stream with header `"AISEG-V1.1-JIPO"`.
    /// Resets `self` via `clear()` + `init()` and stages parsed segments atomically so a
    /// truncated or malformed stream returns `false` without leaving partial segments.
    pub fn load(&mut self, bytes: &[u8]) -> bool {
        self.clear();
        self.init();

        let mut reader = ByteReader::new(bytes);
        let Some(header) = reader.read_bytes(16) else {
            return false;
        };
        if !cstr_eq_ignore_ascii_case(header, AISEG_HEADER) {
            return false;
        }
        let Some(num_u32) = reader.read_u32() else {
            return false;
        };
        let num = num_u32 as usize;
        if num > MAX_CHECK_SEGMENTS {
            return false;
        }
        let min_needed = match num.checked_mul(MIN_CHECK_SEG_RECORD_BYTES) {
            Some(v) => v,
            None => return false,
        };
        if reader.remaining() < min_needed {
            return false;
        }

        let mut staged = CheckSegClusters::default();
        staged.init();
        let clusters_needed = num.div_ceil(4).saturating_sub(1);
        if staged.clusters.try_reserve_exact(clusters_needed).is_err() {
            return false;
        }

        for _ in 0..num {
            let mut seg = CheckSeg::default();
            let Some(flags) = reader.read_u32() else {
                return false;
            };
            let Some(radius) = reader.read_f32_finite() else {
                return false;
            };
            let Some(pos) = reader.read_vec3() else {
                return false;
            };
            let Some(idx_count_u32) = reader.read_u32() else {
                return false;
            };
            let idx_count = idx_count_u32 as usize;
            if idx_count > MAX_CHECK_SEG_INDEXES {
                return false;
            }
            let idx_bytes = match idx_count.checked_mul(4) {
                Some(v) => v,
                None => return false,
            };
            if reader.remaining() < idx_bytes {
                return false;
            }

            seg.flags = flags;
            seg.radius = radius;
            seg.pos = pos;
            if seg.indexes.try_reserve_exact(idx_count).is_err() {
                return false;
            }
            for _ in 0..idx_count {
                let Some(val) = reader.read_u32() else {
                    return false;
                };
                seg.add_index(val);
            }

            let seg_type = seg.get_type().0;
            seg.data = match seg_type {
                CHECK_SEG_UNKNOWN_1 => {
                    let Some(u0) = reader.read_vec3() else {
                        return false;
                    };
                    let Some(uc) = reader.read_vec3() else {
                        return false;
                    };
                    let Some(u18) = reader.read_vec3() else {
                        return false;
                    };
                    let Some(u24) = reader.read_i32() else {
                        return false;
                    };
                    CheckSegData::Type1(CheckSegData1 {
                        unknown_0: u0,
                        unknown_c: uc,
                        unknown_18: u18,
                        unknown_24: u24,
                    })
                }
                CHECK_SEG_UNKNOWN_2 => {
                    let Some(d0) = reader.read_vec3() else {
                        return false;
                    };
                    let Some(d1) = reader.read_vec3() else {
                        return false;
                    };
                    let Some(d2) = reader.read_vec3() else {
                        return false;
                    };
                    let Some(d3) = reader.read_vec3() else {
                        return false;
                    };
                    let Some(u30) = reader.read_i32() else {
                        return false;
                    };
                    CheckSegData::Type2(CheckSegData2 {
                        dirs: [d0, d1, d2, d3],
                        unknown_30: u30,
                    })
                }
                CHECK_SEG_UNKNOWN_4 => {
                    let Some(dir) = reader.read_vec3() else {
                        return false;
                    };
                    let Some(uc) = reader.read_i32() else {
                        return false;
                    };
                    CheckSegData::Type4(CheckSegData4 { dir, unknown_c: uc })
                }
                _ => CheckSegData::None,
            };

            let spec_count = seg.num_specials() as usize;
            if spec_count > MAX_CHECK_SEG_SPECIALS {
                return false;
            }
            if seg.specials.try_reserve_exact(spec_count).is_err() {
                return false;
            }

            for j in 0..spec_count {
                let spec_type = seg.get_special(j as u32).0;
                let special = match spec_type {
                    CHECK_SPECIAL_ACTOR => {
                        let Some(spos) = reader.read_vec3() else {
                            return false;
                        };
                        let Some(name_slice) = reader.read_bytes(32) else {
                            return false;
                        };
                        let mut name = [0u8; 32];
                        name.copy_from_slice(name_slice);
                        let Some(raw_actor) = reader.read_u32() else {
                            return false;
                        };
                        let Some(sradius) = reader.read_f32_finite() else {
                            return false;
                        };
                        let Some(u34) = reader.read_i32() else {
                            return false;
                        };
                        CheckSegSpecial::Actor(CheckSegSpecial1 {
                            pos: spos,
                            name,
                            actor_id: if raw_actor == 0 {
                                None
                            } else {
                                Some(raw_actor)
                            },
                            radius: sradius,
                            unknown_34: u34,
                        })
                    }
                    CHECK_SPECIAL_CORNER => {
                        let Some(spos) = reader.read_vec3() else {
                            return false;
                        };
                        let Some(e0) = reader.read_vec2() else {
                            return false;
                        };
                        let Some(e1) = reader.read_vec2() else {
                            return false;
                        };
                        let Some(across) = reader.read_vec2() else {
                            return false;
                        };
                        let Some(sradius) = reader.read_f32_finite() else {
                            return false;
                        };
                        let Some(angle) = reader.read_f32_finite() else {
                            return false;
                        };
                        let Some(cflags) = reader.read_i32() else {
                            return false;
                        };
                        // Raw file stores use_time (4 bytes) and user ptr (4 bytes),
                        // both explicitly cleared by Load.
                        if reader.read_bytes(8).is_none() {
                            return false;
                        }
                        CheckSegSpecial::Corner(AiSegCorner {
                            pos: spos,
                            edges: [e0, e1],
                            across,
                            radius: sradius,
                            angle,
                            flags: cflags,
                            use_time: 0,
                            user_id: None,
                        })
                    }
                    CHECK_SEG_UNKNOWN_4 => {
                        let Some(spos) = reader.read_vec3() else {
                            return false;
                        };
                        let Some(uc) = reader.read_i32() else {
                            return false;
                        };
                        let Some(sradius) = reader.read_f32_finite() else {
                            return false;
                        };
                        let Some(u14) = reader.read_i32() else {
                            return false;
                        };
                        CheckSegSpecial::Unknown4(CheckSegSpecial4 {
                            pos: spos,
                            unknown_c: uc,
                            radius: sradius,
                            unknown_14: u14,
                        })
                    }
                    CHECK_SEG_UNKNOWN_8 => {
                        let Some(spos) = reader.read_vec3() else {
                            return false;
                        };
                        let Some(raw_u) = reader.read_bytes(24) else {
                            return false;
                        };
                        let mut unknown_c = [0u8; 24];
                        unknown_c.copy_from_slice(raw_u);
                        let Some(sradius) = reader.read_f32_finite() else {
                            return false;
                        };
                        let Some(u28) = reader.read_i32() else {
                            return false;
                        };
                        CheckSegSpecial::Unknown8(CheckSegSpecial8 {
                            pos: spos,
                            unknown_c,
                            radius: sradius,
                            unknown_28: u28,
                        })
                    }
                    _ => CheckSegSpecial::Empty,
                };
                seg.specials.push(special);
            }

            staged.add_segment(&mut seg);
        }

        *self = staged;
        true
    }
}

// ===========================================================================
// Group 2: C_web_node (game/ai/pathweb.cpp, game/ai/pathweb.h)
// ===========================================================================

/// Connection between two web nodes (`C_web_connection`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WebConnection {
    pub node: u16,
    pub flags: u16,
    pub distance: f32,
}

/// Walking/rail path web node (`C_web_node`).
#[derive(Debug, Clone, PartialEq)]
pub struct WebNode {
    pub pos: Vec3,
    pub flags: u16,
    pub id: u16,
    pub width: u32,
    pub packed_desc: u32,
    pub conns: Vec<WebConnection>,
    pub max_conns: u8,
    pub num_conns: u8,
}

impl Default for WebNode {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            flags: 0,
            id: 0,
            width: 50,
            packed_desc: 0,
            conns: Vec::new(),
            max_conns: 0,
            num_conns: 0,
        }
    }
}

impl WebNode {
    /// Port of `C_web_node::Resize` (`Game.exe` RVA `0x149fc0`, `game/ai/pathweb.cpp`).
    ///
    /// Grows the connection buffer to at least `num` (clamped safely to `u8::MAX`),
    /// preserving all existing active connections `0..num_conns`.
    pub fn resize(&mut self, num: u16) {
        if u16::from(self.max_conns) < num {
            let new_max = num.min(u16::from(u8::MAX)) as u8;
            self.max_conns = new_max;
            let mut next = vec![WebConnection::default(); usize::from(new_max)];
            let copy_len = usize::from(self.num_conns)
                .min(self.conns.len())
                .min(next.len());
            next[..copy_len].copy_from_slice(&self.conns[..copy_len]);
            self.conns = next;
        }
    }

    /// Port of `C_web_node::AddConn` (`Game.exe` RVA `0x14a0a0`, `game/ai/pathweb.cpp`).
    ///
    /// Appends a connection to `node` with Euclidean distance `(to - from).magnitude()` and
    /// `flags`, growing capacity as needed. Safely ignores appends once `u8::MAX` connections
    /// are reached.
    pub fn add_conn(&mut self, node: u16, from: Vec3, to: Vec3, flags: u16) {
        if self.num_conns == u8::MAX {
            return;
        }
        let next_cap = u16::from(self.num_conns).saturating_add(1);
        self.resize(next_cap);
        let raw_dist = to.sub(from).magnitude();
        let distance = if raw_dist.is_finite() { raw_dist } else { 0.0 };
        let idx = usize::from(self.num_conns);
        if let Some(slot) = self.conns.get_mut(idx) {
            slot.node = node;
            slot.distance = distance;
            slot.flags = flags;
            self.num_conns = self.num_conns.saturating_add(1);
        }
    }

    /// Port of `C_web_node::DeleteConn` (`Game.exe` RVA `0x14a160`, `game/ai/pathweb.cpp`).
    ///
    /// Removes connection `i` by moving the last active connection into slot `i` and
    /// decrementing `num_conns`.
    pub fn delete_conn(&mut self, i: u16) {
        let count = usize::from(self.num_conns).min(self.conns.len());
        let idx = usize::from(i);
        if idx < count {
            let last = count - 1;
            self.conns[idx] = self.conns[last];
            self.num_conns = (count - 1) as u8;
        }
    }

    /// Port of `C_web_node::FindConnIdx` (`Game.exe` RVA `0x14a1a0`, `game/ai/pathweb.cpp`).
    ///
    /// Returns the index of the first connection targeting `node`, or `WEB_NONE` (`0xffff`).
    pub fn find_conn_idx(&self, node: u16) -> u16 {
        let count = usize::from(self.num_conns).min(self.conns.len());
        for i in 0..count {
            if self.conns[i].node == node {
                return i as u16;
            }
        }
        WEB_NONE
    }

    /// Port of `C_web_node::GetConn` (`Game.exe` RVA `0x104d30`, `game/ai/pathweb.h`).
    ///
    /// Returns the connection at index `i`, or `None` when `i >= num_conns`.
    pub fn get_conn(&self, i: u16) -> Option<&WebConnection> {
        if i < u16::from(self.num_conns) {
            self.conns.get(usize::from(i))
        } else {
            None
        }
    }
}

// ===========================================================================
// Group 3: C_roads (game/ai/road_web.cpp, game/ai/road_web.h)
// ===========================================================================

/// Single lane of a road (`S_road_lanes::S_lane`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RoadLane {
    pub count: [u8; 2],
    pub lane_type: u8,
    pub width: f32,
}

/// Outgoing road descriptor from a crossing (`S_road_lanes`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoadLanes {
    pub cross: u16,
    pub distance: f32,
    pub angle: f32,
    pub priority: bool,
    pub capacity: u16,
    pub count: u16,
    pub lane: [RoadLane; ROAD_LANES],
}

impl Default for RoadLanes {
    fn default() -> Self {
        Self {
            cross: NEARNODE_NONE,
            distance: 0.0,
            angle: 0.0,
            priority: false,
            capacity: 0,
            count: 0,
            lane: [RoadLane::default(); ROAD_LANES],
        }
    }
}

/// Road crossing (`S_road_crossing`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoadCrossing {
    pub pos: Vec3,
    pub semaphore: bool,
    pub speed: f32,
    pub conns: [u16; ROAD_CROSSING_CONNS],
    pub lanes: [RoadLanes; ROAD_CROSSING_CONNS],
}

impl Default for RoadCrossing {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            semaphore: false,
            speed: 0.0,
            conns: [NEARNODE_NONE; ROAD_CROSSING_CONNS],
            lanes: [RoadLanes::default(); ROAD_CROSSING_CONNS],
        }
    }
}

/// Node along a road between two crossings (`S_road_node`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoadNode {
    pub pos: Vec3,
    pub speed: f32,
    pub conns: [u16; ROAD_NODE_CONNS],
    pub cross0: u16,
    pub cross1: u16,
}

impl Default for RoadNode {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            speed: 0.0,
            conns: [NEARNODE_NONE; ROAD_NODE_CONNS],
            cross0: NEARNODE_NONE,
            cross1: NEARNODE_NONE,
        }
    }
}

/// Safe index handle corresponding to `S_road_lanes *` inside `S_car_node`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoadLanesRef {
    pub crossing: u16,
    pub conn_idx: usize,
}

/// Driver path node (`S_car_node` from `game/ai/C_driver.h`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CarNode {
    pub pos: [Vec3; 4],
    pub distance: [f32; 4],
    pub lane: [u8; 4],
    pub cur_lane: u8,
    pub num_lanes: u8,
    pub num_type2: u8,
    pub speed: f32,
    pub reach_radius: f32,
    pub turn_radius: f32,
    pub priority: bool,
    pub road_node: u16,
    pub lanes_ref: Option<RoadLanesRef>,
    pub semaphore_phase: Option<i32>,
}

/// Road network (`C_roads`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Roads {
    pub crossings: Vec<RoadCrossing>,
    pub nodes: Vec<RoadNode>,
}

impl Roads {
    /// Port of `C_roads::C_roads` (`Game.exe` RVA `0x159cd0`, `game/ai/road_web.cpp`).
    pub fn new() -> Self {
        Self {
            crossings: Vec::new(),
            nodes: Vec::new(),
        }
    }

    /// Port of `C_roads::~C_roads` (`Game.exe` RVA `0x159d00`, `game/ai/road_web.cpp`).
    ///
    /// Releases the crossings and nodes vectors.
    pub fn destroy(&mut self) {
        self.crossings.clear();
        self.crossings.shrink_to_fit();
        self.nodes.clear();
        self.nodes.shrink_to_fit();
    }

    /// Port of `C_roads::GetPos` (`Game.exe` RVA `0xa02a0`, `game/ai/road_web.h`).
    ///
    /// Returns a node's position when `NEARNODE_FLAG` is set, otherwise a crossing's position,
    /// or `None` if the index is out of range.
    pub fn get_pos(&self, index: u16) -> Option<Vec3> {
        if (index & NEARNODE_FLAG) != 0 {
            self.nodes
                .get(usize::from(index & NEARNODE_INDEX))
                .map(|n| n.pos)
        } else {
            self.crossings.get(usize::from(index)).map(|c| c.pos)
        }
    }

    /// Helper computing outgoing road direction vector from a crossing `cross_idx` through
    /// `conn` for `RecompileDistances`.
    fn crossing_road_dir(&self, cross_idx: usize, conn: u16, negate_first: bool) -> Option<Vec2> {
        let n = self.nodes.get(usize::from(conn & NEARNODE_INDEX))?;
        let cross_u16 = cross_idx as u16;
        let v = if n.conns[0] != NEARNODE_NONE && n.conns[1] != NEARNODE_NONE {
            let other_conn = if n.conns[0] != cross_u16 {
                n.conns[0]
            } else {
                n.conns[1]
            };
            let other_pos = self.get_pos(other_conn)?;
            if negate_first {
                n.pos.sub(other_pos)
            } else {
                other_pos.sub(n.pos)
            }
        } else if negate_first {
            self.crossings[cross_idx].pos.sub(n.pos)
        } else {
            n.pos.sub(self.crossings[cross_idx].pos)
        };
        Some(Vec2::new(v.x, v.z))
    }

    /// Port of `C_roads::RecompileDistances` (`Game.exe` RVA `0x15a620`, `game/ai/road_web.cpp`).
    ///
    /// Recomputes each node's endpoint crossings (`cross0`, `cross1`), each crossing road's
    /// total length and destination crossing, compacts active connections to the front, sorts
    /// outgoing roads around connection 0 by angle, and records the angular spacing between
    /// consecutive roads.
    pub fn recompile_distances(&mut self) {
        for node in &mut self.nodes {
            node.cross0 = NEARNODE_NONE;
            node.cross1 = NEARNODE_NONE;
        }

        let max_steps = self.nodes.len().saturating_add(2).min(MAX_GRAPH_WALK_DEPTH);
        let num_crossings = self.crossings.len();

        // Pass 1: walk each road from each crossing to compute distances and node cross0/cross1.
        for i in (0..num_crossings).rev() {
            for j in (0..ROAD_CROSSING_CONNS).rev() {
                let first_conn = self.crossings[i].conns[j];
                if first_conn == NEARNODE_NONE || self.crossings[i].lanes[j].cross == NEARNODE_NONE
                {
                    continue;
                }
                let mut path: Vec<usize> = Vec::new();
                let mut cur = first_conn;
                let mut prev = i as u16;
                let mut last = NEARNODE_NONE;
                let mut idx = usize::from(cur & NEARNODE_INDEX);
                let Some(start_node) = self.nodes.get(idx) else {
                    self.crossings[i].lanes[j].distance = 0.0;
                    self.crossings[i].lanes[j].cross = NEARNODE_NONE;
                    continue;
                };
                let mut dist = self.crossings[i].pos.sub(start_node.pos).magnitude();

                for _ in 0..max_steps {
                    if (cur & NEARNODE_FLAG) != 0 {
                        if let Some(n) = self.nodes.get_mut(idx) {
                            n.cross0 = i as u16;
                            path.push(idx);
                        } else {
                            break;
                        }
                    }
                    let Some(node_copy) = self.nodes.get(idx).copied() else {
                        break;
                    };
                    let mut next = node_copy.conns[0];
                    if next == prev || next == NEARNODE_NONE {
                        next = node_copy.conns[1];
                    }
                    if next == prev || next == NEARNODE_NONE {
                        break;
                    }
                    prev = cur;
                    if (next & NEARNODE_FLAG) != 0 {
                        let next_idx = usize::from(next & NEARNODE_INDEX);
                        let cur_idx = usize::from(cur & NEARNODE_INDEX);
                        let (Some(next_n), Some(cur_n)) =
                            (self.nodes.get(next_idx), self.nodes.get(cur_idx))
                        else {
                            break;
                        };
                        dist += next_n.pos.sub(cur_n.pos).magnitude();
                        idx = next_idx;
                        cur = next;
                        continue;
                    }
                    let cur_idx = usize::from(cur & NEARNODE_INDEX);
                    let (Some(cur_n), Some(dst_c)) = (
                        self.nodes.get(cur_idx),
                        self.crossings.get(usize::from(next)),
                    ) else {
                        break;
                    };
                    dist += cur_n.pos.sub(dst_c.pos).magnitude();
                    last = next;
                    for &p in path.iter().rev() {
                        if let Some(n) = self.nodes.get_mut(p) {
                            n.cross1 = next;
                        }
                    }
                    break;
                }

                self.crossings[i].lanes[j].distance = if dist.is_finite() { dist } else { 0.0 };
                self.crossings[i].lanes[j].cross = last;
            }
        }

        // Pass 2: compact active roads to the front, sort by angle around conn[0], compute angles.
        for i in (0..num_crossings).rev() {
            let tl = self.crossings[i].lanes;
            let tc = self.crossings[i].conns;
            let mut front = 0usize;
            let mut back = ROAD_CROSSING_CONNS - 1;
            for j in 0..ROAD_CROSSING_CONNS {
                if tl[j].cross != NEARNODE_NONE {
                    self.crossings[i].lanes[front] = tl[j];
                    self.crossings[i].conns[front] = tc[j];
                    front += 1;
                } else {
                    self.crossings[i].lanes[back] = tl[j];
                    self.crossings[i].conns[back] = tc[j];
                    back = back.saturating_sub(1);
                }
            }

            if self.crossings[i].conns[0] == NEARNODE_NONE {
                continue;
            }
            let Some(ref_dir) = self.crossing_road_dir(i, self.crossings[i].conns[0], true) else {
                continue;
            };

            let mut a = [0.0f32; 3];
            let mut used_count = 1usize;
            while used_count < ROAD_CROSSING_CONNS {
                let conn = self.crossings[i].conns[used_count];
                if conn == NEARNODE_NONE {
                    break;
                }
                let Some(cur_dir) = self.crossing_road_dir(i, conn, false) else {
                    break;
                };
                a[used_count - 1] = angle_to_2(cur_dir, ref_dir);
                used_count += 1;
            }

            // Faithful port of the 3-way and 2-way comparison network in road_web.cpp.
            if used_count > 2 {
                if used_count > 3 {
                    if a[0] > a[1] {
                        let (l0, c0, l1, c1, l2, c2) = if a[0] > a[2] {
                            if a[1] > a[2] {
                                (
                                    self.crossings[i].lanes[3],
                                    self.crossings[i].conns[3],
                                    self.crossings[i].lanes[2],
                                    self.crossings[i].conns[2],
                                    self.crossings[i].lanes[1],
                                    self.crossings[i].conns[1],
                                )
                            } else {
                                (
                                    self.crossings[i].lanes[2],
                                    self.crossings[i].conns[2],
                                    self.crossings[i].lanes[3],
                                    self.crossings[i].conns[3],
                                    self.crossings[i].lanes[1],
                                    self.crossings[i].conns[1],
                                )
                            }
                        } else {
                            (
                                self.crossings[i].lanes[2],
                                self.crossings[i].conns[2],
                                self.crossings[i].lanes[1],
                                self.crossings[i].conns[1],
                                self.crossings[i].lanes[3],
                                self.crossings[i].conns[3],
                            )
                        };
                        self.crossings[i].lanes[1] = l0;
                        self.crossings[i].conns[1] = c0;
                        self.crossings[i].lanes[2] = l1;
                        self.crossings[i].conns[2] = c1;
                        self.crossings[i].lanes[3] = l2;
                        self.crossings[i].conns[3] = c2;
                    } else if a[1] > a[2] {
                        let (l0, c0, l1, c1, l2, c2) = if a[0] > a[2] {
                            (
                                self.crossings[i].lanes[3],
                                self.crossings[i].conns[3],
                                self.crossings[i].lanes[1],
                                self.crossings[i].conns[1],
                                self.crossings[i].lanes[2],
                                self.crossings[i].conns[2],
                            )
                        } else {
                            (
                                self.crossings[i].lanes[1],
                                self.crossings[i].conns[1],
                                self.crossings[i].lanes[3],
                                self.crossings[i].conns[3],
                                self.crossings[i].lanes[2],
                                self.crossings[i].conns[2],
                            )
                        };
                        self.crossings[i].lanes[1] = l0;
                        self.crossings[i].conns[1] = c0;
                        self.crossings[i].lanes[2] = l1;
                        self.crossings[i].conns[2] = c1;
                        self.crossings[i].lanes[3] = l2;
                        self.crossings[i].conns[3] = c2;
                    }
                } else if a[0] > a[1] {
                    self.crossings[i].lanes.swap(1, 2);
                    self.crossings[i].conns.swap(1, 2);
                }
            }

            // Compute angular gaps between consecutive roads around the crossing.
            self.crossings[i].lanes[0].angle = 0.0;
            let mut prev_angle = 0.0f32;
            for j in 1..ROAD_CROSSING_CONNS {
                let conn = self.crossings[i].conns[j];
                if conn == NEARNODE_NONE {
                    break;
                }
                let Some(cur_dir) = self.crossing_road_dir(i, conn, false) else {
                    break;
                };
                let angle = angle_to_2(cur_dir, ref_dir);
                self.crossings[i].lanes[j].angle = angle + MAFIA_PI - prev_angle;
                prev_angle = angle + MAFIA_PI;
            }
            self.crossings[i].lanes[0].angle = MAFIA_PI * 2.0 - prev_angle;
        }
    }

    /// Port of `C_roads::FindCrossing` (`Game.exe` RVA `0x15b570`, `game/ai/road_web.cpp`).
    ///
    /// Walks along the road starting at `node` away from `from` until reaching a crossing
    /// (index without `NEARNODE_FLAG`), or returns `NEARNODE_NONE` at a dead end or cycle.
    pub fn find_crossing(&self, mut node: u16, mut from: u16) -> u16 {
        if (node & NEARNODE_FLAG) == 0 {
            return node;
        }
        if node == NEARNODE_NONE || from == NEARNODE_NONE {
            return NEARNODE_NONE;
        }
        let max_steps = self.nodes.len().saturating_add(2).min(MAX_GRAPH_WALK_DEPTH);
        for _ in 0..max_steps {
            let Some(n) = self.nodes.get(usize::from(node & NEARNODE_INDEX)) else {
                return NEARNODE_NONE;
            };
            let mut next = n.conns[0];
            if next == from {
                next = n.conns[1];
            }
            if next == NEARNODE_NONE {
                return NEARNODE_NONE;
            }
            if (next & NEARNODE_FLAG) == 0 {
                return next;
            }
            from = node;
            node = next;
        }
        NEARNODE_NONE
    }

    /// Internal helper mirroring `C_roads::NPC_FindCrossIdxToCross` (`road_web.cpp:445`).
    fn npc_find_cross_idx_to_cross(&self, cross: u16, to: u16, node: u16) -> i32 {
        let Some(c) = self.crossings.get(usize::from(cross)) else {
            return -1;
        };
        let mut found = -1i32;
        let mut count = 0i32;
        for i in 0..ROAD_CROSSING_CONNS {
            if c.lanes[i].cross == to {
                found = i as i32;
                count += 1;
            }
        }
        if count > 1 {
            if node == NEARNODE_NONE {
                let mut best = f32::MAX;
                for i in 0..ROAD_CROSSING_CONNS {
                    if c.lanes[i].cross == to && c.lanes[i].distance < best {
                        best = c.lanes[i].distance;
                        found = i as i32;
                    }
                }
                return found;
            }
            let max_steps = self.nodes.len().saturating_add(2).min(MAX_GRAPH_WALK_DEPTH);
            for i in 0..ROAD_CROSSING_CONNS {
                if c.lanes[i].cross != to {
                    continue;
                }
                let mut prev = cross;
                let mut cur = c.conns[i];
                for _ in 0..max_steps {
                    if cur == NEARNODE_NONE {
                        break;
                    }
                    if (cur & NEARNODE_FLAG) != 0
                        && (cur & NEARNODE_INDEX) == (node & NEARNODE_INDEX)
                    {
                        return i as i32;
                    }
                    if (cur & NEARNODE_FLAG) == 0 {
                        break;
                    }
                    let Some(n) = self.nodes.get(usize::from(cur & NEARNODE_INDEX)) else {
                        break;
                    };
                    let mut next = n.conns[0];
                    if next == prev {
                        next = n.conns[1];
                    }
                    prev = cur;
                    cur = next;
                }
            }
        }
        found
    }

    /// Port of `C_roads::NPC_FindPathFromNodeToCross` (`Game.exe` RVA `0x15b710`,
    /// `game/ai/road_web.cpp`).
    ///
    /// Builds a traffic car path from road node `node` to the crossing at the end aligned with
    /// `heading`. Empties `path` first; returns `false` if either endpoint is missing or the
    /// endpoint crossings have no connecting road.
    pub fn npc_find_path_from_node_to_cross(
        &self,
        node: u16,
        heading: Vec3,
        path: &mut Vec<CarNode>,
    ) -> bool {
        path.clear();
        if node == NEARNODE_NONE || !heading.is_finite() {
            return false;
        }
        let Some(from_node) = self.nodes.get(usize::from(node)) else {
            return false;
        };
        let flagged = node | NEARNODE_FLAG;
        let cross = [
            self.find_crossing(flagged, from_node.conns[0]),
            self.find_crossing(flagged, from_node.conns[1]),
        ];
        if cross[0] == NEARNODE_NONE || cross[1] == NEARNODE_NONE {
            return false;
        }
        let idx = [
            self.npc_find_cross_idx_to_cross(cross[0], cross[1], node),
            self.npc_find_cross_idx_to_cross(cross[1], cross[0], node),
        ];

        let dir: i32 = if idx[0] != -1 {
            if idx[1] != -1 {
                let Some(p0) = self.get_pos(from_node.conns[0]) else {
                    return false;
                };
                let Some(p1) = self.get_pos(from_node.conns[1]) else {
                    return false;
                };
                let d0 = p0.sub(from_node.pos);
                let d1 = p1.sub(from_node.pos);
                let a0 = heading.angle_to(d0);
                let a1 = heading.angle_to(d1);
                if a1 < a0 {
                    0
                } else {
                    1
                }
            } else {
                0
            }
        } else if idx[1] != -1 {
            1
        } else {
            -1
        };

        if dir == -1 {
            return false;
        }
        let dir_u = dir as usize;
        let other_u = usize::from(dir == 0);
        let dir_conn_idx = idx[dir_u];
        let other_conn_idx = idx[other_u];
        if dir_conn_idx < 0 || dir_conn_idx as usize >= ROAD_CROSSING_CONNS {
            return false;
        }
        let Some(dst_crossing) = self.crossings.get(usize::from(cross[dir_u])) else {
            return false;
        };

        let mut list: Vec<u16> = Vec::new();
        let mut cur = dst_crossing.conns[dir_conn_idx as usize];
        let mut prev = cross[dir_u];
        list.push(prev);

        let max_steps = self.nodes.len().saturating_add(2).min(MAX_GRAPH_WALK_DEPTH);
        let mut reached = false;
        for _ in 0..max_steps {
            if (cur & NEARNODE_INDEX) == node {
                reached = true;
                break;
            }
            if cur == NEARNODE_NONE {
                return false;
            }
            list.push(cur);
            let Some(cur_node) = self.nodes.get(usize::from(cur & NEARNODE_INDEX)) else {
                return false;
            };
            let next = if cur_node.conns[0] == prev || (cur_node.conns[0] & NEARNODE_FLAG) == 0 {
                cur_node.conns[1]
            } else {
                cur_node.conns[0]
            };
            prev = cur;
            cur = next;
        }
        if !reached {
            return false;
        }

        let lanes_ref = if other_conn_idx >= 0 && (other_conn_idx as usize) < ROAD_CROSSING_CONNS {
            Some(RoadLanesRef {
                crossing: cross[other_u],
                conn_idx: other_conn_idx as usize,
            })
        } else {
            None
        };

        let mut n = CarNode {
            road_node: flagged,
            lanes_ref,
            ..CarNode::default()
        };
        path.push(n);
        for &item in list.iter().rev() {
            n.road_node = item;
            path.push(n);
        }
        true
    }

    /// Port of `C_roads::NPC_FindPathToNextCross1` (`Game.exe` RVA `0x15bad0`,
    /// `game/ai/road_web.cpp`).
    ///
    /// Extends a non-empty traffic car path from crossing `cross` along outgoing connection
    /// `dir` through all intermediate nodes up to the next crossing.
    pub fn npc_find_path_to_next_cross1(
        &self,
        cross: u16,
        dir: i32,
        path: &mut Vec<CarNode>,
    ) -> bool {
        if path.is_empty() || dir < 0 || (dir as usize) >= ROAD_CROSSING_CONNS {
            return false;
        }
        let dir_u = dir as usize;
        let Some(c) = self.crossings.get(usize::from(cross)) else {
            return false;
        };
        let mut cur = c.conns[dir_u];
        let mut prev = cross;
        let lanes_ref = Some(RoadLanesRef {
            crossing: cross,
            conn_idx: dir_u,
        });
        let mut staged: Vec<CarNode> = Vec::new();

        let max_steps = self.nodes.len().saturating_add(2).min(MAX_GRAPH_WALK_DEPTH);
        for _ in 0..max_steps {
            if cur == NEARNODE_NONE {
                return false;
            }
            staged.push(CarNode {
                road_node: cur,
                lanes_ref,
                ..CarNode::default()
            });
            if (cur & NEARNODE_FLAG) == 0 {
                if let Some(last) = path.last_mut() {
                    last.lanes_ref = lanes_ref;
                }
                path.extend(staged);
                return true;
            }
            let Some(node) = self.nodes.get(usize::from(cur & NEARNODE_INDEX)) else {
                return false;
            };
            let mut next = node.conns[0];
            if next == prev {
                next = node.conns[1];
            }
            prev = cur;
            cur = next;
        }
        false
    }

    /// Port of `C_roads::IsSorted` (`Game.exe` RVA `0x15caa0`, `game/ai/road_web.cpp`).
    ///
    /// Returns `true` when `nodes` is non-decreasing by `pos.x`.
    pub fn is_sorted(&self) -> bool {
        if self.nodes.iter().any(|n| n.pos.x.is_nan()) {
            return false;
        }
        for i in 1..self.nodes.len() {
            if self.nodes[i].pos.x < self.nodes[i - 1].pos.x {
                return false;
            }
        }
        true
    }

    /// Port of `C_roads::DestroyAllOffPaths` (`Game.exe` RVA `0x15cb00`, `game/ai/road_web.cpp`).
    ///
    /// Disconnects (`cross = NEARNODE_NONE`) every outgoing crossing road whose four lanes all
    /// have `lane_type == LANE_NONE`.
    pub fn destroy_all_off_paths(&mut self) {
        for crossing in self.crossings.iter_mut().rev() {
            for road in crossing.lanes.iter_mut().rev() {
                if road.cross != NEARNODE_NONE {
                    let mut off = true;
                    for lane in road.lane.iter().rev() {
                        if lane.lane_type != LANE_NONE {
                            off = false;
                            break;
                        }
                    }
                    if off {
                        road.cross = NEARNODE_NONE;
                    }
                }
            }
        }
    }
}

// ===========================================================================
// Group 4: C_car_ex (game/vehicles/C_car_ex.cpp, game/vehicles/C_car_ex.h)
// ===========================================================================

/// Model flap record (`S_clap`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CarClap {
    pub frame_id: u32,
    pub rotate: bool,
    pub axis: Vec3,
    pub phase: f32,
    pub amplitude: f32,
    pub pos: Vec3,
    pub rot: Quat,
}

/// Hanging exhaust part record (`S_exh_top`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CarExhTop {
    pub frame_id: u32,
    pub phase: f32,
    pub rot: Quat,
}

/// Dynamic collision box attached to a truck frame (`S_dyn_coll`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CarDynColl {
    pub coll_id: u32,
    pub frame_id: u32,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
}

/// Extended car / truck with dynamic collisions and standing passengers (`C_car_ex`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CarEx {
    pub claps: Vec<CarClap>,
    pub exh_tops: Vec<CarExhTop>,
    pub has_truck_pos: bool,
    pub truck_pos: Vec3,
    pub truck_dir: Vec3,
    pub dyn_colls: Option<Vec<u32>>,
    pub dcs: Vec<CarDynColl>,
    pub persons: Vec<u32>,
    pub destroyed: bool,
}

impl CarEx {
    /// Port of `C_car_ex::~C_car_ex` (`Game.exe` RVA `0x2e300`, `game/vehicles/C_car_ex.cpp`).
    ///
    /// Tears down the truck's member collections (`persons`, `dcs`, `dyn_colls`, `exh_tops`,
    /// `claps`) in reverse declaration order and marks the instance destroyed.
    pub fn destroy(&mut self) {
        self.persons.clear();
        self.dcs.clear();
        self.dyn_colls = None;
        self.exh_tops.clear();
        self.claps.clear();
        self.has_truck_pos = false;
        self.destroyed = true;
    }

    /// Port of `C_car_ex::`scalar deleting destructor'` (`Game.exe` RVA `0x2e2e0`,
    /// `game/vehicles/C_car_ex.h`).
    ///
    /// Runs `destroy()` on `car`; if `delete_flags & 1 != 0`, frees the heap allocation and
    /// returns `None`, otherwise returns the destroyed instance in `Some(car)`.
    pub fn scalar_deleting_destroy(mut car: Box<Self>, delete_flags: u32) -> Option<Box<Self>> {
        car.destroy();
        if (delete_flags & 1) != 0 {
            drop(car);
            None
        } else {
            Some(car)
        }
    }

    /// Port of `C_car_ex::DCAddPerson` (`Game.exe` RVA `0x2f160`, `game/vehicles/C_car_ex.cpp`).
    ///
    /// Adds `human` to the truck's standing-passenger list if non-`None` and not already present.
    pub fn dc_add_person(&mut self, human: Option<u32>) {
        let Some(id) = human else {
            return;
        };
        for &existing in self.persons.iter().rev() {
            if existing == id {
                return;
            }
        }
        self.persons.push(id);
    }

    /// Port of `C_car_ex::DCDelPerson` (`Game.exe` RVA `0x2f320`, `game/vehicles/C_car_ex.cpp`).
    ///
    /// Removes the first matching `human` (scanning backwards) via swap-with-back + pop.
    pub fn dc_del_person(&mut self, human: Option<u32>) {
        let Some(id) = human else {
            return;
        };
        for i in (0..self.persons.len()).rev() {
            if self.persons[i] == id {
                let last = self.persons[self.persons.len() - 1];
                self.persons[i] = last;
                self.persons.pop();
                break;
            }
        }
    }
}

// ===========================================================================
// Group 5: C_rail_generator (game/vehicles/C_rail_generator.cpp/.h)
// ===========================================================================

/// Closed rail track (`S_rail_track`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RailTrack {
    pub nodes: Vec<u16>,
    pub vehicle: Option<u32>,
    pub metro: bool,
    pub time: u32,
}

/// Rail vehicles generator (`C_rail_generator`).
#[derive(Debug, Clone, PartialEq)]
pub struct RailGenerator {
    pub num_vehicles: u32,
    pub ai_period: u32,
    pub range: f32,
    pub unknown_7c: i32,
    pub ai_timer: u32,
    pub rail_tracks: Vec<RailTrack>,
    pub actor_tram: Vec<u32>,
    pub actor_metro: Vec<u32>,
    pub actor_persons: Vec<RailHuman>,
    pub max_person_count: i32,
    pub destroyed: bool,
}

impl Default for RailGenerator {
    fn default() -> Self {
        Self {
            num_vehicles: 1,
            ai_period: 5000,
            range: 130.0,
            unknown_7c: 1,
            ai_timer: 0,
            rail_tracks: Vec::new(),
            actor_tram: Vec::new(),
            actor_metro: Vec::new(),
            actor_persons: Vec::new(),
            max_person_count: 10,
            destroyed: false,
        }
    }
}

impl RailGenerator {
    /// Port of `C_rail_generator::~C_rail_generator` (`Game.exe` RVA `0x196680`,
    /// `game/vehicles/C_rail_generator.cpp`).
    ///
    /// Performs instance destructor teardown (leaving shared static pools intact, matching C++).
    pub fn destroy(&mut self) {
        self.ai_timer = 0;
        self.destroyed = true;
    }

    /// Port of `C_rail_generator::`scalar deleting destructor'` (`Game.exe` RVA `0x196660`,
    /// `game/vehicles/C_rail_generator.h`).
    ///
    /// Runs `destroy()` on `gen`; if `delete_flags & 1 != 0`, drops the heap box and returns
    /// `None`, else returns `Some(gen)`.
    pub fn scalar_deleting_destroy(mut gen: Box<Self>, delete_flags: u32) -> Option<Box<Self>> {
        gen.destroy();
        if (delete_flags & 1) != 0 {
            drop(gen);
            None
        } else {
            Some(gen)
        }
    }

    /// Port of `C_rail_generator::GetNearFreeTrackIDandNodeInRange` (`Game.exe` RVA `0x197ff0`,
    /// `game/vehicles/C_rail_generator.cpp`).
    ///
    /// Finds the free track (one with `vehicle == None`) and its web node nearest to
    /// `active_camera_world_pos` within `self.range`. Returns `(-1, None)` when no active
    /// camera is provided or no free track node lies within range.
    pub fn get_near_free_track_id_and_node_in_range(
        &self,
        checkpoints: &[WebNode],
        active_camera_world_pos: Option<Vec3>,
    ) -> (i32, Option<u16>) {
        let mut best = -1.0f32;
        let mut best_track = -1i32;
        let mut best_node = None;

        let Some(cam_pos) = active_camera_world_pos else {
            return (best_track, best_node);
        };
        if !cam_pos.is_finite() || !self.range.is_finite() || self.range < 0.0 {
            return (best_track, best_node);
        }
        let range_sq = self.range * self.range;
        if !range_sq.is_finite() {
            return (best_track, best_node);
        }

        for (i, track) in self.rail_tracks.iter().enumerate() {
            if track.vehicle.is_some() {
                continue;
            }
            for &node_idx in &track.nodes {
                let Some(n) = checkpoints.get(usize::from(node_idx)) else {
                    continue;
                };
                if !n.pos.is_finite() {
                    continue;
                }
                let dist = cam_pos.sub(n.pos).square();
                if dist.is_finite() && dist < range_sq && (best == -1.0 || dist < best) {
                    best = dist;
                    best_track = i as i32;
                    best_node = Some(node_idx);
                }
            }
        }
        (best_track, best_node)
    }

    /// Port of `C_rail_generator::GetNextTrackNode` (`Game.exe` RVA `0x198150`,
    /// `game/vehicles/C_rail_generator.cpp`).
    ///
    /// Returns the last connection target of `node_idx` that does NOT carry `WEBF_ONEWAY`,
    /// or `None` if no such valid node exists.
    pub fn get_next_track_node(&self, checkpoints: &[WebNode], node_idx: u16) -> Option<u16> {
        let node = checkpoints.get(usize::from(node_idx))?;
        let mut next = None;
        for i in 0..u16::from(node.num_conns) {
            if let Some(conn) = node.get_conn(i) {
                if (conn.flags & WEBF_ONEWAY) == 0 && usize::from(conn.node) < checkpoints.len() {
                    next = Some(conn.node);
                }
            }
        }
        next
    }

    /// Port of `C_rail_generator::GetPrevTrackNode` (`Game.exe` RVA `0x1981c0`,
    /// `game/vehicles/C_rail_generator.cpp`).
    ///
    /// Returns the last connection target of `node_idx` that carries `WEBF_ONEWAY`, or `None`.
    pub fn get_prev_track_node(&self, checkpoints: &[WebNode], node_idx: u16) -> Option<u16> {
        let node = checkpoints.get(usize::from(node_idx))?;
        let mut prev = None;
        for i in 0..u16::from(node.num_conns) {
            if let Some(conn) = node.get_conn(i) {
                if (conn.flags & WEBF_ONEWAY) != 0 && usize::from(conn.node) < checkpoints.len() {
                    prev = Some(conn.node);
                }
            }
        }
        prev
    }

    /// Port of `C_rail_generator::GetNodeOutOfRange` (`Game.exe` RVA `0x198230`,
    /// `game/vehicles/C_rail_generator.cpp`).
    ///
    /// Walks along the rail track from `start_node` (forward or backward) until finding the
    /// first node farther than `self.range` from `active_camera_pos`, stopping if the walk
    /// returns to `start_node`, hits a dead end, or reaches the graph step limit.
    pub fn get_node_out_of_range(
        &self,
        checkpoints: &[WebNode],
        active_camera_pos: Option<Vec3>,
        forward: bool,
        start_node: u16,
    ) -> Option<u16> {
        let cam = active_camera_pos?;
        if !cam.is_finite() || !self.range.is_finite() || self.range < 0.0 {
            return None;
        }
        let range_sq = self.range * self.range;
        if !range_sq.is_finite() {
            return None;
        }
        let max_steps = checkpoints.len().min(MAX_GRAPH_WALK_DEPTH);
        let mut cur = if forward {
            self.get_next_track_node(checkpoints, start_node)
        } else {
            self.get_prev_track_node(checkpoints, start_node)
        };
        for _ in 0..max_steps {
            let Some(c) = cur else {
                break;
            };
            if c == start_node {
                break;
            }
            let Some(n) = checkpoints.get(usize::from(c)) else {
                break;
            };
            if n.pos.is_finite() && cam.sub(n.pos).square() > range_sq {
                return Some(c);
            }
            cur = if forward {
                self.get_next_track_node(checkpoints, c)
            } else {
                self.get_prev_track_node(checkpoints, c)
            };
        }
        None
    }

    /// Port of `C_rail_generator::GetFreeTram` (`Game.exe` RVA `0x198320`,
    /// `game/vehicles/C_rail_generator.cpp`).
    ///
    /// Returns the first tram ID in `actor_tram` not currently assigned to any track in
    /// `rail_tracks`, or `None`.
    pub fn get_free_tram(&self) -> Option<u32> {
        for &tram_id in &self.actor_tram {
            let mut free = true;
            for track in &self.rail_tracks {
                if track.vehicle == Some(tram_id) {
                    free = false;
                }
            }
            if free {
                return Some(tram_id);
            }
        }
        None
    }
}

// ===========================================================================
// Group 6: S_rail_human (game/vehicles/C_railway.cpp, game/vehicles/C_railway.h)
// ===========================================================================

/// Passenger animation table entry (`S_rail_anim`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RailAnimDesc {
    pub index: i32,
    pub file: &'static str,
    pub use_track: bool,
    pub once: bool,
}

/// Complete 27-entry passenger animation table (`ranims[27]`, `Game.exe` global `0x6345c0`).
pub const RAIL_ANIMS: [RailAnimDesc; 27] = [
    RailAnimDesc {
        index: RANIM_BREATH,
        file: "breath1.i3d",
        use_track: false,
        once: false,
    },
    RailAnimDesc {
        index: RANIM_WALK,
        file: "walk1.i3d",
        use_track: false,
        once: false,
    },
    RailAnimDesc {
        index: RANIM_SALINA_NASTUP,
        file: "salina nastup.i3d",
        use_track: true,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_SALINA_VYSTUP,
        file: "salina vystup.i3d",
        use_track: true,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_SED,
        file: "x sed1.I3D",
        use_track: false,
        once: false,
    },
    RailAnimDesc {
        index: RANIM_RIGHT,
        file: "right1.i3d",
        use_track: false,
        once: false,
    },
    RailAnimDesc {
        index: RANIM_LEFT,
        file: "left1.i3d",
        use_track: false,
        once: false,
    },
    RailAnimDesc {
        index: RANIM_SMRT_STOJ,
        file: "smrt stoj zada A.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_SMRT_STOJ + 1,
        file: "smrt stoj bricho A.i3d",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_SMRT_STOJ + 2,
        file: "smrt stoj hlava otocka.i3d",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_SMRT_STOJ + 3,
        file: "smrt stoj bricho C.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_SMRT_STOJ + 4,
        file: "smrt stoj zada B.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_SMRT_ZIDLE,
        file: "x smrt zidle01.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_SMRT_ZIDLE + 1,
        file: "x smrt zidle02.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_SALINDRIVER,
        file: "salindriver.I3D",
        use_track: false,
        once: false,
    },
    RailAnimDesc {
        index: RANIM_SED_PANIKA,
        file: "x sed panika01.I3D",
        use_track: false,
        once: false,
    },
    RailAnimDesc {
        index: RANIM_SED_PANIKA + 1,
        file: "x sed panika02.I3D",
        use_track: false,
        once: false,
    },
    RailAnimDesc {
        index: RANIM_PANIKA_STOJ,
        file: "panika stoj stativ01a.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_PANIKA_STOJ + 1,
        file: "panika stoj stativ01b.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_PANIKA_STOJ + 2,
        file: "panika stoj stativ01c.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_PANIKA_STOJ + 3,
        file: "panika stoj stativ02a.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_PANIKA_STOJ + 4,
        file: "panika stoj stativ02b.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_PANIKA_STOJ + 5,
        file: "panika stoj stativ02c.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_STROJ_TRAM_SMRT,
        file: "StrojTramSmrt.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_STROJ_TRAM_SMRT + 1,
        file: "StrojTramSmrt02.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_ZEN_SALSEZ,
        file: "ZenSalsez02.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDesc {
        index: RANIM_ZEN_SALSEZ + 1,
        file: "ZenSalsez01.I3D",
        use_track: false,
        once: true,
    },
];

#[inline]
pub fn rail_anim_desc(index: i32) -> Option<&'static RailAnimDesc> {
    if index < 0 {
        return None;
    }
    RAIL_ANIMS.get(index as usize)
}

/// Timer (`S_timer` from `game/tools.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RailTimer {
    pub time: u32,
    pub period: u32,
}

impl Default for RailTimer {
    fn default() -> Self {
        Self {
            time: 0,
            period: 200,
        }
    }
}

impl RailTimer {
    pub fn reset(&mut self, period: u32) {
        self.time = 0;
        self.period = period;
    }
}

/// Axis-aligned bounding box (`I3D_bbox`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BBox {
    pub min: Vec3,
    pub max: Vec3,
}

/// Bounding sphere (`I3D_bsphere`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BSphere {
    pub pos: Vec3,
    pub radius: f32,
}

/// Bounding volume (`I3D_bvolume`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BVolume {
    pub bbox: BBox,
    pub bsphere: BSphere,
}

/// Safe representation of a passenger's `I3D_frame` model.
#[derive(Debug, Clone, PartialEq)]
pub struct RailFrameModel {
    pub id: u32,
    pub pos: Vec3,
    pub dir: Vec3,
    pub roll: f32,
    pub world_matrix: Mat4,
    pub hr_bound_volume: BVolume,
    pub ticked_ms: u32,
    pub update_count: u32,
}

impl Default for RailFrameModel {
    fn default() -> Self {
        Self {
            id: 0,
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            roll: 0.0,
            world_matrix: Mat4::IDENTITY,
            hr_bound_volume: BVolume::default(),
            ticked_ms: 0,
            update_count: 0,
        }
    }
}

impl RailFrameModel {
    pub fn set_dir(&mut self, dir: Vec3, roll: f32) {
        self.dir = dir;
        self.roll = roll;
    }

    pub fn set_pos(&mut self, pos: Vec3) {
        self.pos = pos;
    }

    pub fn tick(&mut self, time: u32) {
        self.ticked_ms = self.ticked_ms.saturating_add(time);
    }

    pub fn update(&mut self) {
        self.update_count = self.update_count.saturating_add(1);
    }
}

/// Recorded call into `C_animations_machine_de_luxe::SetAnim`.
#[derive(Debug, Clone, PartialEq)]
pub struct RailAnimRequest {
    pub file: &'static str,
    pub once: bool,
    pub blend_speed: f32,
    pub start_time: f32,
    pub use_track: bool,
    pub load_track: bool,
    pub loop_flag: bool,
    pub mask: u32,
}

/// Safe representation of `C_animations_machine_de_luxe`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RailAnimContainer {
    pub active: bool,
    pub remaining_ms: u32,
    pub last_request: Option<RailAnimRequest>,
    pub ticked_ms: u32,
}

impl RailAnimContainer {
    pub fn start_anim(&mut self, req: RailAnimRequest, duration_ms: u32) {
        self.active = true;
        self.remaining_ms = duration_ms;
        self.last_request = Some(req);
    }

    pub fn tick(&mut self, time: u32) -> u32 {
        self.ticked_ms = self.ticked_ms.saturating_add(time);
        if !self.active {
            return 0;
        }
        if time >= self.remaining_ms {
            self.remaining_ms = 0;
            ANIMTICK_END
        } else {
            self.remaining_ms -= time;
            0
        }
    }
}

/// Dynamic collision object (`tDynamicCollObject`).
#[derive(Debug, Clone, PartialEq)]
pub struct DynamicCollObject {
    pub id: u32,
    pub coll_type: u32,
    pub frame_id: u32,
    pub owner_id: u32,
    pub bsphere: BSphere,
    pub bbox: BBox,
    pub flags: u32,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
}

/// Safe dynamic collision grid modeling `gifCollision.DynInsert`/`DynUpdate`/`DynErase`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DynamicCollGrid {
    pub objects: Vec<DynamicCollObject>,
    next_id: u32,
    pub insert_count: u32,
    pub update_count: u32,
    pub erase_count: u32,
}

impl DynamicCollGrid {
    pub fn dyn_insert(&mut self, mut obj: DynamicCollObject) -> u32 {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let id = self.next_id;
        obj.id = id;
        self.objects.push(obj);
        self.insert_count = self.insert_count.saturating_add(1);
        id
    }

    pub fn dyn_update(&mut self, id: u32, world_pos: Vec3, matrix: Mat4, inv_matrix: Mat4) -> bool {
        for obj in &mut self.objects {
            if obj.id == id {
                obj.bsphere.pos = world_pos;
                obj.matrix = matrix;
                obj.inv_matrix = inv_matrix;
                self.update_count = self.update_count.saturating_add(1);
                return true;
            }
        }
        false
    }

    pub fn dyn_erase(&mut self, id: u32) -> bool {
        if let Some(pos) = self.objects.iter().position(|o| o.id == id) {
            self.objects.swap_remove(pos);
            self.erase_count = self.erase_count.saturating_add(1);
            true
        } else {
            false
        }
    }

    pub fn get(&self, id: u32) -> Option<&DynamicCollObject> {
        self.objects.iter().find(|o| o.id == id)
    }
}

/// Minimal `C_railway` context passed to `S_rail_human::Kill` and `S_rail_human::CreateColl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RailwayContext {
    pub tram_id: u32,
    pub lock_count: u32,
}

impl RailwayContext {
    /// Port of `C_railway::Unlock`: decrements `lock_count` saturating at 0.
    pub fn unlock(&mut self) {
        self.lock_count = self.lock_count.saturating_sub(1);
    }
}

/// Rail vehicle passenger (`S_rail_human`).
#[derive(Debug, Clone, PartialEq)]
pub struct RailHuman {
    pub state: i32,
    pub frame_model: Option<RailFrameModel>,
    pub anim_container: Option<RailAnimContainer>,
    pub should_keep_sitting: i32,
    pub animation_number: i32,
    pub new_animation_number: i32,
    pub wagon_index: u32,
    pub seat_index: i32,
    pub anim_running: bool,
    pub target_position: Vec3,
    pub look_target: Vec3,
    pub fear: RailTimer,
    pub old_state: i32,
    pub old_animation_number: i32,
    pub inverse_global_matrix: Mat4,
    pub flags: i32,
    pub collision_data: Option<u32>,
}

impl Default for RailHuman {
    fn default() -> Self {
        Self::new()
    }
}

impl RailHuman {
    /// Port of `S_rail_human::S_rail_human` (`Game.exe` RVA `0x832e0`,
    /// `game/vehicles/C_railway.cpp`).
    ///
    /// Resets `fear` timer to period `0`, sets `old_state = RH_DEAD`, and clears
    /// `collision_data`.
    pub fn new() -> Self {
        let mut fear = RailTimer::default();
        fear.reset(0);
        Self {
            state: RH_CHOOSE_ENTRY,
            frame_model: None,
            anim_container: None,
            should_keep_sitting: 0,
            animation_number: -1,
            new_animation_number: RANIM_BREATH,
            wagon_index: 0,
            seat_index: -1,
            anim_running: false,
            target_position: Vec3::ZERO,
            look_target: Vec3::ZERO,
            fear,
            old_state: RH_DEAD,
            old_animation_number: -1,
            inverse_global_matrix: Mat4::IDENTITY,
            flags: 0,
            collision_data: None,
        }
    }

    /// Port of `S_rail_human::RotateTo` (`Game.exe` RVA `0x83310`,
    /// `game/vehicles/C_railway.cpp`).
    ///
    /// Turns the passenger toward direction `pos` at 2 rad/s, selecting `RANIM_RIGHT` or
    /// `RANIM_LEFT` while turning. Returns `false` (and selects `RANIM_BREATH`) once the
    /// turn step reaches or passes the target direction.
    pub fn rotate_to(&mut self, pos: Vec3, time: u32) -> bool {
        if !pos.is_finite() {
            return false;
        }
        let Some(frame) = self.frame_model.as_mut() else {
            return false;
        };
        let mut dir = frame.dir;
        let angle = angle_to_2(Vec2::new(pos.x, pos.z), Vec2::new(dir.x, dir.z));
        self.new_animation_number = if angle > 0.0 { RANIM_RIGHT } else { RANIM_LEFT };
        let step = (if angle > 0.0 { -2.0f32 } else { 2.0f32 }) * (time as f32 * 0.001);
        if step.abs() > angle.abs() {
            self.new_animation_number = RANIM_BREATH;
            frame.set_dir(pos, 0.0);
            return false;
        }
        rotate_dir(&mut dir, step);
        frame.set_dir(dir, 0.0);
        true
    }

    /// Port of `S_rail_human::MoveTo` (`Game.exe` RVA `0x83580`,
    /// `game/vehicles/C_railway.cpp`).
    ///
    /// Turns the passenger toward `pos` (at 2 rad/s) when off by more than 2 degrees, and
    /// walks toward `pos` (at 1.7 m/s) once aligned within 2 degrees. Returns `false` and
    /// sets `RANIM_BREATH` upon arrival.
    pub fn move_to(&mut self, pos: Vec3, time: u32) -> bool {
        if !pos.is_finite() {
            return false;
        }
        let Some(frame) = self.frame_model.as_mut() else {
            return false;
        };
        let mut move_dir = pos.sub(frame.pos);
        let dist = move_dir.magnitude();
        if !dist.is_finite() || dist < 0.01 {
            self.new_animation_number = RANIM_BREATH;
            return false;
        }
        move_dir = move_dir.scale(1.0 / dist);
        let mut dir = frame.dir;
        let angle = angle_to_2(Vec2::new(move_dir.x, move_dir.z), Vec2::new(dir.x, dir.z));
        let two_deg = 2.0 * MAFIA_PI / 180.0;
        let t: f32;

        if angle > 0.0 {
            if angle > two_deg {
                self.new_animation_number = RANIM_RIGHT;
                let step = -2.0 * (time as f32 * 0.001);
                if step.abs() > angle.abs() {
                    self.new_animation_number = RANIM_WALK;
                    // Original C++ computes flattened copy (unused) and passes move_dir to SetDir.
                    let mut _flat = move_dir;
                    _flat.y = 0.0;
                    _flat.normalize();
                    frame.set_dir(move_dir, 0.0);
                    return true;
                }
                rotate_dir(&mut dir, step);
                let mut flat = dir;
                flat.y = 0.0;
                flat.normalize();
                frame.set_dir(flat, 0.0);
                return true;
            }
            self.new_animation_number = RANIM_WALK;
            t = time as f32 * 0.001;
            let step = t * -2.0;
            if step.abs() > angle.abs() {
                dir = move_dir;
                let mut flat = dir;
                flat.y = 0.0;
                flat.normalize();
                frame.set_dir(flat, 0.0);
            } else {
                rotate_dir(&mut dir, step);
                let mut flat = dir;
                flat.y = 0.0;
                flat.normalize();
                frame.set_dir(flat, 0.0);
            }
        } else {
            if angle < -two_deg {
                self.new_animation_number = RANIM_LEFT;
                let step = 2.0 * (time as f32 * 0.001);
                if step.abs() > angle.abs() {
                    self.new_animation_number = RANIM_WALK;
                    let mut flat = move_dir;
                    flat.y = 0.0;
                    flat.normalize();
                    frame.set_dir(flat, 0.0);
                    return true;
                }
                rotate_dir(&mut dir, step);
                let mut flat = dir;
                flat.y = 0.0;
                flat.normalize();
                frame.set_dir(flat, 0.0);
                return true;
            }
            self.new_animation_number = RANIM_WALK;
            t = time as f32 * 0.001;
            // Matches C_railway.cpp line 387 (`float step = t * -2.0f;`).
            let step = t * -2.0;
            if step.abs() > angle.abs() {
                dir = move_dir;
                let mut flat = dir;
                flat.y = 0.0;
                flat.normalize();
                frame.set_dir(flat, 0.0);
            } else {
                rotate_dir(&mut dir, step);
                let mut flat = dir;
                flat.y = 0.0;
                flat.normalize();
                frame.set_dir(flat, 0.0);
            }
        }

        if t * 1.7 >= dist {
            frame.set_pos(pos);
            self.new_animation_number = RANIM_BREATH;
            return false;
        }
        let next_pos = dir.scale(t * 1.7).add(frame.pos);
        frame.set_pos(next_pos);
        self.new_animation_number = RANIM_WALK;
        true
    }

    /// Port of `S_rail_human::SetAnim` (`Game.exe` RVA `0x841a0`,
    /// `game/vehicles/C_railway.cpp`).
    ///
    /// Starts `new_animation_number` if it differs from `animation_number`, ticks the
    /// animation container (clearing `anim_running` on `ANIMTICK_END`), ticks and updates
    /// `frame_model`, and records `animation_number = new_animation_number`.
    pub fn set_anim(&mut self, time: u32) {
        if self.new_animation_number != self.animation_number {
            if let (Some(container), Some(desc)) = (
                self.anim_container.as_mut(),
                rail_anim_desc(self.new_animation_number),
            ) {
                container.start_anim(
                    RailAnimRequest {
                        file: desc.file,
                        once: desc.once,
                        blend_speed: 4.0,
                        start_time: 0.0,
                        use_track: desc.use_track,
                        load_track: desc.use_track,
                        loop_flag: true,
                        mask: u32::MAX,
                    },
                    container.remaining_ms.max(1000),
                );
            }
        }
        if let Some(container) = self.anim_container.as_mut() {
            if container.active && (container.tick(time) & ANIMTICK_END) != 0 {
                self.anim_running = false;
            }
        }
        if let Some(frame) = self.frame_model.as_mut() {
            frame.tick(time);
            frame.update();
        }
        self.animation_number = self.new_animation_number;
    }

    /// Port of `S_rail_human::Kill` (`Game.exe` RVA `0x84230`,
    /// `game/vehicles/C_railway.cpp`).
    ///
    /// Restores `old_state` when panicking, unlocks `tram` if the passenger was in a
    /// boarding/alighting state, selects a state-appropriate death animation using `rng_roll`,
    /// transitions to `RH_DYING`, and starts the animation via `set_anim(1)`.
    pub fn kill(&mut self, tram: &mut RailwayContext, rng_roll: u32) {
        if self.state == RH_PANIC {
            self.state = self.old_state;
        }

        match self.state {
            RH_CHOOSE_ENTRY | RH_TO_ENTRY | RH_TURN_TO_DOOR | RH_BOARD_ANIM | RH_WALK_IN
            | RH_LINK | RH_STAND_UP | RH_TO_EXIT | RH_TURN_TO_EXIT | RH_ALIGHT_ANIM
            | RH_WALK_OUT | RH_UNLINK | RH_WALK_AWAY => {
                tram.unlock();
                self.new_animation_number = (rng_roll % 5) as i32 + RANIM_SMRT_STOJ;
            }
            RH_FIND_SEAT | RH_TO_SEAT | RH_SIT_DOWN => {
                self.new_animation_number = (rng_roll % 5) as i32 + RANIM_SMRT_STOJ;
            }
            RH_SITTING | RH_SCARED_SITTING => {
                self.new_animation_number = (rng_roll % 2) as i32 + RANIM_SMRT_ZIDLE;
            }
            RH_DRIVER => {
                self.new_animation_number = (rng_roll % 2) as i32 + RANIM_STROJ_TRAM_SMRT;
            }
            _ => {}
        }

        self.state = RH_DYING;
        self.set_anim(1);
    }

    /// Port of `S_rail_human::CreateColl` (`Game.exe` RVA `0x842d0`,
    /// `game/vehicles/C_railway.cpp`).
    ///
    /// Creates a `DYNCOLL_DYNAMIC` collision object with `DYNCOLLF_LOWER` from the model's
    /// hierarchical bounding volume and world matrix, computes `inverse_global_matrix`, and
    /// inserts it into `grid`.
    pub fn create_coll(&mut self, tram: &RailwayContext, grid: &mut DynamicCollGrid) {
        let Some(frame) = self.frame_model.as_ref() else {
            return;
        };
        if let Some(prev_id) = self.collision_data.take() {
            grid.dyn_erase(prev_id);
        }
        let bvol = frame.hr_bound_volume;
        let world_center = bvol.bsphere.pos.transform_by_matrix(&frame.world_matrix);
        self.inverse_global_matrix = frame.world_matrix;
        self.inverse_global_matrix.invert();

        let obj = DynamicCollObject {
            id: 0,
            coll_type: DYNCOLL_DYNAMIC,
            frame_id: frame.id,
            owner_id: tram.tram_id,
            bsphere: BSphere {
                pos: world_center,
                radius: bvol.bsphere.radius,
            },
            bbox: bvol.bbox,
            flags: DYNCOLLF_LOWER,
            matrix: frame.world_matrix,
            inv_matrix: self.inverse_global_matrix,
        };
        self.collision_data = Some(grid.dyn_insert(obj));
    }

    /// Port of `S_rail_human::UpdateColl` (`Game.exe` RVA `0x84430`,
    /// `game/vehicles/C_railway.cpp`).
    ///
    /// Recomputes the world-space bounding sphere center and `inverse_global_matrix` from
    /// `frame_model` and pushes the update into `grid`.
    pub fn update_coll(&mut self, grid: &mut DynamicCollGrid) {
        let (Some(coll_id), Some(frame)) = (self.collision_data, self.frame_model.as_ref()) else {
            return;
        };
        let bvol = frame.hr_bound_volume;
        let world_center = bvol.bsphere.pos.transform_by_matrix(&frame.world_matrix);
        self.inverse_global_matrix = frame.world_matrix;
        self.inverse_global_matrix.invert();
        grid.dyn_update(
            coll_id,
            world_center,
            frame.world_matrix,
            self.inverse_global_matrix,
        );
    }

    /// Port of `S_rail_human::Done` (`Game.exe` RVA `0x84500`,
    /// `game/vehicles/C_railway.cpp`).
    ///
    /// Drops the animation container and erases any active dynamic collision from `grid`.
    pub fn done(&mut self, grid: &mut DynamicCollGrid) {
        if self.anim_container.is_some() {
            self.anim_container = None;
        }
        if let Some(coll_id) = self.collision_data.take() {
            grid.dyn_erase(coll_id);
        }
    }
}

// ===========================================================================
// Unit Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn push_f32(buf: &mut Vec<u8>, v: f32) {
        buf.extend_from_slice(&v.to_le_bytes());
    }

    fn push_u32(buf: &mut Vec<u8>, v: u32) {
        buf.extend_from_slice(&v.to_le_bytes());
    }

    fn push_i32(buf: &mut Vec<u8>, v: i32) {
        buf.extend_from_slice(&v.to_le_bytes());
    }

    fn push_vec2(buf: &mut Vec<u8>, v: Vec2) {
        push_f32(buf, v.x);
        push_f32(buf, v.y);
    }

    fn push_vec3(buf: &mut Vec<u8>, v: Vec3) {
        push_f32(buf, v.x);
        push_f32(buf, v.y);
        push_f32(buf, v.z);
    }

    // --- Group 1: check_seg & check_seg_clusters ---

    #[test]
    fn check_seg_get_type_special_and_is_in_special() {
        // type = 2, 2 specials: slot 0 = ACTOR (1), slot 1 = CORNER (2)
        let flags = (2u32 << 28)
            | (CHECK_SPECIAL_CORNER << 8)
            | (CHECK_SPECIAL_ACTOR << 4)
            | CHECK_SEG_UNKNOWN_2;
        let seg = CheckSeg {
            pos: Vec3::new(1.0, 2.0, 3.0),
            indexes: vec![10, 20],
            flags,
            radius: 5.0,
            data: CheckSegData::Type2(CheckSegData2 {
                dirs: [
                    Vec3::new(1.0, 0.0, 0.0),
                    Vec3::new(0.0, 0.0, -1.0),
                    Vec3::new(-1.0, 0.0, 0.0),
                    Vec3::new(0.0, 0.0, 1.0),
                ],
                unknown_30: 0,
            }),
            specials: vec![
                CheckSegSpecial::Actor(CheckSegSpecial1 {
                    pos: Vec3::new(10.0, 0.0, 0.0),
                    radius: 2.0,
                    ..CheckSegSpecial1::default()
                }),
                CheckSegSpecial::Corner(AiSegCorner {
                    pos: Vec3::new(-5.0, 0.0, 0.0),
                    radius: 1.5,
                    ..AiSegCorner::default()
                }),
            ],
        };

        let (t, data) = seg.get_type();
        assert_eq!(t, CHECK_SEG_UNKNOWN_2);
        assert!(matches!(data, CheckSegData::Type2(_)));

        let (st0, sp0) = seg.get_special(0);
        assert_eq!(st0, CHECK_SPECIAL_ACTOR);
        assert!(matches!(sp0, Some(CheckSegSpecial::Actor(_))));

        let (st1, sp1) = seg.get_special(1);
        assert_eq!(st1, CHECK_SPECIAL_CORNER);
        assert!(matches!(sp1, Some(CheckSegSpecial::Corner(_))));

        // Out-of-bounds special index does not panic or shift-overflow.
        let (st_oob, sp_oob) = seg.get_special(99);
        assert_eq!(st_oob, 0);
        assert!(sp_oob.is_none());

        assert!(seg.is_in_special(Vec3::new(11.5, 0.0, 0.0)));
        assert!(seg.is_in_special(Vec3::new(-5.0, 1.5, 0.0)));
        assert!(!seg.is_in_special(Vec3::new(0.0, 0.0, 0.0)));
        assert!(!seg.is_in_special(Vec3::new(f32::NAN, 0.0, 0.0)));
    }

    #[test]
    fn check_seg_clusters_init_add_get_num_clear() {
        let mut clusters = CheckSegClusters::default();
        assert_eq!(clusters.num_segments(), 0);
        assert!(clusters.get_segment(0).is_none());

        clusters.init();
        assert_eq!(clusters.clusters.len(), 1);
        assert_eq!(clusters.num_segments(), 0);
        assert!(clusters.get_segment(0).is_none());

        // Add 5 segments to force cluster growth from 1 -> 2.
        for i in 0..5u32 {
            let mut seg = CheckSeg {
                pos: Vec3::new(i as f32, 0.0, 0.0),
                indexes: vec![i, i + 10],
                flags: CHECK_SEG_UNKNOWN_4,
                radius: 3.0,
                data: CheckSegData::Type4(CheckSegData4 {
                    dir: Vec3::new(0.0, 0.0, 1.0),
                    unknown_c: 0,
                }),
                specials: Vec::new(),
            };
            clusters.add_segment(&mut seg);
            // Source segment must be emptied after move.
            assert_eq!(seg.flags, 0);
            assert!(seg.indexes.is_empty());
            assert_eq!(seg.data, CheckSegData::None);
        }

        assert_eq!(clusters.clusters.len(), 2);
        assert_eq!(clusters.num_segments(), 5);
        for i in 0..5u32 {
            let got = clusters.get_segment(i).expect("segment exists");
            assert_eq!(got.pos.x, i as f32);
            assert_eq!(got.indexes, vec![i, i + 10]);
        }
        assert!(clusters.get_segment(5).is_none());
        assert!(clusters.get_segment(100).is_none());

        clusters.clear();
        assert!(clusters.clusters.is_empty());
        assert_eq!(clusters.num_segments(), 0);
    }

    #[test]
    fn check_seg_clusters_load_binary_and_defensive_rejection() {
        // Build a valid clusters.seg stream with 2 segments covering data types & specials.
        let mut buf = Vec::new();
        // Lowercase header tests case-insensitive _strcmpi match.
        buf.extend_from_slice(b"aiseg-v1.1-jipo\0");
        push_u32(&mut buf, 2);

        // Segment 0: type 4 + 2 specials (ACTOR, CORNER)
        let flags0 = (2u32 << 28)
            | (CHECK_SPECIAL_CORNER << 8)
            | (CHECK_SPECIAL_ACTOR << 4)
            | CHECK_SEG_UNKNOWN_4;
        push_u32(&mut buf, flags0);
        push_f32(&mut buf, 4.5);
        push_vec3(&mut buf, Vec3::new(1.0, 2.0, 3.0));
        push_u32(&mut buf, 2); // 2 indexes
        push_u32(&mut buf, 7);
        push_u32(&mut buf, 42);
        // data_4 (16 bytes)
        push_vec3(&mut buf, Vec3::new(0.0, 0.0, 1.0));
        push_i32(&mut buf, 0);
        // special 0: ACTOR (56 bytes)
        push_vec3(&mut buf, Vec3::new(5.0, 0.0, 0.0));
        let mut name = [0u8; 32];
        name[..5].copy_from_slice(b"guard");
        buf.extend_from_slice(&name);
        push_u32(&mut buf, 0x1234); // raw actor pointer placeholder
        push_f32(&mut buf, 2.5);
        push_i32(&mut buf, 0);
        // special 1: CORNER (56 bytes) with non-zero use_time/user that Load must clear
        push_vec3(&mut buf, Vec3::new(-3.0, 0.0, 1.0));
        push_vec2(&mut buf, Vec2::new(1.0, 0.0));
        push_vec2(&mut buf, Vec2::new(0.0, 1.0));
        push_vec2(&mut buf, Vec2::new(0.707, -0.707));
        push_f32(&mut buf, 1.25);
        push_f32(&mut buf, 0.5);
        push_i32(&mut buf, 3);
        push_u32(&mut buf, 9999); // use_time on disk -> cleared to 0
        push_u32(&mut buf, 0xdead_beef); // user on disk -> cleared to None

        // Segment 1: type 1 + 2 specials (UNKNOWN_4, UNKNOWN_8)
        let flags1 = (2u32 << 28)
            | (CHECK_SEG_UNKNOWN_8 << 8)
            | (CHECK_SEG_UNKNOWN_4 << 4)
            | CHECK_SEG_UNKNOWN_1;
        push_u32(&mut buf, flags1);
        push_f32(&mut buf, 6.0);
        push_vec3(&mut buf, Vec3::new(10.0, 0.0, -2.0));
        push_u32(&mut buf, 0);
        // data_1 (40 bytes)
        push_vec3(&mut buf, Vec3::new(1.0, 0.0, 0.0));
        push_vec3(&mut buf, Vec3::new(0.0, 1.0, 0.0));
        push_vec3(&mut buf, Vec3::new(0.0, 0.0, 1.0));
        push_i32(&mut buf, 9);
        // special 0: UNKNOWN_4 (24 bytes)
        push_vec3(&mut buf, Vec3::new(20.0, 0.0, 0.0));
        push_i32(&mut buf, 1);
        push_f32(&mut buf, 3.0);
        push_i32(&mut buf, 2);
        // special 1: UNKNOWN_8 (44 bytes)
        push_vec3(&mut buf, Vec3::new(30.0, 0.0, 0.0));
        buf.extend_from_slice(&[7u8; 24]);
        push_f32(&mut buf, 4.0);
        push_i32(&mut buf, 5);

        let mut clusters = CheckSegClusters::default();
        assert!(clusters.load(&buf));
        assert_eq!(clusters.num_segments(), 2);

        let s0 = clusters.get_segment(0).unwrap();
        assert_eq!(s0.indexes, vec![7, 42]);
        assert!(s0.is_in_special(Vec3::new(6.0, 0.0, 0.0)));
        if let (_, Some(CheckSegSpecial::Corner(c))) = s0.get_special(1) {
            assert_eq!(c.use_time, 0);
            assert!(c.user_id.is_none());
        } else {
            panic!("expected corner special");
        }

        let s1 = clusters.get_segment(1).unwrap();
        assert!(s1.is_in_special(Vec3::new(22.0, 0.0, 0.0)));
        assert!(s1.is_in_special(Vec3::new(33.5, 0.0, 0.0)));

        // Bad header rejected, clusters left cleanly empty-initialized.
        assert!(!clusters.load(b"WRONG-HEADER!!!!\x00\x00\x00\x00"));
        assert_eq!(clusters.num_segments(), 0);
        assert_eq!(clusters.clusters.len(), 1);

        // Truncated stream rejected atomically.
        assert!(!clusters.load(&buf[..buf.len() - 5]));
        assert_eq!(clusters.num_segments(), 0);

        // Huge segment count rejected before allocation.
        let mut bogus = Vec::new();
        bogus.extend_from_slice(b"AISEG-V1.1-JIPO\0");
        push_u32(&mut bogus, 0xffff_ffff);
        assert!(!clusters.load(&bogus));
    }

    // --- Group 2: C_web_node ---

    #[test]
    fn web_node_resize_add_find_get_delete() {
        let mut node = WebNode::default();
        assert_eq!(node.width, 50);
        assert_eq!(node.find_conn_idx(1), WEB_NONE);
        assert!(node.get_conn(0).is_none());

        node.add_conn(10, Vec3::ZERO, Vec3::new(3.0, 4.0, 0.0), WEBF_RAIL);
        node.add_conn(
            20,
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, 6.0),
            WEBF_RAIL | WEBF_ONEWAY,
        );
        node.add_conn(30, Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0), WEBF_PEDESTRIAN);

        assert_eq!(node.num_conns, 3);
        assert_eq!(node.max_conns, 3);
        assert_eq!(node.find_conn_idx(10), 0);
        assert_eq!(node.find_conn_idx(20), 1);
        assert_eq!(node.find_conn_idx(30), 2);
        assert_eq!(node.find_conn_idx(99), WEB_NONE);

        let c0 = node.get_conn(0).unwrap();
        assert_eq!(c0.node, 10);
        assert!((c0.distance - 5.0).abs() < 1e-5);
        assert!(node.get_conn(3).is_none());

        // Delete index 0 -> last element (30) moves into index 0.
        node.delete_conn(0);
        assert_eq!(node.num_conns, 2);
        assert_eq!(node.get_conn(0).unwrap().node, 30);
        assert_eq!(node.get_conn(1).unwrap().node, 20);
        assert_eq!(node.find_conn_idx(10), WEB_NONE);
        assert_eq!(node.find_conn_idx(30), 0);

        // Resize larger preserves existing connections.
        node.resize(10);
        assert_eq!(node.max_conns, 10);
        assert_eq!(node.num_conns, 2);
        assert_eq!(node.get_conn(0).unwrap().node, 30);

        // Resize beyond u8::MAX clamps safely.
        node.resize(500);
        assert_eq!(node.max_conns, 255);
    }

    // --- Group 3: C_roads & S_vector2::Intersection ---

    #[test]
    fn vec2_intersection_hit_and_parallel() {
        let mut out = Vec2::new(99.0, 99.0);
        let hit = out.intersection(
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(0.0, 2.0),
            Vec2::new(1.0, -1.0),
        );
        assert!(hit);
        assert!((out.x - 1.0).abs() < 1e-5);
        assert!((out.y - 1.0).abs() < 1e-5);

        // Parallel lines leave `out` unchanged.
        let parallel = out.intersection(
            Vec2::new(0.0, 0.0),
            Vec2::new(2.0, 0.0),
            Vec2::new(0.0, 5.0),
            Vec2::new(4.0, 0.0),
        );
        assert!(!parallel);
        assert!((out.x - 1.0).abs() < 1e-5);
        assert!((out.y - 1.0).abs() < 1e-5);
    }

    fn build_two_crossing_road() -> Roads {
        // Crossing 0 at (0,0,0) -- Node 0 at (5,0,0) -- Node 1 at (10,0,0) -- Crossing 1 at (15,0,0)
        let mut roads = Roads::new();
        let mut c0 = RoadCrossing {
            pos: Vec3::new(0.0, 0.0, 0.0),
            ..RoadCrossing::default()
        };
        c0.conns[0] = NEARNODE_FLAG;
        c0.lanes[0].cross = 1;
        c0.lanes[0].lane[0].lane_type = LANE_TRAFFIC;

        let mut c1 = RoadCrossing {
            pos: Vec3::new(15.0, 0.0, 0.0),
            ..RoadCrossing::default()
        };
        c1.conns[0] = 1 | NEARNODE_FLAG;
        c1.lanes[0].cross = 0;
        c1.lanes[0].lane[0].lane_type = LANE_TRAFFIC;

        roads.crossings.push(c0);
        roads.crossings.push(c1);

        roads.nodes.push(RoadNode {
            pos: Vec3::new(5.0, 0.0, 0.0),
            speed: 13.3,
            conns: [0, 1 | NEARNODE_FLAG],
            cross0: NEARNODE_NONE,
            cross1: NEARNODE_NONE,
        });
        roads.nodes.push(RoadNode {
            pos: Vec3::new(10.0, 0.0, 0.0),
            speed: 13.3,
            conns: [NEARNODE_FLAG, 1],
            cross0: NEARNODE_NONE,
            cross1: NEARNODE_NONE,
        });
        roads
    }

    #[test]
    fn roads_recompile_find_crossing_paths_sorted_off_paths_get_pos() {
        let mut roads = build_two_crossing_road();
        assert!(roads.is_sorted());
        assert_eq!(roads.get_pos(0), Some(Vec3::new(0.0, 0.0, 0.0)));
        assert_eq!(
            roads.get_pos(1 | NEARNODE_FLAG),
            Some(Vec3::new(10.0, 0.0, 0.0))
        );
        assert_eq!(roads.get_pos(99), None);

        // Add an off-path (all lanes LANE_NONE) on crossing 0 slot 1 -> DestroyAllOffPaths drops it.
        roads.crossings[0].lanes[1].cross = 1;
        roads.destroy_all_off_paths();
        assert_eq!(roads.crossings[0].lanes[1].cross, NEARNODE_NONE);
        assert_eq!(roads.crossings[0].lanes[0].cross, 1);

        roads.recompile_distances();
        assert!((roads.crossings[0].lanes[0].distance - 15.0).abs() < 1e-4);
        assert!((roads.crossings[1].lanes[0].distance - 15.0).abs() < 1e-4);
        assert_eq!(roads.nodes[0].cross0, 0);
        assert_eq!(roads.nodes[0].cross1, 1);
        assert_eq!(roads.nodes[1].cross0, 0);
        assert_eq!(roads.nodes[1].cross1, 1);

        assert_eq!(roads.find_crossing(0, 1), 0);
        assert_eq!(roads.find_crossing(NEARNODE_FLAG, 0), 1);
        assert_eq!(roads.find_crossing(NEARNODE_FLAG, 1 | NEARNODE_FLAG), 0);
        assert_eq!(roads.find_crossing(NEARNODE_NONE, 0), NEARNODE_NONE);

        // Heading +X from node 0 should drive toward crossing 1 through node 1.
        let mut path = Vec::new();
        assert!(roads.npc_find_path_from_node_to_cross(0, Vec3::new(1.0, 0.0, 0.0), &mut path));
        let ids: Vec<u16> = path.iter().map(|n| n.road_node).collect();
        assert_eq!(ids, vec![NEARNODE_FLAG, 1 | NEARNODE_FLAG, 1]);
        assert_eq!(
            path[0].lanes_ref,
            Some(RoadLanesRef {
                crossing: 0,
                conn_idx: 0
            })
        );

        // Continue from crossing 1 back along dir 0 to crossing 0.
        assert!(roads.npc_find_path_to_next_cross1(1, 0, &mut path));
        let ids_after: Vec<u16> = path.iter().map(|n| n.road_node).collect();
        assert_eq!(
            ids_after,
            vec![
                NEARNODE_FLAG,
                1 | NEARNODE_FLAG,
                1,
                1 | NEARNODE_FLAG,
                NEARNODE_FLAG,
                0
            ]
        );

        // Unsorted check & destroy.
        roads.nodes[1].pos.x = -2.0;
        assert!(!roads.is_sorted());

        roads.destroy();
        assert!(roads.crossings.is_empty());
        assert!(roads.nodes.is_empty());
    }

    #[test]
    fn roads_recompile_four_way_crossing_sorts_by_angle() {
        let mut roads = Roads::new();
        // Center crossing 0 at (0,0,0), 4 outer crossings at N/E/S/W, 1 intermediate node each.
        let dirs = [
            Vec3::new(10.0, 0.0, 0.0),  // 0: East
            Vec3::new(-10.0, 0.0, 0.0), // 1: West
            Vec3::new(0.0, 0.0, 10.0),  // 2: North
            Vec3::new(0.0, 0.0, -10.0), // 3: South
        ];
        let mut center = RoadCrossing::default();
        for (k, _) in dirs.iter().enumerate() {
            center.conns[k] = (k as u16) | NEARNODE_FLAG;
            center.lanes[k].cross = (k + 1) as u16;
            center.lanes[k].lane[0].lane_type = LANE_TRAFFIC;
        }
        roads.crossings.push(center);
        for (k, d) in dirs.iter().enumerate() {
            let mut outer = RoadCrossing {
                pos: *d,
                ..RoadCrossing::default()
            };
            outer.conns[0] = (k as u16) | NEARNODE_FLAG;
            outer.lanes[0].cross = 0;
            outer.lanes[0].lane[0].lane_type = LANE_TRAFFIC;
            roads.crossings.push(outer);

            roads.nodes.push(RoadNode {
                pos: d.scale(0.5),
                speed: 13.3,
                conns: [0, (k + 1) as u16],
                cross0: NEARNODE_NONE,
                cross1: NEARNODE_NONE,
            });
        }

        roads.recompile_distances();
        let angle_sum: f32 = roads.crossings[0].lanes.iter().map(|l| l.angle).sum();
        assert!((angle_sum - MAFIA_PI * 2.0).abs() < 1e-4);
        for lane in &roads.crossings[0].lanes {
            assert!((lane.distance - 10.0).abs() < 1e-4);
        }
    }

    // --- Group 4: C_car_ex ---

    #[test]
    fn car_ex_persons_and_destructors() {
        let mut car = Box::new(CarEx::default());
        car.dc_add_person(None);
        assert!(car.persons.is_empty());

        car.dc_add_person(Some(101));
        car.dc_add_person(Some(202));
        car.dc_add_person(Some(303));
        // Duplicate ignored.
        car.dc_add_person(Some(202));
        assert_eq!(car.persons, vec![101, 202, 303]);

        // Removing 101 swaps last (303) into index 0.
        car.dc_del_person(Some(101));
        assert_eq!(car.persons, vec![303, 202]);
        car.dc_del_person(Some(999));
        assert_eq!(car.persons, vec![303, 202]);

        // Scalar deleting destructor with flag 0 destroys in place and returns Some.
        let kept = CarEx::scalar_deleting_destroy(car, 0).expect("flag 0 retains box");
        assert!(kept.destroyed);
        assert!(kept.persons.is_empty());

        // Scalar deleting destructor with flag 1 destroys and frees.
        let freed = CarEx::scalar_deleting_destroy(kept, 1);
        assert!(freed.is_none());
    }

    // --- Group 5: C_rail_generator ---

    #[test]
    fn rail_generator_tracks_navigation_and_free_tram() {
        // Closed 4-node square loop around origin at distance 200 (nodes 0..3).
        // Node 0 at (0,0,0) (in range), node 1 at (100,0,0), node 2 at (200,0,0) (out of range),
        // node 3 at (100,0,100) (out of range for range 130).
        let positions = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(100.0, 0.0, 0.0),
            Vec3::new(200.0, 0.0, 0.0),
            Vec3::new(100.0, 0.0, 100.0),
        ];
        let mut nodes = vec![WebNode::default(); 4];
        for i in 0..4 {
            nodes[i].pos = positions[i];
            nodes[i].flags = WEBF_RAIL;
            let next = ((i + 1) % 4) as u16;
            let prev = ((i + 3) % 4) as u16;
            nodes[i].add_conn(next, positions[i], positions[next as usize], WEBF_RAIL);
            nodes[i].add_conn(
                prev,
                positions[i],
                positions[prev as usize],
                WEBF_RAIL | WEBF_ONEWAY,
            );
        }

        let mut gen = Box::new(RailGenerator::default());
        gen.actor_tram = vec![10, 20];
        gen.rail_tracks.push(RailTrack {
            nodes: vec![0, 1, 2, 3],
            vehicle: Some(10),
            metro: false,
            time: 0,
        });
        gen.rail_tracks.push(RailTrack {
            nodes: vec![0, 1, 2, 3],
            vehicle: None,
            metro: false,
            time: 0,
        });

        // Tram 10 is busy on track 0; tram 20 is free.
        assert_eq!(gen.get_free_tram(), Some(20));

        // Track 0 is occupied, so track 1 is returned with node 0 nearest camera at (10,0,0).
        let (tid, nid) =
            gen.get_near_free_track_id_and_node_in_range(&nodes, Some(Vec3::new(10.0, 0.0, 0.0)));
        assert_eq!(tid, 1);
        assert_eq!(nid, Some(0));

        // Forward / backward track steps.
        assert_eq!(gen.get_next_track_node(&nodes, 0), Some(1));
        assert_eq!(gen.get_prev_track_node(&nodes, 0), Some(3));

        // Forward from node 0 with camera at origin: node 1 is dist 100 (<=130), node 2 is 200 (>130).
        assert_eq!(
            gen.get_node_out_of_range(&nodes, Some(Vec3::ZERO), true, 0),
            Some(2)
        );
        // Backward from node 0: node 3 is sqrt(20000) ~= 141.4 > 130.
        assert_eq!(
            gen.get_node_out_of_range(&nodes, Some(Vec3::ZERO), false, 0),
            Some(3)
        );
        // No active camera -> None.
        assert_eq!(gen.get_node_out_of_range(&nodes, None, true, 0), None);

        // Assign tram 20 -> no free tram left.
        gen.rail_tracks[1].vehicle = Some(20);
        assert_eq!(gen.get_free_tram(), None);

        // Destructors.
        let kept = RailGenerator::scalar_deleting_destroy(gen, 0).expect("flag 0 retains box");
        assert!(kept.destroyed);
        assert!(RailGenerator::scalar_deleting_destroy(kept, 1).is_none());
    }

    // --- Group 6: S_rail_human ---

    #[test]
    fn rail_human_ctor_rotate_move_anim_kill_coll_done() {
        let mut h = RailHuman::new();
        assert_eq!(h.old_state, RH_DEAD);
        assert_eq!(h.fear.period, 0);
        assert!(h.collision_data.is_none());

        let mut model = RailFrameModel {
            id: 77,
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            ..RailFrameModel::default()
        };
        model.world_matrix.m[3][0] = 10.0;
        model.world_matrix.m[3][1] = 2.0;
        model.world_matrix.m[3][2] = -5.0;
        model.hr_bound_volume = BVolume {
            bbox: BBox {
                min: Vec3::new(-0.5, 0.0, -0.5),
                max: Vec3::new(0.5, 1.8, 0.5),
            },
            bsphere: BSphere {
                pos: Vec3::new(0.0, 0.9, 0.0),
                radius: 1.0,
            },
        };
        h.frame_model = Some(model);
        h.anim_container = Some(RailAnimContainer {
            active: false,
            remaining_ms: 500,
            last_request: None,
            ticked_ms: 0,
        });

        // RotateTo: facing +Z, target +X (90 deg right) -> small step returns true, large step snaps & returns false.
        assert!(h.rotate_to(Vec3::new(1.0, 0.0, 0.0), 100));
        assert_eq!(h.new_animation_number, RANIM_RIGHT);
        assert!(!h.rotate_to(Vec3::new(1.0, 0.0, 0.0), 2000));
        assert_eq!(h.new_animation_number, RANIM_BREATH);

        // MoveTo: walk along +X toward (1.0, 0.0, 0.0).
        assert!(h.move_to(Vec3::new(1.0, 0.0, 0.0), 200));
        assert_eq!(h.new_animation_number, RANIM_WALK);
        assert!(h.frame_model.as_ref().unwrap().pos.x > 0.3);
        assert!(!h.move_to(Vec3::new(1.0, 0.0, 0.0), 1000));
        assert_eq!(h.new_animation_number, RANIM_BREATH);
        assert_eq!(
            h.frame_model.as_ref().unwrap().pos,
            Vec3::new(1.0, 0.0, 0.0)
        );

        // SetAnim starts boarding anim and clears anim_running once ANIMTICK_END fires.
        h.anim_running = true;
        h.new_animation_number = RANIM_SALINA_NASTUP;
        h.set_anim(100);
        assert_eq!(h.animation_number, RANIM_SALINA_NASTUP);
        assert!(h.anim_running);
        assert_eq!(
            h.anim_container
                .as_ref()
                .unwrap()
                .last_request
                .as_ref()
                .unwrap()
                .file,
            "salina nastup.i3d"
        );
        h.set_anim(2000);
        assert!(!h.anim_running);

        // CreateColl, UpdateColl, Done.
        let mut grid = DynamicCollGrid::default();
        let mut tram = RailwayContext {
            tram_id: 55,
            lock_count: 2,
        };
        h.create_coll(&tram, &mut grid);
        let cid = h.collision_data.expect("collision created");
        assert_eq!(grid.insert_count, 1);
        {
            let obj = grid.get(cid).unwrap();
            assert_eq!(obj.coll_type, DYNCOLL_DYNAMIC);
            assert_eq!(obj.flags, DYNCOLLF_LOWER);
            assert_eq!(obj.owner_id, 55);
            assert!((obj.bsphere.pos.x - 10.0).abs() < 1e-5);
            assert!((obj.bsphere.pos.y - 2.9).abs() < 1e-5);
            assert!((obj.bsphere.pos.z + 5.0).abs() < 1e-5);
        }

        // Move frame world matrix and verify UpdateColl updates sphere center & inverse matrix.
        h.frame_model.as_mut().unwrap().world_matrix.m[3][0] = 25.0;
        h.update_coll(&mut grid);
        assert_eq!(grid.update_count, 1);
        assert!((grid.get(cid).unwrap().bsphere.pos.x - 25.0).abs() < 1e-5);
        assert!((h.inverse_global_matrix.m[3][0] + 25.0).abs() < 1e-5);

        // Kill while panicking from RH_WALK_IN: restores old_state, unlocks tram, sets standing death anim.
        h.state = RH_PANIC;
        h.old_state = RH_WALK_IN;
        h.kill(&mut tram, 3);
        assert_eq!(tram.lock_count, 1);
        assert_eq!(h.state, RH_DYING);
        assert_eq!(h.animation_number, RANIM_SMRT_STOJ + 3);

        // Kill driver picks driver death anim without touching lock_count.
        h.state = RH_DRIVER;
        h.kill(&mut tram, 1);
        assert_eq!(tram.lock_count, 1);
        assert_eq!(h.animation_number, RANIM_STROJ_TRAM_SMRT + 1);

        // Done releases anim_container and erases collision from grid.
        h.done(&mut grid);
        assert!(h.anim_container.is_none());
        assert!(h.collision_data.is_none());
        assert_eq!(grid.erase_count, 1);
        assert!(grid.objects.is_empty());
    }

    #[test]
    fn regression_m19_r1_roads_and_rail_human_fixes() {
        // #7: npc_find_cross_idx_to_cross handles parallel roads with node == NEARNODE_NONE
        // (shortest road) vs specific node (raw or flagged).
        let mut roads = Roads::default();
        let mut c0 = RoadCrossing {
            pos: Vec3::new(0.0, 0.0, 0.0),
            ..RoadCrossing::default()
        };
        let mut c1 = RoadCrossing {
            pos: Vec3::new(100.0, 0.0, 0.0),
            ..RoadCrossing::default()
        };
        // Parallel road 0 (shorter): c0 <-> n0 <-> c1
        // Parallel road 1 (longer):  c0 <-> n1 <-> c1
        c0.conns[0] = NEARNODE_FLAG;
        c0.lanes[0].cross = 1;
        c0.lanes[0].distance = 10.0;
        c0.conns[1] = 1 | NEARNODE_FLAG;
        c0.lanes[1].cross = 1;
        c0.lanes[1].distance = 50.0;

        c1.conns[0] = NEARNODE_FLAG;
        c1.lanes[0].cross = 0;
        c1.lanes[0].distance = 10.0;
        c1.conns[1] = 1 | NEARNODE_FLAG;
        c1.lanes[1].cross = 0;
        c1.lanes[1].distance = 50.0;

        roads.crossings.push(c0);
        roads.crossings.push(c1);
        roads.nodes.push(RoadNode {
            pos: Vec3::new(50.0, 0.0, 0.0),
            conns: [0, 1],
            ..RoadNode::default()
        });
        roads.nodes.push(RoadNode {
            pos: Vec3::new(50.0, 0.0, 40.0),
            conns: [0, 1],
            ..RoadNode::default()
        });

        assert_eq!(roads.npc_find_cross_idx_to_cross(0, 1, NEARNODE_NONE), 0);
        assert_eq!(roads.npc_find_cross_idx_to_cross(0, 1, 1), 1);
        assert_eq!(
            roads.npc_find_cross_idx_to_cross(0, 1, 1 | NEARNODE_FLAG),
            1
        );
        let mut path = Vec::new();
        assert!(roads.npc_find_path_from_node_to_cross(1, Vec3::new(1.0, 0.0, 0.0), &mut path));
        assert!(!path.is_empty());
        assert_eq!(path[0].road_node, 1 | NEARNODE_FLAG);

        // #20: crossing_road_dir uses get_pos(other_conn) when other_conn is a crossing.
        let mut single_node_roads = Roads::default();
        single_node_roads.crossings.push(RoadCrossing {
            pos: Vec3::new(0.0, 0.0, 0.0),
            ..RoadCrossing::default()
        });
        single_node_roads.crossings.push(RoadCrossing {
            pos: Vec3::new(20.0, 0.0, 10.0),
            ..RoadCrossing::default()
        });
        single_node_roads.nodes.push(RoadNode {
            pos: Vec3::new(5.0, 0.0, 0.0),
            conns: [0, 1], // both endpoints are crossings; nodes.len() == 1
            ..RoadNode::default()
        });
        let dir = single_node_roads
            .crossing_road_dir(0, NEARNODE_FLAG, false)
            .expect("crossing_road_dir should resolve crossing endpoint");
        assert!((dir.x - 15.0).abs() < 1e-5);
        assert!((dir.y - 10.0).abs() < 1e-5);

        // #21: recompile_distances 3-way sort else branch (a[0] <= a[2] < a[1]).
        // Center crossing 0 at origin; 4 outgoing roads via single nodes to crossings 1..=4.
        // ref_dir (conn 0) points along +X (negate_first: n0 - c1 = (-10, 0), wait:
        // let's make conn 0 go to -X so ref_dir = (+1, 0), and conns 1,2,3 have angles
        // a[0] < a[2] < a[1] around ref_dir).
        let mut sort_roads = Roads::default();
        let mut center = RoadCrossing {
            pos: Vec3::ZERO,
            ..RoadCrossing::default()
        };
        for j in 0..4 {
            center.conns[j] = (j as u16) | NEARNODE_FLAG;
            center.lanes[j].cross = (j + 1) as u16;
        }
        sort_roads.crossings.push(center);
        // Crossing targets:
        // conn 0: node (-1,0,0) -> c1 (-10,0,0), so ref_dir (n - c1) = (+9, 0) (angle 0)
        // conn 1: node (0,0,1)  -> c2 (0,0,10),  cur_dir = (0, +9) -> angle_to_2((0,9),(9,0)) = -PI/2
        // conn 2: node (0,0,-1) -> c3 (0,0,-10), cur_dir = (0, -9) -> angle_to_2((0,-9),(9,0)) = +PI/2
        // conn 3: node (1,0,0)  -> c4 (10,0,0),  cur_dir = (+9, 0) -> angle_to_2((9,0),(9,0)) = 0
        // Thus a = [-PI/2, +PI/2, 0.0]: a[0] <= a[1], a[1] > a[2], and a[0] <= a[2] -> else branch!
        let targets = [
            Vec3::new(-10.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 10.0),
            Vec3::new(0.0, 0.0, -10.0),
            Vec3::new(10.0, 0.0, 0.0),
        ];
        let mids = [
            Vec3::new(-1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, -1.0),
            Vec3::new(1.0, 0.0, 0.0),
        ];
        for k in 0..4 {
            let mut end_c = RoadCrossing {
                pos: targets[k],
                ..RoadCrossing::default()
            };
            end_c.conns[0] = (k as u16) | NEARNODE_FLAG;
            end_c.lanes[0].cross = 0;
            sort_roads.crossings.push(end_c);
            sort_roads.nodes.push(RoadNode {
                pos: mids[k],
                conns: [0, (k + 1) as u16],
                ..RoadNode::default()
            });
        }
        sort_roads.recompile_distances();
        // Sorted order of conns[1..4] must be [c2 (-PI/2), c4 (0), c3 (+PI/2)] -> nodes 1, 3, 2.
        assert_eq!(sort_roads.crossings[0].conns[1], 1 | NEARNODE_FLAG);
        assert_eq!(sort_roads.crossings[0].conns[2], 3 | NEARNODE_FLAG);
        assert_eq!(sort_roads.crossings[0].conns[3], 2 | NEARNODE_FLAG);

        // #37: is_sorted rejects NaN.
        let mut nan_roads = Roads::default();
        nan_roads.nodes.push(RoadNode {
            pos: Vec3::new(f32::NAN, 0.0, 0.0),
            ..RoadNode::default()
        });
        assert!(!nan_roads.is_sorted());
        nan_roads.nodes.insert(
            0,
            RoadNode {
                pos: Vec3::new(0.0, 0.0, 0.0),
                ..RoadNode::default()
            },
        );
        assert!(!nan_roads.is_sorted());

        // #37: angle_to_2 / rotate_dir guard non-finite inputs.
        assert_eq!(
            angle_to_2(Vec2::new(f32::NAN, 1.0), Vec2::new(1.0, 0.0)),
            0.0
        );
        assert_eq!(
            angle_to_2(Vec2::new(1.0, 0.0), Vec2::new(f32::INFINITY, 0.0)),
            0.0
        );
        let mut v = Vec3::new(1.0, 0.0, 0.0);
        rotate_dir(&mut v, f32::NAN);
        assert_eq!(v, Vec3::new(1.0, 0.0, 0.0));
        rotate_dir(&mut v, f32::INFINITY);
        assert_eq!(v, Vec3::new(1.0, 0.0, 0.0));

        // #37: npc_find_path_to_next_cross1 does not partially mutate caller's path on failure.
        let mut broken_roads = Roads::default();
        let mut bc = RoadCrossing::default();
        bc.conns[0] = NEARNODE_FLAG;
        broken_roads.crossings.push(bc);
        broken_roads.nodes.push(RoadNode {
            pos: Vec3::new(1.0, 0.0, 0.0),
            conns: [0, NEARNODE_NONE], // dead end!
            ..RoadNode::default()
        });
        let initial_node = CarNode {
            road_node: 0,
            lanes_ref: None,
            ..CarNode::default()
        };
        let mut caller_path = vec![initial_node];
        assert!(!broken_roads.npc_find_path_to_next_cross1(0, 0, &mut caller_path));
        assert_eq!(caller_path.len(), 1);
        assert_eq!(caller_path[0], initial_node);

        // #37: RailHuman::create_coll erases prior grid entry before overwriting collision_data.
        let mut grid = DynamicCollGrid::default();
        let tram = RailwayContext {
            tram_id: 77,
            lock_count: 0,
        };
        let mut rh = RailHuman::new();
        rh.frame_model = Some(RailFrameModel::default());
        rh.create_coll(&tram, &mut grid);
        let first_id = rh.collision_data.unwrap();
        assert_eq!(grid.objects.len(), 1);
        assert_eq!(grid.erase_count, 0);
        rh.create_coll(&tram, &mut grid);
        let second_id = rh.collision_data.unwrap();
        assert_ne!(first_id, second_id);
        assert_eq!(grid.erase_count, 1);
        assert_eq!(grid.objects.len(), 1);
        assert!(grid.get(first_id).is_none());
        assert!(grid.get(second_id).is_some());
    }
}
