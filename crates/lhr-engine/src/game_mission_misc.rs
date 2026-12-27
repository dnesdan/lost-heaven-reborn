#![forbid(unsafe_code)]
//! Remaining Game.exe Mission & World Helpers (Game.exe) - ported from mafia-re.
//!
//! Covers 43 functions across eight Game.exe subsystems:
//! - Menu component tree layout & hit testing (`GM_Component`)
//! - Racing championship circuits, profiles, standings & best times
//!   (`C_best_time`, `C_champ_circuit`, `C_championship`)
//! - Global random particle-like table initializer (`S_unknown_15dc`)
//! - Effect particle lifecycle & simulation (`C_Particle`, `C_ParticleEmitter`, `C_ParticleType`)
//! - Cutscene actor record block sizing & reset (`C_cutscene_records`)
//! - Effects table chunk loader & item destructors
//!   (`C_effect_item`, `C_effect_part`, `C_effect_subpart`)

use std::cell::RefCell;
use std::f32::consts::PI;
use std::ops::{Add, Mul, Neg, Sub};
use std::rc::Rc;

// ============================================================================
// Shared Math, RNG & Defensive Constants
// ============================================================================

/// LS3DF near-zero threshold (`MRG_ZERO`).
pub const MRG_ZERO: f32 = 1e-8;
/// Quaternion near-one threshold (`1.0 - MRG_ZERO`).
const QUAT_ONE_LIMIT: f32 = 1.0 - MRG_ZERO;
/// Quaternion SLERP linear-fallback threshold (`DELTA`).
const QUAT_SLERP_DELTA: f32 = 0.0001;

/// Maximum nesting depth for UI component trees.
pub const MAX_COMPONENT_DEPTH: usize = 64;
/// Maximum best-time records accepted when deserializing a circuit stream.
pub const MAX_BEST_TIMES: usize = 4096;
/// Maximum particles spawned by a single emitter part in a single tick.
pub const MAX_PARTICLES_PER_TICK: usize = 1024;
/// Maximum record steps allowed while walking cutscene record blocks.
pub const MAX_CUTSCENE_STEPS: usize = 65_536;
/// Maximum block hops allowed while walking cutscene record blocks.
pub const MAX_CUTSCENE_BLOCKS: usize = 4096;
/// Maximum chunk nesting depth for `tables/effects.tbl` parsing.
pub const MAX_CHUNK_DEPTH: usize = 64;
/// Maximum child chunks processed inside a single `C_effect_part::Load` call.
pub const MAX_EFFECT_CHUNKS: usize = 4096;
/// Maximum subparts accepted in a single `C_effect_part`.
pub const MAX_EFFECT_SUBPARTS: usize = 512;

/// 3D vector matching LS3DF `S_vector`.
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
    pub const ONE: Self = Self {
        x: 1.0,
        y: 1.0,
        z: 1.0,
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
    pub fn zero(&mut self) {
        self.x = 0.0;
        self.y = 0.0;
        self.z = 0.0;
    }

    #[inline]
    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    #[inline]
    pub fn is_null(self) -> bool {
        self.x == 0.0 && self.y == 0.0 && self.z == 0.0
    }

    #[inline]
    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    #[inline]
    pub fn cross(self, other: Self) -> Self {
        Self {
            x: self.y * other.z - self.z * other.y,
            y: self.z * other.x - self.x * other.z,
            z: self.x * other.y - self.y * other.x,
        }
    }

    #[inline]
    pub fn magnitude(self) -> f32 {
        let sq = self.square();
        if !sq.is_finite() || sq <= MRG_ZERO {
            return 0.0;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }

    /// LS3DF `S_vector::Normalize`: unit vector along first non-zero axis if degenerate.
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
    pub fn component(self, index: usize) -> f32 {
        match index {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }

    #[inline]
    pub fn set_component(&mut self, index: usize, value: f32) {
        match index {
            0 => self.x = value,
            1 => self.y = value,
            _ => self.z = value,
        }
    }

    /// LS3DF `S_vector::RotateByMatrix`: multiplies row vector by upper 3x3 of `m`.
    #[inline]
    pub fn rotate_by_matrix(self, m: &Mat4) -> Self {
        Self {
            x: self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0],
            y: self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1],
            z: self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2],
        }
    }

    /// LS3DF `S_vector::operator*(const S_matrix &)`: affine point transform (includes row 3).
    #[inline]
    pub fn transform_by_matrix(self, m: &Mat4) -> Self {
        Self {
            x: self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0] + m.m[3][0],
            y: self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1] + m.m[3][1],
            z: self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2] + m.m[3][2],
        }
    }
}

impl Add for Vec3 {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: f32) -> Self {
        Self::new(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

impl Neg for Vec3 {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

/// 4x4 row-major affine matrix matching LS3DF `S_matrix`.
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
        if idx >= 4 {
            return Vec3::ZERO;
        }
        Vec3::new(self.m[idx][0], self.m[idx][1], self.m[idx][2])
    }

    #[inline]
    pub fn set_row(&mut self, idx: usize, v: Vec3) {
        if idx >= 4 {
            return;
        }
        self.m[idx][0] = v.x;
        self.m[idx][1] = v.y;
        self.m[idx][2] = v.z;
    }

    #[inline]
    pub fn get_scale(&self) -> Vec3 {
        Vec3::new(
            self.row(0).magnitude(),
            self.row(1).magnitude(),
            self.row(2).magnitude(),
        )
    }

    pub fn rotate_z(angle: f32) -> Self {
        let mut r = Self::IDENTITY;
        let c = angle.cos();
        let s = angle.sin();
        r.m[0][0] = c;
        r.m[0][1] = s;
        r.m[1][0] = -s;
        r.m[1][1] = c;
        r
    }

    pub fn mul_affine(&self, rhs: &Self) -> Self {
        let mut out = Self::IDENTITY;
        for row in 0..3 {
            for col in 0..3 {
                out.m[row][col] = self.m[row][0] * rhs.m[0][col]
                    + self.m[row][1] * rhs.m[1][col]
                    + self.m[row][2] * rhs.m[2][col];
            }
            out.m[row][3] = 0.0;
        }
        for col in 0..3 {
            out.m[3][col] = self.m[3][0] * rhs.m[0][col]
                + self.m[3][1] * rhs.m[1][col]
                + self.m[3][2] * rhs.m[2][col]
                + rhs.m[3][col];
        }
        out.m[3][3] = 1.0;
        out
    }

    /// LS3DF `S_matrix::SetDir(const S_vector &dir)`.
    pub fn from_dir(dir: Vec3) -> Self {
        let mut mat = Self::IDENTITY;
        let d = dir.normalized();
        mat.set_row(2, d);
        let sq = d.z * d.z + d.x * d.x;
        if sq > MRG_ZERO {
            if (sq - 1.0).abs() < MRG_ZERO {
                mat.m[0][0] = d.z;
                mat.m[0][2] = -d.x;
            } else {
                let f = 1.0 / sq.sqrt();
                mat.m[0][0] = d.z * f;
                mat.m[0][2] = -(d.x * f);
            }
        }
        if d.z.abs() + d.x.abs() > MRG_ZERO {
            mat.set_row(0, Vec3::new(d.z, 0.0, -d.x).normalized());
        }
        let r0 = mat.row(0);
        mat.set_row(1, -(r0.cross(d)));
        mat
    }
}

/// Quaternion matching LS3DF `S_quat` (`s` scalar, `v` vector part).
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

    #[inline]
    pub const fn new(s: f32, x: f32, y: f32, z: f32) -> Self {
        Self {
            s,
            v: Vec3::new(x, y, z),
        }
    }

    /// LS3DF `S_quat::Make(const S_vector &axis, float angle)`.
    pub fn from_axis_angle(axis: Vec3, angle: f32) -> Self {
        if !axis.is_finite() || !angle.is_finite() {
            return Self::IDENTITY;
        }
        let half = angle * 0.5;
        let mut s = half.cos();
        let mut v = axis * half.sin();
        let sq = v.x * v.x + v.y * v.y + v.z * v.z + s * s;
        if (sq - 1.0).abs() < MRG_ZERO {
            return Self { s, v };
        }
        if sq < MRG_ZERO || !sq.is_finite() {
            return Self::IDENTITY;
        }
        let inv = 1.0 / sq.sqrt();
        v = v * inv;
        s *= inv;
        Self { s, v }
    }

    /// LS3DF `S_quat::Make(const S_matrix &m)` (depth-guarded for degenerate matrices).
    pub fn from_matrix(m: &Mat4) -> Self {
        Self::from_matrix_inner(m, 0)
    }

    fn from_matrix_inner(m: &Mat4, depth: usize) -> Self {
        if depth > 2 {
            return Self::IDENTITY;
        }
        let mut scale = m.get_scale();
        if !scale.is_finite() || scale.x + scale.y + scale.z < MRG_ZERO {
            return Self::IDENTITY;
        }
        if scale.x * scale.y * scale.z < MRG_ZERO {
            let mut mm = *m;
            if scale.x < MRG_ZERO {
                mm.set_row(0, m.row(1).cross(m.row(2)));
                scale.x = mm.row(0).magnitude();
                if scale.x < MRG_ZERO {
                    mm.set_row(0, Vec3::new(1.0, 0.0, 0.0));
                }
            }
            if scale.y < MRG_ZERO {
                mm.set_row(1, m.row(0).cross(m.row(2)));
                scale.y = mm.row(1).magnitude();
                if scale.y < MRG_ZERO {
                    mm.set_row(1, Vec3::new(0.0, 1.0, 0.0));
                }
            }
            if scale.z < MRG_ZERO {
                mm.set_row(2, m.row(0).cross(m.row(1)));
                scale.z = mm.row(2).magnitude();
                if scale.z < MRG_ZERO {
                    mm.set_row(2, Vec3::new(0.0, 0.0, 1.0));
                }
            }
            let scale2 = mm.get_scale();
            if scale2.x * scale2.y * scale2.z < MRG_ZERO {
                return Self::IDENTITY;
            }
            return Self::from_matrix_inner(&mm, depth + 1);
        }

        let inv_scale = Vec3::new(1.0 / scale.x, 1.0 / scale.y, 1.0 / scale.z);
        let y_axis = Vec3::new(
            m.m[1][0] * inv_scale.y,
            m.m[1][1] * inv_scale.y,
            m.m[1][2] * inv_scale.y,
        );
        let diag = y_axis
            + Vec3::new(
                m.m[0][0] * inv_scale.x,
                m.m[0][1] * inv_scale.x,
                m.m[0][2] * inv_scale.x,
            );

        let q1 = if y_axis.y.abs() >= QUAT_ONE_LIMIT {
            if y_axis.y > 0.0 {
                Self::new(1.0, 0.0, 0.0, 0.0)
            } else {
                Self::new(0.0, 0.0, 0.0, 1.0)
            }
        } else {
            let axis = Vec3::new(y_axis.z, 0.0, -y_axis.x).normalized();
            Self::from_axis_angle(-axis, y_axis.y.clamp(-1.0, 1.0).acos())
        };

        let rot = if q1.s.abs() >= 1.0 {
            Vec3::new(1.0, 1.0, 0.0)
        } else {
            let x2 = q1.v.x + q1.v.x;
            let y2 = q1.v.y + q1.v.y;
            let z2 = q1.v.z + q1.v.z;
            let xx = q1.v.x * x2;
            let xy = q1.v.x * y2;
            let xz = q1.v.x * z2;
            let yy = q1.v.y * y2;
            let yz = q1.v.y * z2;
            let zz = q1.v.z * z2;
            let wx = q1.s * x2;
            let wy = q1.s * y2;
            let wz = q1.s * z2;
            Vec3::new(
                1.0 - (yy + zz) + xy + wz,
                xy - wz + 1.0 - (xx + zz),
                xz + wy + yz - wx,
            )
        };

        let d1 = rot - y_axis;
        let d2 = diag - y_axis;
        let d = d1.dot(d2);
        let q2 = if d.abs() >= QUAT_ONE_LIMIT {
            let normal = y_axis.cross(d1);
            let angle = if d > 0.0 { 0.0 } else { PI };
            if normal.dot(diag) > 0.0 {
                Self::from_axis_angle(-y_axis, angle)
            } else {
                Self::from_axis_angle(y_axis, angle)
            }
        } else {
            let axis = d1.cross(d2).normalized();
            Self::from_axis_angle(-axis, d.clamp(-1.0, 1.0).acos())
        };

        q1 * q2
    }

    /// LS3DF `S_quat::SetDir(const S_vector &dir, float roll)`.
    pub fn from_dir(dir: Vec3, roll: f32) -> Self {
        let mut m = Mat4::from_dir(dir);
        if roll.is_finite() && roll.abs() > MRG_ZERO {
            m = Mat4::rotate_z(roll).mul_affine(&m);
        }
        Self::from_matrix(&m)
    }

    /// LS3DF `S_quat::GetDir()` (rotated +Z axis, third row of `RotationMatrix`).
    pub fn get_dir(self) -> Vec3 {
        if self.s.abs() >= 1.0 {
            return Vec3::new(0.0, 0.0, 1.0);
        }
        let x2 = self.v.x + self.v.x;
        let y2 = self.v.y + self.v.y;
        let z2 = self.v.z + self.v.z;
        let xx = self.v.x * x2;
        let xz = self.v.x * z2;
        let yy = self.v.y * y2;
        let yz = self.v.y * z2;
        let wx = self.s * x2;
        let wy = self.s * y2;
        Vec3::new(xz - wy, yz + wx, 1.0 - (xx + yy))
    }

    /// LS3DF `S_quat::Slerp(const S_quat &q, float t, bool shorten)`.
    pub fn slerp(self, q: Self, t: f32) -> Self {
        let t = if t.is_finite() { t } else { 0.0 };
        let mut cosom = self.v.x * q.v.x + self.v.y * q.v.y + self.v.z * q.v.z + self.s * q.s;
        let (to_x, to_y, to_z, to_s) = if cosom < 0.0 {
            cosom = -cosom;
            (-q.v.x, -q.v.y, -q.v.z, -q.s)
        } else {
            (q.v.x, q.v.y, q.v.z, q.s)
        };
        let (scale0, scale1) = if (1.0 - cosom) > QUAT_SLERP_DELTA {
            let omega = cosom.clamp(-1.0, 1.0).acos();
            let sinom = omega.sin();
            if sinom.abs() > MRG_ZERO {
                (((1.0 - t) * omega).sin() / sinom, (t * omega).sin() / sinom)
            } else {
                (1.0 - t, t)
            }
        } else {
            (1.0 - t, t)
        };
        Self {
            s: scale0 * self.s + scale1 * to_s,
            v: Vec3::new(
                scale0 * self.v.x + scale1 * to_x,
                scale0 * self.v.y + scale1 * to_y,
                scale0 * self.v.z + scale1 * to_z,
            ),
        }
    }
}

impl Mul for Quat {
    type Output = Self;
    #[inline]
    fn mul(self, q: Self) -> Self {
        Self {
            s: self.s * q.s - self.v.dot(q.v),
            v: q.v * self.s + self.v * q.s + self.v.cross(q.v),
        }
    }
}

/// Source of unit random floats in `[0.0, 1.0]`, matching `rnd()` / `RandFloat()`.
pub trait RngSource {
    fn next_unit(&mut self) -> f32;

    /// Returns a finite value in `[-1.0, 1.0]` equivalent to `rnd() * 2.0f - 1.0f`.
    #[inline]
    fn next_signed(&mut self) -> f32 {
        let u = self.next_unit();
        let clamped = if u.is_finite() { u } else { 0.0 };
        clamped * 2.0 - 1.0
    }
}

/// Deterministic MSVC CRT `rand()` LCG matching `Game.exe` `RandFloat()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MsvcRng {
    state: u32,
}

impl Default for MsvcRng {
    fn default() -> Self {
        Self::new(1)
    }
}

impl MsvcRng {
    pub const fn new(seed: u32) -> Self {
        Self { state: seed }
    }
}

impl RngSource for MsvcRng {
    fn next_unit(&mut self) -> f32 {
        self.state = self.state.wrapping_mul(214_013).wrapping_add(2_531_011);
        let raw = (self.state >> 16) & 0x7fff;
        (raw as f32) / 32_767.0
    }
}

/// Safe, bounds-checked little-endian binary reader modeling `dtaRead`.
#[derive(Debug, Clone)]
pub struct BinaryReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> BinaryReader<'a> {
    pub const fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    #[inline]
    pub const fn position(&self) -> usize {
        self.pos
    }

    #[inline]
    pub const fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    #[inline]
    pub fn seek(&mut self, pos: usize) -> bool {
        if pos <= self.data.len() {
            self.pos = pos;
            true
        } else {
            false
        }
    }

    pub fn read_slice(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(len)?;
        if end > self.data.len() {
            return None;
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Some(slice)
    }

    pub fn read_u16_le(&mut self) -> Option<u16> {
        let b = self.read_slice(2)?;
        Some(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn read_u32_le(&mut self) -> Option<u32> {
        let b = self.read_slice(4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn read_i32_le(&mut self) -> Option<i32> {
        let b = self.read_slice(4)?;
        Some(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn read_f32_le(&mut self) -> Option<f32> {
        let b = self.read_slice(4)?;
        let v = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        if v.is_finite() {
            Some(v)
        } else {
            None
        }
    }

    pub fn read_vec3_le(&mut self) -> Option<Vec3> {
        let x = self.read_f32_le()?;
        let y = self.read_f32_le()?;
        let z = self.read_f32_le()?;
        Some(Vec3::new(x, y, z))
    }
}

// ============================================================================
// 1. GM_Component (`game/ui/g_menu.cpp`: 0x1e9da0, 0x1e9de0)
// ============================================================================

pub const COMPF_VISIBLE: u32 = 0x10;
pub const COMPF_ENABLED: u32 = 0x20;
pub const COMPF_ACTIVATABLE: u32 = 0x8000;
pub const COMPF_ACTIVE: u32 = 0x8000_0000;

/// Client-origin behavior for `GM_Component` subclasses.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum GmComponentKind {
    /// Default `GM_Component`: client origin equals `(x, y)`.
    #[default]
    Base,
    /// `GM_Window`: client origin is shifted down by `title_height_scaled`.
    Window { title_height_scaled: f32 },
    /// `GM_Nahrada`: passes through its parent's client origin.
    Nahrada,
}

/// Menu UI component node (`GM_Component`, `g_m_comps.h` / `g_menu.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmComponent {
    pub id: u32,
    pub flags: u32,
    pub text_id: u32,
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
    pub rel_x: f32,
    pub rel_y: f32,
    pub kind: GmComponentKind,
    pub last_after_move_flags: u32,
    pub children: Vec<GmComponent>,
}

impl Default for GmComponent {
    fn default() -> Self {
        Self::new(0, 0, 0.0, 0.0, 0.0, 0.0)
    }
}

impl GmComponent {
    pub fn new(id: u32, flags: u32, rel_x: f32, rel_y: f32, sx: f32, sy: f32) -> Self {
        Self {
            id,
            flags,
            text_id: 0,
            x: rel_x,
            y: rel_y,
            sx,
            sy,
            rel_x,
            rel_y,
            kind: GmComponentKind::Base,
            last_after_move_flags: 0,
            children: Vec::new(),
        }
    }

    pub fn client_origin(&self, parent_origin: Option<(f32, f32)>) -> (f32, f32) {
        match self.kind {
            GmComponentKind::Base => (self.x, self.y),
            GmComponentKind::Window {
                title_height_scaled,
            } => {
                let offset = if title_height_scaled.is_finite() {
                    title_height_scaled
                } else {
                    0.0
                };
                (self.x, self.y + offset)
            }
            GmComponentKind::Nahrada => parent_origin.unwrap_or((self.x, self.y)),
        }
    }

    /// `GM_Component::IsOverClientArea(float x, float y)`.
    pub fn is_over_client_area(&self, px: f32, py: f32) -> bool {
        if !px.is_finite()
            || !py.is_finite()
            || !self.x.is_finite()
            || !self.y.is_finite()
            || !self.sx.is_finite()
            || !self.sy.is_finite()
        {
            return false;
        }
        let dx = px - self.x;
        let dy = py - self.y;
        dx >= 0.0 && dx <= self.sx && dy >= 0.0 && dy <= self.sy
    }

    /// `GM_Component::IsOverActive(float x, float y)`.
    pub fn is_over_active(&self, px: f32, py: f32) -> bool {
        self.is_over_client_area(px, py)
    }

    /// `GM_Component::BaseAfterMove` (`Game.exe` RVA `0x1e9da0`).
    ///
    /// Runs `AfterMove(draw_flags)` on this component and then recursively on
    /// every child in forward order, bounded by `MAX_COMPONENT_DEPTH`.
    pub fn base_after_move(&mut self, draw_flags: u32) {
        self.base_after_move_with_parent(draw_flags, None, 0);
    }

    fn base_after_move_with_parent(
        &mut self,
        draw_flags: u32,
        parent_origin: Option<(f32, f32)>,
        depth: usize,
    ) {
        if depth >= MAX_COMPONENT_DEPTH {
            return;
        }
        self.last_after_move_flags = draw_flags;
        let rx = if self.rel_x.is_finite() {
            self.rel_x
        } else {
            0.0
        };
        let ry = if self.rel_y.is_finite() {
            self.rel_y
        } else {
            0.0
        };
        if let Some((ox, oy)) = parent_origin {
            self.x = ox + rx;
            self.y = oy + ry;
        } else {
            self.x = rx;
            self.y = ry;
        }
        let my_origin = self.client_origin(parent_origin);
        for child in &mut self.children {
            child.base_after_move_with_parent(draw_flags, Some(my_origin), depth + 1);
        }
    }

    /// `GM_Component::FindComponentAt` (`Game.exe` RVA `0x1e9de0`).
    ///
    /// Returns the deepest, last-child-first visible & enabled activatable
    /// component containing `(x, y)`, bounded by `MAX_COMPONENT_DEPTH`.
    pub fn find_component_at(&self, x: f32, y: f32) -> Option<&GmComponent> {
        self.find_component_at_depth(x, y, 0)
    }

    fn find_component_at_depth(&self, x: f32, y: f32, depth: usize) -> Option<&GmComponent> {
        if depth >= MAX_COMPONENT_DEPTH || !x.is_finite() || !y.is_finite() {
            return None;
        }
        if (self.flags & COMPF_VISIBLE) != 0
            && (self.flags & COMPF_ENABLED) != 0
            && self.is_over_client_area(x, y)
        {
            for child in self.children.iter().rev() {
                if let Some(found) = child.find_component_at_depth(x, y, depth + 1) {
                    return Some(found);
                }
            }
            if (self.flags & COMPF_ACTIVATABLE) != 0 && self.is_over_active(x, y) {
                return Some(self);
            }
        }
        None
    }
}

// ============================================================================
// 2. Racing Championship (`game/ui/racing.cpp`: 20 functions)
// ============================================================================

pub const ER_LOCK_PASSED: i32 = 0;
pub const ER_LOCK_OPEN: i32 = 1;
pub const ER_LOCK_LOCKED: i32 = 2;

pub const MAX_OPPONENTS: usize = 20;
pub const CHAMP_RACERS: usize = MAX_OPPONENTS + 1;

pub const RACING_DIFFICULTY_VERY_EASY: i32 = 0;
pub const RACING_DIFFICULTY_EASY: i32 = 1;
pub const RACING_DIFFICULTY_NORMAL: i32 = 2;
pub const RACING_DIFFICULTY_HARD: i32 = 3;
pub const RACING_DIFFICULTY_EXTREME: i32 = 4;

pub const BEST_TIME_NAME_LEN: usize = 32;
/// Serialized size of one `C_best_time` record: 32-byte name + u32 name_index + u32 time.
const BEST_TIME_RECORD_BYTES: usize = BEST_TIME_NAME_LEN + 4 + 4;

/// A best time entry for a circuit (`C_best_time`, `racing.h` / `racing.cpp`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BestTime {
    pub name: [u8; BEST_TIME_NAME_LEN],
    pub time: u32,
    pub name_index: u32,
}

impl Default for BestTime {
    fn default() -> Self {
        Self::new()
    }
}

impl BestTime {
    /// `C_best_time::C_best_time` (`Game.exe` RVA `0x14d320`).
    pub fn new() -> Self {
        let mut name = [0u8; BEST_TIME_NAME_LEN];
        let default_name = b"mafia test driver";
        name[..default_name.len()].copy_from_slice(default_name);
        Self {
            name,
            time: 100,
            name_index: 0,
        }
    }

    pub fn from_driver(driver_name: &str, driver_time: u32, index: u32) -> Self {
        let mut name = [0u8; BEST_TIME_NAME_LEN];
        let bytes = driver_name.as_bytes();
        let copy_len = bytes.len().min(BEST_TIME_NAME_LEN);
        name[..copy_len].copy_from_slice(&bytes[..copy_len]);
        Self {
            name,
            time: driver_time,
            name_index: index,
        }
    }

    /// Returns the NUL-terminated driver name slice decoded safely as UTF-8.
    pub fn name_str(&self) -> String {
        let end = self
            .name
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(BEST_TIME_NAME_LEN);
        String::from_utf8_lossy(&self.name[..end]).into_owned()
    }
}

/// Minimal `C_circuit` state referenced by `C_champ_circuit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaceCircuit {
    pub name: String,
    pub lock_state: i32,
}

impl RaceCircuit {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            lock_state: ER_LOCK_LOCKED,
        }
    }
}

/// Racer state read and updated by `C_champ_circuit::FinalPositionsSet`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RaceOpponent {
    pub id: u32,
    pub dead: bool,
    pub finished: bool,
}

/// Championship circuit (`C_champ_circuit`, `racing.h` / `racing.cpp`).
#[derive(Debug, Clone)]
pub struct ChampCircuit {
    pub circuit: Option<Rc<RefCell<RaceCircuit>>>,
    pub final_positions_set: bool,
    pub lock_state: i32,
    pub final_positions: [u32; CHAMP_RACERS],
    pub laps: i32,
    pub best_times: Vec<BestTime>,
}

impl Drop for ChampCircuit {
    fn drop(&mut self) {
        self.destroy();
    }
}

struct StagedCircuitProfile {
    lock_state: i32,
    positions: Option<(usize, [u32; CHAMP_RACERS])>,
}

impl ChampCircuit {
    /// `C_champ_circuit::C_champ_circuit` (`Game.exe` RVA `0x14df10`).
    pub fn new(circuit: Option<Rc<RefCell<RaceCircuit>>>, _unused: u32) -> Self {
        Self {
            circuit,
            final_positions_set: false,
            lock_state: ER_LOCK_LOCKED,
            final_positions: [0; CHAMP_RACERS],
            laps: 3,
            best_times: Vec::new(),
        }
    }

    /// `C_champ_circuit::~C_champ_circuit` (`Game.exe` RVA `0x14df50`).
    pub fn destroy(&mut self) {
        self.best_times.clear();
    }

    fn parse_profile(reader: &mut BinaryReader<'_>, count: u32) -> Option<StagedCircuitProfile> {
        let new_lock_state = reader.read_i32_le()?;
        if new_lock_state == ER_LOCK_PASSED || new_lock_state == ER_LOCK_OPEN {
            let total = match count.checked_add(1) {
                Some(n) if (n as usize) <= CHAMP_RACERS => n as usize,
                _ => return None,
            };
            let needed_bytes = total.checked_mul(4)?;
            if reader.remaining() < needed_bytes {
                return None;
            }
            let mut staged = [0u32; CHAMP_RACERS];
            for slot in staged.iter_mut().take(total) {
                *slot = reader.read_u32_le()?;
            }
            Some(StagedCircuitProfile {
                lock_state: new_lock_state,
                positions: Some((total, staged)),
            })
        } else {
            Some(StagedCircuitProfile {
                lock_state: new_lock_state,
                positions: None,
            })
        }
    }

    fn apply_profile(&mut self, staged: StagedCircuitProfile) {
        self.lock_state = staged.lock_state;
        if let Some((total, positions)) = staged.positions {
            self.final_positions[..total].copy_from_slice(&positions[..total]);
            if let Some(ref c) = self.circuit {
                c.borrow_mut().lock_state = staged.lock_state;
            }
        }
    }

    /// `C_champ_circuit::LoadProfile` (`Game.exe` RVA `0x14dfc0`).
    pub fn load_profile(&mut self, reader: &mut BinaryReader<'_>, count: u32) -> bool {
        let Some(staged) = Self::parse_profile(reader, count) else {
            return false;
        };
        self.apply_profile(staged);
        true
    }

    /// `C_champ_circuit::SaveProfile` (`Game.exe` RVA `0x14e030`).
    pub fn save_profile(&self, out: &mut Vec<u8>, count: u32) -> bool {
        if self.lock_state == ER_LOCK_PASSED || self.lock_state == ER_LOCK_OPEN {
            let total = match count.checked_add(1) {
                Some(n) if (n as usize) <= CHAMP_RACERS => n as usize,
                _ => return false,
            };
            out.extend_from_slice(&self.lock_state.to_le_bytes());
            for &pos in self.final_positions.iter().take(total) {
                out.extend_from_slice(&pos.to_le_bytes());
            }
        } else {
            out.extend_from_slice(&self.lock_state.to_le_bytes());
        }
        true
    }

    /// `C_champ_circuit::SetLockState` (`Game.exe` RVA `0x14e090`).
    pub fn set_lock_state(&mut self, state: i32) {
        self.lock_state = state;
        if state == ER_LOCK_OPEN || state == ER_LOCK_PASSED {
            if let Some(ref c) = self.circuit {
                c.borrow_mut().lock_state = state;
            }
        }
    }

    /// `C_champ_circuit::SetFinalPos` (`Game.exe` RVA `0x14e0b0`).
    pub fn set_final_pos(&mut self, index: u32, position: u32) {
        if (index as usize) < CHAMP_RACERS {
            self.final_positions[index as usize] = position;
        }
    }

    /// `C_champ_circuit::FinalPositionsSet` (`Game.exe` RVA `0x14e0d0`).
    pub fn final_positions_set(
        &mut self,
        opponents: &mut [RaceOpponent],
        human: &mut RaceOpponent,
    ) {
        self.final_positions_set = true;
        let count = opponents.len().min(MAX_OPPONENTS);
        let mut place: u32 = 0;

        for opp in opponents.iter().take(count) {
            if !opp.dead && place <= opp.id {
                place = opp.id.saturating_add(1);
            }
        }
        if !human.dead && place <= human.id {
            place = human.id.saturating_add(1);
        }

        for (i, opp) in opponents.iter_mut().take(count).enumerate() {
            if !opp.finished {
                opp.finished = true;
                opp.id = place;
                place = place.saturating_add(1);
            }
            self.final_positions[i] = if opp.dead { 0 } else { opp.id };
        }
        self.final_positions[count] = if human.dead { 0 } else { human.id };
    }

    /// `C_champ_circuit::SaveBestTimes` (`Game.exe` RVA `0x159690`).
    pub fn save_best_times(&self, out: &mut Vec<u8>) -> bool {
        let count = match u32::try_from(self.best_times.len()) {
            Ok(c) => c,
            Err(_) => return false,
        };
        out.extend_from_slice(&count.to_le_bytes());
        for bt in &self.best_times {
            out.extend_from_slice(&bt.name);
            out.extend_from_slice(&bt.name_index.to_le_bytes());
            out.extend_from_slice(&bt.time.to_le_bytes());
        }
        true
    }

    fn parse_best_times(reader: &mut BinaryReader<'_>) -> Option<Vec<BestTime>> {
        let count = reader.read_u32_le()? as usize;
        if count > MAX_BEST_TIMES {
            return None;
        }
        let needed = count.checked_mul(BEST_TIME_RECORD_BYTES)?;
        if reader.remaining() < needed {
            return None;
        }
        let mut staged = Vec::new();
        if staged.try_reserve_exact(count).is_err() {
            return None;
        }
        for _ in 0..count {
            let name_bytes = reader.read_slice(BEST_TIME_NAME_LEN)?;
            let name_index = reader.read_u32_le()?;
            let time = reader.read_u32_le()?;
            let mut bt = BestTime::new();
            bt.name.copy_from_slice(name_bytes);
            bt.name_index = name_index;
            bt.time = time;
            staged.push(bt);
        }
        Some(staged)
    }

    /// `C_champ_circuit::LoadBestTimes` (`Game.exe` RVA `0x159720`).
    pub fn load_best_times(&mut self, reader: &mut BinaryReader<'_>) -> bool {
        let Some(staged) = Self::parse_best_times(reader) else {
            return false;
        };
        self.best_times.extend(staged);
        true
    }
}

/// Championship standings entry (`S_champ_result`, `racing.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChampResult {
    pub opponent_id: Option<u32>,
    pub points: u32,
}

/// Championship opponent entry (`S_champ_opponent`, `racing.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChampOpponent {
    pub car_id: u32,
    pub name_index: u32,
}

/// Racing championship (`C_championship`, `racing.h` / `racing.cpp`).
#[derive(Debug, Clone)]
pub struct Championship {
    pub results: [ChampResult; CHAMP_RACERS],
    pub name_id: u32,
    pub circuits: Vec<ChampCircuit>,
    pub opponents: Vec<ChampOpponent>,
    pub lock_state: i32,
    pub difficulty: i32,
    pub opponent_count: u32,
    pub car_classes: u32,
    pub bonus_car: u32,
}

impl Drop for Championship {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl Championship {
    /// `C_championship::C_championship` (`Game.exe` RVA `0x14e1d0`).
    pub fn new(name_text: u32) -> Self {
        Self {
            results: [ChampResult::default(); CHAMP_RACERS],
            name_id: name_text,
            circuits: Vec::new(),
            opponents: Vec::new(),
            lock_state: ER_LOCK_LOCKED,
            difficulty: RACING_DIFFICULTY_EASY,
            opponent_count: 0,
            car_classes: 0,
            bonus_car: 0,
        }
    }

    /// `C_championship::~C_championship` (`Game.exe` RVA `0x14e230`).
    pub fn destroy(&mut self) {
        for c in &mut self.circuits {
            c.destroy();
        }
        self.circuits.clear();
        self.opponents.clear();
    }

    /// `C_championship::AddCircuit` (`Game.exe` RVA `0x14e360`).
    pub fn add_circuit(&mut self, circuit: ChampCircuit) {
        self.circuits.push(circuit);
    }

    /// `C_championship::LoadProfile` (`Game.exe` RVA `0x14e510`).
    pub fn load_profile(&mut self, reader: &mut BinaryReader<'_>) -> bool {
        let new_lock = match reader.read_i32_le() {
            Some(v) => v,
            None => return false,
        };
        let mut staged = Vec::with_capacity(self.circuits.len());
        for _ in 0..self.circuits.len() {
            let Some(update) = ChampCircuit::parse_profile(reader, self.opponent_count) else {
                return false;
            };
            staged.push(update);
        }
        self.lock_state = new_lock;
        for (circuit, update) in self.circuits.iter_mut().zip(staged) {
            circuit.apply_profile(update);
        }
        true
    }

    /// `C_championship::SaveProfile` (`Game.exe` RVA `0x14e580`).
    pub fn save_profile(&self, out: &mut Vec<u8>) -> bool {
        out.extend_from_slice(&self.lock_state.to_le_bytes());
        for circuit in &self.circuits {
            if !circuit.save_profile(out, self.opponent_count) {
                return false;
            }
        }
        true
    }

    /// `C_championship::SetOpponents` (`Game.exe` RVA `0x14e5f0`).
    pub fn set_opponents(&mut self, car_ids: &[u32], name_indices: &[u32]) {
        let count = (self.opponent_count as usize)
            .min(car_ids.len())
            .min(name_indices.len())
            .min(MAX_OPPONENTS);
        for i in 0..count {
            self.opponents.push(ChampOpponent {
                car_id: car_ids[i],
                name_index: name_indices[i],
            });
        }
    }

    /// `C_championship::GetResults` (`Game.exe` RVA `0x157190`).
    pub fn get_results(&self, opponent_id: u32) -> u32 {
        for entry in &self.results {
            if entry.opponent_id == Some(opponent_id) {
                return entry.points;
            }
        }
        0
    }

    /// `C_championship::GetChampionshipPos` (`Game.exe` RVA `0x1571b0`).
    pub fn get_championship_pos(&self, opponent_id: u32) -> u32 {
        for (i, entry) in self.results.iter().enumerate() {
            if entry.opponent_id == Some(opponent_id) {
                return (i as u32) + 1;
            }
        }
        0
    }

    /// `C_championship::SaveBestTimes` (`Game.exe` RVA `0x1595f0`).
    pub fn save_best_times(&self, out: &mut Vec<u8>) -> bool {
        for circuit in &self.circuits {
            if !circuit.save_best_times(out) {
                return false;
            }
        }
        true
    }

    /// `C_championship::LoadBestTimes` (`Game.exe` RVA `0x159640`).
    pub fn load_best_times(&mut self, reader: &mut BinaryReader<'_>) -> bool {
        let mut staged_all = Vec::with_capacity(self.circuits.len());
        for _ in 0..self.circuits.len() {
            let Some(staged) = ChampCircuit::parse_best_times(reader) else {
                return false;
            };
            staged_all.push(staged);
        }
        for (circuit, staged) in self.circuits.iter_mut().zip(staged_all) {
            circuit.best_times.extend(staged);
        }
        true
    }
}

// ============================================================================
// 3. S_unknown_15dc (`game/ui/unnamed_115.cpp`: 0x20f8c0, 0x20f8f0)
// ============================================================================

pub const UNKNOWN_15DC_ENTRIES: usize = 64;
pub const UNKNOWN_15DC_USED: u32 = 18;
pub const UNKNOWN_34_FLAG_KEEP: u8 = 0x2;
pub const UNKNOWN_34_PLACE_Y: f32 = 5.0;
pub const UNKNOWN_34_PULL_Y: f32 = -0.0001;

/// Single 0x34-byte entry of `S_unknown_15dc` (`unnamed_115.cpp`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Unknown34Entry {
    pub pos: Vec3,
    pub prev_pos: Vec3,
    pub unknown_18: Vec3,
    pub pull: Vec3,
    pub flags: u8,
}

/// Global 0x15dc-byte table (`S_unknown_15dc`, `unnamed_115.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct Unknown15dc {
    pub entries: [Unknown34Entry; UNKNOWN_15DC_ENTRIES],
    pub count: u32,
    pub unknown_1504: u32,
    pub unknown_1514: u32,
}

impl Unknown15dc {
    /// `S_unknown_15dc::S_unknown_15dc` (`Game.exe` RVA `0x20f8c0`).
    pub fn new(rng: &mut impl RngSource) -> Self {
        let mut this = Self {
            entries: [Unknown34Entry::default(); UNKNOWN_15DC_ENTRIES],
            count: UNKNOWN_15DC_USED,
            unknown_1504: 0,
            unknown_1514: 0,
        };
        this.init(rng);
        this
    }

    /// `S_unknown_15dc::Init` (`Game.exe` RVA `0x20f8f0`).
    pub fn init(&mut self, rng: &mut impl RngSource) {
        let limit = (self.count as usize).min(UNKNOWN_15DC_ENTRIES);
        for entry in self.entries.iter_mut().take(limit) {
            if (entry.flags & UNKNOWN_34_FLAG_KEEP) == 0 {
                entry.pos.zero();
                entry.prev_pos.zero();
                entry.unknown_18.zero();
                entry.pull.zero();
            }
        }
        for entry in self.entries.iter_mut().take(limit) {
            if (entry.flags & UNKNOWN_34_FLAG_KEEP) == 0 {
                let rx = rng.next_unit();
                let ry = rng.next_unit();
                let rz = rng.next_unit();
                entry.pos.x = if rx.is_finite() { rx } else { 0.0 };
                entry.pos.y = (if ry.is_finite() { ry } else { 0.0 }) + UNKNOWN_34_PLACE_Y;
                entry.pos.z = if rz.is_finite() { rz } else { 0.0 };
                entry.prev_pos = entry.pos;
                entry.pull = Vec3::new(0.0, UNKNOWN_34_PULL_Y, 0.0);
            }
        }
    }
}

// ============================================================================
// 4-6. Particle System (`C_Particle`, `C_ParticleEmitter`, `C_ParticleType`)
// ============================================================================

// C_ParticleType::flags (`PTYPEF_*`)
pub const PTYPEF_BILLBOARD: i32 = 0x1;
pub const PTYPEF_TURN: i32 = 0x2;
pub const PTYPEF_DIR: i32 = 0x4;
pub const PTYPEF_LOCAL_DIR: i32 = 0x8;
pub const PTYPEF_LOCAL_POS: i32 = 0x10;

// S_particle_subpart::flags (`SUBPARTF_*`)
pub const SUBPARTF_GRAVITY: i32 = 0x2;
pub const SUBPARTF_OFF: i32 = 0x8;
pub const SUBPARTF_ROTATE: i32 = 0x10;
pub const SUBPARTF_STILL: i32 = 0x20;

// Visual flags
pub const VISF_PROJECTOR: u32 = 0x8;
pub const PARTF_UNKNOWN_100: u32 = 0x100;

/// Scene frame reference for particle emitters and particle part templates (`I3D_frame`).
#[derive(Debug, Clone, PartialEq)]
pub struct ParticleFrame {
    pub id: u32,
    pub matrix: Mat4,
    pub rotation: Quat,
    pub ref_count: u32,
    pub has_animated_material: bool,
}

impl Default for ParticleFrame {
    fn default() -> Self {
        Self::new(0)
    }
}

impl ParticleFrame {
    pub fn new(id: u32) -> Self {
        Self {
            id,
            matrix: Mat4::IDENTITY,
            rotation: Quat::IDENTITY,
            ref_count: 1,
            has_animated_material: false,
        }
    }
}

/// Visual instance owned by a particle (`I3D_part_base`).
#[derive(Debug, Clone, PartialEq)]
pub struct ParticleVisual {
    pub sort_group: u16,
    pub vis_flags: u32,
    pub name: String,
    pub part_flags: u32,
    pub scale: Vec3,
    pub transparency: f32,
    pub pos: Vec3,
    pub rot: Quat,
    pub on: bool,
    pub billboard: bool,
    pub linked: bool,
    pub released: bool,
    pub sector_updates: u32,
    pub update_count: u32,
    pub duplicated_from_frame: Option<u32>,
    pub mesh_animated: bool,
    pub mesh_detached: bool,
    pub material_detached: bool,
    pub anim_current_frame: i32,
}

impl Default for ParticleVisual {
    fn default() -> Self {
        Self::new()
    }
}

impl ParticleVisual {
    pub fn new() -> Self {
        Self {
            sort_group: 0,
            vis_flags: VISF_PROJECTOR,
            name: String::new(),
            part_flags: 0,
            scale: Vec3::ONE,
            transparency: 1.0,
            pos: Vec3::ZERO,
            rot: Quat::IDENTITY,
            on: true,
            billboard: false,
            linked: true,
            released: false,
            sector_updates: 0,
            update_count: 0,
            duplicated_from_frame: None,
            mesh_animated: false,
            mesh_detached: false,
            material_detached: false,
            anim_current_frame: -1,
        }
    }

    pub fn set_dir(&mut self, dir: Vec3, roll: f32) {
        self.rot = Quat::from_dir(dir, roll);
    }
}

/// Shared pools (`particle_pool`, `particle_parts`, `particle_subparts`) and emitter ID counter.
#[derive(Debug, Default)]
pub struct ParticlePools {
    pub particle_pool: Vec<Particle>,
    pub particle_parts: Vec<ParticleType>,
    pub particle_subparts: Vec<ParticleSubpart>,
    pub next_emitor_id: u16,
}

/// Emitter subpart definition (`S_particle_subpart`, `C_ParticleType.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct ParticleSubpart {
    pub duration: i32,
    pub duration_range: i32,
    pub flags: i32,
    pub dir: Vec3,
    pub dir_spread: Vec3,
    pub rot_speed: Vec3,
    pub scale: Vec3,
    pub scale_range: Vec3,
    pub transparency: f32,
    pub transparency_range: f32,
    pub speed_change: f32,
    pub speed_change_range: f32,
    pub gravity: f32,
}

impl Default for ParticleSubpart {
    fn default() -> Self {
        Self::new()
    }
}

impl ParticleSubpart {
    pub fn new() -> Self {
        Self {
            duration: 0,
            duration_range: 0,
            flags: 1,
            dir: Vec3::ZERO,
            dir_spread: Vec3::ZERO,
            rot_speed: Vec3::ZERO,
            scale: Vec3::ONE,
            scale_range: Vec3::ZERO,
            transparency: 0.0,
            transparency_range: 0.0,
            speed_change: 0.0,
            speed_change_range: 0.0,
            gravity: 9.8,
        }
    }

    pub fn reset(&mut self) {
        self.duration = 0;
        self.duration_range = 0;
        self.flags = 1;
        self.scale = Vec3::ONE;
        self.scale_range = Vec3::ZERO;
        self.transparency = 0.0;
        self.transparency_range = 0.0;
        self.speed_change = 0.0;
        self.speed_change_range = 0.0;
        self.gravity = 9.8;
    }

    #[inline]
    pub fn is_on(&self) -> bool {
        (self.flags & SUBPARTF_OFF) == 0
    }
}

/// `SpreadDir(S_vector &dir, const S_vector &spread)` helper used by `C_Particle::SetPhase`.
pub fn spread_dir(dir: &mut Vec3, spread: Vec3, rng: &mut impl RngSource) {
    if !spread.is_finite() || spread.square() == 0.0 {
        return;
    }
    let across = dir.cross(spread);
    let mut delta = spread * rng.next_signed();
    delta = delta + across * rng.next_signed();
    *dir = *dir + delta;
    dir.normalize();
}

/// Single particle instance (`C_Particle`, `C_Particle.h` / `C_Particle.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct Particle {
    pub visual: Option<ParticleVisual>,
    pub has_type: bool,
    pub subpart: i32,
    pub velocity: Vec3,
    pub start_rot: Quat,
    pub end_rot: Quat,
    pub turning: bool,
    pub time_left: i32,
    pub flags: i32,
    pub duration: i32,
    pub scale_change: Vec3,
    pub transparency_change: f32,
    pub speed_change: f32,
}

impl Default for Particle {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Particle {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl Particle {
    pub fn new() -> Self {
        Self {
            visual: None,
            has_type: false,
            subpart: 0,
            velocity: Vec3::ZERO,
            start_rot: Quat::IDENTITY,
            end_rot: Quat::IDENTITY,
            turning: false,
            time_left: 0,
            flags: 0,
            duration: 0,
            scale_change: Vec3::ZERO,
            transparency_change: 0.0,
            speed_change: 0.0,
        }
    }

    /// `C_Particle::~C_Particle` (`Game.exe` RVA `0x47150`).
    pub fn destroy(&mut self) {
        if let Some(ref mut v) = self.visual {
            v.released = true;
        }
        self.visual = None;
    }

    /// `C_Particle::Reset` (`Game.exe` RVA `0x47160`).
    pub fn reset(&mut self) {
        if let Some(ref mut v) = self.visual {
            v.linked = false;
        }
        self.subpart = 0;
        self.has_type = false;
        self.time_left = 0;
        self.speed_change = 0.0;
        self.flags = 0;
        self.transparency_change = 0.0;
    }

    /// `C_Particle::Init` (`Game.exe` RVA `0x47190`).
    pub fn init(
        &mut self,
        id: u16,
        pos: Vec3,
        dir: Vec3,
        part: &ParticleType,
        time: i32,
        rng: &mut impl RngSource,
    ) -> bool {
        if self.visual.is_none() {
            self.visual = Some(ParticleVisual::new());
        }
        if let Some(ref mut v) = self.visual {
            v.sort_group = id;
            v.vis_flags &= !VISF_PROJECTOR;
        }
        if self.visual.is_none() || part.subparts.is_empty() || !pos.is_finite() || !dir.is_finite()
        {
            self.time_left = i32::MAX;
            return false;
        }

        let parent_mat = part.parent_matrix();
        let is_local_dir = part.is_local_dir();
        let is_local_pos = part.is_local_pos();

        if let Some(ref mut v) = self.visual {
            if let Some(ref frm) = part.frame {
                let fb = frm.borrow();
                // Duplicate replaces the local orientation and mesh even on a
                // recycled visual. See mafia-re 2a0d9f5 game/mission/C_Particle.cpp:52-69,
                // ls3df/I3D/frames/I3d_frame.cpp:818-828 and visuals/I3d_object.cpp:113-143.
                v.duplicated_from_frame = Some(fb.id);
                v.rot = fb.rotation;
                v.mesh_animated = fb.has_animated_material;
                v.mesh_detached = false;
                v.material_detached = false;
                v.anim_current_frame = -1;
            }
            v.name = String::from("MaraJe");
            let blend_shift = (part.blend.max(0) as u32).min(30);
            v.part_flags = (1u32 << blend_shift) | PARTF_UNKNOWN_100;
            // Host membership for SetFrameSector (mafia-re 2a0d9f5
            // ls3df/I3D/I3d_scene.cpp:565-580), without a native sector tree.
            v.linked = true;
            v.sector_updates = v.sector_updates.saturating_add(1);
            v.scale = part.scale + part.scale_spread * rng.next_signed();
            v.transparency = rng.next_signed() * part.transparency_spread + part.transparency;
        }

        if !part.dir.is_null() {
            if is_local_dir {
                if let Some(ref m) = parent_mat {
                    self.velocity = part.dir.rotate_by_matrix(m);
                } else {
                    self.velocity = part.dir;
                }
            } else {
                self.velocity = part.dir;
            }
        } else {
            self.velocity = dir;
        }

        self.has_type = true;
        self.set_phase(0, &part.subparts, is_local_dir, parent_mat.as_ref(), rng);

        let spread = if is_local_dir {
            if let Some(ref m) = parent_mat {
                part.dir_spread.rotate_by_matrix(m)
            } else {
                part.dir_spread
            }
        } else {
            part.dir_spread
        };
        for i in 0..3 {
            let cur = self.velocity.component(i);
            let add = rng.next_signed() * spread.component(i);
            self.velocity.set_component(i, cur + add);
        }
        let speed = rng.next_signed() * part.speed_spread + part.speed;
        self.velocity = self.velocity * speed;

        let mut at = part.offset;
        let offset = Vec3::new(
            rng.next_signed() * part.offset_spread.x,
            rng.next_signed() * part.offset_spread.y,
            rng.next_signed() * part.offset_spread.z,
        );
        at = at + offset;
        if is_local_pos {
            if let Some(ref m) = parent_mat {
                at = at.rotate_by_matrix(m);
            }
        }

        let first_on = part.subparts[0].is_on();
        self.flags = part.flags;

        if let Some(ref mut v) = self.visual {
            v.pos = at + pos;
            v.on = first_on;
            if v.mesh_animated {
                v.mesh_detached = true;
                v.material_detached = true;
                v.anim_current_frame = 0;
            }
            v.billboard = (part.flags & PTYPEF_BILLBOARD) != 0;
            if (self.flags & PTYPEF_TURN) != 0 {
                v.set_dir(self.velocity, 0.0);
            }
            v.sector_updates = v.sector_updates.saturating_add(1);
            v.update_count = v.update_count.saturating_add(1);
        }

        if time != 0 {
            self.tick(time, &part.subparts);
        }
        true
    }

    /// `C_Particle::SetPhase` (`Game.exe` RVA `0x476c0`).
    pub fn set_phase(
        &mut self,
        phase: i32,
        subparts: &[ParticleSubpart],
        is_local_dir: bool,
        parent_matrix: Option<&Mat4>,
        rng: &mut impl RngSource,
    ) {
        if phase < 0 || (phase as usize) >= subparts.len() {
            return;
        }
        self.subpart = phase;
        let sp = &subparts[phase as usize];
        let dur_f = rng.next_signed() * (sp.duration_range as f32) + (sp.duration as f32);
        let dur = if dur_f.is_finite() { dur_f as i32 } else { 0 };
        self.duration = dur;
        self.time_left = dur;

        if !sp.dir.is_null() || !sp.dir_spread.is_null() {
            let mut dir = sp.dir;
            if !sp.dir_spread.is_null() {
                spread_dir(&mut dir, sp.dir_spread, rng);
            }
            dir.normalize();
            if is_local_dir {
                if let Some(m) = parent_matrix {
                    dir = dir.rotate_by_matrix(m);
                }
            }
            let cur = self.velocity.normalized();
            if cur.dot(dir) < 0.95 {
                self.start_rot = Quat::from_dir(cur, 0.0);
                self.end_rot = Quat::from_dir(dir, 0.0);
                self.turning = true;
            } else {
                let speed = self.velocity.magnitude();
                self.velocity = dir * speed;
                self.turning = false;
            }
        } else {
            self.turning = false;
        }

        if let Some(ref mut v) = self.visual {
            v.on = (sp.flags & SUBPARTF_OFF) == 0;
        }

        let cur_scale_x = self.visual.as_ref().map_or(1.0, |v| v.scale.x);
        let cur_alpha = self.visual.as_ref().map_or(1.0, |v| v.transparency);
        let r = rng.next_signed();
        let dt_sec = (self.time_left as f32) * 0.001;
        for i in 0..3 {
            let mut s = r * sp.scale_range.component(i) + sp.scale.component(i);
            if s < 0.0 {
                s = 0.0;
            }
            if (self.time_left as f32) < 0.001 || dt_sec == 0.0 {
                self.scale_change.set_component(i, 0.001);
            } else {
                self.scale_change
                    .set_component(i, (s - cur_scale_x) / dt_sec);
            }
        }

        let a = (rng.next_signed() * sp.transparency_range + sp.transparency).clamp(0.0, 1.0);
        self.transparency_change = if dt_sec.abs() > MRG_ZERO {
            (a - cur_alpha) / dt_sec
        } else {
            0.0
        };
        self.speed_change = rng.next_signed() * sp.speed_change_range + sp.speed_change;
    }

    /// `C_Particle::Tick` (`Game.exe` RVA `0x47c20`).
    pub fn tick(&mut self, time: i32, subparts: &[ParticleSubpart]) {
        if time <= 0 {
            return;
        }
        self.time_left = self.time_left.saturating_sub(time);
        if self.time_left < 0 {
            self.time_left = 0;
        }
        if self.subpart < 0 || (self.subpart as usize) >= subparts.len() {
            return;
        }
        let sp = &subparts[self.subpart as usize];
        let mut mv = Vec3::ZERO;

        if self.turning {
            let speed = self.velocity.magnitude();
            let t = if self.duration != 0 {
                (self.duration.saturating_sub(self.time_left) as f32) / (self.duration as f32)
            } else {
                1.0
            };
            let q = self.start_rot.slerp(self.end_rot, t);
            self.velocity = q.get_dir() * speed;
        }

        let dt_ms = time as f32;
        if (sp.flags & SUBPARTF_STILL) == 0 {
            mv = self.velocity * dt_ms * 0.001;
        }

        if let Some(ref mut v) = self.visual {
            if (self.flags & PTYPEF_TURN) != 0 {
                let d = mv.normalized();
                v.set_dir(d, 0.0);
            }
            if (sp.flags & SUBPARTF_ROTATE) != 0 {
                if sp.rot_speed.x != 0.0 {
                    let q = Quat::from_axis_angle(
                        Vec3::new(1.0, 0.0, 0.0),
                        dt_ms * sp.rot_speed.x * 0.001,
                    );
                    v.rot = v.rot * q;
                }
                if sp.rot_speed.y != 0.0 {
                    let q = Quat::from_axis_angle(
                        Vec3::new(0.0, 1.0, 0.0),
                        dt_ms * sp.rot_speed.y * 0.001,
                    );
                    v.rot = v.rot * q;
                }
                if sp.rot_speed.z != 0.0 {
                    let q = Quat::from_axis_angle(
                        Vec3::new(0.0, 0.0, 1.0),
                        dt_ms * sp.rot_speed.z * 0.001,
                    );
                    v.rot = v.rot * q;
                }
            }
            if !self.scale_change.is_null() {
                v.scale = self.scale_change * dt_ms * 0.001 + v.scale;
            }
            if self.transparency_change != 0.0 {
                let a = (dt_ms * self.transparency_change * 0.001 + v.transparency).clamp(0.0, 1.0);
                v.transparency = a;
            }
            v.pos = v.pos + mv;
            v.update_count = v.update_count.saturating_add(1);
        }

        self.velocity = self.velocity + self.velocity * self.speed_change * dt_ms * 0.001;
        if (sp.flags & SUBPARTF_GRAVITY) != 0 {
            self.velocity.y -= dt_ms * sp.gravity * 0.001;
        }
    }
}

/// Initialization parameters for `ParticleType::init` (mirrors `C_ParticleType::Init`).
#[derive(Debug, Clone)]
pub struct ParticleTypeInitParams {
    pub parent: Option<Rc<RefCell<ParticleFrame>>>,
    pub frame: Option<Rc<RefCell<ParticleFrame>>>,
    pub offset: Vec3,
    pub offset_spread: Vec3,
    pub burst: i32,
    pub rate: f32,
    pub rate_fall: f32,
    pub fall_delay: i32,
    pub repeats: i32,
    pub restart_delay: i32,
}

impl Default for ParticleTypeInitParams {
    fn default() -> Self {
        Self {
            parent: None,
            frame: None,
            offset: Vec3::ZERO,
            offset_spread: Vec3::ZERO,
            burst: 0,
            rate: 0.0,
            rate_fall: 0.0,
            fall_delay: 0,
            repeats: 0,
            restart_delay: 0,
        }
    }
}

/// Emitter part (`C_ParticleType`, `C_ParticleType.h` / `C_ParticleType.cpp`).
#[derive(Debug)]
pub struct ParticleType {
    pub subparts: Vec<ParticleSubpart>,
    pub frame: Option<Rc<RefCell<ParticleFrame>>>,
    pub parent: Option<Rc<RefCell<ParticleFrame>>>,
    pub particles: Vec<Particle>,
    pub blend: i32,
    pub offset: Vec3,
    pub offset_spread: Vec3,
    pub dir: Vec3,
    pub dir_spread: Vec3,
    pub speed: f32,
    pub speed_spread: f32,
    pub scale: Vec3,
    pub scale_spread: Vec3,
    pub transparency: f32,
    pub transparency_spread: f32,
    pub burst: i32,
    pub rate: f32,
    pub start_rate: f32,
    pub rate_fall: f32,
    pub interval: f32,
    pub fall_interval: f32,
    pub fall_delay: i32,
    pub run_time: i32,
    pub restart_delay: i32,
    pub wait: i32,
    pub repeats: i32,
    pub emit_time: i32,
    pub forever: bool,
    pub flags: i32,
}

impl Default for ParticleType {
    fn default() -> Self {
        Self::new()
    }
}

impl Clone for ParticleType {
    fn clone(&self) -> Self {
        if let Some(ref f) = self.frame {
            let mut fb = f.borrow_mut();
            fb.ref_count = fb.ref_count.saturating_add(1);
        }
        Self {
            subparts: self.subparts.clone(),
            frame: self.frame.clone(),
            parent: self.parent.clone(),
            particles: self.particles.clone(),
            blend: self.blend,
            offset: self.offset,
            offset_spread: self.offset_spread,
            dir: self.dir,
            dir_spread: self.dir_spread,
            speed: self.speed,
            speed_spread: self.speed_spread,
            scale: self.scale,
            scale_spread: self.scale_spread,
            transparency: self.transparency,
            transparency_spread: self.transparency_spread,
            burst: self.burst,
            rate: self.rate,
            start_rate: self.start_rate,
            rate_fall: self.rate_fall,
            interval: self.interval,
            fall_interval: self.fall_interval,
            fall_delay: self.fall_delay,
            run_time: self.run_time,
            restart_delay: self.restart_delay,
            wait: self.wait,
            repeats: self.repeats,
            emit_time: self.emit_time,
            forever: self.forever,
            flags: self.flags,
        }
    }
}

impl Drop for ParticleType {
    fn drop(&mut self) {
        self.subparts.clear();
        for p in &mut self.particles {
            p.reset();
        }
        self.particles.clear();
        if let Some(f) = self.frame.take() {
            let mut fb = f.borrow_mut();
            fb.ref_count = fb.ref_count.saturating_sub(1);
        }
    }
}

impl ParticleType {
    pub fn new() -> Self {
        Self {
            subparts: Vec::new(),
            frame: None,
            parent: None,
            particles: Vec::new(),
            blend: 0,
            offset: Vec3::ZERO,
            offset_spread: Vec3::ZERO,
            dir: Vec3::ZERO,
            dir_spread: Vec3::ZERO,
            speed: 0.0,
            speed_spread: 0.0,
            scale: Vec3::ONE,
            scale_spread: Vec3::ZERO,
            transparency: 1.0,
            transparency_spread: 0.0,
            burst: 0,
            rate: 0.0,
            start_rate: 0.0,
            rate_fall: 0.0,
            interval: 0.0,
            fall_interval: 0.0,
            fall_delay: 0,
            run_time: 0,
            restart_delay: 0,
            wait: 0,
            repeats: 0,
            emit_time: 0,
            forever: false,
            flags: 0,
        }
    }

    #[inline]
    pub fn is_local_dir(&self) -> bool {
        self.parent.is_some() && (self.flags & PTYPEF_LOCAL_DIR) != 0
    }

    #[inline]
    pub fn is_local_pos(&self) -> bool {
        self.parent.is_some() && (self.flags & PTYPEF_LOCAL_POS) != 0
    }

    #[inline]
    pub fn parent_matrix(&self) -> Option<Mat4> {
        self.parent.as_ref().map(|p| p.borrow().matrix)
    }

    /// `C_ParticleType::~C_ParticleType` (`Game.exe` RVA `0x4c0d0`).
    ///
    /// Deletes subparts from the back, returns particles to `pools.particle_pool`
    /// from the back, and releases the frame reference.
    pub fn destroy(&mut self, pools: &mut ParticlePools) {
        while self.subparts.pop().is_some() {}
        while let Some(mut p) = self.particles.pop() {
            p.reset();
            pools.particle_pool.push(p);
        }
        if let Some(f) = self.frame.take() {
            let mut fb = f.borrow_mut();
            fb.ref_count = fb.ref_count.saturating_sub(1);
        }
    }

    /// `C_ParticleType::Reset` (`Game.exe` RVA `0x4c200`).
    ///
    /// Returns subparts to `pools.particle_subparts` and particles to
    /// `pools.particle_pool`, releases frame, and restores default fields.
    pub fn reset(&mut self, pools: &mut ParticlePools) {
        for mut sp in self.subparts.drain(..) {
            sp.reset();
            pools.particle_subparts.push(sp);
        }
        for mut p in self.particles.drain(..) {
            p.reset();
            pools.particle_pool.push(p);
        }
        if let Some(f) = self.frame.take() {
            let mut fb = f.borrow_mut();
            fb.ref_count = fb.ref_count.saturating_sub(1);
        }
        self.scale = Vec3::ONE;
        self.flags = 0;
        self.burst = 0;
        self.rate = 0.0;
        self.rate_fall = 0.0;
        self.start_rate = 0.0;
        self.interval = 0.0;
        self.fall_delay = 0;
        self.fall_interval = 0.0;
        self.forever = false;
        self.emit_time = 0;
        self.wait = 0;
        self.repeats = 0;
        self.restart_delay = 0;
        self.speed = 0.0;
        self.speed_spread = 0.0;
        self.scale_spread = Vec3::ZERO;
    }

    /// `C_ParticleType::Init` (`Game.exe` RVA `0x4c3e0`).
    pub fn init(&mut self, params: ParticleTypeInitParams) {
        self.parent = params.parent;
        if let Some(ref f) = params.frame {
            let mut fb = f.borrow_mut();
            fb.ref_count = fb.ref_count.saturating_add(1);
        }
        let old_frame = std::mem::replace(&mut self.frame, params.frame);
        if let Some(old) = old_frame {
            let mut fb = old.borrow_mut();
            fb.ref_count = fb.ref_count.saturating_sub(1);
        }
        self.offset = params.offset;
        self.offset_spread = params.offset_spread;
        self.burst = params.burst;
        let rate = if params.rate.is_finite() {
            params.rate
        } else {
            0.0
        };
        let rate_fall = if params.rate_fall.is_finite() {
            params.rate_fall
        } else {
            0.0
        };
        self.rate = rate;
        self.start_rate = rate;
        self.rate_fall = rate_fall;
        self.interval = if rate != 0.0 {
            (1.0 / rate) * 1000.0
        } else {
            0.0
        };
        self.fall_interval = if rate_fall != 0.0 {
            (1.0 / rate_fall) * 1000.0
        } else {
            0.0
        };
        self.fall_delay = params.fall_delay;
        self.forever = params.repeats == -1;
        self.repeats = params.repeats;
        self.run_time = 0;
        self.restart_delay = params.restart_delay;
        self.wait = -1;
    }
}

/// Initialization parameters for `ParticleEmitter::init` (mirrors `C_ParticleEmitter::Init`).
#[derive(Debug, Clone, Default)]
pub struct ParticleEmitterInitParams {
    pub parent: Option<Rc<RefCell<ParticleFrame>>>,
    pub pos: Vec3,
    pub dir: Vec3,
    pub local_pos: bool,
    pub local_dir: bool,
    pub offset: Vec3,
    pub offset_spread: Vec3,
}

/// Active effect emitter (`C_ParticleEmitter`, `C_ParticleEmitter.h` / `C_ParticleEmitter.cpp`).
#[derive(Debug, Clone)]
pub struct ParticleEmitter {
    pub parent: Option<Rc<RefCell<ParticleFrame>>>,
    pub types: Vec<ParticleType>,
    pub id: u16,
    pub pos: Vec3,
    pub dir: Vec3,
    pub offset: Vec3,
    pub offset_spread: Vec3,
    pub emitting: bool,
    pub frozen: bool,
    pub local_pos: bool,
    pub local_dir: bool,
}

impl Default for ParticleEmitter {
    fn default() -> Self {
        Self::new()
    }
}

impl ParticleEmitter {
    pub fn new() -> Self {
        Self {
            parent: None,
            types: Vec::new(),
            id: 0,
            pos: Vec3::ZERO,
            dir: Vec3::ZERO,
            offset: Vec3::ZERO,
            offset_spread: Vec3::ZERO,
            emitting: true,
            frozen: false,
            local_pos: false,
            local_dir: false,
        }
    }

    /// `C_ParticleEmitter::~C_ParticleEmitter` (`Game.exe` RVA `0x48570`).
    pub fn destroy(&mut self, pools: &mut ParticlePools) {
        while let Some(mut t) = self.types.pop() {
            t.destroy(pools);
        }
    }

    /// `C_ParticleEmitter::Reset` (`Game.exe` RVA `0x48610`).
    pub fn reset(&mut self, pools: &mut ParticlePools) {
        for mut t in self.types.drain(..) {
            t.reset(pools);
            pools.particle_parts.push(t);
        }
        self.parent = None;
        self.emitting = true;
        self.frozen = false;
        self.local_pos = false;
        self.local_dir = false;
    }

    /// `C_ParticleEmitter::Init` (`Game.exe` RVA `0x48680`).
    pub fn init(&mut self, params: ParticleEmitterInitParams, pools: &mut ParticlePools) {
        let id = pools.next_emitor_id;
        pools.next_emitor_id = id.wrapping_add(1);
        self.init_with_id(params, id);
    }

    /// Live sessions allocate this sort group from their I3D driver.
    pub(crate) fn init_with_id(&mut self, params: ParticleEmitterInitParams, id: u16) {
        self.parent = params.parent;
        self.dir = params.dir;
        self.pos = params.pos;
        self.local_pos = params.local_pos;
        self.local_dir = params.local_dir;
        self.offset = params.offset;
        self.offset_spread = params.offset_spread;
        self.id = id;
    }

    /// `C_ParticleEmitter::CreateParticle` (`Game.exe` RVA `0x48710`).
    pub fn create_particle(
        &mut self,
        type_index: usize,
        time: i32,
        pools: &mut ParticlePools,
        rng: &mut impl RngSource,
    ) {
        if type_index >= self.types.len() {
            return;
        }
        let mut p = pools.particle_pool.pop().unwrap_or_default();
        let ptype = &mut self.types[type_index];

        let mut d = if (ptype.flags & PTYPEF_DIR) != 0 {
            self.dir
        } else {
            Vec3::ZERO
        };

        let parent_mat = self.parent.as_ref().map(|f| f.borrow().matrix);
        let at = if let (Some(ref m), true) = (&parent_mat, self.local_pos) {
            self.pos.transform_by_matrix(m) + self.offset.rotate_by_matrix(m)
        } else {
            self.offset + self.pos
        };

        if let (Some(ref m), true) = (&parent_mat, self.local_dir) {
            if !self.dir.is_null() {
                d = self.dir.rotate_by_matrix(m);
            }
        }

        if p.init(self.id, at, d, ptype, time, rng) {
            ptype.particles.push(p);
        } else {
            p.reset();
            pools.particle_pool.push(p);
        }
    }

    /// `C_ParticleEmitter::Tick` (`Game.exe` RVA `0x48960`).
    pub fn tick(&mut self, time: i32, pools: &mut ParticlePools, rng: &mut impl RngSource) -> bool {
        if self.frozen {
            return true;
        }
        if self.types.is_empty() {
            return false;
        }
        if time <= 0 {
            return self.types.iter().any(|t| {
                t.wait > 0
                    || t.rate > 0.0
                    || t.forever
                    || t.repeats > 1
                    || !t.particles.is_empty()
                    || (self.emitting && t.run_time == 0 && t.burst > 0)
            });
        }
        let mut alive = false;

        for i in 0..self.types.len() {
            let mut existing_end = self.types[i].particles.len();
            if self.emitting {
                if self.types[i].wait > 0 {
                    self.types[i].wait = self.types[i].wait.saturating_sub(time);
                }
                if self.types[i].run_time == 0 && self.types[i].burst > 0 {
                    let num_new = (self.types[i].burst as usize).min(MAX_PARTICLES_PER_TICK);
                    for _ in 0..num_new {
                        self.create_particle(i, 0, pools, rng);
                    }
                } else if self.types[i].rate > 0.0 && self.types[i].wait <= 0 {
                    self.types[i].emit_time = self.types[i].emit_time.saturating_add(time);
                    let elapsed = self.types[i].emit_time as f32;
                    let interval = self.types[i].interval;
                    if interval > 0.0 && interval.is_finite() && elapsed.is_finite() {
                        let raw = (elapsed / interval).max(0.0);
                        let num_new = (raw as usize).min(MAX_PARTICLES_PER_TICK);
                        if num_new > 0 {
                            self.types[i].emit_time =
                                (elapsed - (num_new as f32) * interval) as i32;
                            for j in 0..num_new {
                                self.create_particle(i, ((j as f32) * interval) as i32, pools, rng);
                            }
                        }
                    }
                }
            }

            let t = &mut self.types[i];
            let mut j: usize = 0;
            while j < existing_end {
                t.particles[j].tick(time, &t.subparts);
                if t.particles[j].time_left > 0 {
                    j += 1;
                    continue;
                }
                let next_subpart = t.particles[j].subpart.saturating_add(1);
                if t.subparts.is_empty()
                    || next_subpart < 0
                    || (next_subpart as usize) >= t.subparts.len()
                {
                    let mut p = t.particles.remove(j);
                    p.reset();
                    pools.particle_pool.push(p);
                    existing_end -= 1;
                } else {
                    let local_dir = t.is_local_dir();
                    let parent_mat = t.parent_matrix();
                    t.particles[j].set_phase(
                        next_subpart,
                        &t.subparts,
                        local_dir,
                        parent_mat.as_ref(),
                        rng,
                    );
                    j += 1;
                }
            }

            if t.wait <= 0 {
                t.run_time = t.run_time.saturating_add(time);
                if t.run_time > t.fall_delay && t.rate > 0.0 {
                    t.rate -= (time as f32) * t.rate_fall * 0.001;
                    if t.rate > 0.0 {
                        t.interval = (1.0 / t.rate) * 1000.0;
                    }
                }
                if t.rate > 0.0 {
                    alive = true;
                    continue;
                }
                if t.forever || t.repeats > 1 {
                    if t.repeats > 1 {
                        t.repeats -= 1;
                    }
                    t.rate = t.start_rate;
                    t.run_time = 0;
                    t.interval = if t.rate != 0.0 {
                        (1.0 / t.rate) * 1000.0
                    } else {
                        0.0
                    };
                    t.wait = t.restart_delay;
                    t.emit_time = 0;
                    alive = true;
                }
                if !t.particles.is_empty() {
                    alive = true;
                }
            } else {
                alive = true;
            }
        }

        alive
    }
}

// ============================================================================
// 7. C_cutscene_records (`game/mission/C_cutscene_records.cpp`: 0x1c25e0, 0x1c25f0)
// ============================================================================

pub const RECORDS_NO_KEY: i32 = -666;
pub const RECORDS_BLOCK_SIZE: usize = 0x1800;
pub const RECORDS_BLOCK_LIMIT: usize = 0xff0;
pub const RECORDS_BLOCK_HEADER: usize = 8;
pub const RECORDS_BLOCK_END: u32 = 0xeeee_eeee;

/// One 0x1800-byte cutscene record block (payload begins after the 8-byte header).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CutsceneRecordBlock {
    pub next: Option<usize>,
    pub payload: Vec<u8>,
}

/// Actor cutscene records (`C_cutscene_records`, `C_recorder.h` / `C_cutscene_records.cpp`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutsceneRecords {
    pub last_key_time: i32,
    pub first_block: Option<usize>,
    pub last_block: Option<usize>,
    pub blocks: Vec<CutsceneRecordBlock>,
    pub name: String,
    pub record_sizes: [usize; 4],
    pub ended: i32,
}

impl Default for CutsceneRecords {
    fn default() -> Self {
        Self::new()
    }
}

impl CutsceneRecords {
    pub fn new() -> Self {
        Self {
            last_key_time: RECORDS_NO_KEY,
            first_block: None,
            last_block: None,
            blocks: Vec::new(),
            name: String::new(),
            record_sizes: [8, 8, 8, 8],
            ended: 0,
        }
    }

    fn read_record_header(payload: &[u8], offset: usize) -> Option<(i32, i32)> {
        let end = offset.checked_add(8)?;
        if end > payload.len() {
            return None;
        }
        let time = i32::from_le_bytes([
            payload[offset],
            payload[offset + 1],
            payload[offset + 2],
            payload[offset + 3],
        ]);
        let rec_type = i32::from_le_bytes([
            payload[offset + 4],
            payload[offset + 5],
            payload[offset + 6],
            payload[offset + 7],
        ]);
        Some((time, rec_type))
    }

    fn stride_for_type(&self, rec_type: i32) -> Option<usize> {
        if !(0..4).contains(&rec_type) {
            return None;
        }
        let stride = self.record_sizes[rec_type as usize];
        if stride < 8 {
            return None;
        }
        Some(stride)
    }

    /// `C_cutscene_records::Reset` (`Game.exe` RVA `0x1c25e0`).
    ///
    /// Drops the blocks from walks without freeing their backing storage.
    pub fn reset(&mut self) {
        self.first_block = None;
    }

    /// `C_cutscene_records::GetRecordsSize` (`Game.exe` RVA `0x1c25f0`).
    ///
    /// Walks all record blocks up to and including `last_key_time` and returns
    /// the total payload byte length across blocks.
    pub fn get_records_size(&self) -> i32 {
        let mut block_idx = match self.first_block {
            Some(idx) if idx < self.blocks.len() => idx,
            _ => return 0,
        };
        let mut size: usize = 0;
        let mut offset: usize = 0;
        let mut steps: usize = 0;
        let mut block_hops: usize = 0;

        let (mut time, mut rec_type) =
            match Self::read_record_header(&self.blocks[block_idx].payload, offset) {
                Some(h) => h,
                None => return 0,
            };

        while time < self.last_key_time {
            steps += 1;
            if steps > MAX_CUTSCENE_STEPS {
                break;
            }
            let stride = match self.stride_for_type(rec_type) {
                Some(s) => s,
                None => break,
            };
            let next_offset = match offset.checked_add(stride) {
                Some(o) if o <= self.blocks[block_idx].payload.len() => o,
                _ => break,
            };
            offset = next_offset;

            let Some((next_time, next_type)) =
                Self::read_record_header(&self.blocks[block_idx].payload, offset)
            else {
                // Check if only a 4-byte RECORDS_BLOCK_END marker sits at `offset`.
                if offset
                    .checked_add(4)
                    .is_some_and(|e| e <= self.blocks[block_idx].payload.len())
                {
                    let marker = u32::from_le_bytes([
                        self.blocks[block_idx].payload[offset],
                        self.blocks[block_idx].payload[offset + 1],
                        self.blocks[block_idx].payload[offset + 2],
                        self.blocks[block_idx].payload[offset + 3],
                    ]);
                    if marker == RECORDS_BLOCK_END {
                        size = size.saturating_add(offset);
                        block_hops += 1;
                        if block_hops > MAX_CUTSCENE_BLOCKS {
                            return size.min(i32::MAX as usize) as i32;
                        }
                        match self.blocks[block_idx].next {
                            Some(nb) if nb < self.blocks.len() => {
                                block_idx = nb;
                                offset = 0;
                                match Self::read_record_header(
                                    &self.blocks[block_idx].payload,
                                    offset,
                                ) {
                                    Some((t, ty)) => {
                                        time = t;
                                        rec_type = ty;
                                        continue;
                                    }
                                    None => return size.min(i32::MAX as usize) as i32,
                                }
                            }
                            _ => return size.min(i32::MAX as usize) as i32,
                        }
                    }
                }
                break;
            };

            time = next_time;
            rec_type = next_type;

            if (time as u32) == RECORDS_BLOCK_END {
                size = size.saturating_add(offset);
                block_hops += 1;
                if block_hops > MAX_CUTSCENE_BLOCKS {
                    return size.min(i32::MAX as usize) as i32;
                }
                match self.blocks[block_idx].next {
                    Some(nb) if nb < self.blocks.len() => {
                        block_idx = nb;
                        offset = 0;
                        match Self::read_record_header(&self.blocks[block_idx].payload, offset) {
                            Some((t, ty)) => {
                                time = t;
                                rec_type = ty;
                            }
                            None => return size.min(i32::MAX as usize) as i32,
                        }
                    }
                    _ => return size.min(i32::MAX as usize) as i32,
                }
            }
        }

        if time == self.last_key_time {
            if let Some(stride) = self.stride_for_type(rec_type) {
                if let Some(next_offset) = offset.checked_add(stride) {
                    offset = next_offset;
                }
            }
        }

        size.saturating_add(offset).min(i32::MAX as usize) as i32
    }
}

// ============================================================================
// 8. Effects Table Chunks (`game/mission/C_effects.h`: 0x4b820, 0x4b8e0, 0x4be70, 0x4be90)
// ============================================================================

pub const CT_EFFECT: u16 = 0x64;
pub const CT_EFFECT_PART: u16 = 0x65;
pub const CT_EFFECT_SUBPART: u16 = 0x66;
pub const CT_EFFECT_NAME: u16 = 0x67;
pub const CT_EFFECT_MODEL: u16 = 0x68;
pub const CT_EFFECT_FRAME: u16 = 0x69;
pub const CT_EFFECT_PARAMS: u16 = 0x6a;

pub const EFFECT_ITEM_EFFECT: i32 = 1;
pub const EFFECT_ITEM_PART: i32 = 2;
pub const EFFECT_ITEM_SUBPART: i32 = 3;

const CHUNK_HEADER_SIZE: usize = 6;

/// Safe chunk stream reader modeling `C_chunk` (`C_chunk.h`).
#[derive(Debug, Clone)]
pub struct ChunkReader<'a> {
    reader: BinaryReader<'a>,
    stack: Vec<usize>,
}

impl<'a> ChunkReader<'a> {
    /// Opens a slice as the root chunk frame.
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            reader: BinaryReader::new(data),
            stack: vec![data.len()],
        }
    }

    /// Remaining bytes in the current chunk (`C_chunk::Size`).
    pub fn size(&self) -> usize {
        match self.stack.last() {
            Some(&end) => end.saturating_sub(self.reader.position()),
            None => 0,
        }
    }

    /// Enters the next child chunk (`C_chunk::RAscend`), returning its type tag.
    pub fn r_ascend(&mut self) -> Option<u16> {
        if self.stack.len() >= MAX_CHUNK_DEPTH || self.size() < CHUNK_HEADER_SIZE {
            return None;
        }
        let parent_end = *self.stack.last()?;
        let start = self.reader.position();
        let chunk_type = self.reader.read_u16_le()?;
        let raw_size = self.reader.read_i32_le()?;
        if raw_size < CHUNK_HEADER_SIZE as i32 {
            return None;
        }
        let end = start.checked_add(raw_size as usize)?;
        if end > parent_end {
            return None;
        }
        self.stack.push(end);
        Some(chunk_type)
    }

    /// Leaves the current chunk, seeking to its end (`C_chunk::Descend`).
    pub fn descend(&mut self) -> bool {
        if self.stack.len() <= 1 {
            return false;
        }
        if let Some(end) = self.stack.pop() {
            self.reader.seek(end)
        } else {
            false
        }
    }

    fn read_bytes_bounded(&mut self, len: usize) -> Option<&'a [u8]> {
        if len > self.size() {
            return None;
        }
        self.reader.read_slice(len)
    }

    pub fn read_f32(&mut self) -> Option<f32> {
        let b = self.read_bytes_bounded(4)?;
        let v = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        if v.is_finite() {
            Some(v)
        } else {
            None
        }
    }

    pub fn read_i32(&mut self) -> Option<i32> {
        let b = self.read_bytes_bounded(4)?;
        Some(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn read_vec3(&mut self) -> Option<Vec3> {
        let x = self.read_f32()?;
        let y = self.read_f32()?;
        let z = self.read_f32()?;
        Some(Vec3::new(x, y, z))
    }

    /// Reads up to 999 bytes of the current chunk as a NUL-terminated UTF-8 string
    /// and descends (`C_chunk::ReadString`).
    pub fn read_string(&mut self) -> Option<String> {
        let avail = self.size().min(999);
        let raw = self.read_bytes_bounded(avail)?;
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        let s = String::from_utf8_lossy(&raw[..end]).into_owned();
        self.descend();
        Some(s)
    }
}

/// Common base for effects, parts, and subparts (`C_effect_item`, `C_effects.h`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectItem {
    pub item_type: i32,
    pub name: String,
}

impl Default for EffectItem {
    fn default() -> Self {
        Self::new()
    }
}

impl EffectItem {
    /// `C_effect_item::C_effect_item` (`Game.exe` RVA `0x4be70`).
    pub fn new() -> Self {
        Self {
            item_type: 0,
            name: String::new(),
        }
    }
}

/// Effect subpart (`C_effect_subpart`, `C_effects.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct EffectSubpart {
    pub base: EffectItem,
    pub dir: Vec3,
    pub dir_spread: Vec3,
    pub rot_speed: Vec3,
    pub duration: i32,
    pub duration_range: i32,
    pub scale: Vec3,
    pub scale_range: Vec3,
    pub transparency: f32,
    pub transparency_range: f32,
    pub speed_change: f32,
    pub speed_change_range: f32,
    pub flags: i32,
    pub gravity: f32,
}

impl Default for EffectSubpart {
    fn default() -> Self {
        Self::new()
    }
}

impl EffectSubpart {
    pub fn new() -> Self {
        let mut base = EffectItem::new();
        base.item_type = EFFECT_ITEM_SUBPART;
        Self {
            base,
            dir: Vec3::new(0.0, 1.0, 0.0),
            dir_spread: Vec3::ZERO,
            rot_speed: Vec3::ZERO,
            duration: 1000,
            duration_range: 0,
            scale: Vec3::ONE,
            scale_range: Vec3::ZERO,
            transparency: 1.0,
            transparency_range: 0.0,
            speed_change: 0.0,
            speed_change_range: 0.0,
            flags: 1,
            gravity: 9.8,
        }
    }

    /// `C_effect_subpart::Load` (inlined in `C_effect_part::Load`).
    pub fn load(&mut self, chunk: &mut ChunkReader<'_>) -> bool {
        let mut staged = self.clone();
        let mut iters = 0usize;
        while chunk.size() > 0 {
            iters += 1;
            if iters > MAX_EFFECT_CHUNKS {
                return false;
            }
            let Some(tag) = chunk.r_ascend() else {
                return false;
            };
            match tag {
                CT_EFFECT_NAME => {
                    let Some(name) = chunk.read_string() else {
                        return false;
                    };
                    staged.base.name = name;
                }
                0x6b => {
                    let Some(g) = chunk.read_f32() else {
                        chunk.descend();
                        return false;
                    };
                    staged.gravity = g;
                    chunk.descend();
                }
                0x6c => {
                    let (Some(sc), Some(sr)) = (chunk.read_vec3(), chunk.read_vec3()) else {
                        chunk.descend();
                        return false;
                    };
                    staged.scale = sc;
                    staged.scale_range = sr;
                    chunk.descend();
                }
                _ => {
                    // CT_EFFECT_PARAMS (0x6a) and default branch
                    let (
                        Some(dir),
                        Some(dir_spread),
                        Some(rot_speed),
                        Some(duration),
                        Some(duration_range),
                        Some(scale_x),
                        Some(scale_range_x),
                        Some(transparency),
                        Some(transparency_range),
                        Some(speed_change),
                        Some(speed_change_range),
                        Some(flags),
                    ) = (
                        chunk.read_vec3(),
                        chunk.read_vec3(),
                        chunk.read_vec3(),
                        chunk.read_i32(),
                        chunk.read_i32(),
                        chunk.read_f32(),
                        chunk.read_f32(),
                        chunk.read_f32(),
                        chunk.read_f32(),
                        chunk.read_f32(),
                        chunk.read_f32(),
                        chunk.read_i32(),
                    )
                    else {
                        chunk.descend();
                        return false;
                    };
                    staged.dir = dir;
                    staged.dir_spread = dir_spread;
                    staged.rot_speed = rot_speed;
                    staged.duration = duration;
                    staged.duration_range = duration_range;
                    staged.scale.x = scale_x;
                    staged.scale_range.x = scale_range_x;
                    staged.transparency = transparency;
                    staged.transparency_range = transparency_range;
                    staged.speed_change = speed_change;
                    staged.speed_change_range = speed_change_range;
                    staged.flags = flags;
                    chunk.descend();
                }
            }
        }
        *self = staged;
        true
    }

    /// `C_effect_subpart::scalar deleting destructor` (`Game.exe` RVA `0x4be90`).
    ///
    /// Tears down the base `C_effect_item` state and returns `true` when bit 0
    /// of `delete_flags` requests freeing the heap allocation.
    pub fn scalar_deleting_destroy(&mut self, delete_flags: u32) -> bool {
        self.base.name.clear();
        self.base.item_type = 0;
        (delete_flags & 1) != 0
    }
}

/// Effect part (`C_effect_part`, `C_effects.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct EffectPart {
    pub base: EffectItem,
    pub subparts: Vec<EffectSubpart>,
    pub frame: String,
    pub offset: Vec3,
    pub offset_spread: Vec3,
    pub dir: Vec3,
    pub dir_spread: Vec3,
    pub speed: f32,
    pub speed_spread: f32,
    pub scale: Vec3,
    pub scale_spread: Vec3,
    pub transparency: f32,
    pub transparency_spread: f32,
    pub rate: f32,
    pub burst: i32,
    pub rate_fall: f32,
    pub fall_delay: f32,
    pub repeats: f32,
    pub restart_delay: f32,
    pub blend: i32,
    pub variant: f32,
    pub flags: i32,
}

impl Default for EffectPart {
    fn default() -> Self {
        Self::new()
    }
}

impl EffectPart {
    /// `C_effect_part::C_effect_part` (`Game.exe` RVA `0x4b820`).
    pub fn new() -> Self {
        let mut base = EffectItem::new();
        base.item_type = EFFECT_ITEM_PART;
        Self {
            base,
            subparts: Vec::new(),
            frame: String::new(),
            offset: Vec3::ZERO,
            offset_spread: Vec3::ZERO,
            dir: Vec3::ZERO,
            dir_spread: Vec3::ZERO,
            speed: 1.0,
            speed_spread: 0.0,
            scale: Vec3::ONE,
            scale_spread: Vec3::ZERO,
            transparency: 1.0,
            transparency_spread: 0.0,
            rate: 0.0,
            burst: 0,
            rate_fall: 0.0,
            fall_delay: 0.0,
            repeats: 0.0,
            restart_delay: 0.0,
            blend: 0,
            variant: 0.0,
            flags: 0,
        }
    }

    /// `C_effect_part::Load` (`Game.exe` RVA `0x4b8e0`).
    ///
    /// Parses all child chunks of a `CT_EFFECT_PART` block into this part,
    /// validating finite floats, chunk bounds, and subpart caps.
    pub fn load(&mut self, chunk: &mut ChunkReader<'_>) -> bool {
        let mut staged = self.clone();
        let mut iters = 0usize;
        while chunk.size() > 0 {
            iters += 1;
            if iters > MAX_EFFECT_CHUNKS {
                return false;
            }
            let Some(tag) = chunk.r_ascend() else {
                return false;
            };
            match tag {
                CT_EFFECT_SUBPART => {
                    if staged.subparts.len() >= MAX_EFFECT_SUBPARTS {
                        chunk.descend();
                        return false;
                    }
                    let mut subpart = EffectSubpart::new();
                    let ok = subpart.load(chunk);
                    chunk.descend();
                    if !ok {
                        return false;
                    }
                    staged.subparts.push(subpart);
                }
                CT_EFFECT_NAME => {
                    let Some(name) = chunk.read_string() else {
                        return false;
                    };
                    staged.base.name = name;
                }
                CT_EFFECT_FRAME => {
                    let Some(frame) = chunk.read_string() else {
                        return false;
                    };
                    staged.frame = frame;
                }
                0x6b => {
                    let (Some(dir), Some(dir_spread)) = (chunk.read_vec3(), chunk.read_vec3())
                    else {
                        chunk.descend();
                        return false;
                    };
                    staged.dir = dir;
                    staged.dir_spread = dir_spread;
                    chunk.descend();
                }
                0x6c => {
                    let (Some(scale), Some(scale_spread)) = (chunk.read_vec3(), chunk.read_vec3())
                    else {
                        chunk.descend();
                        return false;
                    };
                    staged.scale = scale;
                    staged.scale_spread = scale_spread;
                    chunk.descend();
                }
                0x6d => {
                    let Some(burst) = chunk.read_i32() else {
                        chunk.descend();
                        return false;
                    };
                    staged.burst = burst;
                    chunk.descend();
                }
                _ => {
                    // CT_EFFECT_PARAMS (0x6a) and default branch
                    let (
                        Some(offset),
                        Some(offset_spread),
                        Some(speed),
                        Some(speed_spread),
                        Some(scale_x),
                        Some(scale_spread_x),
                        Some(transparency),
                        Some(transparency_spread),
                        Some(rate),
                        Some(rate_fall),
                        Some(fall_delay),
                        Some(repeats),
                        Some(restart_delay),
                        Some(blend),
                        Some(variant),
                        Some(flags),
                    ) = (
                        chunk.read_vec3(),
                        chunk.read_vec3(),
                        chunk.read_f32(),
                        chunk.read_f32(),
                        chunk.read_f32(),
                        chunk.read_f32(),
                        chunk.read_f32(),
                        chunk.read_f32(),
                        chunk.read_f32(),
                        chunk.read_f32(),
                        chunk.read_f32(),
                        chunk.read_f32(),
                        chunk.read_f32(),
                        chunk.read_i32(),
                        chunk.read_f32(),
                        chunk.read_i32(),
                    )
                    else {
                        chunk.descend();
                        return false;
                    };
                    staged.offset = offset;
                    staged.offset_spread = offset_spread;
                    staged.speed = speed;
                    staged.speed_spread = speed_spread;
                    staged.scale.x = scale_x;
                    staged.scale_spread.x = scale_spread_x;
                    staged.transparency = transparency;
                    staged.transparency_spread = transparency_spread;
                    staged.rate = rate;
                    staged.rate_fall = rate_fall;
                    staged.fall_delay = fall_delay;
                    staged.repeats = repeats;
                    staged.restart_delay = restart_delay;
                    staged.blend = blend;
                    staged.variant = variant;
                    staged.flags = flags;
                    chunk.descend();
                }
            }
        }
        *self = staged;
        true
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    struct ConstRng(f32);
    impl RngSource for ConstRng {
        fn next_unit(&mut self) -> f32 {
            self.0
        }
    }

    fn make_chunk(tag: u16, payload: &[u8]) -> Vec<u8> {
        let total = (CHUNK_HEADER_SIZE + payload.len()) as i32;
        let mut out = Vec::with_capacity(CHUNK_HEADER_SIZE + payload.len());
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&total.to_le_bytes());
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn test_gm_component_base_after_move_and_find_at() {
        let mut root = GmComponent::new(1, COMPF_VISIBLE | COMPF_ENABLED, 10.0, 20.0, 400.0, 300.0);
        root.kind = GmComponentKind::Window {
            title_height_scaled: 40.0,
        };

        let child_a = GmComponent::new(
            2,
            COMPF_VISIBLE | COMPF_ENABLED | COMPF_ACTIVATABLE,
            5.0,
            10.0,
            100.0,
            50.0,
        );
        // Overlapping sibling placed after child_a: reverse iteration hits child_b first.
        let mut child_b = GmComponent::new(
            3,
            COMPF_VISIBLE | COMPF_ENABLED | COMPF_ACTIVATABLE,
            20.0,
            15.0,
            100.0,
            50.0,
        );
        let grand_disabled = GmComponent::new(
            4,
            COMPF_VISIBLE | COMPF_ACTIVATABLE, // disabled
            0.0,
            0.0,
            50.0,
            50.0,
        );
        let grand_active = GmComponent::new(
            5,
            COMPF_VISIBLE | COMPF_ENABLED | COMPF_ACTIVATABLE,
            10.0,
            10.0,
            20.0,
            20.0,
        );
        child_b.children.push(grand_disabled);
        child_b.children.push(grand_active);
        root.children.push(child_a);
        root.children.push(child_b);

        root.base_after_move(0x4000_0000);
        // Window client origin is (10, 20 + 40) = (10, 60)
        assert_eq!((root.children[0].x, root.children[0].y), (15.0, 70.0));
        assert_eq!((root.children[1].x, root.children[1].y), (30.0, 75.0));
        assert_eq!(
            (
                root.children[1].children[1].x,
                root.children[1].children[1].y
            ),
            (40.0, 85.0)
        );
        assert_eq!(
            root.children[1].children[1].last_after_move_flags,
            0x4000_0000
        );

        // Deepest child wins inside grand_active (40..60, 85..105)
        assert_eq!(root.find_component_at(45.0, 90.0).map(|c| c.id), Some(5));
        // Overlap between child_a and child_b outside grand_active -> last sibling child_b wins
        assert_eq!(root.find_component_at(35.0, 80.0).map(|c| c.id), Some(3));
        // Only inside child_a
        assert_eq!(root.find_component_at(16.0, 72.0).map(|c| c.id), Some(2));
        // Outside all activatable children (root is not activatable)
        assert_eq!(root.find_component_at(350.0, 250.0), None);
        // Non-finite coordinates rejected safely
        assert_eq!(root.find_component_at(f32::NAN, 80.0), None);
    }

    #[test]
    fn test_best_time_and_champ_circuit_profile_and_best_times() {
        let bt_default = BestTime::new();
        assert_eq!(bt_default.name_str(), "mafia test driver");
        assert_eq!(bt_default.time, 100);
        assert_eq!(bt_default.name_index, 0);

        let shared_circuit = Rc::new(RefCell::new(RaceCircuit::new("autodrom")));
        let mut cc = ChampCircuit::new(Some(Rc::clone(&shared_circuit)), 0);
        assert_eq!(cc.lock_state, ER_LOCK_LOCKED);
        assert_eq!(cc.laps, 3);

        cc.set_lock_state(ER_LOCK_OPEN);
        assert_eq!(shared_circuit.borrow().lock_state, ER_LOCK_OPEN);

        cc.set_final_pos(0, 2);
        cc.set_final_pos(1, 1);
        cc.set_final_pos(2, 3);
        cc.set_final_pos(99, 7); // out of bounds safely ignored

        let mut buf = Vec::new();
        assert!(cc.save_profile(&mut buf, 2));
        assert_eq!(buf.len(), 4 + 3 * 4);

        let shared_circuit_2 = Rc::new(RefCell::new(RaceCircuit::new("autodrom2")));
        let mut cc2 = ChampCircuit::new(Some(Rc::clone(&shared_circuit_2)), 0);
        let mut reader = BinaryReader::new(&buf);
        assert!(cc2.load_profile(&mut reader, 2));
        assert_eq!(cc2.lock_state, ER_LOCK_OPEN);
        assert_eq!(shared_circuit_2.borrow().lock_state, ER_LOCK_OPEN);
        assert_eq!(&cc2.final_positions[..3], &[2, 1, 3]);

        // Truncated profile fails without mutating
        let mut short_reader = BinaryReader::new(&buf[..8]);
        let mut cc_bad = ChampCircuit::new(None, 0);
        assert!(!cc_bad.load_profile(&mut short_reader, 2));
        assert_eq!(cc_bad.lock_state, ER_LOCK_LOCKED);

        // SaveBestTimes & LoadBestTimes preserve exact wire order (name, name_index, time)
        cc.best_times
            .push(BestTime::from_driver("Tommy", 54_321, 7));
        cc.best_times
            .push(BestTime::from_driver("Paulie", 61_000, 3));
        let mut bt_buf = Vec::new();
        assert!(cc.save_best_times(&mut bt_buf));
        assert_eq!(bt_buf.len(), 4 + 2 * BEST_TIME_RECORD_BYTES);

        let mut bt_reader = BinaryReader::new(&bt_buf);
        assert!(cc2.load_best_times(&mut bt_reader));
        assert_eq!(cc2.best_times.len(), 2);
        assert_eq!(cc2.best_times[0].name_str(), "Tommy");
        assert_eq!(cc2.best_times[0].name_index, 7);
        assert_eq!(cc2.best_times[0].time, 54_321);
        assert_eq!(cc2.best_times[1].name_str(), "Paulie");
        assert_eq!(cc2.best_times[1].name_index, 3);
        assert_eq!(cc2.best_times[1].time, 61_000);

        // Bogus oversized count rejected before allocation
        let bogus = (MAX_BEST_TIMES as u32 + 10).to_le_bytes();
        let mut bogus_reader = BinaryReader::new(&bogus);
        assert!(!cc2.load_best_times(&mut bogus_reader));

        cc2.destroy();
        assert!(cc2.best_times.is_empty());
    }

    #[test]
    fn test_champ_circuit_final_positions_set() {
        let mut cc = ChampCircuit::new(None, 0);
        let mut opponents = [
            RaceOpponent {
                id: 1,
                dead: false,
                finished: true,
            },
            RaceOpponent {
                id: 99,
                dead: true,
                finished: false,
            },
            RaceOpponent {
                id: 0,
                dead: false,
                finished: false,
            },
        ];
        let mut human = RaceOpponent {
            id: 2,
            dead: false,
            finished: true,
        };

        cc.final_positions_set(&mut opponents, &mut human);
        assert!(cc.final_positions_set);
        // Max alive id was human=2 -> next place starts at 3.
        // opp[0]: finished, alive -> 1
        // opp[1]: unfinished -> assigned 3, but dead -> final_positions[1] = 0
        // opp[2]: unfinished -> assigned 4, alive -> final_positions[2] = 4
        // human: alive -> final_positions[3] = 2
        assert!(opponents[1].finished);
        assert_eq!(opponents[1].id, 3);
        assert!(opponents[2].finished);
        assert_eq!(opponents[2].id, 4);
        assert_eq!(&cc.final_positions[..4], &[1, 0, 4, 2]);
    }

    #[test]
    fn test_championship_lifecycle_standings_and_serialization() {
        let mut champ = Championship::new(9001);
        assert_eq!(champ.name_id, 9001);
        assert_eq!(champ.lock_state, ER_LOCK_LOCKED);
        assert_eq!(champ.difficulty, RACING_DIFFICULTY_EASY);

        champ.opponent_count = 2;
        champ.set_opponents(&[10, 20, 30], &[100, 200, 300]);
        assert_eq!(champ.opponents.len(), 2);
        assert_eq!(
            champ.opponents[1],
            ChampOpponent {
                car_id: 20,
                name_index: 200
            }
        );

        let mut c0 = ChampCircuit::new(None, 0);
        c0.set_lock_state(ER_LOCK_PASSED);
        c0.set_final_pos(0, 1);
        c0.set_final_pos(1, 2);
        c0.set_final_pos(2, 3);
        c0.best_times
            .push(BestTime::from_driver("RacerA", 42_000, 1));
        let c1 = ChampCircuit::new(None, 0); // stays locked
        champ.add_circuit(c0);
        champ.add_circuit(c1);
        champ.lock_state = ER_LOCK_OPEN;

        champ.results[0] = ChampResult {
            opponent_id: Some(77),
            points: 30,
        };
        champ.results[1] = ChampResult {
            opponent_id: Some(88),
            points: 18,
        };
        assert_eq!(champ.get_results(77), 30);
        assert_eq!(champ.get_results(88), 18);
        assert_eq!(champ.get_results(99), 0);
        assert_eq!(champ.get_championship_pos(77), 1);
        assert_eq!(champ.get_championship_pos(88), 2);
        assert_eq!(champ.get_championship_pos(99), 0);

        let mut prof = Vec::new();
        assert!(champ.save_profile(&mut prof));

        let mut champ2 = Championship::new(9001);
        champ2.opponent_count = 2;
        champ2.add_circuit(ChampCircuit::new(None, 0));
        champ2.add_circuit(ChampCircuit::new(None, 0));
        let mut pr = BinaryReader::new(&prof);
        assert!(champ2.load_profile(&mut pr));
        assert_eq!(champ2.lock_state, ER_LOCK_OPEN);
        assert_eq!(champ2.circuits[0].lock_state, ER_LOCK_PASSED);
        assert_eq!(&champ2.circuits[0].final_positions[..3], &[1, 2, 3]);
        assert_eq!(champ2.circuits[1].lock_state, ER_LOCK_LOCKED);

        let mut times_buf = Vec::new();
        assert!(champ.save_best_times(&mut times_buf));
        let mut tr = BinaryReader::new(&times_buf);
        assert!(champ2.load_best_times(&mut tr));
        assert_eq!(champ2.circuits[0].best_times.len(), 1);
        assert_eq!(champ2.circuits[0].best_times[0].name_str(), "RacerA");
        assert!(champ2.circuits[1].best_times.is_empty());

        champ2.destroy();
        assert!(champ2.circuits.is_empty());
        assert!(champ2.opponents.is_empty());
    }

    #[test]
    fn test_unknown_15dc_constructor_and_keep_flag() {
        let mut rng = MsvcRng::new(42);
        let mut tbl = Unknown15dc::new(&mut rng);
        assert_eq!(tbl.count, UNKNOWN_15DC_USED);
        assert_eq!(tbl.unknown_1504, 0);
        assert_eq!(tbl.unknown_1514, 0);
        for i in 0..UNKNOWN_15DC_USED as usize {
            assert_eq!(tbl.entries[i].pos, tbl.entries[i].prev_pos);
            assert!(tbl.entries[i].pos.y >= UNKNOWN_34_PLACE_Y);
            assert_eq!(tbl.entries[i].pull, Vec3::new(0.0, UNKNOWN_34_PULL_Y, 0.0));
        }
        // Entry 18 untouched
        assert_eq!(tbl.entries[18].pos, Vec3::ZERO);

        // Flagged entry survives re-init
        let saved_pos = Vec3::new(11.0, 22.0, 33.0);
        tbl.entries[0].flags = UNKNOWN_34_FLAG_KEEP;
        tbl.entries[0].pos = saved_pos;
        tbl.init(&mut ConstRng(0.5));
        assert_eq!(tbl.entries[0].pos, saved_pos);
        assert_eq!(tbl.entries[1].pos, Vec3::new(0.5, 5.5, 0.5));
    }

    #[test]
    fn test_particle_system_full_lifecycle() {
        let mut pools = ParticlePools::default();
        let mut rng = ConstRng(0.5); // next_signed() == 0.0 for deterministic math

        let parent = Rc::new(RefCell::new(ParticleFrame::new(10)));
        let frame = Rc::new(RefCell::new(ParticleFrame::new(20)));
        frame.borrow_mut().has_animated_material = true;

        let mut ptype = ParticleType::new();
        ptype.init(ParticleTypeInitParams {
            parent: Some(Rc::clone(&parent)),
            frame: Some(Rc::clone(&frame)),
            offset: Vec3::new(1.0, 2.0, 3.0),
            offset_spread: Vec3::ZERO,
            burst: 2,
            rate: 10.0,
            rate_fall: 5.0,
            fall_delay: 100,
            repeats: 2,
            restart_delay: 50,
        });
        assert_eq!(frame.borrow().ref_count, 2);
        assert!((ptype.interval - 100.0).abs() < 1e-3);
        assert!((ptype.fall_interval - 200.0).abs() < 1e-3);
        assert_eq!(ptype.wait, -1);

        ptype.dir = Vec3::new(0.0, 0.0, 1.0);
        ptype.speed = 10.0;
        ptype.flags = PTYPEF_BILLBOARD | PTYPEF_DIR | PTYPEF_TURN;
        ptype.blend = 1;

        let mut sp0 = ParticleSubpart::new();
        sp0.duration = 500;
        sp0.scale = Vec3::new(2.0, 2.0, 2.0);
        sp0.transparency = 0.5;
        sp0.flags = SUBPARTF_GRAVITY | SUBPARTF_ROTATE;
        sp0.rot_speed = Vec3::new(1.0, 0.0, 0.0);
        sp0.gravity = 9.8;

        let mut sp1 = ParticleSubpart::new();
        sp1.duration = 500;
        sp1.dir = Vec3::new(1.0, 0.0, 0.0);
        sp1.scale = Vec3::new(3.0, 3.0, 3.0);
        sp1.transparency = 0.0;
        sp1.flags = SUBPARTF_OFF;

        ptype.subparts.push(sp0);
        ptype.subparts.push(sp1);

        let mut emitter = ParticleEmitter::new();
        emitter.init(
            ParticleEmitterInitParams {
                parent: Some(Rc::clone(&parent)),
                pos: Vec3::new(10.0, 0.0, 0.0),
                dir: Vec3::new(0.0, 0.0, 1.0),
                local_pos: false,
                local_dir: false,
                offset: Vec3::ZERO,
                offset_spread: Vec3::ZERO,
            },
            &mut pools,
        );
        assert_eq!(emitter.id, 0);
        assert_eq!(pools.next_emitor_id, 1);
        emitter.types.push(ptype);

        // First tick spawns burst of 2 particles at time=0
        assert!(emitter.tick(100, &mut pools, &mut rng));
        assert_eq!(emitter.types[0].particles.len(), 2);
        let v0 = emitter.types[0].particles[0].visual.as_ref().unwrap();
        assert_eq!(v0.name, "MaraJe");
        assert_eq!(v0.pos, Vec3::new(11.0, 2.0, 3.0));
        assert!(v0.billboard);
        assert!(v0.mesh_detached && v0.material_detached && v0.anim_current_frame == 0);
        assert_eq!(v0.part_flags, (1 << 1) | PARTF_UNKNOWN_100);

        // Second tick advances the 2 burst particles by 500ms -> transitions them to phase 1
        emitter.emitting = false;
        assert!(emitter.tick(500, &mut pools, &mut rng));
        assert_eq!(emitter.types[0].particles[0].subpart, 1);
        assert!(emitter.types[0].particles[0].turning);
        assert!(!emitter.types[0].particles[0].visual.as_ref().unwrap().on);

        // Third tick finishes phase 1 -> particles recycled to particle_pool
        emitter.tick(600, &mut pools, &mut rng);
        assert!(emitter.types[0].particles.is_empty());
        assert_eq!(pools.particle_pool.len(), 2);

        // Reset returns part to particle_parts and subparts to particle_subparts
        emitter.reset(&mut pools);
        assert!(emitter.types.is_empty());
        assert_eq!(pools.particle_parts.len(), 1);
        assert_eq!(pools.particle_subparts.len(), 2);
        assert_eq!(frame.borrow().ref_count, 1);

        // Destroy emitter with active part & particle
        let mut p2 = ParticleType::new();
        p2.subparts.push(ParticleSubpart::new());
        p2.particles.push(Particle::new());
        emitter.types.push(p2);
        emitter.destroy(&mut pools);
        assert!(emitter.types.is_empty());
        assert_eq!(pools.particle_pool.len(), 3);
    }

    #[test]
    fn test_cutscene_records_reset_and_get_records_size() {
        let mut recs = CutsceneRecords::new();
        recs.record_sizes = [8, 16, 24, 12];
        recs.last_key_time = 300;

        // Block 0: rec(time=100, type=1, 16B) + rec(time=200, type=2, 24B) + END sentinel
        let mut b0 = Vec::new();
        b0.extend_from_slice(&100i32.to_le_bytes());
        b0.extend_from_slice(&1i32.to_le_bytes());
        b0.extend_from_slice(&[0u8; 8]);
        b0.extend_from_slice(&200i32.to_le_bytes());
        b0.extend_from_slice(&2i32.to_le_bytes());
        b0.extend_from_slice(&[0u8; 16]);
        b0.extend_from_slice(&RECORDS_BLOCK_END.to_le_bytes());
        b0.extend_from_slice(&0i32.to_le_bytes());

        // Block 1: rec(time=300, type=3, 12B)
        let mut b1 = Vec::new();
        b1.extend_from_slice(&300i32.to_le_bytes());
        b1.extend_from_slice(&3i32.to_le_bytes());
        b1.extend_from_slice(&[0u8; 4]);

        recs.blocks.push(CutsceneRecordBlock {
            next: Some(1),
            payload: b0,
        });
        recs.blocks.push(CutsceneRecordBlock {
            next: None,
            payload: b1,
        });
        recs.first_block = Some(0);
        recs.last_block = Some(1);

        // 16 + 24 (block 0) + 12 (block 1 including last_key_time record) = 52
        assert_eq!(recs.get_records_size(), 52);

        recs.reset();
        assert_eq!(recs.first_block, None);
        assert_eq!(recs.get_records_size(), 0);
        // Backing blocks stay allocated
        assert_eq!(recs.blocks.len(), 2);
    }

    #[test]
    fn test_effect_item_part_and_subpart_load_and_dtor() {
        let item = EffectItem::new();
        assert_eq!(item.item_type, 0);
        assert!(item.name.is_empty());

        // Build subpart chunks
        let mut sp_params = Vec::new();
        for f in [
            0.0f32, 1.0, 0.0, // dir
            0.1, 0.2, 0.3, // dir_spread
            0.5, 0.0, 0.0, // rot_speed
        ] {
            sp_params.extend_from_slice(&f.to_le_bytes());
        }
        sp_params.extend_from_slice(&2500i32.to_le_bytes()); // duration
        sp_params.extend_from_slice(&250i32.to_le_bytes()); // duration_range
        for f in [
            1.5f32, // scale.x
            0.25,   // scale_range.x
            0.8,    // transparency
            0.1,    // transparency_range
            -0.2,   // speed_change
            0.05,   // speed_change_range
        ] {
            sp_params.extend_from_slice(&f.to_le_bytes());
        }
        sp_params.extend_from_slice(&SUBPARTF_GRAVITY.to_le_bytes());

        let mut sp_body = Vec::new();
        sp_body.extend_from_slice(&make_chunk(CT_EFFECT_NAME, b"smoke_phase\0"));
        sp_body.extend_from_slice(&make_chunk(CT_EFFECT_PARAMS, &sp_params));
        sp_body.extend_from_slice(&make_chunk(0x6b, &4.5f32.to_le_bytes()));
        let mut sp_scale = Vec::new();
        for f in [2.0f32, 2.5, 3.0, 0.1, 0.2, 0.3] {
            sp_scale.extend_from_slice(&f.to_le_bytes());
        }
        sp_body.extend_from_slice(&make_chunk(0x6c, &sp_scale));

        // Build part params chunk
        let mut part_params = Vec::new();
        for f in [
            1.0f32, 2.0, 3.0, // offset
            0.1, 0.2, 0.3,   // offset_spread
            5.0,   // speed
            1.0,   // speed_spread
            0.5,   // scale.x
            0.1,   // scale_spread.x
            0.9,   // transparency
            0.05,  // transparency_spread
            12.0,  // rate
            2.0,   // rate_fall
            100.0, // fall_delay
            3.0,   // repeats
            50.0,  // restart_delay
        ] {
            part_params.extend_from_slice(&f.to_le_bytes());
        }
        part_params.extend_from_slice(&2i32.to_le_bytes()); // blend
        part_params.extend_from_slice(&1.0f32.to_le_bytes()); // variant
        part_params.extend_from_slice(&PTYPEF_BILLBOARD.to_le_bytes()); // flags

        let mut part_body = Vec::new();
        part_body.extend_from_slice(&make_chunk(CT_EFFECT_NAME, b"exhaust\0"));
        part_body.extend_from_slice(&make_chunk(CT_EFFECT_FRAME, b"smoke01\0"));
        part_body.extend_from_slice(&make_chunk(CT_EFFECT_PARAMS, &part_params));
        part_body.extend_from_slice(&make_chunk(0x6d, &4i32.to_le_bytes()));
        part_body.extend_from_slice(&make_chunk(CT_EFFECT_SUBPART, &sp_body));

        let mut part = EffectPart::new();
        assert_eq!(part.base.item_type, EFFECT_ITEM_PART);
        assert_eq!(part.speed, 1.0);
        assert_eq!(part.scale, Vec3::ONE);
        assert_eq!(part.transparency, 1.0);

        let mut chunk = ChunkReader::new(&part_body);
        assert!(part.load(&mut chunk));
        assert_eq!(part.base.name, "exhaust");
        assert_eq!(part.frame, "smoke01");
        assert_eq!(part.burst, 4);
        assert_eq!(part.blend, 2);
        assert_eq!(part.flags, PTYPEF_BILLBOARD);
        assert_eq!(part.subparts.len(), 1);
        assert_eq!(part.subparts[0].base.name, "smoke_phase");
        assert_eq!(part.subparts[0].duration, 2500);
        assert_eq!(part.subparts[0].gravity, 4.5);
        assert_eq!(part.subparts[0].scale, Vec3::new(2.0, 2.5, 3.0));

        assert!(!part.subparts[0].scalar_deleting_destroy(0));
        assert!(part.subparts[0].base.name.is_empty());
        assert_eq!(part.subparts[0].base.item_type, 0);
        assert!(part.subparts[0].scalar_deleting_destroy(1));

        // Non-finite float in chunk rejected cleanly
        let bad_gravity = make_chunk(
            CT_EFFECT_SUBPART,
            &make_chunk(0x6b, &f32::NAN.to_le_bytes()),
        );
        let mut bad_part = EffectPart::new();
        let mut bad_chunk = ChunkReader::new(&bad_gravity);
        assert!(!bad_part.load(&mut bad_chunk));
    }

    #[test]
    fn test_particle_rate_emission_fall_repeat_and_edge_cases() {
        let mut pools = ParticlePools::default();
        let mut rng = ConstRng(0.5);

        // Empty emitter returns false unless frozen
        let mut emitter = ParticleEmitter::new();
        assert!(!emitter.tick(16, &mut pools, &mut rng));
        emitter.frozen = true;
        assert!(emitter.tick(16, &mut pools, &mut rng));
        emitter.frozen = false;

        // Particle::init fails safely when part has no subparts and recycles to pool
        let empty_type = ParticleType::new();
        let mut p = Particle::new();
        assert!(!p.init(1, Vec3::ZERO, Vec3::ONE, &empty_type, 0, &mut rng));
        assert_eq!(p.time_left, i32::MAX);
        p.destroy();
        assert!(p.visual.is_none());

        // Rate-driven emission, fall_delay, rate_fall, and repeat restart
        let mut pt = ParticleType::new();
        pt.init(ParticleTypeInitParams {
            parent: None,
            frame: None,
            offset: Vec3::ZERO,
            offset_spread: Vec3::ZERO,
            burst: 0,
            rate: 10.0,      // interval = 100ms
            rate_fall: 20.0, // drops to 0 in 500ms after fall_delay
            fall_delay: 50,
            repeats: 2,
            restart_delay: 200,
        });
        let mut sp = ParticleSubpart::new();
        sp.duration = 50;
        pt.subparts.push(sp);
        emitter.types.push(pt);

        // Tick 250ms: emits 2 particles (at 0ms and 100ms lived), run_time=250 > 50,
        // rate = 10 - 250*20*0.001 = 5.0 -> alive
        assert!(emitter.tick(250, &mut pools, &mut rng));
        assert_eq!(emitter.types[0].particles.len(), 2);
        assert!((emitter.types[0].rate - 5.0).abs() < 1e-3);

        // Tick 300ms: rate drops <= 0, repeats decrements 2 -> 1, restarts with wait=200
        assert!(emitter.tick(300, &mut pools, &mut rng));
        assert_eq!(emitter.types[0].repeats, 1);
        assert_eq!(emitter.types[0].wait, 200);
        assert!((emitter.types[0].rate - 10.0).abs() < 1e-3);
    }

    #[test]
    fn test_cutscene_records_cycle_guard_and_effect_part_vector_chunks() {
        // Self-looping block cannot hang GetRecordsSize
        let mut recs = CutsceneRecords::new();
        recs.record_sizes = [8, 8, 8, 8];
        recs.last_key_time = 10_000;
        let mut loop_payload = Vec::new();
        loop_payload.extend_from_slice(&0i32.to_le_bytes());
        loop_payload.extend_from_slice(&0i32.to_le_bytes());
        loop_payload.extend_from_slice(&RECORDS_BLOCK_END.to_le_bytes());
        loop_payload.extend_from_slice(&0i32.to_le_bytes());
        recs.blocks.push(CutsceneRecordBlock {
            next: Some(0),
            payload: loop_payload,
        });
        recs.first_block = Some(0);
        assert!(recs.get_records_size() > 0);

        // EffectPart chunks 0x6b (dir + dir_spread) and 0x6c (scale + scale_spread)
        let mut dir_bytes = Vec::new();
        for f in [0.0f32, 0.0, 1.0, 0.2, 0.3, 0.4] {
            dir_bytes.extend_from_slice(&f.to_le_bytes());
        }
        let mut scale_bytes = Vec::new();
        for f in [3.0f32, 4.0, 5.0, 0.5, 0.6, 0.7] {
            scale_bytes.extend_from_slice(&f.to_le_bytes());
        }
        let mut payload = Vec::new();
        payload.extend_from_slice(&make_chunk(0x6b, &dir_bytes));
        payload.extend_from_slice(&make_chunk(0x6c, &scale_bytes));

        let mut part = EffectPart::new();
        let mut cr = ChunkReader::new(&payload);
        assert!(part.load(&mut cr));
        assert_eq!(part.dir, Vec3::new(0.0, 0.0, 1.0));
        assert_eq!(part.dir_spread, Vec3::new(0.2, 0.3, 0.4));
        assert_eq!(part.scale, Vec3::new(3.0, 4.0, 5.0));
        assert_eq!(part.scale_spread, Vec3::new(0.5, 0.6, 0.7));
    }

    #[test]
    fn test_mat4_row_bounds_and_from_dir_orthonormal() {
        let mut mat = Mat4::IDENTITY;
        assert_eq!(mat.row(4), Vec3::ZERO);
        assert_eq!(mat.row(usize::MAX), Vec3::ZERO);
        mat.set_row(4, Vec3::new(9.0, 8.0, 7.0));
        mat.set_row(usize::MAX, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(mat, Mat4::IDENTITY);

        for raw_dir in [
            Vec3::new(3.0, 4.0, 0.0),
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::new(10.0, -20.0, 30.0),
            Vec3::new(0.0, 7.0, 0.0),
        ] {
            let m = Mat4::from_dir(raw_dir);
            let r0 = m.row(0);
            let r1 = m.row(1);
            let r2 = m.row(2);
            assert!(
                (r0.magnitude() - 1.0).abs() < 1e-4,
                "r0 len for {raw_dir:?}"
            );
            assert!(
                (r1.magnitude() - 1.0).abs() < 1e-4,
                "r1 len for {raw_dir:?}"
            );
            assert!(
                (r2.magnitude() - 1.0).abs() < 1e-4,
                "r2 len for {raw_dir:?}"
            );
            assert!(r0.dot(r1).abs() < 1e-4);
            assert!(r0.dot(r2).abs() < 1e-4);
            assert!(r1.dot(r2).abs() < 1e-4);
        }
    }

    #[test]
    fn test_atomic_loads_leave_state_unchanged_on_failure() {
        // 1. Championship::load_profile atomic across circuits & shared RaceCircuit
        let rc0 = Rc::new(RefCell::new(RaceCircuit::new("circuit0")));
        let rc1 = Rc::new(RefCell::new(RaceCircuit::new("circuit1")));
        let mut champ = Championship::new(1);
        champ.opponent_count = 1; // 2 positions per passed/open circuit
        champ.lock_state = ER_LOCK_LOCKED;
        champ.add_circuit(ChampCircuit::new(Some(Rc::clone(&rc0)), 0));
        champ.add_circuit(ChampCircuit::new(Some(Rc::clone(&rc1)), 0));

        // Valid champ lock + valid circuit 0 (PASSED + 2 positions), truncated circuit 1
        let mut bad_prof = Vec::new();
        bad_prof.extend_from_slice(&ER_LOCK_OPEN.to_le_bytes());
        bad_prof.extend_from_slice(&ER_LOCK_PASSED.to_le_bytes());
        bad_prof.extend_from_slice(&1u32.to_le_bytes());
        bad_prof.extend_from_slice(&2u32.to_le_bytes());
        bad_prof.extend_from_slice(&ER_LOCK_PASSED.to_le_bytes());
        // missing circuit 1 positions!
        let mut br = BinaryReader::new(&bad_prof);
        assert!(!champ.load_profile(&mut br));
        assert_eq!(champ.lock_state, ER_LOCK_LOCKED);
        assert_eq!(champ.circuits[0].lock_state, ER_LOCK_LOCKED);
        assert_eq!(champ.circuits[0].final_positions[0], 0);
        assert_eq!(rc0.borrow().lock_state, ER_LOCK_LOCKED);
        assert_eq!(rc1.borrow().lock_state, ER_LOCK_LOCKED);

        // 2. Championship::load_best_times atomic across circuits
        let mut bad_times = Vec::new();
        bad_times.extend_from_slice(&1u32.to_le_bytes()); // circuit 0: 1 valid record
        bad_times.extend_from_slice(&[b'A'; BEST_TIME_NAME_LEN]);
        bad_times.extend_from_slice(&10u32.to_le_bytes());
        bad_times.extend_from_slice(&5000u32.to_le_bytes());
        bad_times.extend_from_slice(&5u32.to_le_bytes()); // circuit 1: 5 records but 0 bytes
        let mut br2 = BinaryReader::new(&bad_times);
        assert!(!champ.load_best_times(&mut br2));
        assert!(champ.circuits[0].best_times.is_empty());
        assert!(champ.circuits[1].best_times.is_empty());

        // 3. EffectSubpart::load atomic on mid-stream failure
        let mut sub = EffectSubpart::new();
        sub.base.name = String::from("orig_sub");
        sub.gravity = 4.2;
        let mut bad_sub_data = Vec::new();
        bad_sub_data.extend_from_slice(&make_chunk(CT_EFFECT_NAME, b"changed\0"));
        bad_sub_data.extend_from_slice(&make_chunk(0x6b, &f32::NAN.to_le_bytes()));
        let mut cr_sub = ChunkReader::new(&bad_sub_data);
        assert!(!sub.load(&mut cr_sub));
        assert_eq!(sub.base.name, "orig_sub");
        assert!((sub.gravity - 4.2).abs() < 1e-6);

        // 4. EffectPart::load atomic on mid-stream failure
        let mut part = EffectPart::new();
        part.base.name = String::from("orig_part");
        part.frame = String::from("orig_frame");
        let mut bad_part_data = Vec::new();
        bad_part_data.extend_from_slice(&make_chunk(CT_EFFECT_NAME, b"new_part\0"));
        bad_part_data.extend_from_slice(&make_chunk(CT_EFFECT_FRAME, b"new_frame\0"));
        bad_part_data.extend_from_slice(&make_chunk(
            CT_EFFECT_SUBPART,
            &make_chunk(CT_EFFECT_NAME, b"ok_sub\0"),
        ));
        bad_part_data.extend_from_slice(&make_chunk(
            CT_EFFECT_SUBPART,
            &make_chunk(0x6b, &f32::INFINITY.to_le_bytes()),
        ));
        let mut cr_part = ChunkReader::new(&bad_part_data);
        assert!(!part.load(&mut cr_part));
        assert_eq!(part.base.name, "orig_part");
        assert_eq!(part.frame, "orig_frame");
        assert!(part.subparts.is_empty());
    }

    #[test]
    fn test_particle_type_refcount_consistency_and_emitter_tick_guards() {
        // 1. ParticleType::init re-init & Clone keep ParticleFrame::ref_count consistent
        let f1 = Rc::new(RefCell::new(ParticleFrame::new(1)));
        let f2 = Rc::new(RefCell::new(ParticleFrame::new(2)));
        assert_eq!(f1.borrow().ref_count, 1);
        assert_eq!(f2.borrow().ref_count, 1);

        {
            let mut pt = ParticleType::new();
            pt.init(ParticleTypeInitParams {
                frame: Some(Rc::clone(&f1)),
                ..ParticleTypeInitParams::default()
            });
            assert_eq!(f1.borrow().ref_count, 2);

            // Re-init with same frame: no drift, no RefCell double-borrow
            pt.init(ParticleTypeInitParams {
                frame: Some(Rc::clone(&f1)),
                ..ParticleTypeInitParams::default()
            });
            assert_eq!(f1.borrow().ref_count, 2);

            // Clone increments ref_count, drop decrements it
            {
                let pt_clone = pt.clone();
                assert_eq!(f1.borrow().ref_count, 3);
                drop(pt_clone);
            }
            assert_eq!(f1.borrow().ref_count, 2);

            // Re-init with different frame releases f1 and acquires f2
            pt.init(ParticleTypeInitParams {
                frame: Some(Rc::clone(&f2)),
                ..ParticleTypeInitParams::default()
            });
            assert_eq!(f1.borrow().ref_count, 1);
            assert_eq!(f2.borrow().ref_count, 2);
        }
        assert_eq!(f1.borrow().ref_count, 1);
        assert_eq!(f2.borrow().ref_count, 1);

        // 2. ParticleEmitter::tick guards negative/zero time
        let mut pools = ParticlePools::default();
        let mut rng = ConstRng(0.5);
        let mut emitter = ParticleEmitter::new();
        let mut pt = ParticleType::new();
        pt.init(ParticleTypeInitParams {
            rate: 10.0,
            ..ParticleTypeInitParams::default()
        });
        pt.wait = 100;
        let mut sp = ParticleSubpart::new();
        sp.duration = 500;
        pt.subparts.push(sp);
        let mut existing = Particle::new();
        existing.time_left = 200;
        pt.particles.push(existing);
        emitter.types.push(pt);

        assert!(emitter.tick(-50, &mut pools, &mut rng));
        assert_eq!(emitter.types[0].wait, 100);
        assert_eq!(emitter.types[0].run_time, 0);
        assert_eq!(emitter.types[0].particles[0].time_left, 200);
        assert!(emitter.tick(0, &mut pools, &mut rng));
        assert_eq!(emitter.types[0].particles[0].time_left, 200);

        // 3. Prune dead particles even when subparts.is_empty() AND failed spawns don't skip ticks
        let mut em2 = ParticleEmitter::new();
        let mut pt2 = ParticleType::new();
        pt2.init(ParticleTypeInitParams {
            burst: 5, // all 5 spawns will fail because subparts is empty
            ..ParticleTypeInitParams::default()
        });
        let mut dead_p = Particle::new();
        dead_p.subpart = -1; // next_subpart = 0 would previously fail > max_subpart(0)
        dead_p.time_left = 10;
        let mut live_p = Particle::new();
        live_p.subpart = 0;
        live_p.time_left = 100;
        pt2.particles.push(dead_p);
        pt2.particles.push(live_p);
        em2.types.push(pt2);

        em2.tick(20, &mut pools, &mut rng);
        // dead_p must be pruned despite subparts.is_empty() and 5 failed burst spawns,
        // and live_p must have been ticked (100 -> 80) instead of skipped!
        assert_eq!(em2.types[0].particles.len(), 1);
        assert_eq!(em2.types[0].particles[0].time_left, 80);
    }
}
