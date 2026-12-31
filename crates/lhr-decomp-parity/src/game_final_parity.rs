#![forbid(unsafe_code)]
//! Final 15 Game.exe (<50%) Non-STL mafia-re Functions - ported from mafia-re.
//!
//! Covers:
//! - `0xd3a0`   `C_airplane::GetEnginesPosLocal`
//! - `0x167a0`  `C_dyn_object::LineVsBox`
//! - `0x496e0`  `C_effects::CreateParticle(C_effect*, ...)`
//! - `0x4a3a0`  `C_effects::CreateSParticle`
//! - `0x5ade0`  `C_PhThing::MoveWheel`
//! - `0xab910`  `C_traffic_car::ActivateElems`
//! - `0xaf6a0`  `C_traffic_car::FindLastCrossing`
//! - `0xb3ea0`  `C_traffic_car::LockCrossing`
//! - `0xdc170`  `C_Vehicle::UpdateStrips`
//! - `0xfd6c0`  `ai_path::GetSpecNodeA`
//! - `0xfeb80`  `ai_path::GetSpecNodeB`
//! - `0xffdd0`  `ai_path::GetSpecNodeC`
//! - `0x123370` `DotProduct` (`GAME 0x523370`)
//! - `0x124750` `ai_action_manager::DestroyAction`
//! - `0x162780` `C_Break_plain_glass::CutMesh`
//! - `0x203880` `G_IndicatorsClass::OutText`

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};
use std::ops::{Add, Mul, Neg, Sub};

// ---------------------------------------------------------------------------
// Shared Math & Constants
// ---------------------------------------------------------------------------

pub const MRG_ZERO: f32 = 1e-8;
pub const UP: Vec3 = Vec3 {
    x: 0.0,
    y: 1.0,
    z: 0.0,
};
pub const DOWN: Vec3 = Vec3 {
    x: 0.0,
    y: -1.0,
    z: 0.0,
};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s)
    }

    pub fn magnitude(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    pub fn normalized(self) -> Self {
        let len = self.magnitude();
        if len.is_finite() && len > MRG_ZERO {
            Self::new(self.x / len, self.y / len)
        } else {
            self
        }
    }

    /// 2D line intersection matching `S_vector2::Intersection(p0, d0, p1, d1)`.
    pub fn line_intersection(p0: Self, d0: Self, p1: Self, d1: Self) -> Option<Self> {
        let denom = d0.x * d1.y - d0.y * d1.x;
        if !denom.is_finite() || denom.abs() <= MRG_ZERO {
            return None;
        }
        let diff = p1.sub(p0);
        let t = (diff.x * d1.y - diff.y * d1.x) / denom;
        if !t.is_finite() {
            return None;
        }
        let out = p0.add(d0.scale(t));
        if out.is_finite() {
            Some(out)
        } else {
            None
        }
    }
}

impl Add for Vec2 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for Vec2 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

/// Signed angle from `a` to `b` in `[-PI, PI]` (`AngleTo2` in `C_actor.cpp`).
pub fn angle_to_2(a: Vec2, b: Vec2) -> f32 {
    if !a.is_finite() || !b.is_finite() {
        return 0.0;
    }
    let aa = a.y.atan2(a.x);
    let ab = b.y.atan2(b.x);
    let mut angle = ab - aa;
    if angle < -PI {
        angle += PI * 2.0;
    }
    if angle > PI {
        angle -= PI * 2.0;
    }
    if angle.is_finite() {
        angle
    } else {
        0.0
    }
}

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

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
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
        self.dot(self)
    }

    pub fn magnitude(self) -> f32 {
        self.square().sqrt()
    }

    pub fn normalized(self) -> Self {
        let sq = self.square();
        if !sq.is_finite() {
            return Self::ZERO;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return self;
        }
        if sq < MRG_ZERO {
            if self.x != 0.0 {
                return Self::new(if self.x < 0.0 { -1.0 } else { 1.0 }, self.y, self.z);
            } else if self.z != 0.0 {
                return Self::new(self.x, self.y, if self.z < 0.0 { -1.0 } else { 1.0 });
            } else {
                return Self::new(self.x, if self.y < 0.0 { -1.0 } else { 1.0 }, self.z);
            }
        }
        let inv = 1.0 / sq.sqrt();
        Self::new(self.x * inv, self.y * inv, self.z * inv)
    }

    pub fn angle_to(self, rhs: Self) -> f32 {
        if !self.is_finite() || !rhs.is_finite() {
            return 0.0;
        }
        let denom = (self.square() * rhs.square()).sqrt();
        if !denom.is_finite() || denom <= MRG_ZERO {
            return 0.0;
        }
        let cos_a = (self.dot(rhs) / denom).clamp(-1.0, 1.0);
        cos_a.acos()
    }

    /// Row-vector transform `self * m` (matching LS3DF `S_vector::operator*(S_matrix)`).
    pub fn transform(self, m: &Mat4) -> Self {
        Self::new(
            self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0] + m.m[3][0],
            self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1] + m.m[3][1],
            self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2] + m.m[3][2],
        )
    }

    /// Row-vector linear rotation `self * upper3x3(m)` (matching `S_vector::RotateByMatrix`).
    pub fn rotate_by_matrix(self, m: &Mat4) -> Self {
        Self::new(
            self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0],
            self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1],
            self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2],
        )
    }

    pub fn distance_to_plane(self, plane: Plane) -> f32 {
        self.dot(plane.normal) + plane.d
    }
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl Neg for Vec3 {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4 {
    pub m: [[f32; 4]; 4],
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::identity()
    }
}

impl Mat4 {
    pub const fn identity() -> Self {
        Self {
            m: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    pub fn is_finite(&self) -> bool {
        self.m.iter().all(|row| row.iter().all(|v| v.is_finite()))
    }

    pub fn row(&self, r: usize) -> Vec3 {
        if r >= 4 {
            return Vec3::ZERO;
        }
        Vec3::new(self.m[r][0], self.m[r][1], self.m[r][2])
    }

    pub fn set_row(&mut self, r: usize, v: Vec3) {
        if r < 4 {
            self.m[r][0] = v.x;
            self.m[r][1] = v.y;
            self.m[r][2] = v.z;
        }
    }

    pub fn mul(&self, rhs: &Self) -> Self {
        let mut out = [[0.0_f32; 4]; 4];
        for (i, out_row) in out.iter_mut().enumerate() {
            for (j, cell) in out_row.iter_mut().enumerate() {
                *cell = self.m[i][0] * rhs.m[0][j]
                    + self.m[i][1] * rhs.m[1][j]
                    + self.m[i][2] * rhs.m[2][j]
                    + self.m[i][3] * rhs.m[3][j];
            }
        }
        Self { m: out }
    }

    /// Affine/general 4x4 matrix inversion with singularity guard.
    pub fn inverse(&self) -> Option<Self> {
        if !self.is_finite() {
            return None;
        }
        let mut aug = [[0.0_f64; 8]; 4];
        for (i, aug_row) in aug.iter_mut().enumerate() {
            for j in 0..4 {
                aug_row[j] = f64::from(self.m[i][j]);
                aug_row[j + 4] = if i == j { 1.0 } else { 0.0 };
            }
        }
        for col in 0..4 {
            let mut pivot_row = col;
            let mut max_val = aug[col][col].abs();
            for (row, r_slice) in aug.iter().enumerate().skip(col + 1) {
                let val = r_slice[col].abs();
                if val > max_val {
                    max_val = val;
                    pivot_row = row;
                }
            }
            if !max_val.is_finite() || max_val < 1e-12 {
                return None;
            }
            if pivot_row != col {
                aug.swap(col, pivot_row);
            }
            let pivot = aug[col][col];
            for entry in &mut aug[col] {
                *entry /= pivot;
            }
            let pivot_copy = aug[col];
            for (row, r_slice) in aug.iter_mut().enumerate() {
                if row == col {
                    continue;
                }
                let factor = r_slice[col];
                if factor != 0.0 {
                    for (dst, src) in r_slice.iter_mut().zip(pivot_copy.iter()) {
                        *dst -= factor * *src;
                    }
                }
            }
        }
        let mut out = [[0.0_f32; 4]; 4];
        for (out_row, aug_row) in out.iter_mut().zip(aug.iter()) {
            for (dst, &src) in out_row.iter_mut().zip(aug_row[4..8].iter()) {
                let v = src as f32;
                if !v.is_finite() {
                    return None;
                }
                *dst = v;
            }
        }
        Some(Self { m: out })
    }

    pub fn from_basis(dir_x: Vec3, dir_y: Vec3, dir_z: Vec3, pos: Vec3) -> Self {
        Self {
            m: [
                [dir_x.x, dir_x.y, dir_x.z, 0.0],
                [dir_y.x, dir_y.y, dir_y.z, 0.0],
                [dir_z.x, dir_z.y, dir_z.z, 0.0],
                [pos.x, pos.y, pos.z, 1.0],
            ],
        }
    }
}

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

impl Quat {
    pub fn from_axis_angle(axis: Vec3, angle: f32) -> Self {
        if !axis.is_finite() || !angle.is_finite() {
            return Self::default();
        }
        let half = angle * 0.5;
        let (sin_h, cos_h) = half.sin_cos();
        let n = axis.normalized();
        Self {
            s: cos_h,
            v: n.scale(sin_h),
        }
    }

    pub fn to_rotation_matrix(self) -> Mat4 {
        let x = self.v.x;
        let y = self.v.y;
        let z = self.v.z;
        let w = self.s;
        let xx = x * x;
        let yy = y * y;
        let zz = z * z;
        let xy = x * y;
        let xz = x * z;
        let yz = y * z;
        let wx = w * x;
        let wy = w * y;
        let wz = w * z;
        Mat4 {
            m: [
                [1.0 - 2.0 * (yy + zz), 2.0 * (xy + wz), 2.0 * (xz - wy), 0.0],
                [2.0 * (xy - wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz + wx), 0.0],
                [2.0 * (xz + wy), 2.0 * (yz - wx), 1.0 - 2.0 * (xx + yy), 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }
}

impl Mul for Quat {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        Self {
            s: self.s * rhs.s - self.v.dot(rhs.v),
            v: rhs
                .v
                .scale(self.s)
                .add(self.v.scale(rhs.s))
                .add(self.v.cross(rhs.v)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Plane {
    pub normal: Vec3,
    pub d: f32,
}

impl Plane {
    pub const fn new(normal: Vec3, d: f32) -> Self {
        Self { normal, d }
    }

    pub fn is_finite(self) -> bool {
        self.normal.is_finite() && self.d.is_finite()
    }

    /// Matching `S_plane::operator*(const S_matrix &m)` in `I3d_math.h`.
    pub fn transform(self, m: &Mat4) -> Self {
        let n = self.normal.rotate_by_matrix(m);
        let p = self.normal.neg().scale(self.d).transform(m);
        Self::new(n, -p.dot(n))
    }

    /// Matching `S_plane::IntersectionLine` in `I3d_math.cpp`.
    pub fn intersection_line(self, other: Self) -> Option<(Vec3, Vec3)> {
        if !self.is_finite() || !other.is_finite() {
            return None;
        }
        let mut xdir = self.normal.cross(other.normal);
        let dir2 = Vec3::new(xdir.x * xdir.x, xdir.y * xdir.y, xdir.z * xdir.z);
        let (invdet, mut xpt) = if dir2.z > dir2.y && dir2.z > dir2.x && dir2.z > MRG_ZERO {
            (
                1.0 / xdir.z,
                Vec3::new(
                    self.normal.y * other.d - other.normal.y * self.d,
                    other.normal.x * self.d - self.normal.x * other.d,
                    0.0,
                ),
            )
        } else if dir2.y > dir2.x && dir2.y > MRG_ZERO {
            (
                1.0 / xdir.y,
                Vec3::new(
                    other.normal.z * self.d - self.normal.z * other.d,
                    0.0,
                    self.normal.x * other.d - other.normal.x * self.d,
                ),
            )
        } else if dir2.x > MRG_ZERO {
            (
                1.0 / xdir.x,
                Vec3::new(
                    0.0,
                    self.normal.z * other.d - other.normal.z * self.d,
                    other.normal.y * self.d - self.normal.y * other.d,
                ),
            )
        } else {
            return None;
        };
        xpt = xpt.scale(invdet);
        let len = (dir2.x + dir2.y + dir2.z).sqrt();
        if !len.is_finite() || len <= MRG_ZERO {
            return None;
        }
        xdir = xdir.scale(1.0 / len);
        if xpt.is_finite() && xdir.is_finite() {
            Some((xpt, xdir))
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------------------
// 1. C_airplane::GetEnginesPosLocal (RVA 0xd3a0 / VA 0x0040d3a0)
// ---------------------------------------------------------------------------

/// Local-space engine and nose positions returned by `C_airplane::GetEnginesPosLocal`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AirplaneEnginePositionsLocal {
    pub engine_left: Vec3,
    pub engine_right: Vec3,
    pub nose: Vec3,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Airplane;

impl Airplane {
    pub const fn new() -> Self {
        Self
    }

    /// Faithful port of `C_airplane::GetEnginesPosLocal` (`game/vehicles/C_airplane.cpp`).
    ///
    /// Computes the local-space left engine, right engine, and nose coordinates
    /// relative to the airplane's canonical frame (`side = +X`, `up = +Y`, `dir = +Z`).
    pub fn get_engines_pos_local(&self) -> AirplaneEnginePositionsLocal {
        let side = Vec3::new(1.0, 0.0, 0.0);
        let up = Vec3::new(0.0, 1.0, 0.0);
        let dir = Vec3::new(0.0, 0.0, 1.0);
        let p0 = Vec3::ZERO;
        let p1 = Vec3::ZERO;
        let p2 = Vec3::ZERO;
        let engine_left = p0.add(side.neg().scale(2.9)).add(dir.scale(4.0));
        let engine_right = p1.add(side.scale(2.9)).add(dir.scale(4.0));
        let nose = p2.add(up.scale(0.7)).add(dir.scale(7.5));
        AirplaneEnginePositionsLocal {
            engine_left,
            engine_right,
            nose,
        }
    }
}

// ---------------------------------------------------------------------------
// 2. C_dyn_object::LineVsBox (RVA 0x167a0 / VA 0x004167a0)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineVsBoxResult {
    pub hit: bool,
    pub hit_pos: Vec3,
    pub normal: Vec3,
}

#[derive(Debug, Clone)]
pub struct DynObjectBox {
    pub is_cylinder: bool,
    pub world_matrix: Mat4,
    pub scale: Vec3,
    pub corners: [Vec3; 8],
}

impl Default for DynObjectBox {
    fn default() -> Self {
        Self::new()
    }
}

impl DynObjectBox {
    pub fn new() -> Self {
        let mut corners = [Vec3::ZERO; 8];
        corners[0] = Vec3::new(-0.5, -0.5, -0.5);
        corners[6] = Vec3::new(0.5, 0.5, 0.5);
        Self {
            is_cylinder: false,
            world_matrix: Mat4::identity(),
            scale: Vec3::new(1.0, 1.0, 1.0),
            corners,
        }
    }

    /// Faithful port of `C_dyn_object::LineVsBox` (`game/actors/C_dyn_object.cpp`).
    ///
    /// Tests where the segment `from -> to` first enters the oriented box through
    /// one of its four side faces (`-Z`, `+X`, `+Z`, `-X`). Returns `hit = false`
    /// with `hit_pos = to` for cylinders, invalid/non-finite inputs, or misses.
    pub fn line_vs_box(&self, from: Vec3, to: Vec3) -> LineVsBoxResult {
        if !self.is_cylinder
            && from.is_finite()
            && to.is_finite()
            && self.world_matrix.is_finite()
            && self.scale.is_finite()
            && self.scale.x.abs() > MRG_ZERO
            && self.scale.y.abs() > MRG_ZERO
            && self.scale.z.abs() > MRG_ZERO
            && self.corners[0].is_finite()
            && self.corners[6].is_finite()
        {
            let m = &self.world_matrix;
            let n0 = m.row(2).neg().scale(1.0 / self.scale.z);
            let n1 = m.row(0).scale(1.0 / self.scale.x);
            let n = [n0, n1, n0.neg(), n1.neg()];
            let n4 = m.row(1).scale(1.0 / self.scale.y);
            let n5 = n4.neg();
            let pmin = self.corners[0].transform(m);
            let pmax = self.corners[6].transform(m);
            let d = [
                -n[0].dot(pmin),
                -n[1].dot(pmax),
                -n[2].dot(pmax),
                -n[3].dot(pmin),
                -n4.dot(pmax),
                -n5.dot(pmin),
            ];
            let dir = to.sub(from);
            for i in 0..4 {
                let nrm = n[i];
                if nrm.angle_to(dir) > FRAC_PI_2 {
                    let denom = dir.dot(nrm);
                    if !denom.is_finite() || denom.abs() <= MRG_ZERO {
                        continue;
                    }
                    let t = -((nrm.x * from.x + d[i] + nrm.y * from.y + nrm.z * from.z) / denom);
                    if !t.is_finite() {
                        continue;
                    }
                    if t <= 1.0 || dir.scale(t - 1.0).magnitude() <= 0.001 {
                        let pt = dir.scale(t).add(from);
                        if !pt.is_finite() {
                            continue;
                        }
                        let mut inside_others = true;
                        for j in 0..4 {
                            if j == i {
                                continue;
                            }
                            let dist_j = pt.dot(n[j]) + d[j];
                            if !dist_j.is_finite() || dist_j >= 0.0 {
                                inside_others = false;
                                break;
                            }
                        }
                        if inside_others {
                            return LineVsBoxResult {
                                hit: true,
                                hit_pos: pt,
                                normal: nrm,
                            };
                        }
                    }
                }
            }
        }
        LineVsBoxResult {
            hit: false,
            hit_pos: to,
            normal: Vec3::ZERO,
        }
    }
}

// ---------------------------------------------------------------------------
// 3 & 4. C_effects::CreateParticle (0x496e0) & CreateSParticle (0x4a3a0)
// ---------------------------------------------------------------------------

pub const MAX_EFFECT_PARTS: usize = 1024;
pub const MAX_EFFECT_SUBPARTS: usize = 1024;
pub const MAX_ACTIVE_EMITTERS: usize = 16_384;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct EffectSubpartDef {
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

#[derive(Debug, Clone, PartialEq, Default)]
pub struct EffectPartDef {
    pub frame: String,
    pub variant: f32,
    pub offset: Vec3,
    pub offset_spread: Vec3,
    pub burst: i32,
    pub rate: f32,
    pub rate_fall: f32,
    pub fall_delay: f32,
    pub repeats: f32,
    pub restart_delay: f32,
    pub flags: i32,
    pub scale: Vec3,
    pub scale_spread: Vec3,
    pub transparency: f32,
    pub transparency_spread: f32,
    pub blend: i32,
    pub speed: f32,
    pub speed_spread: f32,
    pub dir: Vec3,
    pub dir_spread: Vec3,
    pub subparts: Vec<EffectSubpartDef>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct EffectDef {
    pub model: String,
    pub local_pos: bool,
    pub local_dir: bool,
    pub offset: Vec3,
    pub offset_spread: Vec3,
    pub parts: Vec<EffectPartDef>,
}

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
    /// VC6 `S_particle_subpart::S_particle_subpart()` (`game/mission/C_ParticleType.h`).
    pub fn new() -> Self {
        Self {
            duration: 0,
            duration_range: 0,
            flags: 1,
            dir: Vec3::ZERO,
            dir_spread: Vec3::ZERO,
            rot_speed: Vec3::ZERO,
            scale: Vec3::new(1.0, 1.0, 1.0),
            scale_range: Vec3::ZERO,
            transparency: 0.0,
            transparency_range: 0.0,
            speed_change: 0.0,
            speed_change_range: 0.0,
            gravity: 9.8,
        }
    }

    /// VC6 `S_particle_subpart::Reset()` (`game/mission/C_ParticleType.h`).
    pub fn reset(&mut self) {
        self.duration = 0;
        self.duration_range = 0;
        self.flags = 1;
        self.scale = Vec3::new(1.0, 1.0, 1.0);
        self.scale_range = Vec3::ZERO;
        self.transparency = 0.0;
        self.transparency_range = 0.0;
        self.speed_change = 0.0;
        self.speed_change_range = 0.0;
        self.gravity = 9.8;
    }

    pub fn set_values(
        &mut self,
        duration: i32,
        duration_range: i32,
        flags: i32,
        dir: Vec3,
        dir_spread: Vec3,
        rot_speed: Vec3,
    ) {
        self.duration = duration;
        self.duration_range = duration_range;
        self.flags = flags;
        self.dir = dir;
        self.dir_spread = dir_spread;
        self.rot_speed = rot_speed;
    }

    pub fn set_transparency(&mut self, transparency: f32, transparency_range: f32) {
        self.transparency = transparency;
        self.transparency_range = transparency_range;
    }

    pub fn set_motion(&mut self, speed_change: f32, speed_change_range: f32, gravity: f32) {
        self.speed_change = speed_change;
        self.speed_change_range = speed_change_range;
        self.gravity = gravity;
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParticleType {
    pub parent_frame_id: Option<u32>,
    pub visual_frame_id: u32,
    pub frame_ref_count: u32,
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
    pub blend: i32,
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
    pub subparts: Vec<ParticleSubpart>,
}

impl Default for ParticleType {
    fn default() -> Self {
        Self::new()
    }
}

impl ParticleType {
    pub fn new() -> Self {
        Self {
            parent_frame_id: None,
            visual_frame_id: 0,
            frame_ref_count: 0,
            offset: Vec3::ZERO,
            offset_spread: Vec3::ZERO,
            dir: Vec3::ZERO,
            dir_spread: Vec3::ZERO,
            speed: 0.0,
            speed_spread: 0.0,
            scale: Vec3::new(1.0, 1.0, 1.0),
            scale_spread: Vec3::ZERO,
            transparency: 0.0,
            transparency_spread: 0.0,
            blend: 0,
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
            subparts: Vec::new(),
        }
    }

    pub fn init(
        &mut self,
        parent_frame_id: Option<u32>,
        visual_frame_id: u32,
        part: &EffectPartDef,
    ) {
        self.parent_frame_id = parent_frame_id;
        self.visual_frame_id = visual_frame_id;
        self.frame_ref_count = 1;
        self.offset = part.offset;
        self.offset_spread = part.offset_spread;
        self.burst = part.burst;
        self.rate = part.rate;
        self.start_rate = part.rate;
        self.rate_fall = part.rate_fall;
        self.interval = if part.rate.is_finite() && part.rate != 0.0 {
            (1.0 / part.rate) * 1000.0
        } else {
            0.0
        };
        self.fall_interval = if part.rate_fall.is_finite() && part.rate_fall != 0.0 {
            (1.0 / part.rate_fall) * 1000.0
        } else {
            0.0
        };
        self.fall_delay = if part.fall_delay.is_finite() {
            part.fall_delay as i32
        } else {
            0
        };
        let num_runs = if part.repeats.is_finite() {
            part.repeats as i32
        } else {
            0
        };
        self.forever = num_runs == -1;
        self.repeats = num_runs;
        self.run_time = 0;
        self.restart_delay = if part.restart_delay.is_finite() {
            part.restart_delay as i32
        } else {
            0
        };
        self.wait = -1;
    }

    /// VC6 `C_ParticleType::Reset()` (`Game.exe` `0x44c200`, `game/mission/C_ParticleType.cpp`).
    pub fn reset(&mut self) {
        self.parent_frame_id = None;
        self.visual_frame_id = 0;
        self.frame_ref_count = 0;
        self.subparts.clear();
        self.scale = Vec3::new(1.0, 1.0, 1.0);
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
        self.run_time = 0;
        self.repeats = 0;
        self.restart_delay = 0;
        self.speed = 0.0;
        self.speed_spread = 0.0;
        self.scale_spread = Vec3::ZERO;
    }

    /// Resets this part and returns all of its subparts back to `particle_subparts`
    /// (`C_ParticleType::Reset`, `Game.exe` `0x44c200`).
    pub fn reset_into_pool(&mut self, particle_subparts: &mut Vec<ParticleSubpart>) {
        for mut sp in self.subparts.drain(..) {
            sp.reset();
            particle_subparts.push(sp);
        }
        self.reset();
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParticleEmitter {
    pub id: u16,
    pub parent_frame_id: Option<u32>,
    pub pos: Vec3,
    pub dir: Vec3,
    pub local_pos: bool,
    pub local_dir: bool,
    pub offset: Vec3,
    pub offset_spread: Vec3,
    pub types: Vec<ParticleType>,
}

impl ParticleEmitter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn init(
        &mut self,
        id: u16,
        parent_frame_id: Option<u32>,
        pos: Vec3,
        dir: Vec3,
        effect: &EffectDef,
    ) {
        self.id = id;
        self.parent_frame_id = parent_frame_id;
        self.pos = pos;
        self.dir = dir;
        self.local_pos = effect.local_pos;
        self.local_dir = effect.local_dir;
        self.offset = effect.offset;
        self.offset_spread = effect.offset_spread;
        self.types.clear();
    }

    /// VC6 `C_ParticleEmitter::Reset()` (`Game.exe` `0x448610`, `game/mission/C_ParticleEmitter.cpp`).
    pub fn reset(&mut self) {
        self.parent_frame_id = None;
        self.local_pos = false;
        self.local_dir = false;
        self.types.clear();
    }

    /// Resets this emitter and returns all of its types and subparts back to the free pools
    /// (`C_ParticleEmitter::Reset`, `Game.exe` `0x448610`).
    pub fn reset_into_pools(
        &mut self,
        particle_parts: &mut Vec<ParticleType>,
        particle_subparts: &mut Vec<ParticleSubpart>,
    ) {
        for mut t in self.types.drain(..) {
            t.reset_into_pool(particle_subparts);
            particle_parts.push(t);
        }
        self.reset();
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParticleInUse {
    pub emitter: ParticleEmitter,
    pub guid: i32,
}

/// Model cache and scene frame lookup interface for `EffectsManager`.
pub trait EffectModelHost {
    /// Opens a model by name and returns a model handle on success.
    fn open_model(&mut self, model_name: &str) -> Option<u32>;
    /// Finds a visual child frame (`ENUMF_VISUAL`) in the opened model.
    fn find_visual_child(&self, model_handle: u32, child_name: &str) -> Option<u32>;
    /// Adds a resolved visual frame to the mission scene.
    fn add_frame_to_scene(&mut self, frame_id: u32);
    /// Releases the temporary model handle.
    fn release_model(&mut self, model_handle: u32);
}

#[derive(Debug, Clone)]
pub struct EffectsManager {
    pub effects: Vec<Option<EffectDef>>,
    pub particle_emitters: Vec<ParticleEmitter>,
    pub particle_parts: Vec<ParticleType>,
    pub particle_subparts: Vec<ParticleSubpart>,
    pub in_use: Vec<ParticleInUse>,
    pub static_emitters: Vec<ParticleEmitter>,
    pub last_guid: i32,
    pub next_emitter_id: u16,
}

impl Default for EffectsManager {
    fn default() -> Self {
        Self::new()
    }
}

impl EffectsManager {
    /// VC6 `C_effects::C_effects()` (`Game.exe` `0x449080`): initializes `last_guid = -1`
    /// so the first created particle receives GUID `0`.
    pub fn new() -> Self {
        Self {
            effects: Vec::new(),
            particle_emitters: Vec::new(),
            particle_parts: Vec::new(),
            particle_subparts: Vec::new(),
            in_use: Vec::new(),
            static_emitters: Vec::new(),
            last_guid: -1,
            next_emitter_id: 0,
        }
    }

    fn populate_emitter_types(
        &mut self,
        effect: &EffectDef,
        variant: Option<i32>,
        parent_frame_id: Option<u32>,
        model_handle: u32,
        host: &mut dyn EffectModelHost,
    ) -> Option<Vec<ParticleType>> {
        let part_count = effect.parts.len().min(MAX_EFFECT_PARTS);
        let mut staged_types: Vec<ParticleType> = Vec::new();
        staged_types.try_reserve_exact(part_count).ok()?;

        for part in effect.parts.iter().take(part_count) {
            if part.frame.is_empty() {
                continue;
            }
            if let Some(var) = variant {
                if var > 0 && part.variant > 0.0 && (var as f32) != part.variant {
                    continue;
                }
            }
            // Match VC6 evaluation order: FindChildFrame runs before checking subparts.size() && f.
            let visual_frame = host.find_visual_child(model_handle, &part.frame);
            if part.subparts.is_empty() {
                continue;
            }
            let Some(visual_frame) = visual_frame else {
                continue;
            };
            host.add_frame_to_scene(visual_frame);
            let mut ptype = self.particle_parts.pop().unwrap_or_default();
            for mut sp in ptype.subparts.drain(..) {
                sp.reset();
                self.particle_subparts.push(sp);
            }
            ptype.init(parent_frame_id, visual_frame, part);
            ptype.flags = part.flags;
            ptype.scale = part.scale;
            ptype.scale_spread = part.scale_spread;
            ptype.transparency = part.transparency;
            ptype.transparency_spread = part.transparency_spread;
            ptype.blend = part.blend;
            ptype.speed = part.speed;
            ptype.speed_spread = part.speed_spread;
            ptype.dir = part.dir;
            ptype.dir_spread = part.dir_spread;

            let sub_count = part.subparts.len().min(MAX_EFFECT_SUBPARTS);
            if ptype.subparts.try_reserve_exact(sub_count).is_err() {
                ptype.reset_into_pool(&mut self.particle_subparts);
                self.particle_parts.push(ptype);
                for mut staged in staged_types.drain(..) {
                    staged.reset_into_pool(&mut self.particle_subparts);
                    self.particle_parts.push(staged);
                }
                return None;
            }
            for sub in part.subparts.iter().take(sub_count) {
                let mut sp = self.particle_subparts.pop().unwrap_or_default();
                sp.set_values(
                    sub.duration,
                    sub.duration_range,
                    sub.flags,
                    sub.dir,
                    sub.dir_spread,
                    sub.rot_speed,
                );
                sp.scale = sub.scale;
                sp.scale_range = sub.scale_range;
                sp.set_transparency(sub.transparency, sub.transparency_range);
                sp.set_motion(sub.speed_change, sub.speed_change_range, sub.gravity);
                ptype.subparts.push(sp);
            }
            staged_types.push(ptype);
        }
        Some(staged_types)
    }

    /// Faithful port of `C_effects::CreateParticle(C_effect *, ...)` (`Game.exe` `0x4496e0`,
    /// `game/mission/C_effects.cpp`).
    ///
    /// Loads the effect's model through `host`, builds an emitter (reusing pooled emitters,
    /// parts, and subparts when available), filters parts by `variant` when both are positive,
    /// rolls back and recycles an empty emitter, registers the emitter in `in_use` with the
    /// next GUID (`++last_guid`, starting at `0`), and returns that GUID (or `-1`).
    pub fn create_particle(
        &mut self,
        effect: Option<&EffectDef>,
        pos: Vec3,
        dir: Vec3,
        variant: i32,
        parent_frame_id: Option<u32>,
        host: &mut dyn EffectModelHost,
    ) -> i32 {
        let Some(e) = effect else {
            return -1;
        };
        if e.parts.is_empty()
            || e.model.is_empty()
            || !pos.is_finite()
            || !dir.is_finite()
            || self.in_use.len() >= MAX_ACTIVE_EMITTERS
        {
            return -1;
        }
        let Some(model_handle) = host.open_model(&e.model) else {
            return -1;
        };
        let mut emitter = self.particle_emitters.pop().unwrap_or_default();
        let emitter_id = self.next_emitter_id;
        self.next_emitter_id = self.next_emitter_id.wrapping_add(1);
        emitter.init(emitter_id, parent_frame_id, pos, dir, e);

        let staged_types =
            self.populate_emitter_types(e, Some(variant), parent_frame_id, model_handle, host);
        let Some(types) = staged_types else {
            host.release_model(model_handle);
            emitter.reset_into_pools(&mut self.particle_parts, &mut self.particle_subparts);
            self.particle_emitters.push(emitter);
            return -1;
        };
        emitter.types = types;
        if emitter.types.is_empty() {
            host.release_model(model_handle);
            emitter.reset_into_pools(&mut self.particle_parts, &mut self.particle_subparts);
            self.particle_emitters.push(emitter);
            return -1;
        }
        let Some(next_guid) = self.last_guid.checked_add(1) else {
            host.release_model(model_handle);
            emitter.reset_into_pools(&mut self.particle_parts, &mut self.particle_subparts);
            self.particle_emitters.push(emitter);
            return -1;
        };
        self.last_guid = next_guid;
        self.in_use.push(ParticleInUse {
            emitter,
            guid: next_guid,
        });
        host.release_model(model_handle);
        next_guid
    }

    /// Faithful port of `C_effects::DestroyParticle` (`Game.exe` `0x44a240`,
    /// `game/mission/C_effects.cpp`): locates `guid` in `in_use`, resets its emitter
    /// (recycling all types and subparts into the free pools), pushes the emitter back to
    /// `particle_emitters`, and removes the entry from `in_use`.
    pub fn destroy_particle(&mut self, guid: i32) -> bool {
        let Ok(index) = self.in_use.binary_search_by_key(&guid, |p| p.guid) else {
            return false;
        };
        let mut entry = self.in_use.remove(index);
        entry
            .emitter
            .reset_into_pools(&mut self.particle_parts, &mut self.particle_subparts);
        self.particle_emitters.push(entry.emitter);
        true
    }

    /// Faithful port of `C_effects::CreateSParticle` (`Game.exe` `0x44a3a0`,
    /// `game/mission/C_effects.cpp`).
    ///
    /// Instantiates a static emitter at `matrix.row(3)` pointing along `matrix.row(1)`
    /// for the indexed effect definition and stores it in `static_emitters`, or recycles
    /// an empty emitter back to `particle_emitters`.
    pub fn create_s_particle(
        &mut self,
        effect_index: i32,
        matrix: &Mat4,
        parent_frame_id: Option<u32>,
        host: &mut dyn EffectModelHost,
    ) {
        if effect_index < 0
            || !matrix.is_finite()
            || self.static_emitters.len() >= MAX_ACTIVE_EMITTERS
        {
            return;
        }
        let idx = effect_index as usize;
        let Some(Some(e)) = self.effects.get(idx).cloned() else {
            return;
        };
        if e.parts.is_empty() || e.model.is_empty() {
            return;
        }
        let Some(model_handle) = host.open_model(&e.model) else {
            return;
        };
        let mut emitter = self.particle_emitters.pop().unwrap_or_default();
        let emitter_id = self.next_emitter_id;
        self.next_emitter_id = self.next_emitter_id.wrapping_add(1);
        emitter.init(
            emitter_id,
            parent_frame_id,
            matrix.row(3),
            matrix.row(1),
            &e,
        );

        let staged_types =
            self.populate_emitter_types(&e, None, parent_frame_id, model_handle, host);
        if let Some(types) = staged_types {
            emitter.types = types;
        }
        if emitter.types.is_empty() {
            host.release_model(model_handle);
            emitter.reset_into_pools(&mut self.particle_parts, &mut self.particle_subparts);
            self.particle_emitters.push(emitter);
        } else {
            self.static_emitters.push(emitter);
            host.release_model(model_handle);
        }
    }
}

// ---------------------------------------------------------------------------
// 5. C_PhThing::MoveWheel (RVA 0x5ade0 / VA 0x0045ade0)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WheelRayHit {
    pub hit_pos: Vec3,
    pub normal: Vec3,
    pub material: u32,
    pub is_car: bool,
}

pub trait WheelCollisionWorld {
    /// Casts a line from `from` along offset `delta` (`DYNCOLLF_UPPER`) and applies
    /// `CollisionFilter`. Returns `None` if no valid contact is hit.
    fn test_line_filtered(&mut self, from: Vec3, delta: Vec3) -> Option<WheelRayHit>;
}

#[derive(Debug, Clone)]
pub struct PhThingWheel {
    pub pos: Vec3,
    pub center: Vec3,
    pub has_center_offset: bool,
    pub dir: Vec3,
    pub dir_y: Vec3,
    pub dir_x: Vec3,
    pub velocity: Vec3,
    pub rot_velocity: Vec3,
    pub gravity_force: Vec3,
    pub gravity: f32,
    pub weight: f32,
    pub radius: f32,
    pub width: f32,
    pub rolling_friction: f32,
    pub friction: f32,
    pub bounce: f32,
    pub stiffness: f32,
    pub spring_force: f32,
    pub contact_reach: f32,
    pub contact_dist: f32,
    pub contact_normal: Vec3,
    pub contact_pos: Vec3,
    pub contact_material: u32,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
    pub rot_matrix: Mat4,
    pub inv_rot_matrix: Mat4,
    pub inv_inertia: Mat4,
    pub hit_impulse: f32,
    pub hit_index: u16,
    pub hit_point: Vec3,
    pub collision_count_calls: u32,
}

impl Default for PhThingWheel {
    fn default() -> Self {
        Self::new()
    }
}

impl PhThingWheel {
    pub fn new() -> Self {
        Self {
            pos: Vec3::ZERO,
            center: Vec3::ZERO,
            has_center_offset: false,
            dir: Vec3::new(0.0, 0.0, 1.0),
            dir_y: Vec3::new(0.0, 1.0, 0.0),
            dir_x: Vec3::new(1.0, 0.0, 0.0),
            velocity: Vec3::ZERO,
            rot_velocity: Vec3::ZERO,
            gravity_force: Vec3::new(0.0, -9.81 * 20.0, 0.0),
            gravity: 9.81,
            weight: 20.0,
            radius: 0.35,
            width: 0.22,
            rolling_friction: 0.05,
            friction: 0.8,
            bounce: 0.3,
            stiffness: 1200.0,
            spring_force: 0.0,
            contact_reach: 0.05,
            contact_dist: 0.05,
            contact_normal: UP,
            contact_pos: Vec3::ZERO,
            contact_material: 0,
            matrix: Mat4::identity(),
            inv_matrix: Mat4::identity(),
            rot_matrix: Mat4::identity(),
            inv_rot_matrix: Mat4::identity(),
            inv_inertia: Mat4::identity(),
            hit_impulse: 0.0,
            hit_index: 0,
            hit_point: Vec3::ZERO,
            collision_count_calls: 0,
        }
    }

    fn current_frame_matrix(&self) -> Mat4 {
        Mat4::from_basis(self.dir_x, self.dir_y, self.dir, self.pos)
    }

    fn move_count(&mut self, time: f32, mv: Vec3) {
        let mut m = self.inv_matrix;
        m.set_row(3, Vec3::ZERO);
        let w = self.rot_velocity.scale(time).transform(&m);
        let qx = Quat::from_axis_angle(self.dir_x, w.x);
        let qy = Quat::from_axis_angle(self.dir_y, w.y);
        let qz = Quat::from_axis_angle(self.dir, w.z);
        let mut rm = qx.mul(qy).mul(qz).to_rotation_matrix();
        self.dir = self.dir.transform(&rm);
        self.dir_y = self.dir_y.transform(&rm);
        if self.has_center_offset {
            let mut m1 = Mat4::identity();
            let mut m2 = Mat4::identity();
            m1.set_row(3, self.center.neg());
            m2.set_row(3, self.center);
            rm = m1.mul(&rm).mul(&m2);
            self.pos = self.pos.transform(&rm);
        }
        self.dir_x = self.dir_y.cross(self.dir).normalized();
        self.dir_y = self.dir.cross(self.dir_x).normalized();
        self.dir = self.dir.normalized();
        self.pos = self.pos.add(mv);
    }

    fn collision_count(&mut self, normal: Vec3, point: Vec3, index: u16) {
        self.collision_count_calls = self.collision_count_calls.saturating_add(1);
        let r = point.sub(self.center);
        let rel = self.velocity.sub(self.rot_velocity.cross(r));
        let a = r
            .cross(normal)
            .transform(&self.inv_rot_matrix)
            .transform(&self.inv_inertia)
            .transform(&self.rot_matrix);
        let vn = rel.dot(normal);
        if vn < 0.0 {
            let e = (-self.bounce) * vn;
            let mut d = a.cross(r).dot(normal) + 1.0 / self.weight;
            if !d.is_finite() || d.abs() < 1e-6 {
                d = 1e-6;
            }
            let j = e / d;
            let imp = normal.scale(j);
            self.velocity = self.velocity.add(imp.scale(1.0 / self.weight));
            let rot_imp = r
                .cross(imp)
                .transform(&self.inv_rot_matrix)
                .transform(&self.inv_inertia)
                .transform(&self.rot_matrix);
            self.rot_velocity = self.rot_velocity.sub(rot_imp);
            let mag = imp.magnitude();
            if mag > self.hit_impulse {
                self.hit_impulse = mag;
                self.hit_index = index;
                self.hit_point = point;
            }
            let tang = rel.normalized().cross(normal).cross(normal).normalized();
            let sin_a = rel.angle_to(normal).sin();
            let mut fr = mag * self.friction * sin_a;
            let cap = self.gravity * self.friction * self.weight * 3.0;
            if fr > cap {
                fr = cap;
            }
            let tang_scaled = tang.scale(fr);
            self.velocity = self.velocity.add(tang_scaled.scale(1.0 / self.weight));
            let rot_fric = tang_scaled
                .cross(r)
                .transform(&self.inv_rot_matrix)
                .transform(&self.inv_inertia)
                .transform(&self.rot_matrix);
            self.rot_velocity = self.rot_velocity.add(rot_fric);
        }
    }

    fn compute_rim_contact(&self, wm: &Mat4, hit_pos: Vec3) -> (Vec3, Plane) {
        let wheel_plane = Plane::new(Vec3::new(1.0, 0.0, 0.0), 0.0).transform(wm);
        let ground_plane = Plane::new(self.contact_normal, -hit_pos.dot(self.contact_normal));
        let half = if self.contact_normal.dot(self.dir_x) > 0.0 {
            -(self.width * 0.5)
        } else {
            self.width * 0.5
        };
        let axis = self.dir_x.scale(half);
        let pt = if let Some((xpt, xdir)) = wheel_plane.intersection_line(ground_plane) {
            let rel = self.pos.sub(xpt);
            let binormal = xdir.cross(rel);
            let radial = binormal.cross(xdir);
            let rim = radial.neg().normalized().scale(self.radius).add(self.pos);
            axis.add(rim)
        } else {
            axis.add(self.pos)
        };
        (pt, ground_plane)
    }

    /// Faithful port of `C_PhThing::MoveWheel` (`game/actors/C_PhThings.cpp`).
    ///
    /// Integrates rolling friction, sliding friction, spring force, and gravity over `time`,
    /// steps the wheel via `move_count`, probes the ground below (and along steep normals or
    /// along the motion vector), updates `spring_force`, triggers `collision_count` on impact,
    /// and refreshes the world/rotation/inverse matrices.
    pub fn move_wheel(&mut self, time: f32, world: &mut dyn WheelCollisionWorld) {
        if !time.is_finite()
            || time <= 0.0
            || !self.weight.is_finite()
            || self.weight <= MRG_ZERO
            || !self.radius.is_finite()
            || self.radius <= MRG_ZERO
        {
            return;
        }
        let mut torque = Vec3::ZERO;
        let mut force = Vec3::ZERO;
        let speed = self.velocity.magnitude();
        if self.spring_force > 0.0 {
            let mut drag = self.velocity.neg().normalized();
            if speed < 1.0 {
                drag = drag.scale(speed);
            }
            drag = drag.scale(self.rolling_friction / self.radius * (self.weight * self.gravity));
            force = drag;
            let contact_arm = self
                .pos
                .add(self.contact_normal.scale(-self.radius))
                .sub(self.pos);
            torque = drag.cross(contact_arm);

            let v = self.velocity.sub(
                self.rot_velocity
                    .cross(self.contact_normal.scale(-self.radius)),
            );
            let n = v.normalized();
            let mut side = n.scale(-self.friction * self.weight * self.gravity);
            let s = v.angle_to(UP).sin();
            if s < 1.0 {
                side = side.scale(s);
            }
            let v_mag = v.magnitude();
            if v_mag < 1.0 {
                side = side.scale(v_mag);
            }
            force = force.add(side);
            torque = torque.add(side.cross(self.contact_normal.scale(-self.radius)));

            let spring = self.contact_normal.scale(self.spring_force);
            force = force.add(spring);
            torque = torque.add(spring.cross(self.contact_pos.sub(self.pos)));
        }

        self.velocity = self
            .velocity
            .add(force.add(self.gravity_force).scale(time / self.weight));
        let step = self.velocity.scale(time);
        let w = torque
            .transform(&self.inv_rot_matrix)
            .transform(&self.inv_inertia)
            .transform(&self.rot_matrix)
            .scale(time);
        self.rot_velocity = self.rot_velocity.add(w);

        let old_pos = self.pos;
        let old_dir = self.dir;
        let old_dir_y = self.dir_y;
        let old_dir_x = self.dir_x;
        self.move_count(time, step);

        let wm = self.current_frame_matrix();
        let inv = wm.inverse().unwrap_or_else(Mat4::identity);
        self.spring_force = 0.0;
        self.contact_dist = self.contact_reach;

        let step_mag = step.magnitude();
        let mut len = step.angle_to(DOWN).cos() * step_mag;
        let reach = self.radius + self.radius + self.contact_reach + len;
        let down = DOWN.scale(reach);
        let from = self.pos;
        let mut hit_pos = Vec3::ZERO;

        if let Some(hit) = world.test_line_filtered(from, down) {
            hit_pos = hit.hit_pos;
            self.contact_normal = hit.normal;
            self.contact_material = hit.material;
            if self.contact_normal.angle_to(UP) > 0.35 {
                let back = self.contact_normal.neg();
                len = step.angle_to(back).cos() * step_mag;
                let reach2 = self.contact_reach + self.radius + len;
                let down2 = back.scale(reach2);
                if let Some(hit2) = world.test_line_filtered(from, down2) {
                    hit_pos = hit2.hit_pos;
                    self.contact_normal = hit2.normal;
                    self.contact_dist = hit_pos.sub(old_pos).magnitude() - (len + self.radius);
                }
            } else {
                self.contact_dist = hit_pos.sub(old_pos).magnitude() - (len + self.radius);
            }
        }

        if self.contact_dist < self.contact_reach {
            let (pt, ground_plane) = self.compute_rim_contact(&wm, hit_pos);
            self.contact_pos = pt;
            let c2 = self
                .contact_pos
                .add(self.contact_normal.scale(-self.contact_reach));
            self.contact_dist = c2.distance_to_plane(ground_plane).max(0.0);
            self.spring_force = (self.contact_reach - self.contact_dist) * self.stiffness;
        }

        if self.contact_dist < 0.0001 && self.contact_normal.dot(self.velocity) < 0.0 {
            self.contact_pos = self.contact_pos.transform(&inv).transform(&self.matrix);
            self.dir = old_dir;
            self.dir_y = old_dir_y;
            self.dir_x = old_dir_x;
            self.pos = old_pos;
            let normal = self.contact_normal;
            let cpos = self.contact_pos;
            self.collision_count(normal, cpos, 0);
            let next_step = self.velocity.scale(time);
            self.move_count(time, next_step);
        } else {
            let mut p3 = Vec3::ZERO;
            let l2 = step.magnitude();
            let ahead = step.normalized().scale(l2 + self.radius);
            if let Some(hit3) = world.test_line_filtered(from, ahead) {
                self.contact_normal = hit3.normal;
                self.contact_material = hit3.material;
                let (pt, ground_plane) = self.compute_rim_contact(&wm, hit3.hit_pos);
                p3 = pt;
                let c2 = p3.add(self.contact_normal.scale(-self.contact_reach));
                self.contact_dist = c2.distance_to_plane(ground_plane);
            }
            if self.contact_dist < 0.0001 && self.contact_normal.dot(self.velocity) < 0.0 {
                self.contact_pos = self.contact_pos.transform(&inv).transform(&self.matrix);
                p3 = p3.transform(&inv).transform(&self.matrix);
                self.dir = old_dir;
                self.dir_y = old_dir_y;
                self.dir_x = old_dir_x;
                self.pos = old_pos;
                let normal = self.contact_normal;
                self.collision_count(normal, p3, 0);
                let next_step = self.velocity.scale(time);
                self.move_count(time, next_step);
            }
        }

        self.matrix = self.current_frame_matrix();
        self.inv_matrix = self.matrix.inverse().unwrap_or_else(Mat4::identity);
        self.rot_matrix = self.matrix;
        self.rot_matrix.set_row(3, Vec3::ZERO);
        self.inv_rot_matrix = self.inv_matrix;
        self.inv_rot_matrix.set_row(3, Vec3::ZERO);
        self.center = self.pos;
    }
}

// ---------------------------------------------------------------------------
// 6, 7 & 8. C_traffic_car::ActivateElems (0xab910), FindLastCrossing (0xaf6a0),
//           LockCrossing (0xb3ea0)
// ---------------------------------------------------------------------------

pub const TRAFFIC_NAME_ORDER_SIZE: usize = 100;
pub const NEARNODE_FLAG: u16 = 0x8000;
pub const NEARNODE_INDEX: u16 = 0x7fff;
pub const NEARNODE_NONE: u16 = 0xffff;
pub const LANE_TRAFFIC: u8 = 2;
pub const LANE_SIDE: u8 = 3;
pub const DRIVER_STATE_TURN_LEFT: u32 = 0x0100_0000;
pub const DRIVER_STATE_TURN_RIGHT: u32 = 0x0200_0000;
pub const VEHDETAIL_SLAIF: u32 = 0x40;
pub const VEHDETAIL_PROJECTOR_LIGHTS: u32 = 0x1000;
pub const VLIGHT_MAIN: u32 = 0x0001_0000;
pub const MAX_CROSSING_WALK: usize = 1024;
pub const MAX_TRAFFIC_POOL_SCAN: usize = TRAFFIC_NAME_ORDER_SIZE * 2;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RoadLane {
    pub lane_type: u8,
    pub width: f32,
    pub count: [i32; 2],
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct RoadLanes {
    pub cross: u16,
    pub angle: f32,
    pub count: i32,
    pub capacity: i32,
    pub priority: i32,
    pub lane: [RoadLane; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoadCrossing {
    pub pos: Vec3,
    pub speed: f32,
    pub semaphore: bool,
    pub conns: [u16; 4],
    pub lanes: [RoadLanes; 4],
}

impl Default for RoadCrossing {
    fn default() -> Self {
        let mut lane_sets = [
            RoadLanes::default(),
            RoadLanes::default(),
            RoadLanes::default(),
            RoadLanes::default(),
        ];
        for ls in &mut lane_sets {
            ls.cross = NEARNODE_NONE;
        }
        Self {
            pos: Vec3::ZERO,
            speed: 13.8,
            semaphore: false,
            conns: [NEARNODE_NONE; 4],
            lanes: lane_sets,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoadNode {
    pub pos: Vec3,
    pub speed: f32,
    pub conns: [u16; 2],
    pub cross0: u16,
    pub cross1: u16,
}

impl Default for RoadNode {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            speed: 13.8,
            conns: [NEARNODE_NONE; 2],
            cross0: NEARNODE_NONE,
            cross1: NEARNODE_NONE,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct RoadGraph {
    pub nodes: Vec<RoadNode>,
    pub crossings: Vec<RoadCrossing>,
}

impl RoadGraph {
    pub fn get_pos(&self, idx: u16) -> Option<Vec3> {
        if (idx & NEARNODE_FLAG) != 0 {
            self.nodes
                .get((idx & NEARNODE_INDEX) as usize)
                .map(|n| n.pos)
        } else {
            self.crossings.get(idx as usize).map(|c| c.pos)
        }
    }

    pub fn get_near_node(&self, pos: Vec3) -> Option<u16> {
        let mut best_idx = None;
        let mut best_sq = f32::INFINITY;
        for (i, node) in self.nodes.iter().enumerate() {
            let sq = node.pos.sub(pos).square();
            if sq.is_finite() && sq < best_sq {
                best_sq = sq;
                best_idx = u16::try_from(i).ok();
            }
        }
        best_idx
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CarPathNode {
    pub road_node: u16,
    pub lanes: RoadLanes,
    pub pos: [Vec3; 4],
    pub lane: [u8; 4],
    pub distance: [f32; 4],
    pub speed: f32,
    pub reach_radius: f32,
    pub cur_lane: u8,
    pub num_lanes: u8,
    pub num_type2: u8,
    pub priority: i32,
    pub fixed: bool,
    pub semaphore_source: Option<SemaphoreSource>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemaphoreSource {
    PhaseX,
    PhaseZ,
    Bridge(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CrossingLock {
    pub crossing: u16,
    pub first: [[bool; 4]; 4],
    pub second: [[bool; 4]; 4],
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrafficDriver {
    pub path: Vec<CarPathNode>,
    pub next_node: usize,
    pub path_ending: bool,
    pub road_conn: usize,
    pub road_crossing: u16,
    pub end_conn: usize,
    pub end_lane: usize,
    pub end_dir: Vec2,
    pub state: u32,
    pub speed_factor_period: f32,
    pub stop_node: i32,
    pub reset_count: u32,
    pub lock_crosses: Vec<CrossingLock>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrafficCarInit {
    pub steer_speed_slow: f32,
    pub steer_speed_fast: f32,
    pub steer_back_speed_slow: f32,
    pub steer_back_speed_fast: f32,
    pub brake_pct_left: [f32; 2],
    pub brake_pct_right: [f32; 2],
    pub stability_control: bool,
}

impl Default for TrafficCarInit {
    fn default() -> Self {
        Self {
            steer_speed_slow: 0.0,
            steer_speed_fast: 0.0,
            steer_back_speed_slow: 0.0,
            steer_back_speed_fast: 0.0,
            brake_pct_left: [0.0; 2],
            brake_pct_right: [0.0; 2],
            stability_control: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrafficCarState {
    pub pos: Vec3,
    pub dir: Vec3,
    pub inv_model_matrix: Mat4,
    pub ai_point_front: Vec3,
    pub ai_point_back: Vec3,
    pub has_driver: bool,
    pub engine_on: bool,
    pub enter_protect: bool,
    pub analog_steer: bool,
    pub analog_power: bool,
    pub analog_brake: bool,
    pub analog_clutch: bool,
    pub steer: f32,
    pub must_steal: bool,
    pub unbreakable_flags: u32,
    pub lights: u32,
    pub wake_up_called: bool,
    pub seat_mass: [f32; 2],
    pub entry_pos: Vec3,
    pub init: TrafficCarInit,
    pub dynamic_colls_on: bool,
    pub upper_coll_on: bool,
    pub tank_size: f32,
    pub fuel: f32,
    pub reset_speed: f32,
}

impl Default for TrafficCarState {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            inv_model_matrix: Mat4::identity(),
            ai_point_front: Vec3::new(0.0, 0.0, 2.0),
            ai_point_back: Vec3::new(0.0, 0.0, -2.0),
            has_driver: false,
            engine_on: false,
            enter_protect: true,
            analog_steer: false,
            analog_power: false,
            analog_brake: false,
            analog_clutch: false,
            steer: 0.0,
            must_steal: false,
            unbreakable_flags: 0,
            lights: 0,
            wake_up_called: false,
            seat_mass: [0.0; 2],
            entry_pos: Vec3::ZERO,
            init: TrafficCarInit::default(),
            dynamic_colls_on: false,
            upper_coll_on: true,
            tank_size: 45.0,
            fuel: 0.0,
            reset_speed: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrafficElement {
    pub active: bool,
    pub has_frame: bool,
    pub frame_on: bool,
    pub frame_pos: Vec3,
    pub frame_dir: Vec3,
    pub picked: u8,
    pub police: bool,
    pub mafia: bool,
    pub external: bool,
    pub has_driver_model: bool,
    pub driver_model_on: bool,
    pub has_passenger_model: bool,
    pub door_anim_on: bool,
    pub driver_out: bool,
    pub getting_in: bool,
    pub shadow_added: bool,
    pub car: TrafficCarState,
    pub driver: TrafficDriver,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TrafficBridge {
    pub node: u16,
    pub state: i32,
    pub world_pos: Vec3,
}

/// Host callbacks for road pathfinding and RNG in `TrafficCarSystem`.
pub trait TrafficCarHost {
    /// Deterministic/host uniform float in `[0.0, 1.0)`.
    fn rnd(&mut self) -> f32;
    /// Deterministic/host non-negative random integer (`rand()`).
    fn rand_u32(&mut self) -> u32;
    /// `C_traffic_car::GetNewPosInfo(node, crossing)`.
    fn get_new_pos_info(&mut self, roads: &RoadGraph) -> Option<(u16, u16)>;
    /// `C_roads::NPC_FindPathFromNodeToCross(crossing_idx, dir, out_path)`.
    fn npc_find_path_from_node_to_cross(
        &mut self,
        roads: &RoadGraph,
        crossing_idx: u16,
        dir: Vec3,
    ) -> Option<Vec<CarPathNode>>;
    /// `C_traffic_car::PrepareNextDir(slot, count_road)` returning `(end_conn, end_lane)`.
    fn prepare_next_dir(&mut self, elem: &mut TrafficElement, roads: &RoadGraph, count_road: bool);
}

#[derive(Debug, Clone)]
pub struct TrafficCarSystem {
    pub num_elems: usize,
    pub num_active: usize,
    pub chlupac_count: usize,
    pub mafian_count: usize,
    pub reach_min: f32,
    pub reach_max: f32,
    pub reach: f32,
    pub cam_pos: Vec3,
    pub cam_dir: Vec3,
    pub night_mission: bool,
    pub name_order: [usize; TRAFFIC_NAME_ORDER_SIZE],
    pub name_order_index: usize,
    /// All car elements stored by stable ID; pools, external queue, active slots, and `v_elems`
    /// reference elements by ID in safe Rust.
    pub elements: Vec<TrafficElement>,
    /// Active element slot table (`elems[0..num_elems]`).
    pub slots: Vec<Option<usize>>,
    /// Per-car-name pools of element IDs.
    pub pools: Vec<Vec<usize>>,
    /// External cars waiting to enter traffic (`v_elems_external`).
    pub external_queue: Vec<usize>,
    /// Active/tracked list (`v_elems`).
    pub active_list: Vec<usize>,
    /// Railway positions (`C_railway::rlws`).
    pub railway_positions: Vec<Vec3>,
    /// Chase car positions (`sledovacka.elements`).
    pub chase_positions: Vec<Vec3>,
    /// Bridges (`v_bridges`).
    pub bridges: Vec<TrafficBridge>,
    pub roads: RoadGraph,
}

impl Default for TrafficCarSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl TrafficCarSystem {
    pub fn new() -> Self {
        Self {
            num_elems: 0,
            num_active: 0,
            chlupac_count: 0,
            mafian_count: 0,
            reach_min: 60.0,
            reach_max: 110.0,
            reach: 80.0,
            cam_pos: Vec3::ZERO,
            cam_dir: Vec3::new(0.0, 0.0, 1.0),
            night_mission: false,
            name_order: [0; TRAFFIC_NAME_ORDER_SIZE],
            name_order_index: 0,
            elements: Vec::new(),
            slots: Vec::new(),
            pools: Vec::new(),
            external_queue: Vec::new(),
            active_list: Vec::new(),
            railway_positions: Vec::new(),
            chase_positions: Vec::new(),
            bridges: Vec::new(),
            roads: RoadGraph::default(),
        }
    }

    pub fn is_in_reach(&self, pos: Vec3, radius: f32) -> bool {
        if !pos.is_finite() || !radius.is_finite() || !self.cam_pos.is_finite() {
            return false;
        }
        let diff = pos.sub(self.cam_pos);
        let dist = diff.magnitude();
        let angle = self.cam_dir.angle_to(diff);
        let factor = if angle < 1.571 {
            (1.0 - angle.sin()) * 0.3 + 0.7
        } else {
            0.7
        };
        f64::from(radius * factor) > f64::from(dist)
    }

    fn deactivate_external(&mut self, slot: usize) {
        if let Some(Some(elem_id)) = self.slots.get(slot).copied() {
            if let Some(elem) = self.elements.get_mut(elem_id) {
                elem.active = false;
                elem.frame_on = false;
            }
            self.active_list.retain(|&id| id != elem_id);
        }
    }

    fn setup_lanes(&self, elem: &mut TrafficElement, lane_choice: u8) {
        let path_len = elem.driver.path.len();
        if path_len < 2 {
            return;
        }
        let mut end_dir = elem.driver.end_dir;
        let prev54 = elem.driver.path[0].priority;
        for i in 0..path_len {
            elem.driver.path[i].priority = prev54;
            let (end0, end1) = if i == 0 {
                (i, i + 1)
            } else if i == path_len - 1 {
                (i - 1, i)
            } else {
                (i - 1, i + 1)
            };
            if (elem.driver.path[i].road_node & NEARNODE_FLAG) != 0 {
                elem.driver.path[i].fixed = true;
            }
            if i == path_len - 1 {
                let prev_idx = (elem.driver.path[i - 1].road_node & NEARNODE_INDEX) as usize;
                if let Some(prev_node) = self.roads.nodes.get(prev_idx) {
                    let nb = if prev_node.conns[0] == elem.driver.path[i].road_node {
                        prev_node.conns[1]
                    } else {
                        prev_node.conns[0]
                    };
                    if let Some(nb_node) = self.roads.nodes.get((nb & NEARNODE_INDEX) as usize) {
                        let dd = prev_node.pos.sub(nb_node.pos);
                        end_dir = Vec2::new(dd.x, dd.z);
                    }
                }
            }
            let p0 = self
                .roads
                .get_pos(elem.driver.path[end0].road_node)
                .unwrap_or(Vec3::ZERO);
            let p1 = self
                .roads
                .get_pos(elem.driver.path[end1].road_node)
                .unwrap_or(Vec3::ZERO);
            let dv = Vec2::new(p1.x - p0.x, p1.z - p0.z);
            let n = Vec2::new(dv.y, -dv.x).normalized();
            let lanes = elem.driver.path[i].lanes.clone();
            let mut offset = 0.0_f32;
            let mut num_lanes = 0usize;
            let mut num_type2 = 0u8;
            for (k, lane_def) in lanes.lane.iter().enumerate() {
                if lane_def.lane_type == LANE_TRAFFIC || lane_def.lane_type == LANE_SIDE {
                    offset += lane_def.width * 0.5;
                    let off = n.scale(offset);
                    if num_lanes < 4 {
                        elem.driver.path[i].pos[num_lanes].x += off.x;
                        elem.driver.path[i].pos[num_lanes].z += off.y;
                        elem.driver.path[i].lane[num_lanes] = k as u8;
                        num_lanes += 1;
                    }
                    offset += lane_def.width * 0.5;
                    if lane_def.lane_type == LANE_TRAFFIC {
                        num_type2 = num_type2.saturating_add(1);
                    }
                } else {
                    offset += lane_def.width;
                }
            }
            elem.driver.path[i].cur_lane = lane_choice;
            elem.driver.path[i].num_lanes = num_lanes as u8;
            elem.driver.path[i].num_type2 = num_type2;
        }

        // Adjust crossing lane positions by line intersection with neighboring segments.
        for i in 1..path_len.saturating_sub(2) {
            if !elem.driver.path[i].fixed {
                let prev_lane = (elem.driver.path[i - 1].cur_lane as usize).min(3);
                let p_prev = elem.driver.path[i - 1].pos[prev_lane];
                let v0 = Vec2::new(p_prev.x, p_prev.z);
                let v1 = elem.driver.end_dir;
                let next_lanes = (elem.driver.path[i + 1].num_lanes as usize).min(4);
                for k in 0..next_lanes {
                    let p_next = elem.driver.path[i + 1].pos[k];
                    let v2 = Vec2::new(p_next.x, p_next.z);
                    let diff = elem.driver.path[i + 1].pos[k].sub(elem.driver.path[i + 2].pos[k]);
                    let v3 = Vec2::new(diff.x, diff.z);
                    let angle = angle_to_2(v3, v1).abs();
                    if angle < 2.65 && angle > 0.35 {
                        if let Some(mut v4) = Vec2::line_intersection(v0, v1, v2, v3) {
                            if angle < 1.35 {
                                let d3 = v2.sub(v4).scale(0.55);
                                let d1 = v0.sub(v4).scale(0.1);
                                v4 = v4.add(d1).add(d3);
                            }
                            elem.driver.path[i].pos[k].x = v4.x;
                            elem.driver.path[i].pos[k].z = v4.y;
                        }
                    }
                }
                elem.driver.path[i].fixed = true;
            }
        }
        elem.driver.end_dir = end_dir;

        // Semaphore phase on the final approach node.
        if path_len > 1 {
            let n = path_len - 2;
            let next_cross = elem.driver.path[n + 1].road_node;
            if (elem.driver.path[n].road_node & NEARNODE_FLAG) != 0
                && self
                    .roads
                    .crossings
                    .get(next_cross as usize)
                    .map(|c| c.semaphore)
                    .unwrap_or(false)
            {
                let bridge_idx = self.bridges.iter().rposition(|b| b.node == next_cross);
                elem.driver.path[n].semaphore_source = match bridge_idx {
                    Some(b) => Some(SemaphoreSource::Bridge(b)),
                    None => {
                        let dx =
                            (elem.driver.path[n].pos[0].x - elem.driver.path[n + 1].pos[0].x).abs();
                        let dz =
                            (elem.driver.path[n].pos[0].z - elem.driver.path[n + 1].pos[0].z).abs();
                        if dx > dz {
                            Some(SemaphoreSource::PhaseX)
                        } else {
                            Some(SemaphoreSource::PhaseZ)
                        }
                    }
                };
            }
        }

        // Per-lane segment distances.
        for i in 0..path_len.saturating_sub(1) {
            let lane_cnt = (elem.driver.path[i + 1].num_lanes as usize).min(4);
            for k in 0..lane_cnt {
                elem.driver.path[i + 1].distance[k] = elem.driver.path[i].pos[k]
                    .sub(elem.driver.path[i + 1].pos[k])
                    .magnitude();
            }
        }
    }

    /// Faithful port of `C_traffic_car::ActivateElems` (`game/vehicles/C_trf_c.cpp`).
    ///
    /// Picks a free traffic slot and car (from `external_queue` or the weighted pool order),
    /// places it along a road path clear of the camera frustum, other cars, railways, chases,
    /// and open bridges, and configures the car and driver for active traffic driving.
    pub fn activate_elems(
        &mut self,
        _update: bool,
        mut index: i32,
        host: &mut dyn TrafficCarHost,
    ) -> bool {
        if self.num_active >= self.num_elems || self.slots.len() < self.num_elems {
            return true;
        }
        let mut slot = match self.slots[..self.num_elems]
            .iter()
            .position(|s| s.is_none())
        {
            Some(s) => s,
            None => return true,
        };

        if index < 0 {
            let ext_pos = self
                .external_queue
                .iter()
                .position(|&id| self.elements.get(id).map(|e| !e.active).unwrap_or(false));
            if let Some(ext) = ext_pos {
                let elem_id = self.external_queue.remove(ext);
                self.slots[slot] = Some(elem_id);
                index = 0;
            } else {
                if self.pools.is_empty() {
                    return true;
                }
                let mut picked_elem_id = None;
                for _ in 0..MAX_TRAFFIC_POOL_SCAN {
                    let order_idx = self.name_order_index % TRAFFIC_NAME_ORDER_SIZE;
                    let pool_idx = self.name_order[order_idx];
                    if let Some(pool) = self.pools.get(pool_idx) {
                        let mut found = pool.iter().rev().copied().find(|&id| {
                            self.elements
                                .get(id)
                                .map(|e| e.picked == 0 && !e.active)
                                .unwrap_or(false)
                        });
                        if found.is_none() {
                            for &id in pool {
                                if let Some(e) = self.elements.get_mut(id) {
                                    e.picked = 0;
                                }
                            }
                            found = pool.iter().rev().copied().find(|&id| {
                                self.elements.get(id).map(|e| !e.active).unwrap_or(false)
                            });
                        }
                        if let Some(id) = found {
                            picked_elem_id = Some(id);
                            break;
                        }
                    }
                    self.name_order_index = (self.name_order_index + 1) % TRAFFIC_NAME_ORDER_SIZE;
                }
                let Some(elem_id) = picked_elem_id else {
                    return true;
                };
                self.slots[slot] = Some(elem_id);
                self.name_order_index = (self.name_order_index + 1) % TRAFFIC_NAME_ORDER_SIZE;
                let (is_police, is_mafia) = self
                    .elements
                    .get(elem_id)
                    .map(|e| (e.police, e.mafia))
                    .unwrap_or((false, false));
                if is_police && self.num_active.saturating_add(self.chlupac_count) >= self.num_elems
                {
                    self.slots[slot] = None;
                    return true;
                }
                if is_mafia && self.num_active.saturating_add(self.mafian_count) >= self.num_elems {
                    self.slots[slot] = None;
                    return true;
                }
            }
        } else {
            let idx_usize = index as usize;
            if idx_usize >= self.slots.len() {
                return true;
            }
            slot = idx_usize;
        }

        let Some(elem_id) = self.slots[slot] else {
            return true;
        };
        let Some(e_check) = self.elements.get(elem_id) else {
            self.slots[slot] = None;
            return true;
        };
        if (e_check.active && index < 0) || !e_check.has_frame {
            self.slots[slot] = None;
            return true;
        }

        self.reach = host.rnd() * (self.reach_max - self.reach_min) + self.reach_min;
        let (mut node, mut crossing) = if index < 0 {
            match host.get_new_pos_info(&self.roads) {
                Some(pair) => pair,
                None => {
                    self.slots[slot] = None;
                    return true;
                }
            }
        } else {
            let car_pos = self.elements[elem_id].car.pos;
            let Some(near_idx) = self.roads.get_near_node(car_pos) else {
                self.slots[slot] = None;
                return true;
            };
            let n = near_idx | NEARNODE_FLAG;
            let Some(rnode) = self.roads.nodes.get(near_idx as usize) else {
                self.slots[slot] = None;
                return true;
            };
            let c = if (rnode.conns[0] & NEARNODE_FLAG) != 0 {
                rnode.conns[0]
            } else {
                rnode.conns[1]
            };
            (n, c)
        };

        let mut swapped = false;
        if index < 0 && host.rnd() > 0.65 {
            std::mem::swap(&mut node, &mut crossing);
            swapped = true;
        }
        let Some(pa_node) = self.roads.nodes.get((node & NEARNODE_INDEX) as usize) else {
            self.slots[slot] = None;
            return false;
        };
        let Some(pb_node) = self.roads.nodes.get((crossing & NEARNODE_INDEX) as usize) else {
            self.slots[slot] = None;
            return false;
        };
        let d = pa_node.pos.sub(pb_node.pos);
        let mut dir = d;
        if index >= 0 {
            let cd = self.elements[elem_id].car.dir;
            if d.dot(cd) < 0.0 {
                std::mem::swap(&mut node, &mut crossing);
                dir = dir.neg();
            }
        }
        dir = dir.normalized();

        self.elements[elem_id].driver.path.clear();
        self.elements[elem_id].driver.next_node = 1;
        self.elements[elem_id].driver.path_ending = false;

        let Some(mut found_path) =
            host.npc_find_path_from_node_to_cross(&self.roads, crossing & NEARNODE_INDEX, dir)
        else {
            if self.elements[elem_id].external {
                self.deactivate_external(slot);
            }
            self.slots[slot] = None;
            return false;
        };
        if found_path.len() < 2 {
            if self.elements[elem_id].external {
                self.deactivate_external(slot);
            }
            self.slots[slot] = None;
            return false;
        }

        let num_traffic_lanes = found_path[0]
            .lanes
            .lane
            .iter()
            .filter(|l| l.lane_type == LANE_TRAFFIC)
            .count();
        if num_traffic_lanes == 0 {
            if self.elements[elem_id].external {
                self.deactivate_external(slot);
            }
            self.slots[slot] = None;
            return false;
        }
        let lane_choice = (host.rand_u32() as usize % num_traffic_lanes) as u8;

        let last_path_node = found_path[found_path.len() - 1].road_node;
        let Some(src_node) = self.roads.nodes.get((node & NEARNODE_INDEX) as usize) else {
            if self.elements[elem_id].external {
                self.deactivate_external(slot);
            }
            self.slots[slot] = None;
            return false;
        };
        let start_cross = if last_path_node == src_node.cross0 {
            src_node.cross1
        } else {
            src_node.cross0
        };
        if start_cross == NEARNODE_NONE || (start_cross as usize) >= self.roads.crossings.len() {
            if self.elements[elem_id].external {
                self.deactivate_external(slot);
            }
            self.slots[slot] = None;
            return false;
        }

        let lk = self.roads.crossings[start_cross as usize]
            .lanes
            .iter()
            .position(|ls| ls.cross == last_path_node);
        let Some(lk) = lk else {
            if self.elements[elem_id].external {
                self.deactivate_external(slot);
            }
            self.slots[slot] = None;
            return false;
        };

        let lane_entry = &self.roads.crossings[start_cross as usize].lanes[lk];
        if index < 0 && lane_entry.count >= lane_entry.capacity {
            if self.elements[elem_id].external {
                self.deactivate_external(slot);
            }
            self.slots[slot] = None;
            return false;
        }

        let priority = lane_entry.priority;
        for pnode in &mut found_path {
            if (pnode.road_node & NEARNODE_FLAG) != 0 {
                if let Some(rn) = self
                    .roads
                    .nodes
                    .get((pnode.road_node & NEARNODE_INDEX) as usize)
                {
                    pnode.speed = rn.speed;
                    pnode.reach_radius = 1.5;
                    pnode.pos = [rn.pos; 4];
                }
            } else if let Some(rc) = self.roads.crossings.get(pnode.road_node as usize) {
                pnode.speed = rc.speed;
                pnode.reach_radius = 3.5;
                pnode.pos = [rc.pos; 4];
            }
        }
        found_path[0].priority = priority;

        let mut elem_work = self.elements[elem_id].clone();
        elem_work.driver.road_conn = lk;
        elem_work.driver.road_crossing = start_cross;
        elem_work.driver.path = found_path;
        self.setup_lanes(&mut elem_work, lane_choice);
        host.prepare_next_dir(&mut elem_work, &self.roads, false);

        let plen = elem_work.driver.path.len();
        let lane0 = elem_work.driver.path[plen - 2].cur_lane;
        for k in (1..=(plen - 2)).rev() {
            elem_work.driver.path[k - 1].cur_lane = lane0;
        }
        let lane0_idx = (lane0 as usize).min(3);
        let p0 = elem_work.driver.path[0].pos[lane0_idx];
        let p1 = elem_work.driver.path[1].pos[lane0_idx];
        let mut seg_dir = p1.sub(p0);
        let mut spawn_pos = p0;

        if index < 0 {
            let back = seg_dir.normalized().scale(-elem_work.car.ai_point_front.z);
            let pa_front = elem_work.car.ai_point_front;
            let pb_back = elem_work.car.ai_point_back;
            let mut total = 0.0_f32;
            for k in 2..plen.saturating_sub(1) {
                total += elem_work.driver.path[k].distance[lane0_idx];
            }
            let len = seg_dir.magnitude();
            if !len.is_finite() || len + total <= 5.0 {
                self.elements[elem_id] = elem_work;
                if self.elements[elem_id].external {
                    self.deactivate_external(slot);
                }
                self.slots[slot] = None;
                return false;
            }
            seg_dir = seg_dir.normalized();
            let step = (len * 0.1).max(1e-3);
            let mut t = 0.0_f32;
            let mut found_in_reach = false;
            for _ in 0..1024 {
                if t >= len {
                    break;
                }
                spawn_pos = if swapped {
                    p1.sub(seg_dir.scale(t)).add(back)
                } else {
                    p0.add(seg_dir.scale(t)).add(back)
                };
                if self.is_in_reach(spawn_pos, self.reach) {
                    found_in_reach = true;
                    break;
                }
                t += step;
            }

            let mut blocked = !found_in_reach;
            if !blocked {
                let rest_len = spawn_pos.sub(p1).magnitude();
                if pa_front.z + 3.0 > total + rest_len {
                    blocked = true;
                } else {
                    let clear = pa_front.z.max(-pb_back.z) + 5.0;
                    let clear_2 = clear * clear;
                    for &other_id in self.active_list.iter().rev() {
                        if let Some(other) = self.elements.get(other_id) {
                            if other.active && other.has_frame {
                                let off = spawn_pos.sub(other.frame_pos);
                                if off.square() <= clear_2 {
                                    let local = spawn_pos.transform(&other.car.inv_model_matrix);
                                    if (local.x < 3.0 && local.x > -2.0)
                                        || (local.z < 7.0 && local.z > -7.0)
                                    {
                                        blocked = true;
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if !blocked {
                for &rail_pos in self.railway_positions.iter().rev() {
                    if spawn_pos.sub(rail_pos).square() < 49.0 {
                        blocked = true;
                        break;
                    }
                }
            }
            if !blocked {
                for &chase_pos in self.chase_positions.iter().rev() {
                    if spawn_pos.sub(chase_pos).square() < 49.0 {
                        blocked = true;
                        break;
                    }
                }
            }
            if !blocked {
                if let Some(nd) = self
                    .roads
                    .nodes
                    .get((elem_work.driver.path[0].road_node & NEARNODE_INDEX) as usize)
                {
                    let along =
                        elem_work.driver.path[1].pos[0].sub(elem_work.driver.path[0].pos[0]);
                    for br in self.bridges.iter().rev() {
                        if br.state != 0 && (br.node == nd.cross0 || br.node == nd.cross1) {
                            let to_bridge = br.world_pos.sub(elem_work.driver.path[0].pos[0]);
                            if to_bridge.dot(along) < 0.0 {
                                blocked = true;
                                break;
                            }
                        }
                    }
                }
            }

            if blocked {
                self.elements[elem_id] = elem_work;
                if self.elements[elem_id].external {
                    self.deactivate_external(slot);
                }
                self.slots[slot] = None;
                return false;
            }
        }

        // Bring the car alive.
        elem_work.active = true;
        let driver_flags =
            elem_work.driver.state & (DRIVER_STATE_TURN_LEFT | DRIVER_STATE_TURN_RIGHT);
        elem_work.picked = 1;
        elem_work.frame_on = true;
        if index < 0 {
            self.num_active = self.num_active.saturating_add(1);
            elem_work.frame_pos = spawn_pos;
            elem_work.frame_dir = seg_dir;
            elem_work.car.pos = spawn_pos;
            elem_work.car.dir = seg_dir;
        }
        if !elem_work.external {
            if index < 0 {
                elem_work.car.reset_speed = 8.0;
            }
        } else {
            self.active_list.push(elem_id);
            self.num_active = self.num_active.saturating_add(1);
        }
        elem_work.car.has_driver = true;
        elem_work.car.engine_on = true;
        elem_work.car.enter_protect = false;
        if index < 0 {
            if !elem_work.police && !elem_work.mafia {
                elem_work.has_passenger_model = false;
            }
            elem_work.getting_in = false;
        }
        elem_work.driver.speed_factor_period = (host.rand_u32() % 8000 + 3000) as f32;
        elem_work.driver.reset_count = elem_work.driver.reset_count.saturating_add(1);
        if elem_work.driver.road_conn < 4 {
            if let Some(cross) = self
                .roads
                .crossings
                .get_mut(elem_work.driver.road_crossing as usize)
            {
                let c = &mut cross.lanes[elem_work.driver.road_conn].count;
                *c = c.saturating_add(1);
            }
        }
        let end_node = elem_work.driver.path[plen - 1].road_node;
        if elem_work.driver.end_conn < 4 {
            if let Some(cross) = self.roads.crossings.get_mut(end_node as usize) {
                let c = &mut cross.lanes[elem_work.driver.end_conn].count;
                *c = c.saturating_add(1);
            }
        }
        elem_work.driver.state |= driver_flags >> 16;
        if index < 0 {
            self.active_list.push(elem_id);
            elem_work.shadow_added = true;
            if elem_work.has_driver_model {
                elem_work.driver_model_on = true;
            }
            elem_work.door_anim_on = false;
            elem_work.driver_out = false;
            elem_work.car.analog_steer = true;
            elem_work.car.analog_power = true;
            elem_work.car.analog_brake = true;
            elem_work.car.analog_clutch = true;
            elem_work.car.steer = 0.0;
        }
        elem_work.car.must_steal = true;
        elem_work.car.unbreakable_flags = VEHDETAIL_SLAIF | VEHDETAIL_PROJECTOR_LIGHTS;
        elem_work.driver.stop_node = -1;
        if self.night_mission {
            elem_work.car.lights |= VLIGHT_MAIN;
            elem_work.car.wake_up_called = true;
        }
        elem_work.car.seat_mass[0] = 10.0;
        if elem_work.has_passenger_model {
            elem_work.car.seat_mass[1] = 10.0;
        }
        elem_work.car.entry_pos = Vec3::new(0.0, -900_000.0, 0.0);
        elem_work.car.init.steer_speed_slow = 160.0;
        elem_work.car.init.steer_speed_fast = 160.0;
        elem_work.car.init.steer_back_speed_slow = 260.0;
        elem_work.car.init.steer_back_speed_fast = 260.0;
        elem_work.car.init.brake_pct_left[0] = 90.0;
        elem_work.car.init.brake_pct_right[0] = 90.0;
        elem_work.car.init.stability_control = true;
        elem_work.car.dynamic_colls_on = true;
        elem_work.car.fuel = elem_work.car.tank_size;

        self.elements[elem_id] = elem_work;
        true
    }

    /// Faithful port of `C_traffic_car::FindLastCrossing` (`game/vehicles/C_trf_c.cpp`).
    ///
    /// Walks connected road crossings away from the camera heading until leaving `reach`,
    /// writing the final crossing index and the entry road direction (`0..4`).
    pub fn find_last_crossing(
        &self,
        crossing: &mut u16,
        dir: &mut i32,
        host: &mut dyn TrafficCarHost,
    ) -> bool {
        let Some(start_cross) = self.roads.crossings.get(*crossing as usize) else {
            return false;
        };
        let mut visited = Vec::new();
        visited.push(*crossing);
        let mut pos = start_cross.pos;

        for _ in 0..MAX_CROSSING_WALK {
            let Some(cur) = self.roads.crossings.get(*crossing as usize) else {
                return false;
            };
            let mut best = PI;
            let mut second = PI;
            let mut cross = [NEARNODE_NONE; 4];
            let mut to = [Vec3::ZERO; 4];
            let mut count = 0usize;
            for lane_set in &cur.lanes {
                if lane_set.cross != NEARNODE_NONE {
                    if let Some(target) = self.roads.crossings.get(lane_set.cross as usize) {
                        cross[count] = lane_set.cross;
                        to[count] = target.pos.sub(pos);
                        count += 1;
                    }
                }
            }
            if count == 0 {
                return false;
            }
            let mut first_dir: i32 = -1;
            let mut second_dir: i32 = -1;
            for i in (0..count).rev() {
                let angle = self.cam_dir.angle_to(to[i]);
                if angle < best {
                    if !visited.contains(&cross[i]) {
                        second_dir = first_dir;
                        first_dir = i as i32;
                        best = angle;
                    }
                } else if angle < second && !visited.contains(&cross[i]) {
                    second = angle;
                    second_dir = i as i32;
                }
            }
            if first_dir < 0 {
                return false;
            }
            if second_dir >= 0 && host.rnd() > 0.65 {
                first_dir = second_dir;
            }
            let old = *crossing;
            let next = cross[first_dir as usize];
            let Some(next_cross) = self.roads.crossings.get(next as usize) else {
                return false;
            };
            let back_dir = (0..4).rev().find(|&k| next_cross.lanes[k].cross == old);
            let Some(k) = back_dir else {
                *dir = -1;
                return false;
            };
            *dir = k as i32;
            *crossing = next;
            visited.push(*crossing);
            pos = next_cross.pos;
            if !self.is_in_reach(pos, self.reach) {
                return true;
            }
        }
        false
    }

    fn get_road_lanes(
        crossings: &[RoadCrossing],
        cross_idx: usize,
        road: usize,
        out: &mut [usize; 4],
    ) -> usize {
        let mut n = 0usize;
        let other = crossings[cross_idx].lanes[road].cross;
        if other == NEARNODE_NONE {
            for (l, slot) in out.iter_mut().enumerate() {
                *slot = l;
                n += 1;
            }
        } else if let Some(back) = crossings.get(other as usize) {
            if let Some(j) = (0..4).find(|&j| back.lanes[j].cross as usize == cross_idx) {
                for l in 0..4 {
                    if back.lanes[j].lane[l].lane_type == LANE_TRAFFIC {
                        out[n] = l;
                        n += 1;
                    }
                }
            }
        }
        n
    }

    fn lock_first(
        crossings: &mut [RoadCrossing],
        cross_idx: usize,
        lock: &mut CrossingLock,
        road: usize,
        lane: usize,
    ) {
        let c = &mut crossings[cross_idx].lanes[road].lane[lane].count[1];
        *c = c.saturating_add(1);
        lock.first[road][lane] = true;
    }

    fn lock_second(
        crossings: &mut [RoadCrossing],
        cross_idx: usize,
        lock: &mut CrossingLock,
        road: usize,
        lane: usize,
    ) {
        lock.second[road][lane] = true;
        let c = &mut crossings[cross_idx].lanes[road].lane[lane].count[0];
        *c = c.saturating_add(1);
    }

    /// Faithful port of `C_traffic_car::LockCrossing` (`game/vehicles/C_trf_c.cpp`).
    ///
    /// Computes which conflicting approach lanes of a 3-way or 4-way crossing must be
    /// locked for the driver traversing path node `path_index`, increments the lane
    /// reservation counters, and records the `CrossingLock` in `driver.lock_crosses`.
    pub fn lock_crossing(&mut self, slot_index: usize, path_index: usize) {
        let Some(Some(elem_id)) = self.slots.get(slot_index).copied() else {
            return;
        };
        let Some(elem) = self.elements.get(elem_id) else {
            return;
        };
        if path_index == 0 || path_index >= elem.driver.path.len() {
            return;
        }
        let cross_u16 = elem.driver.path[path_index].road_node;
        if (cross_u16 & NEARNODE_FLAG) != 0 {
            return;
        }
        let cross_idx = cross_u16 as usize;
        if cross_idx >= self.roads.crossings.len() {
            return;
        }
        let last = match (0..4)
            .rev()
            .find(|&l| self.roads.crossings[cross_idx].lanes[l].cross != NEARNODE_NONE)
        {
            Some(l) if l >= 2 => l,
            _ => return,
        };

        let (to, next_lane) = if elem.driver.path.len() == path_index + 1 {
            (elem.driver.end_conn, elem.driver.end_lane)
        } else {
            let next_rn = elem.driver.path[path_index + 1].road_node;
            let Some(t) = (0..4)
                .rev()
                .find(|&t| self.roads.crossings[cross_idx].conns[t] == next_rn)
            else {
                return;
            };
            (t, elem.driver.path[path_index + 1].cur_lane as usize)
        };
        if to >= 4 {
            return;
        }

        let num_lanes = self.roads.crossings[cross_idx].lanes[to]
            .lane
            .iter()
            .filter(|l| l.lane_type == LANE_TRAFFIC)
            .count();
        let prev_rn = elem.driver.path[path_index - 1].road_node;
        let mut lock = CrossingLock {
            crossing: cross_u16,
            first: [[false; 4]; 4],
            second: [[false; 4]; 4],
        };
        let mut lanes = [0usize; 4];

        if last == 2 {
            let Some(from) = (0..3)
                .rev()
                .find(|&f| self.roads.crossings[cross_idx].conns[f] == prev_rn)
            else {
                return;
            };
            let next = if from + 1 > 2 { 0 } else { from + 1 };
            if next == to {
                let p = if from == 0 { 2 } else { from - 1 };
                let angle_p = self.roads.crossings[cross_idx].lanes[p].angle;
                let angle_to = self.roads.crossings[cross_idx].lanes[to].angle;
                let n = Self::get_road_lanes(&self.roads.crossings, cross_idx, p, &mut lanes);
                if (angle_p + angle_to - PI).abs() < 0.35 {
                    for &ln in &lanes[..n] {
                        Self::lock_first(&mut self.roads.crossings, cross_idx, &mut lock, p, ln);
                    }
                    for (j, &ln) in lanes[..n].iter().enumerate() {
                        if j + 1 < n || num_lanes < 2 {
                            Self::lock_second(
                                &mut self.roads.crossings,
                                cross_idx,
                                &mut lock,
                                p,
                                ln,
                            );
                        }
                    }
                } else if (angle_p - PI).abs() < 0.35 {
                    for (j, &ln) in lanes[..n].iter().enumerate() {
                        if j == 0 || num_lanes < 2 {
                            Self::lock_first(
                                &mut self.roads.crossings,
                                cross_idx,
                                &mut lock,
                                p,
                                ln,
                            );
                            Self::lock_second(
                                &mut self.roads.crossings,
                                cross_idx,
                                &mut lock,
                                p,
                                ln,
                            );
                        }
                    }
                } else {
                    for (j, &ln) in lanes[..n].iter().enumerate() {
                        Self::lock_first(&mut self.roads.crossings, cross_idx, &mut lock, p, ln);
                        if j + 1 < n || next_lane + 1 == num_lanes {
                            Self::lock_second(
                                &mut self.roads.crossings,
                                cross_idx,
                                &mut lock,
                                p,
                                ln,
                            );
                        }
                    }
                }

                let n_to = Self::get_road_lanes(&self.roads.crossings, cross_idx, to, &mut lanes);
                if (angle_p + angle_to - PI).abs() < 0.35 {
                    for (j, &ln) in lanes[..n_to].iter().enumerate() {
                        Self::lock_first(&mut self.roads.crossings, cross_idx, &mut lock, to, ln);
                        if j + 1 < n_to {
                            Self::lock_second(
                                &mut self.roads.crossings,
                                cross_idx,
                                &mut lock,
                                to,
                                ln,
                            );
                        }
                    }
                } else if n_to != 0 {
                    Self::lock_second(
                        &mut self.roads.crossings,
                        cross_idx,
                        &mut lock,
                        to,
                        lanes[0],
                    );
                }
            } else {
                let p = if from + 1 > 2 { 0 } else { from + 1 };
                let angle_p = self.roads.crossings[cross_idx].lanes[p].angle;
                let angle_to = self.roads.crossings[cross_idx].lanes[to].angle;
                let n = Self::get_road_lanes(&self.roads.crossings, cross_idx, p, &mut lanes);
                if (angle_p + angle_to - PI).abs() < 0.35 {
                    for (j, &ln) in lanes[..n].iter().enumerate() {
                        Self::lock_first(&mut self.roads.crossings, cross_idx, &mut lock, p, ln);
                        if j + 1 < n && next_lane == 0 {
                            Self::lock_second(
                                &mut self.roads.crossings,
                                cross_idx,
                                &mut lock,
                                p,
                                ln,
                            );
                        }
                    }
                } else if (angle_to - PI).abs() < 0.35 {
                    if n != 0 {
                        Self::lock_first(
                            &mut self.roads.crossings,
                            cross_idx,
                            &mut lock,
                            p,
                            lanes[n - 1],
                        );
                    }
                } else if n != 0 && num_lanes < 2 {
                    Self::lock_second(&mut self.roads.crossings, cross_idx, &mut lock, p, lanes[0]);
                }
            }
        } else if last == 3 {
            let Some(from) = (0..4)
                .rev()
                .find(|&f| self.roads.crossings[cross_idx].conns[f] == prev_rn)
            else {
                return;
            };
            let mut others = [0usize; 2];
            let mut other_count = 0usize;
            let mut r = (from + 1) & 3;
            while r != from {
                if r != to && other_count < 2 {
                    others[other_count] = r;
                    other_count += 1;
                }
                r = (r + 1) & 3;
            }
            if other_count < 2 {
                return;
            }

            if ((from + 3) & 3) == to {
                let n0 =
                    Self::get_road_lanes(&self.roads.crossings, cross_idx, others[0], &mut lanes);
                if num_lanes > 1 {
                    if n0 != 0 {
                        Self::lock_first(
                            &mut self.roads.crossings,
                            cross_idx,
                            &mut lock,
                            others[0],
                            lanes[n0 - 1],
                        );
                    }
                } else {
                    for &ln in &lanes[..n0] {
                        Self::lock_first(
                            &mut self.roads.crossings,
                            cross_idx,
                            &mut lock,
                            others[0],
                            ln,
                        );
                    }
                }
                let n1 =
                    Self::get_road_lanes(&self.roads.crossings, cross_idx, others[1], &mut lanes);
                if num_lanes < 2 && n1 != 0 {
                    Self::lock_second(
                        &mut self.roads.crossings,
                        cross_idx,
                        &mut lock,
                        others[1],
                        lanes[0],
                    );
                }
            } else if ((from + 1) & 3) == to {
                let n0 =
                    Self::get_road_lanes(&self.roads.crossings, cross_idx, others[0], &mut lanes);
                if num_lanes < 2 {
                    for &ln in &lanes[..n0] {
                        Self::lock_first(
                            &mut self.roads.crossings,
                            cross_idx,
                            &mut lock,
                            others[0],
                            ln,
                        );
                        Self::lock_second(
                            &mut self.roads.crossings,
                            cross_idx,
                            &mut lock,
                            others[0],
                            ln,
                        );
                    }
                } else {
                    for (j, &ln) in lanes[..n0].iter().enumerate() {
                        Self::lock_first(
                            &mut self.roads.crossings,
                            cross_idx,
                            &mut lock,
                            others[0],
                            ln,
                        );
                        if j + 1 < n0 {
                            Self::lock_second(
                                &mut self.roads.crossings,
                                cross_idx,
                                &mut lock,
                                others[0],
                                ln,
                            );
                        }
                    }
                }
                let n1 =
                    Self::get_road_lanes(&self.roads.crossings, cross_idx, others[1], &mut lanes);
                if num_lanes > 1 {
                    if n1 != 0 {
                        Self::lock_first(
                            &mut self.roads.crossings,
                            cross_idx,
                            &mut lock,
                            others[1],
                            lanes[0],
                        );
                        Self::lock_second(
                            &mut self.roads.crossings,
                            cross_idx,
                            &mut lock,
                            others[1],
                            lanes[0],
                        );
                    }
                } else {
                    for (j, &ln) in lanes[..n1].iter().enumerate() {
                        Self::lock_first(
                            &mut self.roads.crossings,
                            cross_idx,
                            &mut lock,
                            others[1],
                            ln,
                        );
                        if j == 0 {
                            Self::lock_second(
                                &mut self.roads.crossings,
                                cross_idx,
                                &mut lock,
                                others[1],
                                lanes[0],
                            );
                        }
                    }
                }
                let n_to = Self::get_road_lanes(&self.roads.crossings, cross_idx, to, &mut lanes);
                for (j, &ln) in lanes[..n_to].iter().enumerate() {
                    Self::lock_first(&mut self.roads.crossings, cross_idx, &mut lock, to, ln);
                    if j == 0 {
                        Self::lock_second(
                            &mut self.roads.crossings,
                            cross_idx,
                            &mut lock,
                            to,
                            lanes[0],
                        );
                    }
                }
            } else {
                let n0 =
                    Self::get_road_lanes(&self.roads.crossings, cross_idx, others[0], &mut lanes);
                for (j, &ln) in lanes[..n0].iter().enumerate() {
                    Self::lock_first(
                        &mut self.roads.crossings,
                        cross_idx,
                        &mut lock,
                        others[0],
                        ln,
                    );
                    if j == 0 && next_lane == 0 {
                        Self::lock_second(
                            &mut self.roads.crossings,
                            cross_idx,
                            &mut lock,
                            others[0],
                            lanes[0],
                        );
                    }
                }
                let n1 =
                    Self::get_road_lanes(&self.roads.crossings, cross_idx, others[1], &mut lanes);
                for (j, &ln) in lanes[..n1].iter().enumerate() {
                    Self::lock_first(
                        &mut self.roads.crossings,
                        cross_idx,
                        &mut lock,
                        others[1],
                        ln,
                    );
                    if j + 1 < n1 || (num_lanes > 0 && next_lane == num_lanes - 1) {
                        Self::lock_second(
                            &mut self.roads.crossings,
                            cross_idx,
                            &mut lock,
                            others[1],
                            ln,
                        );
                    }
                }
                let n_to = Self::get_road_lanes(&self.roads.crossings, cross_idx, to, &mut lanes);
                if n_to != 0 {
                    Self::lock_second(
                        &mut self.roads.crossings,
                        cross_idx,
                        &mut lock,
                        to,
                        lanes[0],
                    );
                }
            }
        }

        if let Some(elem_mut) = self.elements.get_mut(elem_id) {
            elem_mut.driver.lock_crosses.push(lock);
        }
    }
}

// ---------------------------------------------------------------------------
// 9. C_Vehicle::UpdateStrips (RVA 0xdc170 / VA 0x004dc170)
// ---------------------------------------------------------------------------

pub const STRIPF_DYNAMIC: u32 = 1;
pub const STRIPF_FRONT: u32 = 2;
pub const STRIPF_BACK: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct VehicleWheel {
    pub pos: Vec3,
    pub radius: f32,
    pub compression: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackStrip {
    pub kind: u32,
    pub wheel_number: usize,
    pub length: f32,
    pub pos: Vec3,
    pub scale: Vec3,
    pub dir: Vec3,
    pub updated: bool,
    pub is_visual_object: bool,
    pub has_mesh: bool,
    pub u_ofs: f32,
    pub v_ofs: f32,
}

impl Default for TrackStrip {
    fn default() -> Self {
        Self {
            kind: 0,
            wheel_number: 0,
            length: 1.0,
            pos: Vec3::ZERO,
            scale: Vec3::new(1.0, 1.0, 1.0),
            dir: Vec3::new(0.0, 0.0, 1.0),
            updated: false,
            is_visual_object: true,
            has_mesh: true,
            u_ofs: 0.0,
            v_ofs: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VehicleStrips {
    pub wheels: Vec<VehicleWheel>,
    pub strips_l: Vec<TrackStrip>,
    pub strips_r: Vec<TrackStrip>,
    pub strip_u_l: f32,
    pub strip_u_r: f32,
    pub rotations: f32,
    pub min_rotations: f32,
    pub max_rotations: f32,
    pub strip_speed: f32,
}

impl Default for VehicleStrips {
    fn default() -> Self {
        Self::new()
    }
}

impl VehicleStrips {
    pub fn new() -> Self {
        Self {
            wheels: Vec::new(),
            strips_l: Vec::new(),
            strips_r: Vec::new(),
            strip_u_l: 0.0,
            strip_u_r: 0.0,
            rotations: 0.0,
            min_rotations: 0.0,
            max_rotations: 1.0,
            strip_speed: 1.0,
        }
    }

    fn update_strip_side(strips: &mut [TrackStrip], wheels: &[VehicleWheel]) {
        for strip in strips.iter_mut().rev() {
            if (strip.kind & STRIPF_DYNAMIC) == 0 {
                continue;
            }
            if !strip.length.is_finite() || strip.length.abs() <= MRG_ZERO {
                continue;
            }
            let inv_len = 1.0 / strip.length;
            let dir_vec = if (strip.kind & STRIPF_FRONT) != 0 {
                let Some(w) = wheels.get(strip.wheel_number) else {
                    continue;
                };
                let mut a = strip.pos;
                a.x = 0.0;
                let d0 = -(w.radius + w.compression);
                let b = Vec3::new(0.0, d0 + w.pos.y, w.pos.z);
                strip.scale = Vec3::new(1.0, 1.0, a.sub(b).magnitude() * inv_len);
                a.sub(b).normalized()
            } else if (strip.kind & STRIPF_BACK) != 0 {
                let Some(w) = wheels.get(strip.wheel_number) else {
                    continue;
                };
                let mut a = strip.pos;
                a.x = 0.0;
                let d1 = -(w.radius + w.compression);
                let b = Vec3::new(0.0, d1 + w.pos.y, w.pos.z);
                strip.scale = Vec3::new(1.0, 1.0, a.sub(b).magnitude() * inv_len);
                b.sub(a).normalized()
            } else {
                let Some(w0) = wheels.get(strip.wheel_number) else {
                    continue;
                };
                let Some(w1) = strip
                    .wheel_number
                    .checked_add(2)
                    .and_then(|idx| wheels.get(idx))
                else {
                    continue;
                };
                let d2 = -(w0.radius + w0.compression);
                let a = Vec3::new(0.0, d2 + w0.pos.y, w0.pos.z);
                let d3 = -(w1.radius + w1.compression);
                let b = Vec3::new(0.0, d3 + w1.pos.y, w1.pos.z);
                strip.scale = Vec3::new(1.0, 1.0, a.sub(b).magnitude() * inv_len);
                strip.pos = Vec3::new(strip.pos.x, a.y, a.z);
                a.sub(b).normalized()
            };
            strip.dir = dir_vec;
            strip.updated = true;
        }
    }

    fn advance_uv_scroll(
        strips: &mut [TrackStrip],
        strip_u: &mut f32,
        rotations: f32,
        min_rotations: f32,
        max_rotations: f32,
        strip_speed: f32,
        time: f32,
    ) {
        if strips.is_empty() {
            return;
        }
        let rot_span = max_rotations - min_rotations;
        if rot_span.is_finite() && rot_span.abs() > MRG_ZERO && time.is_finite() {
            let delta = (rotations - min_rotations) / rot_span * strip_speed * time;
            if delta.is_finite() {
                *strip_u += delta;
                if *strip_u > 1.0 {
                    *strip_u -= strip_u.floor();
                } else if *strip_u < -1.0 {
                    *strip_u -= strip_u.ceil();
                }
            }
        }
        for strip in strips.iter_mut() {
            if strip.is_visual_object && strip.has_mesh {
                strip.u_ofs = *strip_u;
            }
        }
    }

    /// Faithful port of `C_Vehicle::UpdateStrips` (`game/vehicles/C_Vehicle_effects.cpp`).
    ///
    /// Stretches and orients dynamic left/right track strips between wheel positions
    /// and scrolls the visual mesh U offsets according to engine rotations and `time`.
    pub fn update_strips(&mut self, time: f32) {
        if !time.is_finite() {
            return;
        }
        Self::update_strip_side(&mut self.strips_l, &self.wheels);
        Self::update_strip_side(&mut self.strips_r, &self.wheels);
        Self::advance_uv_scroll(
            &mut self.strips_l,
            &mut self.strip_u_l,
            self.rotations,
            self.min_rotations,
            self.max_rotations,
            self.strip_speed,
            time,
        );
        Self::advance_uv_scroll(
            &mut self.strips_r,
            &mut self.strip_u_r,
            self.rotations,
            self.min_rotations,
            self.max_rotations,
            self.strip_speed,
            time,
        );
    }
}

// ---------------------------------------------------------------------------
// 10, 11 & 12. ai_path::GetSpecNodeA (0xfd6c0), GetSpecNodeB (0xfeb80),
//              GetSpecNodeC (0xffdd0)
// ---------------------------------------------------------------------------

pub const AIPATH_END: u32 = 0;
pub const AIPATH_NORMAL: u32 = 1;
pub const AIPATH_SPECIAL: u32 = 2;
pub const AIPATH_BLOCKED: u32 = 3;
pub const AIPATH_FAILED: u32 = 4;
pub const AIEVADE_LEFT: u32 = 1;
pub const AIEVADE_RIGHT: u32 = 2;
pub const BLOCKED_CON_NODE: u32 = 666;
pub const MAX_SPEC_DEPTH: u32 = 8;
pub const MAX_SPEC_NODES: usize = 1024;
pub const MAX_EVADING_ACTORS: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiActorType {
    Entity,
    Dog,
    Door,
    Car,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorState {
    Closed,
    Open,
    Moving,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiDynamicHit {
    pub coll_id: u32,
    pub owner_id: Option<u32>,
    pub owner_type: Option<AiActorType>,
    pub door_state: Option<DoorState>,
    pub door_locked: bool,
    pub frame_world_pos: Vec3,
    pub hit_pos: Vec3,
    pub car_bsphere_radius: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiWebNode {
    pub pos: Vec3,
    pub width: f32,
    pub conns: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AiPathNode {
    pub web_node: usize,
    pub pos: Vec3,
    pub width: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AiBlockedCon {
    pub node: usize,
    pub blocked_node: usize,
    pub conn: u32,
    pub time: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiActorEvading {
    pub actor_id: u32,
    pub actor_type: AiActorType,
    pub world_pos: Vec3,
    pub car_bsphere_radius: f32,
    pub time: u32,
    pub depth: u32,
    pub side: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiPathSpecNode {
    pub pos: Vec3,
    pub unknown_c: u32,
    pub actor_id: Option<u32>,
    pub coll_id: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiWalkerActor {
    pub id: u32,
    pub actor_type: AiActorType,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpecNodeQuery {
    pub from: Vec3,
    pub to: Vec3,
    pub walker: AiWalkerActor,
    pub depth: u32,
    pub ignore_actor: Option<u32>,
}

struct EvadeCornerCtx {
    pos: Vec2,
    dir: Vec2,
    min_i: usize,
    max_i: usize,
    depth: u32,
    game_time: u32,
    prefer_max_on_tie: bool,
}

pub trait AiPathCollisionHost {
    fn game_time(&self) -> u32;
    fn test_line_h_dynamic(&mut self, from: Vec3, delta: Vec3) -> Option<AiDynamicHit>;
    fn test_line_h_static(&mut self, from: Vec3, delta: Vec3) -> bool;
    fn get_bound_points_2d(&self, hit: &AiDynamicHit) -> Option<Vec<Vec2>>;
    fn on_entity_step_away(&mut self, target_actor_id: u32, caller_actor_id: u32);
    fn must_evade(&self, _owner_id: Option<u32>, _from: Vec2, _dir: Vec2) -> bool {
        true
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiPath {
    pub state: u32,
    pub stuck_count: u32,
    pub node_index: usize,
    pub spec_index: i32,
    pub spec_found: bool,
    pub obstacle: Option<u32>,
    pub obstacle_corner: usize,
    pub obstacle_pos: Vec3,
    pub blocked: AiBlockedCon,
    pub nodes: Vec<AiPathNode>,
    pub web_nodes: Vec<AiWebNode>,
    pub specnodes: Vec<AiPathSpecNode>,
    pub evading: Vec<AiActorEvading>,
}

impl Default for AiPath {
    fn default() -> Self {
        Self::new()
    }
}

impl AiPath {
    pub fn new() -> Self {
        Self {
            state: AIPATH_NORMAL,
            stuck_count: 0,
            node_index: 0,
            spec_index: -1,
            spec_found: false,
            obstacle: None,
            obstacle_corner: 0,
            obstacle_pos: Vec3::ZERO,
            blocked: AiBlockedCon::default(),
            nodes: Vec::new(),
            web_nodes: Vec::new(),
            specnodes: Vec::new(),
            evading: Vec::new(),
        }
    }

    pub fn destroy(&mut self) {
        self.nodes.clear();
        self.specnodes.clear();
        self.evading.clear();
        self.spec_index = -1;
        self.node_index = 0;
    }

    pub fn is_in_checkpoint(pos: Vec3, pt: Vec2, radius: f32) -> bool {
        let dx = pt.x - pos.x;
        let dz = pt.y - pos.z;
        dx * dx + dz * dz < radius * radius
    }

    pub fn is_in_connection(a: Vec3, b: Vec3, pos: Vec2, width_a: f32, width_b: f32) -> bool {
        if Self::is_in_checkpoint(a, pos, width_a) || Self::is_in_checkpoint(b, pos, width_b) {
            return true;
        }
        let n = b.sub(a).cross(UP).normalized();
        let oa = n.scale(width_a);
        let a1 = a.add(oa);
        let a2 = a.sub(oa);
        let ob = n.scale(width_b);
        let b1 = b.add(ob);
        let b2 = b.sub(ob);
        let side0 = (pos.x - a2.x) * (a1.z - a2.z) - (a1.x - a2.x) * (pos.y - a2.z);
        let side1 = (pos.x - a1.x) * (b1.z - a1.z) - (b1.x - a1.x) * (pos.y - a1.z);
        let side2 = (pos.x - b1.x) * (b2.z - b1.z) - (b2.x - b1.x) * (pos.y - b1.z);
        let side3 = (pos.x - b2.x) * (a2.z - b2.z) - (a2.x - b2.x) * (pos.y - b2.z);
        if side0 >= 0.0 {
            side1 >= 0.0 && side2 >= 0.0 && side3 >= 0.0
        } else {
            side1 <= 0.0 && side2 <= 0.0 && side3 <= 0.0
        }
    }

    fn test_detail_lines(
        from: Vec3,
        width: Vec3,
        dir: Vec3,
        host: &mut dyn AiPathCollisionHost,
    ) -> Option<AiDynamicHit> {
        let d = dir.scale(0.4);
        let mut h = 0.5_f32;
        for _ in 0..8 {
            if h >= 1.5 {
                break;
            }
            let p = Vec3::new(from.x, from.y + h, from.z);
            if let Some(hit) = host.test_line_h_dynamic(p.sub(width), d) {
                return Some(hit);
            }
            if let Some(hit) = host.test_line_h_dynamic(p.add(width), d) {
                return Some(hit);
            }
            h += 0.3;
        }
        let mut h = 0.4_f32;
        for _ in 0..4 {
            let p = Vec3::new(from.x, from.y + h, from.z);
            if let Some(hit) = host.test_line_h_dynamic(p.sub(width), d) {
                return Some(hit);
            }
            if let Some(hit) = host.test_line_h_dynamic(p.add(width), d) {
                return Some(hit);
            }
            h -= 0.3;
            if h <= 0.2 {
                break;
            }
        }
        let mut h = 1.5_f32;
        for _ in 0..4 {
            let p = Vec3::new(from.x, from.y + h, from.z);
            if let Some(hit) = host.test_line_h_dynamic(p.sub(width), d) {
                return Some(hit);
            }
            if let Some(hit) = host.test_line_h_dynamic(p.add(width), d) {
                return Some(hit);
            }
            h += 0.3;
            if h >= 1.8 {
                break;
            }
        }
        None
    }

    fn probe_dynamic_pair(
        &self,
        from: Vec3,
        side: Vec3,
        to: Vec3,
        ignore_actor: Option<u32>,
        host: &mut dyn AiPathCollisionHost,
    ) -> (Option<AiDynamicHit>, Option<AiDynamicHit>) {
        if self.stuck_count > 20 {
            let hit = Self::test_detail_lines(from, side, to, host);
            return (hit, hit);
        }
        let filter = |h: Option<AiDynamicHit>| -> Option<AiDynamicHit> {
            match h {
                Some(v) if v.owner_id.is_some() && v.owner_id == ignore_actor => None,
                other => other,
            }
        };
        let lift_hi = Vec3::new(0.0, 0.75, 0.0);
        let mut obj = filter(host.test_line_h_dynamic(from.add(side).add(lift_hi), to));
        let mut obj2 = filter(host.test_line_h_dynamic(from.sub(side).add(lift_hi), to));
        if obj.is_none() && obj2.is_none() {
            let lift_lo = Vec3::new(0.0, 0.25, 0.0);
            obj = filter(host.test_line_h_dynamic(from.add(side).add(lift_lo), to));
            obj2 = filter(host.test_line_h_dynamic(from.sub(side).add(lift_lo), to));
        }
        (obj, obj2)
    }

    /// Evaluates a door hit; returns `true` if the caller must abort immediately.
    fn handle_door_hit(
        &mut self,
        hit_slot: &mut Option<AiDynamicHit>,
        from: Vec3,
        walker: AiWalkerActor,
        dist_sq_limit: f32,
        game_time: u32,
    ) -> bool {
        let Some(hit) = *hit_slot else {
            return false;
        };
        if hit.owner_type != Some(AiActorType::Door) {
            return false;
        }
        let dstate = hit.door_state.unwrap_or(DoorState::Closed);
        if dstate != DoorState::Open {
            *hit_slot = None;
        }
        if dstate == DoorState::Closed {
            if walker.actor_type == AiActorType::Dog {
                self.mark_node_blocked(self.node_index, game_time.saturating_add(30_000));
                return true;
            }
            let dx = from.x - hit.frame_world_pos.x;
            let dz = from.z - hit.frame_world_pos.z;
            if dx * dx + dz * dz < dist_sq_limit {
                self.obstacle = hit.owner_id;
                if !hit.door_locked {
                    return true;
                }
                self.mark_node_blocked(self.node_index, game_time.saturating_add(30_000));
                return true;
            }
        }
        false
    }

    fn mark_node_blocked(&mut self, idx: usize, until_time: u32) {
        self.state = AIPATH_BLOCKED;
        if let Some(node) = self.nodes.get(idx) {
            self.blocked.node = node.web_node;
            self.blocked.blocked_node = node.web_node;
        }
        self.blocked.conn = BLOCKED_CON_NODE;
        self.blocked.time = until_time;
    }

    fn pick_nearer_hit(
        &self,
        from: Vec3,
        obj: AiDynamicHit,
        obj2: Option<AiDynamicHit>,
        host: &dyn AiPathCollisionHost,
    ) -> Option<(AiDynamicHit, Vec<Vec2>)> {
        let chosen = match obj2 {
            Some(o2) if o2.coll_id != obj.coll_id => {
                let d1 = obj.hit_pos.sub(from).square();
                let d2 = o2.hit_pos.sub(from).square();
                if d1 < d2 {
                    obj
                } else {
                    o2
                }
            }
            _ => obj,
        };
        let pts = host.get_bound_points_2d(&chosen)?;
        if pts.is_empty() {
            return None;
        }
        Some((chosen, pts))
    }

    fn find_angle_extrema(pts: &[Vec2], pos: Vec2, ndir: Vec2) -> Option<(usize, usize)> {
        let mut min_ang = 666.0_f32;
        let mut max_ang = -666.0_f32;
        let mut min_i = 0usize;
        let mut max_i = 0usize;
        let mut found = false;
        for (i, &pt) in pts.iter().enumerate() {
            let d = pt.sub(pos);
            let len = d.magnitude();
            if len <= 0.3 {
                continue;
            }
            let dn = d.scale(1.0 / len);
            let ang = angle_to_2(ndir, dn);
            if ang <= min_ang {
                min_ang = ang;
                min_i = i;
                found = true;
            }
            if ang >= max_ang {
                max_ang = ang;
                max_i = i;
                found = true;
            }
        }
        if found {
            Some((min_i, max_i))
        } else {
            None
        }
    }

    fn select_evasion_corner(
        &mut self,
        hit: AiDynamicHit,
        pts: &[Vec2],
        ctx: EvadeCornerCtx,
    ) -> (usize, bool) {
        if let Some(oa) = hit.owner_id {
            if let Some(ev) = self.evading.iter_mut().find(|e| e.actor_id == oa) {
                if ev.time == ctx.game_time && ev.depth < ctx.depth {
                    ev.side = if ev.side == AIEVADE_LEFT {
                        AIEVADE_RIGHT
                    } else {
                        AIEVADE_LEFT
                    };
                }
                let sel = if ev.side == AIEVADE_LEFT {
                    ctx.max_i
                } else {
                    ctx.min_i
                };
                return (sel, true);
            }
            if hit.owner_type == Some(AiActorType::Car) {
                let mut matched_side = None;
                for other in &self.evading {
                    if other.actor_type != AiActorType::Car {
                        continue;
                    }
                    let dist = other.world_pos.sub(hit.frame_world_pos).magnitude()
                        - hit.car_bsphere_radius
                        - other.car_bsphere_radius;
                    if dist < 0.0 {
                        matched_side = Some(other.side);
                        break;
                    }
                }
                if let Some(side) = matched_side {
                    if self.evading.len() < MAX_EVADING_ACTORS {
                        self.evading.push(AiActorEvading {
                            actor_id: oa,
                            actor_type: AiActorType::Car,
                            world_pos: hit.frame_world_pos,
                            car_bsphere_radius: hit.car_bsphere_radius,
                            time: ctx.game_time,
                            depth: ctx.depth,
                            side,
                        });
                    }
                    let sel = if side == AIEVADE_LEFT {
                        ctx.max_i
                    } else {
                        ctx.min_i
                    };
                    return (sel, true);
                }
            }
        }
        let mut sel = ctx.min_i;
        if ctx.depth == 0 {
            let q = ctx.pos.add(ctx.dir);
            let dmax = q.sub(pts[ctx.max_i]).magnitude();
            let dmin = q.sub(pts[ctx.min_i]).magnitude();
            let pick_max = if ctx.prefer_max_on_tie {
                dmax - dmin <= 0.0
            } else {
                dmax - dmin < 0.0
            };
            if pick_max {
                sel = ctx.max_i;
            }
        }
        (sel, false)
    }

    fn record_evading_if_new(
        &mut self,
        hit: AiDynamicHit,
        sel: usize,
        max_i: usize,
        depth: u32,
        game_time: u32,
    ) {
        let Some(oa) = hit.owner_id else {
            return;
        };
        if self.evading.iter().any(|e| e.actor_id == oa) || self.evading.len() >= MAX_EVADING_ACTORS
        {
            return;
        }
        let side = if sel != max_i {
            AIEVADE_RIGHT
        } else {
            AIEVADE_LEFT
        };
        self.evading.push(AiActorEvading {
            actor_id: oa,
            actor_type: hit.owner_type.unwrap_or(AiActorType::Other),
            world_pos: hit.frame_world_pos,
            car_bsphere_radius: hit.car_bsphere_radius,
            time: game_time,
            depth,
            side,
        });
    }

    /// Faithful port of `ai_path::GetSpecNodeA` (`game/ai/jp_ai_checkpoints.cpp`).
    ///
    /// Recursively locates an obstacle-avoidance waypoint projected onto `plane`, checking
    /// web-connection bounds (`isInConnection`) and static geometry along both candidate corners.
    pub fn get_spec_node_a(
        &mut self,
        query: SpecNodeQuery,
        plane: Plane,
        host: &mut dyn AiPathCollisionHost,
    ) {
        let SpecNodeQuery {
            from,
            to,
            walker,
            depth,
            ignore_actor,
        } = query;
        if depth > MAX_SPEC_DEPTH || !from.is_finite() || !to.is_finite() || !plane.is_finite() {
            return;
        }
        let mut side = to.cross(UP);
        let len = side.magnitude();
        if !len.is_finite() || len <= 0.001 {
            return;
        }
        side = side.scale(0.24 / len);

        let (mut obj, mut obj2) = self.probe_dynamic_pair(from, side, to, ignore_actor, host);
        let game_time = host.game_time();
        if self.handle_door_hit(&mut obj, from, walker, 9.0, game_time) {
            return;
        }
        if self.handle_door_hit(&mut obj2, from, walker, 9.0, game_time) {
            return;
        }
        let primary = match (obj, obj2) {
            (Some(a), _) => a,
            (None, Some(b)) => b,
            (None, None) => return,
        };
        let Some((chosen, pts)) = self.pick_nearer_hit(from, primary, obj2, host) else {
            return;
        };

        let pos2 = Vec2::new(from.x, from.z);
        let dir2 = Vec2::new(to.x, to.z);
        let ndir = dir2.normalized();
        if !host.must_evade(chosen.owner_id, pos2, dir2) {
            return;
        }
        let Some((min_i, max_i)) = Self::find_angle_extrema(&pts, pos2, ndir) else {
            return;
        };

        let mut blk_max = false;
        let mut blk_min = false;
        if self.node_index > 0 && self.node_index < self.nodes.len() {
            let prev_wn = self.nodes[self.node_index - 1].web_node;
            let cur_wn = self.nodes[self.node_index].web_node;
            if let (Some(prev), Some(cur)) =
                (self.web_nodes.get(prev_wn), self.web_nodes.get(cur_wn))
            {
                if !Self::is_in_connection(
                    prev.pos,
                    cur.pos,
                    pts[max_i],
                    prev.width * 0.01,
                    cur.width * 0.01,
                ) {
                    let dv = Vec3::new(pts[max_i].x, from.y + 0.5, pts[max_i].y).sub(from);
                    if host.test_line_h_static(from, dv) {
                        blk_max = true;
                    }
                }
                if !Self::is_in_connection(
                    prev.pos,
                    cur.pos,
                    pts[min_i],
                    prev.width * 0.01,
                    cur.width * 0.01,
                ) {
                    let dv = Vec3::new(pts[min_i].x, from.y + 0.5, pts[min_i].y).sub(from);
                    if host.test_line_h_static(from, dv) {
                        blk_min = true;
                    }
                }
            }
        }

        let (sel, already_recorded) = if blk_max {
            if blk_min {
                let mut delay = 10_000_u32;
                if chosen.owner_type == Some(AiActorType::Entity) {
                    if let Some(oa) = chosen.owner_id {
                        host.on_entity_step_away(oa, walker.id);
                    }
                    delay = 1_000;
                }
                self.state = AIPATH_BLOCKED;
                self.blocked.time = 0;
                if self.node_index > 0 && self.node_index < self.nodes.len() {
                    let prev_wn = self.nodes[self.node_index - 1].web_node;
                    let cur_wn = self.nodes[self.node_index].web_node;
                    self.blocked.node = prev_wn;
                    self.blocked.blocked_node = cur_wn;
                    if let Some(wn) = self.web_nodes.get(prev_wn) {
                        if let Some(j) = wn.conns.iter().position(|&c| c == cur_wn) {
                            self.blocked.conn = j as u32;
                            self.blocked.time = game_time.saturating_add(delay);
                        }
                    }
                }
                return;
            }
            (min_i, false)
        } else if blk_min {
            (max_i, false)
        } else {
            self.select_evasion_corner(
                chosen,
                &pts,
                EvadeCornerCtx {
                    pos: pos2,
                    dir: dir2,
                    min_i,
                    max_i,
                    depth,
                    game_time,
                    prefer_max_on_tie: false,
                },
            )
        };
        if !already_recorded {
            self.record_evading_if_new(chosen, sel, max_i, depth, game_time);
        }

        let wy = if plane.normal.y.abs() > MRG_ZERO {
            -((pts[sel].x * plane.normal.x + pts[sel].y * plane.normal.z + plane.d)
                / plane.normal.y)
        } else {
            from.y
        };
        let w = Vec3::new(pts[sel].x, wy, pts[sel].y);
        let dv = w.sub(from);
        self.obstacle = chosen.owner_id;
        self.obstacle_corner = sel;
        if chosen.owner_id.is_some() {
            self.obstacle_pos = chosen.frame_world_pos;
        }
        self.get_spec_node_a(
            SpecNodeQuery {
                from,
                to: dv,
                walker,
                depth: depth + 1,
                ignore_actor: chosen.owner_id,
            },
            plane,
            host,
        );
        if self.spec_found || self.specnodes.len() >= MAX_SPEC_NODES {
            return;
        }
        self.specnodes.push(AiPathSpecNode {
            pos: w,
            unknown_c: 1,
            actor_id: chosen.owner_id,
            coll_id: primary.coll_id,
        });
        self.spec_found = true;
    }

    /// Faithful port of `ai_path::GetSpecNodeB` (`game/ai/jp_ai_checkpoints.cpp`).
    ///
    /// Variant B tests static occlusion directly at `hit_y + 0.5` without checking
    /// `isInConnection`, uses `9.0` vs `2.25` door radii on the two probes, and only
    /// populates `blocked` when `node_index == 0`.
    pub fn get_spec_node_b(
        &mut self,
        query: SpecNodeQuery,
        plane: Plane,
        host: &mut dyn AiPathCollisionHost,
    ) {
        let SpecNodeQuery {
            from,
            to,
            walker,
            depth,
            ignore_actor,
        } = query;
        if depth > MAX_SPEC_DEPTH || !from.is_finite() || !to.is_finite() || !plane.is_finite() {
            return;
        }
        let mut right = to.cross(UP);
        let len = right.magnitude();
        if !len.is_finite() || len < 0.001 {
            return;
        }
        right = right.scale(0.24 / len);

        let (mut obj, mut obj2) = self.probe_dynamic_pair(from, right, to, ignore_actor, host);
        let game_time = host.game_time();
        if self.handle_door_hit(&mut obj, from, walker, 9.0, game_time) {
            return;
        }
        if self.handle_door_hit(&mut obj2, from, walker, 2.25, game_time) {
            return;
        }
        let primary = match (obj, obj2) {
            (Some(a), _) => a,
            (None, Some(b)) => b,
            (None, None) => return,
        };
        let Some((chosen, pts)) = self.pick_nearer_hit(from, primary, obj2, host) else {
            return;
        };

        let from2d = Vec2::new(from.x, from.z);
        let to2d = Vec2::new(to.x, to.z);
        let dir2d = to2d.normalized();
        if !host.must_evade(chosen.owner_id, from2d, to2d) {
            return;
        }
        let Some((imin, imax)) = Self::find_angle_extrema(&pts, from2d, dir2d) else {
            return;
        };

        let ey = chosen.frame_world_pos.y + 0.5;
        let blocked_a =
            host.test_line_h_static(from, Vec3::new(pts[imax].x, ey, pts[imax].y).sub(from));
        let blocked_b =
            host.test_line_h_static(from, Vec3::new(pts[imin].x, ey, pts[imin].y).sub(from));

        let (idx, already_recorded) = if blocked_a {
            if blocked_b {
                let mut delay = 10_000_u32;
                if chosen.owner_type == Some(AiActorType::Entity) {
                    if let Some(oa) = chosen.owner_id {
                        host.on_entity_step_away(oa, walker.id);
                    }
                    delay = 1_000;
                }
                self.state = AIPATH_BLOCKED;
                self.blocked.time = 0;
                if self.node_index == 0 {
                    self.mark_node_blocked(0, game_time.saturating_add(delay));
                }
            }
            (imin, false)
        } else if !blocked_b {
            self.select_evasion_corner(
                chosen,
                &pts,
                EvadeCornerCtx {
                    pos: from2d,
                    dir: to2d,
                    min_i: imin,
                    max_i: imax,
                    depth,
                    game_time,
                    prefer_max_on_tie: false,
                },
            )
        } else {
            (imax, false)
        };
        if !already_recorded {
            self.record_evading_if_new(chosen, idx, imax, depth, game_time);
        }

        let cy = if plane.normal.y.abs() > MRG_ZERO {
            -((pts[idx].y * plane.normal.z + pts[idx].x * plane.normal.x + plane.d)
                / plane.normal.y)
        } else {
            from.y
        };
        let corner = Vec3::new(pts[idx].x, cy, pts[idx].y);
        let dir = corner.sub(from);
        self.obstacle = chosen.owner_id;
        self.obstacle_corner = idx;
        if chosen.owner_id.is_some() {
            self.obstacle_pos = chosen.frame_world_pos;
        }
        self.get_spec_node_b(
            SpecNodeQuery {
                from,
                to: dir,
                walker,
                depth: depth + 1,
                ignore_actor: chosen.owner_id,
            },
            plane,
            host,
        );
        if self.spec_found || self.specnodes.len() >= MAX_SPEC_NODES {
            return;
        }
        self.specnodes.push(AiPathSpecNode {
            pos: corner,
            unknown_c: 1,
            actor_id: chosen.owner_id,
            coll_id: primary.coll_id,
        });
        self.spec_found = true;
    }

    /// Faithful port of `ai_path::GetSpecNodeC` (`game/ai/jp_ai_checkpoints.cpp`).
    ///
    /// Variant C works without a ground plane, validates corners against `nodes[0]`'s
    /// checkpoint radius via `isInCheckpoint`, uses `2.25` door radii on both probes,
    /// blocks for `15000` ms when both sides are occluded, and stores `y = from.y - 0.3`.
    pub fn get_spec_node_c(&mut self, query: SpecNodeQuery, host: &mut dyn AiPathCollisionHost) {
        let SpecNodeQuery {
            from,
            to,
            walker,
            depth,
            ignore_actor,
        } = query;
        if depth > MAX_SPEC_DEPTH || !from.is_finite() || !to.is_finite() {
            return;
        }
        let mut right = to.cross(UP);
        let len = right.magnitude();
        if !len.is_finite() || len < 0.001 {
            return;
        }
        right = right.scale(0.24 / len);

        let (mut obj, mut obj2) = self.probe_dynamic_pair(from, right, to, ignore_actor, host);
        let game_time = host.game_time();
        if self.handle_door_hit(&mut obj, from, walker, 2.25, game_time) {
            return;
        }
        if self.handle_door_hit(&mut obj2, from, walker, 2.25, game_time) {
            return;
        }
        let primary = match (obj, obj2) {
            (Some(a), _) => a,
            (None, Some(b)) => b,
            (None, None) => return,
        };
        let Some((chosen, pts)) = self.pick_nearer_hit(from, primary, obj2, host) else {
            return;
        };

        let from2 = Vec2::new(from.x, from.z);
        let to2 = Vec2::new(to.x, to.z);
        let dir2 = to2.normalized();
        if !host.must_evade(chosen.owner_id, from2, to2) {
            return;
        }
        let Some((min_idx, max_idx)) = Self::find_angle_extrema(&pts, from2, dir2) else {
            return;
        };

        let mut max_blocked = false;
        let mut min_blocked = false;
        let obj_y = chosen.frame_world_pos.y;
        if let Some(first_node) = self.nodes.first() {
            if let Some(wnode) = self.web_nodes.get(first_node.web_node) {
                let rad = wnode.width * 0.01;
                if !Self::is_in_checkpoint(wnode.pos, pts[max_idx], rad) {
                    let pt = Vec3::new(pts[max_idx].x, obj_y + 0.5, pts[max_idx].y);
                    if host.test_line_h_static(from, pt.sub(from)) {
                        max_blocked = true;
                    }
                }
                if !Self::is_in_checkpoint(wnode.pos, pts[min_idx], rad) {
                    let pt = Vec3::new(pts[min_idx].x, obj_y + 0.5, pts[min_idx].y);
                    if host.test_line_h_static(from, pt.sub(from)) {
                        min_blocked = true;
                    }
                }
            }
        }

        let (idx, already_recorded) = if max_blocked {
            if !min_blocked {
                (min_idx, false)
            } else {
                let mut delay = 15_000_u32;
                if chosen.owner_type == Some(AiActorType::Entity) {
                    if let Some(oa) = chosen.owner_id {
                        host.on_entity_step_away(oa, walker.id);
                    }
                    delay = 1_000;
                }
                self.mark_node_blocked(0, game_time.saturating_add(delay));
                return;
            }
        } else if min_blocked {
            (max_idx, false)
        } else {
            self.select_evasion_corner(
                chosen,
                &pts,
                EvadeCornerCtx {
                    pos: from2,
                    dir: to2,
                    min_i: min_idx,
                    max_i: max_idx,
                    depth,
                    game_time,
                    prefer_max_on_tie: true,
                },
            )
        };
        if !already_recorded {
            self.record_evading_if_new(chosen, idx, max_idx, depth, game_time);
        }

        let np = Vec3::new(pts[idx].x, from.y, pts[idx].y);
        let dir = np.sub(from);
        self.obstacle = chosen.owner_id;
        self.obstacle_corner = idx;
        let spos = Vec3::new(np.x, np.y - 0.3, np.z);
        if chosen.owner_id.is_some() {
            self.obstacle_pos = chosen.frame_world_pos;
        }
        self.get_spec_node_c(
            SpecNodeQuery {
                from,
                to: dir,
                walker,
                depth: depth + 1,
                ignore_actor: chosen.owner_id,
            },
            host,
        );
        if self.spec_found || self.specnodes.len() >= MAX_SPEC_NODES {
            return;
        }
        self.specnodes.push(AiPathSpecNode {
            pos: spos,
            unknown_c: 1,
            actor_id: chosen.owner_id,
            coll_id: primary.coll_id,
        });
        self.spec_found = true;
    }
}

// ---------------------------------------------------------------------------
// 13. ai_action_manager::DestroyAction (RVA 0x124750 / VA 0x00524750)
// ---------------------------------------------------------------------------

pub const AIACTION_MOVE: u32 = 0x00;
pub const AIACTION_FOLLOW: u32 = 0x01;
pub const AIACTION_UNKNOWN_2: u32 = 0x02;
pub const AIACTION_POSETO: u32 = 0x03;
pub const AIACTION_UNKNOWN_4: u32 = 0x04;
pub const AIACTION_TURNTO: u32 = 0x05;
pub const AIACTION_FIRE: u32 = 0x06;
pub const AIACTION_OPENDOOR: u32 = 0x07;
pub const AIACTION_FOLLOWLINK: u32 = 0x08;
pub const AIACTION_BLOCKEDWAY: u32 = 0x09;
pub const AIACTION_RUNAWAYDIST: u32 = 0x0a;
pub const AIACTION_SIDELOOK: u32 = 0x0b;
pub const AIACTION_BACKLOOK: u32 = 0x0c;
pub const AIACTION_UNLINK: u32 = 0x0d;
pub const AIACTION_UNKNOWN_E: u32 = 0x0e;
pub const AIACTION_UNKNOWN_F: u32 = 0x0f;
pub const AIACTION_RUNCLOSERTO: u32 = 0x10;
pub const AIACTION_LOOKAROUND: u32 = 0x11;
pub const AIACTION_FREEZE: u32 = 0x12;
pub const AIACTION_CLOSEDOOR: u32 = 0x13;
pub const AIACTION_MOVETOCAR: u32 = 0x14;
pub const AIACTION_STEPAWAY: u32 = 0x15;
pub const AIACTION_STRAFE: u32 = 0x16;
pub const AIACTION_JUMP: u32 = 0x17;
pub const AIACTION_CORNERTAKEPOS: u32 = 0x18;
pub const AIACTION_CORNERLOOK: u32 = 0x19;
pub const AIACTION_CORNERCOVERFIRE: u32 = 0x1a;
pub const AIACTION_CORNERFIRE: u32 = 0x1b;
pub const AIACTION_CORNERFIGHT: u32 = 0x1c;
pub const AIACTION_CROUCHFIGHT: u32 = 0x1d;
pub const AIACTION_NORMALFIGHT: u32 = 0x1e;
pub const AIACTION_BARRICADEFIGHT: u32 = 0x1f;
pub const AIACTION_FOLLOWINRAIL: u32 = 0x20;
pub const AIACTION_POLICEACTION: u32 = 0x21;
pub const AIACTION_SEARCH: u32 = 0x22;
pub const AIACTION_KICKDRIVER: u32 = 0x23;
pub const AIACTION_HOSTILECOVERAGE: u32 = 0x24;
pub const AIACTION_CARJUMP: u32 = 0x25;
pub const AIACTION_CARSTOP: u32 = 0x26;
pub const AIACTION_CARAIM: u32 = 0x27;
pub const AIACTION_POLICECALL: u32 = 0x28;
pub const AIACTION_STRAFEHIM: u32 = 0x29;
pub const AIACTION_STRAFEBEWARE: u32 = 0x2a;

#[derive(Debug, Clone, PartialEq)]
pub enum AiActionParams {
    WithPath(Option<AiPath>),
    HostileCoverage { actors: Option<Vec<u32>> },
    Plain,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AiAction {
    pub uid: u32,
    pub action_type: u32,
    pub params: Option<AiActionParams>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DestroyActionSummary {
    pub action_type: u32,
    pub path_destroyed: bool,
    pub actors_cleared: usize,
    pub params_freed: bool,
    pub action_freed: bool,
}

#[derive(Debug, Clone, Default)]
pub struct AiActionManager {
    pub uid: u32,
    pub destroyed_actions: u64,
    pub destroyed_paths: u64,
    pub cleared_actor_refs: u64,
}

impl AiActionManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Faithful port of `ai_action_manager::DestroyAction` (`game/ai/jp_ai_entity.cpp`).
    ///
    /// Dispatches on all `AIACTION_*` codes: destroys and frees owned `AiPath` instances
    /// for the 15 path-owning job types, clears and frees the actor list for
    /// `AIACTION_HOSTILECOVERAGE`, frees typed parameter blocks for all handled action
    /// types, and frees the `AiAction` itself.
    pub fn destroy_action(&mut self, mut action: AiAction) -> DestroyActionSummary {
        let mut summary = DestroyActionSummary {
            action_type: action.action_type,
            path_destroyed: false,
            actors_cleared: 0,
            params_freed: false,
            action_freed: true,
        };

        match action.action_type {
            AIACTION_MOVE
            | AIACTION_FOLLOW
            | AIACTION_FOLLOWLINK
            | AIACTION_RUNAWAYDIST
            | AIACTION_RUNCLOSERTO
            | AIACTION_LOOKAROUND
            | AIACTION_MOVETOCAR
            | AIACTION_CORNERTAKEPOS
            | AIACTION_NORMALFIGHT
            | AIACTION_POLICEACTION
            | AIACTION_SEARCH
            | AIACTION_KICKDRIVER
            | AIACTION_CARSTOP
            | AIACTION_CARAIM
            | AIACTION_POLICECALL => {
                if let Some(AiActionParams::WithPath(maybe_path)) = action.params.take() {
                    if let Some(mut path) = maybe_path {
                        path.destroy();
                        summary.path_destroyed = true;
                        self.destroyed_paths = self.destroyed_paths.saturating_add(1);
                    }
                    summary.params_freed = true;
                }
            }
            AIACTION_HOSTILECOVERAGE => {
                if let Some(AiActionParams::HostileCoverage { mut actors }) = action.params.take() {
                    if let Some(mut list) = actors.take() {
                        summary.actors_cleared = list.len();
                        self.cleared_actor_refs =
                            self.cleared_actor_refs.saturating_add(list.len() as u64);
                        list.clear();
                    }
                    summary.params_freed = true;
                }
            }
            AIACTION_TURNTO
            | AIACTION_POSETO
            | AIACTION_FIRE
            | AIACTION_BLOCKEDWAY
            | AIACTION_SIDELOOK
            | AIACTION_BACKLOOK
            | AIACTION_UNLINK
            | AIACTION_UNKNOWN_E
            | AIACTION_UNKNOWN_F
            | AIACTION_FREEZE
            | AIACTION_STEPAWAY
            | AIACTION_STRAFE
            | AIACTION_JUMP
            | AIACTION_CORNERLOOK
            | AIACTION_CORNERCOVERFIRE
            | AIACTION_CORNERFIRE
            | AIACTION_CORNERFIGHT
            | AIACTION_CROUCHFIGHT
            | AIACTION_BARRICADEFIGHT
            | AIACTION_FOLLOWINRAIL
            | AIACTION_CARJUMP
            | AIACTION_STRAFEHIM
            | AIACTION_STRAFEBEWARE => {
                summary.params_freed = action.params.take().is_some();
            }
            _ => {
                // Unknown or parameterless actions (`OPENDOOR`, `CLOSEDOOR`, `UNKNOWN_2`,
                // `UNKNOWN_4`, etc.): switch does nothing; action itself is still freed.
            }
        }

        self.destroyed_actions = self.destroyed_actions.saturating_add(1);
        drop(action);
        summary
    }
}

// ---------------------------------------------------------------------------
// 14. C_Break_plain_glass::CutMesh (RVA 0x162780 / VA 0x00562780)
// ---------------------------------------------------------------------------

pub const GLASS_MAX_FACES: usize = 200;
pub const GLASS_MAX_INPUT_FACES: usize = 16_384;
pub const GLASS_MAX_CUT_PASSES: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TriFace {
    pub vi: [u16; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GlassVertex {
    pub pos: Vec3,
    pub normal: Vec3,
    pub u: f32,
    pub v: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct GlassMaterial {
    pub name: String,
    pub diffuse: Vec3,
    pub opacity: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct GlassSourceMesh {
    pub material: GlassMaterial,
    pub vertices: Vec<GlassVertex>,
    pub faces: Vec<TriFace>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BreakPlainGlass;

impl BreakPlainGlass {
    pub const fn new() -> Self {
        Self
    }

    /// Faithful port of `C_Break_plain_glass::CutMesh` (`game/vehicles/VE_BreakageGlass.cpp`).
    ///
    /// Duplicates the LOD0 face-group material, keeps only faces aligned with the first
    /// face's normal (`dot > 0`), unshares vertices and transforms positions by `matrix`,
    /// then subdivides any face with perimeter `> 0.7` along its longest edge at a random
    /// split in `[0.25, 0.75)` until no face is cut or `faces.len() > 200`.
    ///
    /// Note: Matches PC `Game.exe` where `normal.RotateByMatrix(m)` is called without
    /// storing back the rotated normal.
    pub fn cut_mesh<R: FnMut() -> u32>(
        &self,
        source: &GlassSourceMesh,
        matrix: &Mat4,
        out_faces: &mut Vec<TriFace>,
        out_verts: &mut Vec<GlassVertex>,
        out_mat: &mut GlassMaterial,
        mut next_rand: R,
    ) -> bool {
        if !matrix.is_finite()
            || source.faces.is_empty()
            || source.faces.len() > GLASS_MAX_INPUT_FACES
            || source.vertices.is_empty()
        {
            return false;
        }
        let first_vi = source.faces[0].vi[0] as usize;
        let Some(first_vert) = source.vertices.get(first_vi) else {
            return false;
        };
        let ref_normal = first_vert.normal;
        if !ref_normal.is_finite() {
            return false;
        }

        let mut list = Vec::new();
        for (i, face) in source.faces.iter().enumerate() {
            let Some(v0) = source.vertices.get(face.vi[0] as usize) else {
                return false;
            };
            if source.vertices.get(face.vi[1] as usize).is_none()
                || source.vertices.get(face.vi[2] as usize).is_none()
            {
                return false;
            }
            if v0.normal.dot(ref_normal) > 0.0 {
                list.push(i);
            }
        }

        let initial_vert_count = match list.len().checked_mul(3) {
            Some(n) if n <= usize::from(u16::MAX) => n,
            _ => return false,
        };
        let mut staged_faces = Vec::new();
        let mut staged_verts = Vec::new();
        if staged_faces.try_reserve_exact(list.len()).is_err()
            || staged_verts.try_reserve_exact(initial_vert_count).is_err()
        {
            return false;
        }

        for (i, &face_idx) in list.iter().enumerate() {
            let base = (i * 3) as u16;
            staged_faces.push(TriFace {
                vi: [base, base + 1, base + 2],
            });
            let src_face = source.faces[face_idx];
            staged_verts.push(source.vertices[src_face.vi[0] as usize]);
            staged_verts.push(source.vertices[src_face.vi[1] as usize]);
            staged_verts.push(source.vertices[src_face.vi[2] as usize]);
        }

        for v in staged_verts.iter_mut().rev() {
            v.pos = v.pos.transform(matrix);
            let _ = v.normal.rotate_by_matrix(matrix);
        }

        for _pass in 0..GLASS_MAX_CUT_PASSES {
            let mut cut = false;
            let mut i = staged_faces.len();
            while i > 0 {
                i -= 1;
                if staged_faces.len() > GLASS_MAX_FACES {
                    break;
                }
                let face = staged_faces[i];
                let va = staged_verts[face.vi[0] as usize];
                let vb = staged_verts[face.vi[1] as usize];
                let vc = staged_verts[face.vi[2] as usize];
                let a = va.pos;
                let b = vb.pos;
                let c = vc.pos;
                let l1 = a.sub(b).magnitude();
                let l2 = b.sub(c).magnitude();
                let l3 = c.sub(a).magnitude();
                if l1.is_finite() && l2.is_finite() && l3.is_finite() && (l2 + l3 + l1) > 0.7 {
                    let Ok(new_vi) = u16::try_from(staged_verts.len()) else {
                        break;
                    };
                    let longest = if l1 > l2 {
                        if l1 > l3 {
                            0
                        } else {
                            2
                        }
                    } else if l2 > l3 {
                        1
                    } else {
                        2
                    };
                    let t = ((next_rand() % 100) as f32 * 0.01) * 0.5 + 0.25;
                    let (nv, f1, f2) = match longest {
                        0 => (
                            GlassVertex {
                                pos: a.add(b.sub(a).scale(t)),
                                normal: va.normal.add(vb.normal).normalized(),
                                u: (vb.u - va.u) * t + va.u,
                                v: (vb.v - va.v) * t + va.v,
                            },
                            TriFace {
                                vi: [face.vi[0], new_vi, face.vi[2]],
                            },
                            TriFace {
                                vi: [new_vi, face.vi[1], face.vi[2]],
                            },
                        ),
                        1 => (
                            GlassVertex {
                                pos: b.add(c.sub(b).scale(t)),
                                normal: vb.normal.add(vc.normal).normalized(),
                                u: (vc.u - vb.u) * t + vb.u,
                                v: (vc.v - vb.v) * t + vb.v,
                            },
                            TriFace {
                                vi: [face.vi[0], face.vi[1], new_vi],
                            },
                            TriFace {
                                vi: [new_vi, face.vi[2], face.vi[0]],
                            },
                        ),
                        _ => (
                            GlassVertex {
                                pos: c.add(a.sub(c).scale(t)),
                                normal: vc.normal.add(va.normal).normalized(),
                                u: (va.u - vc.u) * t + vc.u,
                                v: (va.v - vc.v) * t + vc.v,
                            },
                            TriFace {
                                vi: [face.vi[0], face.vi[1], new_vi],
                            },
                            TriFace {
                                vi: [face.vi[1], face.vi[2], new_vi],
                            },
                        ),
                    };
                    staged_faces.push(f1);
                    staged_faces[i] = f2;
                    staged_verts.push(nv);
                    cut = true;
                }
            }
            if staged_faces.len() > GLASS_MAX_FACES || !cut {
                break;
            }
        }

        // Atomic commit to caller outputs.
        *out_mat = source.material.clone();
        out_faces.extend(staged_faces);
        out_verts.extend(staged_verts);
        true
    }
}

// ---------------------------------------------------------------------------
// 15. G_IndicatorsClass::OutText (RVA 0x203880 / VA 0x00603880)
// ---------------------------------------------------------------------------

pub const OUTTEXT_UNDERLINE: u32 = 0x01;
pub const OUTTEXT_CENTER: u32 = 0x02;
pub const OUTTEXT_RIGHT: u32 = 0x04;
pub const OUTTEXT_INDENT: u32 = 0x08;
pub const OUTTEXT_FIT: u32 = 0x10;
pub const OUTTEXT_MAX_CHARS: usize = 100;
pub const OUTTEXT_UNDERLINE_COLOR: u32 = 0x7fff_0000;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FontGlyph {
    pub width: f32,
    pub u: f32,
    pub v: f32,
    pub u1: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IndicatorFont {
    pub top: f32,
    pub height: f32,
    pub width: f32,
    pub spacing: f32,
    pub tex_height: f32,
    pub texture_id: u32,
    pub chars: Vec<FontGlyph>,
    pub transtable: Vec<u16>,
}

impl Default for IndicatorFont {
    fn default() -> Self {
        Self::new()
    }
}

impl IndicatorFont {
    pub fn new() -> Self {
        Self {
            top: 0.0,
            height: 1.0,
            width: 1.0,
            spacing: 0.0,
            tex_height: 0.0625,
            texture_id: 0,
            chars: vec![FontGlyph::default(); 256],
            transtable: (0..256u16).collect(),
        }
    }

    pub fn glyph(&self, idx: usize) -> FontGlyph {
        self.chars.get(idx).copied().unwrap_or_default()
    }

    pub fn translate(&self, code_byte: u8) -> u16 {
        self.transtable
            .get(usize::from(code_byte))
            .copied()
            .unwrap_or(u16::from(code_byte))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TlVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rhw: f32,
    pub color: u32,
    pub u: f32,
    pub v: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextDrawCall {
    pub texture_id: Option<u32>,
    pub is_line_list: bool,
    pub primitive_count: usize,
    pub vertices: Vec<TlVertex>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutTextStyle {
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
    pub color: u32,
    pub flags: u32,
    pub font: usize,
    pub stop_chars: Option<usize>,
}

impl Default for OutTextStyle {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            sx: 0.0,
            sy: 16.0,
            color: 0xffff_ffff,
            flags: 0,
            font: 0,
            stop_chars: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct IndicatorsRenderer {
    pub fonts: Vec<IndicatorFont>,
    pub draw_calls: Vec<TextDrawCall>,
    pub unicode_to_cp: HashMap<char, u8>,
}

impl IndicatorsRenderer {
    pub fn new() -> Self {
        Self::default()
    }

    fn map_char_to_code_byte(&self, ch: char) -> u8 {
        if let Some(&b) = self.unicode_to_cp.get(&ch) {
            return b;
        }
        let cp = ch as u32;
        if cp <= 0xff {
            cp as u8
        } else {
            b'?'
        }
    }

    /// Port of `G_IndicatorsClass::TextSize` (`0x6036d0`) used by `OutText`.
    pub fn text_size(
        &self,
        text: &str,
        size: f32,
        font_idx: usize,
        stop_chars: Option<usize>,
    ) -> f32 {
        let Some(f) = self.fonts.get(font_idx) else {
            return 0.0;
        };
        if !size.is_finite() {
            return 0.0;
        }
        let spacing = size * f.spacing;
        let char_scale = size * f.width;
        let mut width = 0.0_f32;
        for (idx, ch) in text.chars().enumerate() {
            if let Some(limit) = stop_chars {
                if idx >= limit {
                    break;
                }
            }
            let raw = self.map_char_to_code_byte(ch);
            if raw == 0 {
                break;
            }
            let c = (f.translate(raw) & 0xff) as usize;
            let glyph = f.glyph(c);
            if glyph.width < 0.001 {
                width += char_scale * 0.3;
            } else {
                width += char_scale * glyph.width - spacing;
            }
        }
        width + spacing
    }

    fn push_quad(
        verts: &mut Vec<TlVertex>,
        rect: [f32; 4],
        color: u32,
        glyph: FontGlyph,
        tex_height: f32,
    ) {
        let [x, y, w, h] = rect;
        verts.push(TlVertex {
            x,
            y,
            z: 0.0,
            rhw: 1.0,
            color,
            u: glyph.u,
            v: glyph.v,
        });
        verts.push(TlVertex {
            x: x + w,
            y,
            z: 0.0,
            rhw: 1.0,
            color,
            u: glyph.u1,
            v: glyph.v,
        });
        verts.push(TlVertex {
            x,
            y: y + h,
            z: 0.0,
            rhw: 1.0,
            color,
            u: glyph.u,
            v: tex_height + glyph.v,
        });
        verts.push(TlVertex {
            x: x + w,
            y: y + h,
            z: 0.0,
            rhw: 1.0,
            color,
            u: glyph.u1,
            v: tex_height + glyph.v,
        });
    }

    /// Faithful port of `G_IndicatorsClass::OutText` (`game/ui/g_indicators.cpp`).
    ///
    /// Lays out and submits textured character quads (including composite accented glyphs
    /// where `transtable[c] > 0xff`, with `0x8000` vertical offset), handles alignment,
    /// indentation, horizontal fit scaling, and optional red double-line underline,
    /// returning the final pen X position.
    pub fn out_text(&mut self, text: Option<&str>, style: OutTextStyle) -> f32 {
        let Some(text) = text else {
            return style.x;
        };
        if !style.x.is_finite()
            || !style.y.is_finite()
            || !style.sx.is_finite()
            || !style.sy.is_finite()
        {
            return style.x;
        }
        let Some(f) = self.fonts.get(style.font).cloned() else {
            return style.x;
        };

        let mut x = style.x;
        let mut y = style.y - style.sy * f.top;
        let tex_height = f.tex_height;
        let size = style.sy * f.height;
        let mut spacing = style.sy * f.spacing;
        let mut char_width = size * f.width;

        if (style.flags & (OUTTEXT_CENTER | OUTTEXT_RIGHT)) != 0 {
            let tsize = self.text_size(text, size, style.font, style.stop_chars);
            if (style.flags & OUTTEXT_CENTER) != 0 {
                x = x + style.sx * 0.5 - tsize * 0.5;
            } else {
                x = x + style.sx - tsize;
            }
        } else {
            if (style.flags & OUTTEXT_INDENT) != 0 {
                x += style.sy * 0.5;
            }
            if (style.flags & OUTTEXT_FIT) != 0 {
                let tsize = self.text_size(text, size, style.font, style.stop_chars);
                if tsize > MRG_ZERO {
                    if (style.flags & OUTTEXT_INDENT) != 0 {
                        if tsize > style.sx - style.sy {
                            let scale = (style.sx - style.sy) / tsize;
                            char_width *= scale;
                            spacing *= scale;
                        }
                    } else if tsize > style.sx {
                        let scale = style.sx / tsize;
                        char_width *= scale;
                        spacing *= scale;
                    }
                }
            }
        }

        let max_verts = OUTTEXT_MAX_CHARS * 4;
        let mut verts = Vec::new();
        if verts.try_reserve_exact(max_verts).is_err() {
            return x;
        }

        let mut cur_x = x;
        for (idx, ch_scalar) in text.chars().enumerate() {
            if let Some(limit) = style.stop_chars {
                if idx >= limit {
                    break;
                }
            }
            let c = self.map_char_to_code_byte(ch_scalar);
            if c == 0 {
                break;
            }
            let code = f.translate(c);
            if code > 0xff {
                let accent_code = ((code >> 8) & 0x7f) as usize;
                let base_code = (code & 0xff) as usize;
                let accent = f.glyph(accent_code);
                let ch = f.glyph(base_code);
                let accent_width = char_width * accent.width;
                let mut cy = y;
                let mut ax = cur_x;
                let mut ch_width = 0.0_f32;
                if ch.width >= 0.001 {
                    ch_width = char_width * ch.width;
                    ax = cur_x + (ch_width - accent_width) * 0.5;
                    if (code & 0x8000) != 0 {
                        cy = y - size * 0.12;
                    }
                }
                Self::push_quad(
                    &mut verts,
                    [ax, cy, accent_width, size],
                    style.color,
                    accent,
                    tex_height,
                );
                if verts.len() >= max_verts {
                    break;
                }
                if ch.width < 0.001 {
                    if base_code != 0 {
                        cur_x += size * 0.3;
                    } else {
                        cur_x += accent_width - spacing;
                    }
                    continue;
                }
                Self::push_quad(
                    &mut verts,
                    [cur_x, y, ch_width, size],
                    style.color,
                    ch,
                    tex_height,
                );
                if verts.len() >= max_verts {
                    break;
                }
                cur_x += ch_width - spacing;
            } else {
                let ch = f.glyph((code & 0xff) as usize);
                if ch.width < 0.001 {
                    cur_x += size * 0.3;
                } else {
                    let ch_width = char_width * ch.width;
                    Self::push_quad(
                        &mut verts,
                        [cur_x, y, ch_width, size],
                        style.color,
                        ch,
                        tex_height,
                    );
                    cur_x += ch_width - spacing;
                    if verts.len() >= max_verts {
                        break;
                    }
                }
            }
        }

        let num = verts.len();
        self.draw_calls.push(TextDrawCall {
            texture_id: Some(f.texture_id),
            is_line_list: false,
            primitive_count: num / 2,
            vertices: verts,
        });

        if (style.flags & OUTTEXT_UNDERLINE) != 0 {
            y += if style.font == 0 {
                size * 0.9
            } else {
                size * 0.8
            };
            let end = cur_x + spacing;
            let line0 = vec![
                TlVertex {
                    x,
                    y,
                    z: 0.0,
                    rhw: 1.0,
                    color: OUTTEXT_UNDERLINE_COLOR,
                    u: 0.0,
                    v: 0.0,
                },
                TlVertex {
                    x: end,
                    y,
                    z: 0.0,
                    rhw: 1.0,
                    color: OUTTEXT_UNDERLINE_COLOR,
                    u: 0.0,
                    v: 0.0,
                },
            ];
            let line1 = vec![
                TlVertex {
                    x,
                    y: y - 1.0,
                    z: 0.0,
                    rhw: 1.0,
                    color: OUTTEXT_UNDERLINE_COLOR,
                    u: 0.0,
                    v: 0.0,
                },
                TlVertex {
                    x: end,
                    y: y - 1.0,
                    z: 0.0,
                    rhw: 1.0,
                    color: OUTTEXT_UNDERLINE_COLOR,
                    u: 0.0,
                    v: 0.0,
                },
            ];
            self.draw_calls.push(TextDrawCall {
                texture_id: None,
                is_line_list: true,
                primitive_count: 1,
                vertices: line0,
            });
            self.draw_calls.push(TextDrawCall {
                texture_id: None,
                is_line_list: true,
                primitive_count: 1,
                vertices: line1,
            });
        }

        cur_x
    }
}

// ---------------------------------------------------------------------------
// 16. DotProduct (RVA 0x123370 / VA 0x00523370)
// ---------------------------------------------------------------------------

// FUNCTION: GAME 0x523370
/// Faithful port of `DotProduct` (`game/ai/jp_ai_entity.cpp`, `GAME 0x523370`, `RVA 0x123370`).
///
/// Computes the 3D dot product using separate `f32` multiplications and additions
/// (no fused multiply-add) to match VC6 / PC24 evaluation order.
pub fn dot_product(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] * b[0]) + (a[1] * b[1]) + (a[2] * b[2])
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32, eps: f32) {
        assert!(
            (a - b).abs() <= eps,
            "expected {a} to be within {eps} of {b}"
        );
    }

    // 1. C_airplane::GetEnginesPosLocal
    #[test]
    fn airplane_get_engines_pos_local_exact() {
        let plane = Airplane::new();
        let pos = plane.get_engines_pos_local();
        approx(pos.engine_left.x, -2.9, 1e-5);
        approx(pos.engine_left.y, 0.0, 1e-5);
        approx(pos.engine_left.z, 4.0, 1e-5);
        approx(pos.engine_right.x, 2.9, 1e-5);
        approx(pos.engine_right.y, 0.0, 1e-5);
        approx(pos.engine_right.z, 4.0, 1e-5);
        approx(pos.nose.x, 0.0, 1e-5);
        approx(pos.nose.y, 0.7, 1e-5);
        approx(pos.nose.z, 7.5, 1e-5);
    }

    // 2. C_dyn_object::LineVsBox
    #[test]
    fn dyn_object_line_vs_box_hits_front_face_and_rejects_cylinder() {
        let mut obj = DynObjectBox::new();
        obj.corners[0] = Vec3::new(-1.0, -1.0, -2.0);
        obj.corners[6] = Vec3::new(1.0, 1.0, 2.0);
        let res = obj.line_vs_box(Vec3::new(0.0, 0.0, -5.0), Vec3::new(0.0, 0.0, 0.0));
        assert!(res.hit);
        approx(res.hit_pos.x, 0.0, 1e-4);
        approx(res.hit_pos.z, -2.0, 1e-4);
        approx(res.normal.z, -1.0, 1e-4);

        let miss = obj.line_vs_box(Vec3::new(5.0, 0.0, -5.0), Vec3::new(5.0, 0.0, 5.0));
        assert!(!miss.hit);
        assert_eq!(miss.hit_pos, Vec3::new(5.0, 0.0, 5.0));

        obj.is_cylinder = true;
        let cyl = obj.line_vs_box(Vec3::new(0.0, 0.0, -5.0), Vec3::new(0.0, 0.0, 0.0));
        assert!(!cyl.hit);
        assert_eq!(cyl.hit_pos, Vec3::new(0.0, 0.0, 0.0));

        // Zero scale guard.
        obj.is_cylinder = false;
        obj.scale.x = 0.0;
        let deg = obj.line_vs_box(Vec3::new(0.0, 0.0, -5.0), Vec3::new(0.0, 0.0, 0.0));
        assert!(!deg.hit);
    }

    // 3 & 4. C_effects::CreateParticle & CreateSParticle
    struct MockEffectHost {
        opened: Vec<String>,
        added_frames: Vec<u32>,
        released: Vec<u32>,
        fail_open: bool,
    }

    impl EffectModelHost for MockEffectHost {
        fn open_model(&mut self, model_name: &str) -> Option<u32> {
            if self.fail_open {
                return None;
            }
            self.opened.push(model_name.to_string());
            Some(self.opened.len() as u32)
        }

        fn find_visual_child(&self, _model_handle: u32, child_name: &str) -> Option<u32> {
            if child_name == "smoke_quad" {
                Some(101)
            } else if child_name == "spark_quad" {
                Some(102)
            } else {
                None
            }
        }

        fn add_frame_to_scene(&mut self, frame_id: u32) {
            self.added_frames.push(frame_id);
        }

        fn release_model(&mut self, model_handle: u32) {
            self.released.push(model_handle);
        }
    }

    fn sample_effect() -> EffectDef {
        EffectDef {
            model: "fx_smoke.4ds".to_string(),
            local_pos: true,
            local_dir: false,
            offset: Vec3::new(0.0, 0.5, 0.0),
            offset_spread: Vec3::new(0.1, 0.1, 0.1),
            parts: vec![
                EffectPartDef {
                    frame: "smoke_quad".to_string(),
                    variant: 1.0,
                    rate: 25.0,
                    rate_fall: 5.0,
                    repeats: -1.0,
                    subparts: vec![EffectSubpartDef {
                        duration: 500,
                        gravity: 9.8,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                EffectPartDef {
                    frame: "spark_quad".to_string(),
                    variant: 2.0,
                    rate: 10.0,
                    repeats: 3.0,
                    subparts: vec![EffectSubpartDef {
                        duration: 200,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
        }
    }

    #[test]
    fn effects_create_particle_and_s_particle_lifecycle() {
        let mut mgr = EffectsManager::new();
        let eff = sample_effect();
        mgr.effects.push(Some(eff.clone()));
        let mut host = MockEffectHost {
            opened: Vec::new(),
            added_frames: Vec::new(),
            released: Vec::new(),
            fail_open: false,
        };

        // Variant 1 filters out part 2 (variant 2.0). First GUID is 0 (last_guid starts at -1).
        let guid = mgr.create_particle(
            Some(&eff),
            Vec3::new(1.0, 2.0, 3.0),
            Vec3::new(0.0, 1.0, 0.0),
            1,
            Some(7),
            &mut host,
        );
        assert_eq!(guid, 0);
        assert_eq!(mgr.in_use.len(), 1);
        assert_eq!(mgr.in_use[0].emitter.types.len(), 1);
        assert!(mgr.in_use[0].emitter.types[0].forever);
        approx(mgr.in_use[0].emitter.types[0].interval, 40.0, 1e-4);
        approx(mgr.in_use[0].emitter.types[0].fall_interval, 200.0, 1e-4);
        assert_eq!(host.released.len(), 1);

        // Variant 99 filters out both parts -> returns emitter to pool and returns -1.
        let bad_guid = mgr.create_particle(Some(&eff), Vec3::ZERO, UP, 99, None, &mut host);
        assert_eq!(bad_guid, -1);
        assert_eq!(mgr.particle_emitters.len(), 1);

        // CreateSParticle creates a static emitter with both parts (no variant filter).
        let mut m = Mat4::identity();
        m.set_row(3, Vec3::new(10.0, 0.0, -4.0));
        m.set_row(1, Vec3::new(0.0, 1.0, 0.0));
        mgr.create_s_particle(0, &m, Some(99), &mut host);
        assert_eq!(mgr.static_emitters.len(), 1);
        assert_eq!(mgr.static_emitters[0].types.len(), 2);
        assert_eq!(mgr.static_emitters[0].pos, Vec3::new(10.0, 0.0, -4.0));
        assert_eq!(mgr.particle_emitters.len(), 0); // Reused pooled emitter!
    }

    #[test]
    fn effects_vc6_pool_reuse_rollback_and_guid_semantics() {
        // ParticleSubpart defaults & reset match VC6 S_particle_subpart.
        let mut sp = ParticleSubpart::default();
        assert_eq!(sp.flags, 1);
        assert_eq!(sp.scale, Vec3::new(1.0, 1.0, 1.0));
        approx(sp.gravity, 9.8, 1e-6);
        sp.duration = 750;
        sp.flags = 0x22;
        sp.scale = Vec3::new(3.0, 4.0, 5.0);
        sp.gravity = 1.5;
        sp.reset();
        assert_eq!(sp.duration, 0);
        assert_eq!(sp.flags, 1);
        assert_eq!(sp.scale, Vec3::new(1.0, 1.0, 1.0));
        approx(sp.gravity, 9.8, 1e-6);

        let mut mgr = EffectsManager::new();
        assert_eq!(mgr.last_guid, -1);

        let eff = sample_effect();
        mgr.effects.push(Some(eff.clone()));
        let mut host = MockEffectHost {
            opened: Vec::new(),
            added_frames: Vec::new(),
            released: Vec::new(),
            fail_open: false,
        };

        // Variant 0 bypasses positive part variants -> both parts (and their 2 subparts) active.
        let g0 = mgr.create_particle(Some(&eff), Vec3::ZERO, UP, 0, Some(5), &mut host);
        assert_eq!(g0, 0);
        assert_eq!(mgr.in_use[0].emitter.types.len(), 2);
        assert_eq!(mgr.in_use[0].emitter.types[0].frame_ref_count, 1);
        assert_eq!(mgr.in_use[0].emitter.types[1].frame_ref_count, 1);
        assert_eq!(host.added_frames, vec![101, 102]);

        // Mutate stale fields on active types before destroying to verify full VC6 Reset().
        mgr.in_use[0].emitter.types[0].emit_time = 777;
        mgr.in_use[0].emitter.types[0].speed = 99.0;
        mgr.in_use[0].emitter.types[0].flags = 0x1f;
        assert!(mgr.destroy_particle(g0));
        assert!(mgr.in_use.is_empty());
        assert_eq!(mgr.particle_emitters.len(), 1);
        assert_eq!(mgr.particle_parts.len(), 2);
        assert_eq!(mgr.particle_subparts.len(), 2);
        // Pooled ParticleType fields were fully cleared by Reset().
        assert_eq!(mgr.particle_parts[0].emit_time, 0);
        assert_eq!(mgr.particle_parts[0].flags, 0);
        assert_eq!(mgr.particle_parts[0].speed, 0.0);
        assert_eq!(mgr.particle_parts[0].scale, Vec3::new(1.0, 1.0, 1.0));
        assert_eq!(mgr.particle_parts[0].frame_ref_count, 0);
        assert_eq!(mgr.particle_subparts[0].flags, 1);
        approx(mgr.particle_subparts[0].gravity, 9.8, 1e-6);

        // Recreate with variant 0: must consume from all 3 pools (LIFO).
        let g1 = mgr.create_particle(Some(&eff), Vec3::ZERO, UP, 0, Some(6), &mut host);
        assert_eq!(g1, 1);
        assert!(mgr.particle_emitters.is_empty());
        assert!(mgr.particle_parts.is_empty());
        assert!(mgr.particle_subparts.is_empty());
        assert_eq!(mgr.in_use[0].emitter.types[0].frame_ref_count, 1);
        assert_eq!(mgr.in_use[0].emitter.types[0].emit_time, 0);

        // Exact float variant inequality: part.variant = 1.0 + f32::EPSILON must NOT match variant = 1.
        let mut near_eff = eff.clone();
        near_eff.parts.truncate(1);
        near_eff.parts[0].variant = 1.0 + f32::EPSILON;
        let g_near = mgr.create_particle(Some(&near_eff), Vec3::ZERO, UP, 1, None, &mut host);
        assert_eq!(g_near, -1);
        assert_eq!(mgr.particle_emitters.len(), 1);
        assert_eq!(mgr.last_guid, 1);

        // Model open failure leaves pools, last_guid, and next_emitter_id untouched.
        let next_id_before = mgr.next_emitter_id;
        host.fail_open = true;
        assert_eq!(
            mgr.create_particle(Some(&eff), Vec3::ZERO, UP, 0, None, &mut host),
            -1
        );
        assert_eq!(mgr.particle_emitters.len(), 1);
        assert_eq!(mgr.next_emitter_id, next_id_before);
        assert_eq!(mgr.last_guid, 1);
        host.fail_open = false;

        // CreateSParticle empty-emitter rollback when visual child is missing releases model and recycles emitter.
        let mut missing_eff = eff.clone();
        missing_eff.parts[0].frame = "nonexistent_quad".to_string();
        missing_eff.parts[1].subparts.clear();
        mgr.effects.push(Some(missing_eff));
        let released_before = host.released.len();
        mgr.create_s_particle(1, &Mat4::identity(), None, &mut host);
        assert!(mgr.static_emitters.is_empty());
        assert_eq!(host.released.len(), released_before + 1);
        assert_eq!(mgr.particle_emitters.len(), 1);

        // GUID overflow at i32::MAX rolls back emitter, parts, and subparts to pools without colliding.
        mgr.last_guid = i32::MAX;
        let parts_before = mgr.particle_parts.len();
        let subs_before = mgr.particle_subparts.len();
        let g_ovf = mgr.create_particle(Some(&eff), Vec3::ZERO, UP, 0, None, &mut host);
        assert_eq!(g_ovf, -1);
        assert_eq!(mgr.last_guid, i32::MAX);
        assert_eq!(mgr.particle_emitters.len(), 1);
        assert_eq!(mgr.particle_parts.len(), parts_before + 2);
        assert_eq!(mgr.particle_subparts.len(), subs_before + 2);
    }

    // 5. C_PhThing::MoveWheel
    struct FlatGroundWorld {
        ground_y: f32,
        material: u32,
    }

    impl WheelCollisionWorld for FlatGroundWorld {
        fn test_line_filtered(&mut self, from: Vec3, delta: Vec3) -> Option<WheelRayHit> {
            let end = from.add(delta);
            if from.y >= self.ground_y && end.y <= self.ground_y && delta.y.abs() > MRG_ZERO {
                let t = (self.ground_y - from.y) / delta.y;
                if (0.0..=1.0).contains(&t) {
                    return Some(WheelRayHit {
                        hit_pos: from.add(delta.scale(t)),
                        normal: UP,
                        material: self.material,
                        is_car: false,
                    });
                }
            }
            None
        }
    }

    #[test]
    fn phthing_move_wheel_compresses_spring_and_collides() {
        let mut wheel = PhThingWheel::new();
        wheel.pos = Vec3::new(0.0, 0.36, 0.0);
        wheel.center = wheel.pos;
        wheel.velocity = Vec3::new(2.0, -1.5, 0.0);
        wheel.spring_force = 100.0;
        let mut world = FlatGroundWorld {
            ground_y: 0.0,
            material: 12,
        };
        wheel.move_wheel(0.02, &mut world);
        assert_eq!(wheel.contact_material, 12);
        assert!(wheel.pos.is_finite());
        assert!(wheel.velocity.is_finite());
        assert!(wheel.collision_count_calls >= 1 || wheel.spring_force > 0.0);
    }

    // 6, 7 & 8. C_traffic_car: ActivateElems, FindLastCrossing, LockCrossing
    struct MockTrafficHost {
        rng: u32,
        start_pair: Option<(u16, u16)>,
    }

    impl TrafficCarHost for MockTrafficHost {
        fn rnd(&mut self) -> f32 {
            self.rng = self.rng.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            ((self.rng >> 16) & 0x7fff) as f32 / 32768.0
        }

        fn rand_u32(&mut self) -> u32 {
            self.rng = self.rng.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (self.rng >> 16) & 0x7fff
        }

        fn get_new_pos_info(&mut self, _roads: &RoadGraph) -> Option<(u16, u16)> {
            self.start_pair
        }

        fn npc_find_path_from_node_to_cross(
            &mut self,
            roads: &RoadGraph,
            crossing_idx: u16,
            _dir: Vec3,
        ) -> Option<Vec<CarPathNode>> {
            let mut lanes = RoadLanes::default();
            lanes.lane[0] = RoadLane {
                lane_type: LANE_TRAFFIC,
                width: 3.0,
                count: [0, 0],
            };
            lanes.lane[1] = RoadLane {
                lane_type: LANE_TRAFFIC,
                width: 3.0,
                count: [0, 0],
            };
            let next_node = if crossing_idx == 0 { 1 } else { 0 };
            let n0 = CarPathNode {
                road_node: crossing_idx | NEARNODE_FLAG,
                lanes: lanes.clone(),
                ..Default::default()
            };
            let n1 = CarPathNode {
                road_node: next_node | NEARNODE_FLAG,
                lanes: lanes.clone(),
                ..Default::default()
            };
            let n2 = CarPathNode {
                road_node: if roads.crossings.len() > 1 { 1 } else { 0 },
                lanes,
                ..Default::default()
            };
            Some(vec![n0, n1, n2])
        }

        fn prepare_next_dir(
            &mut self,
            elem: &mut TrafficElement,
            _roads: &RoadGraph,
            _count_road: bool,
        ) {
            elem.driver.end_conn = 0;
            elem.driver.end_lane = 0;
        }
    }

    #[test]
    fn traffic_car_activate_elems_and_find_last_crossing() {
        let mut sys = TrafficCarSystem::new();
        sys.num_elems = 2;
        sys.slots = vec![None; 2];
        sys.reach_min = 40.0;
        sys.reach_max = 40.0;
        sys.reach = 40.0;
        sys.cam_pos = Vec3::new(0.0, 0.0, 0.0);
        sys.cam_dir = Vec3::new(0.0, 0.0, 1.0);
        sys.night_mission = true;

        // Build 3 crossings along +Z: 0 -> 1 -> 2 (at z=0, 30, 80).
        let mut c0 = RoadCrossing {
            pos: Vec3::new(0.0, 0.0, 0.0),
            ..Default::default()
        };
        c0.lanes[0].cross = 1;
        c0.lanes[0].capacity = 4;
        c0.lanes[0].priority = 2;
        let mut c1 = RoadCrossing {
            pos: Vec3::new(0.0, 0.0, 30.0),
            ..Default::default()
        };
        c1.lanes[0].cross = 0;
        c1.lanes[1].cross = 2;
        let mut c2 = RoadCrossing {
            pos: Vec3::new(0.0, 0.0, 80.0),
            ..Default::default()
        };
        c2.lanes[0].cross = 1;
        sys.roads.crossings = vec![c0, c1, c2];
        sys.roads.nodes = vec![
            RoadNode {
                pos: Vec3::new(0.0, 0.0, 10.0),
                speed: 14.0,
                conns: [1 | NEARNODE_FLAG, 0],
                cross0: 0,
                cross1: 1,
            },
            RoadNode {
                pos: Vec3::new(0.0, 0.0, 22.0),
                speed: 14.0,
                conns: [NEARNODE_FLAG, 1],
                cross0: 0,
                cross1: 1,
            },
        ];

        let mut host = MockTrafficHost {
            rng: 42,
            start_pair: Some((NEARNODE_FLAG, 1 | NEARNODE_FLAG)),
        };

        // Test FindLastCrossing walking 0 -> 1 -> 2 (outside reach 40).
        let mut cross = 0u16;
        let mut dir = -1i32;
        assert!(sys.find_last_crossing(&mut cross, &mut dir, &mut host));
        assert_eq!(cross, 2);
        assert_eq!(dir, 0);

        // Add one car to pool 0 and test ActivateElems.
        let elem = TrafficElement {
            has_frame: true,
            has_driver_model: true,
            ..Default::default()
        };
        sys.elements.push(elem);
        sys.pools.push(vec![0]);

        assert!(sys.activate_elems(true, -1, &mut host));
        assert_eq!(sys.num_active, 1);
        assert!(sys.elements[0].active);
        assert_eq!(sys.elements[0].car.lights & VLIGHT_MAIN, VLIGHT_MAIN);
        assert_eq!(sys.elements[0].car.init.steer_speed_slow, 160.0);
        assert_eq!(sys.elements[0].car.fuel, sys.elements[0].car.tank_size);
    }

    #[test]
    fn traffic_car_lock_crossing_four_way_locks_conflicting_lanes() {
        let mut sys = TrafficCarSystem::new();
        sys.num_elems = 1;
        sys.slots = vec![Some(0)];

        // Create 4-way crossing at index 0 with 4 neighbor crossings 1..=4.
        let mut c0 = RoadCrossing::default();
        for k in 0..4 {
            c0.conns[k] = (k as u16) | NEARNODE_FLAG;
            c0.lanes[k].cross = (k + 1) as u16;
            c0.lanes[k].angle = FRAC_PI_2;
            c0.lanes[k].lane[0].lane_type = LANE_TRAFFIC;
        }
        sys.roads.crossings.push(c0);
        for _ in 1..=4 {
            let mut nb = RoadCrossing::default();
            nb.lanes[0].cross = 0;
            nb.lanes[0].lane[0].lane_type = LANE_TRAFFIC;
            sys.roads.crossings.push(nb);
        }

        let mut elem = TrafficElement::default();
        elem.driver.path = vec![
            CarPathNode {
                road_node: NEARNODE_FLAG,
                ..Default::default()
            },
            CarPathNode {
                road_node: 0,
                ..Default::default()
            },
            CarPathNode {
                road_node: 2 | NEARNODE_FLAG,
                cur_lane: 0,
                ..Default::default()
            },
        ];
        sys.elements.push(elem);

        // Straight through crossing 0: from road 0 to road 2.
        sys.lock_crossing(0, 1);
        assert_eq!(sys.elements[0].driver.lock_crosses.len(), 1);
        let lock = sys.elements[0].driver.lock_crosses[0];
        assert_eq!(lock.crossing, 0);
        // Others are roads 1 and 3; road 2 (to) gets second[2][0] locked.
        assert!(lock.first[1][0]);
        assert!(lock.second[1][0]);
        assert!(lock.first[3][0]);
        assert!(lock.second[3][0]);
        assert!(lock.second[2][0]);
        assert_eq!(sys.roads.crossings[0].lanes[1].lane[0].count[1], 1);
        assert_eq!(sys.roads.crossings[0].lanes[2].lane[0].count[0], 1);
    }

    // 9. C_Vehicle::UpdateStrips
    #[test]
    fn vehicle_update_strips_scales_orients_and_scrolls_uv() {
        let mut veh = VehicleStrips::new();
        veh.wheels = vec![
            VehicleWheel {
                pos: Vec3::new(-0.8, 0.5, 1.0),
                radius: 0.3,
                compression: 0.05,
            },
            VehicleWheel {
                pos: Vec3::new(0.8, 0.5, 1.0),
                radius: 0.3,
                compression: 0.05,
            },
            VehicleWheel {
                pos: Vec3::new(-0.8, 0.5, -1.0),
                radius: 0.3,
                compression: 0.05,
            },
        ];
        veh.strips_l.push(TrackStrip {
            kind: STRIPF_DYNAMIC,
            wheel_number: 0,
            length: 2.0,
            pos: Vec3::new(-0.8, 0.0, 0.0),
            ..Default::default()
        });
        veh.strips_r.push(TrackStrip {
            kind: STRIPF_DYNAMIC | STRIPF_FRONT,
            wheel_number: 1,
            length: 1.0,
            pos: Vec3::new(0.8, 0.15, 2.0),
            ..Default::default()
        });
        veh.rotations = 3.0;
        veh.min_rotations = 1.0;
        veh.max_rotations = 5.0;
        veh.strip_speed = 3.0;

        veh.update_strips(1.0);
        assert!(veh.strips_l[0].updated);
        approx(veh.strips_l[0].scale.z, 1.0, 1e-4);
        approx(veh.strips_l[0].dir.z, 1.0, 1e-4);
        // Delta = (3-1)/(5-1) * 3 * 1 = 1.5 -> wraps to 0.5.
        approx(veh.strip_u_l, 0.5, 1e-4);
        approx(veh.strips_l[0].u_ofs, 0.5, 1e-4);
        assert!(veh.strips_r[0].updated);
        approx(veh.strips_r[0].u_ofs, 0.5, 1e-4);
    }

    // 10, 11 & 12. ai_path::GetSpecNodeA / B / C
    struct MockAiHost {
        time: u32,
        obstacle_hit: Option<AiDynamicHit>,
        static_blocked: bool,
        step_away_events: Vec<(u32, u32)>,
    }

    impl AiPathCollisionHost for MockAiHost {
        fn game_time(&self) -> u32 {
            self.time
        }

        fn test_line_h_dynamic(&mut self, _from: Vec3, delta: Vec3) -> Option<AiDynamicHit> {
            // Only return obstacle when probing straight along +Z (not after corner detour).
            if delta.x.abs() < 0.5 {
                self.obstacle_hit
            } else {
                None
            }
        }

        fn test_line_h_static(&mut self, _from: Vec3, _delta: Vec3) -> bool {
            self.static_blocked
        }

        fn get_bound_points_2d(&self, _hit: &AiDynamicHit) -> Option<Vec<Vec2>> {
            Some(vec![
                Vec2::new(-1.5, 4.0),
                Vec2::new(1.5, 4.0),
                Vec2::new(-1.5, 6.0),
                Vec2::new(1.5, 6.0),
            ])
        }

        fn on_entity_step_away(&mut self, target_actor_id: u32, caller_actor_id: u32) {
            self.step_away_events
                .push((target_actor_id, caller_actor_id));
        }
    }

    #[test]
    fn ai_path_get_spec_node_a_b_c_evade_and_block() {
        let walker = AiWalkerActor {
            id: 1,
            actor_type: AiActorType::Entity,
        };
        let ground = Plane::new(UP, 0.0);
        let box_hit = AiDynamicHit {
            coll_id: 77,
            owner_id: Some(50),
            owner_type: Some(AiActorType::Entity),
            door_state: None,
            door_locked: false,
            frame_world_pos: Vec3::new(0.0, 0.0, 5.0),
            hit_pos: Vec3::new(0.0, 0.5, 4.0),
            car_bsphere_radius: 0.0,
        };

        // GetSpecNodeA finds evasion corner and projects onto ground plane.
        let mut path_a = AiPath::new();
        path_a.web_nodes = vec![
            AiWebNode {
                pos: Vec3::new(0.0, 0.0, 0.0),
                width: 200.0,
                conns: vec![1],
            },
            AiWebNode {
                pos: Vec3::new(0.0, 0.0, 10.0),
                width: 200.0,
                conns: vec![0],
            },
        ];
        path_a.nodes = vec![
            AiPathNode {
                web_node: 0,
                pos: Vec3::new(0.0, 0.0, 0.0),
                width: 2.0,
            },
            AiPathNode {
                web_node: 1,
                pos: Vec3::new(0.0, 0.0, 10.0),
                width: 2.0,
            },
        ];
        path_a.node_index = 1;
        let mut host = MockAiHost {
            time: 1000,
            obstacle_hit: Some(box_hit),
            static_blocked: false,
            step_away_events: Vec::new(),
        };
        path_a.get_spec_node_a(
            SpecNodeQuery {
                from: Vec3::ZERO,
                to: Vec3::new(0.0, 0.0, 10.0),
                walker,
                depth: 0,
                ignore_actor: None,
            },
            ground,
            &mut host,
        );
        assert!(path_a.spec_found);
        assert_eq!(path_a.specnodes.len(), 1);
        assert_eq!(path_a.specnodes[0].actor_id, Some(50));
        approx(path_a.specnodes[0].pos.y, 0.0, 1e-4);

        // GetSpecNodeB with both sides statically blocked sets AIPATH_BLOCKED and triggers step-away.
        let mut path_b = AiPath::new();
        path_b.nodes = vec![AiPathNode {
            web_node: 0,
            pos: Vec3::ZERO,
            width: 2.0,
        }];
        path_b.node_index = 0;
        host.static_blocked = true;
        path_b.get_spec_node_b(
            SpecNodeQuery {
                from: Vec3::ZERO,
                to: Vec3::new(0.0, 0.0, 10.0),
                walker,
                depth: 0,
                ignore_actor: None,
            },
            ground,
            &mut host,
        );
        assert_eq!(path_b.state, AIPATH_BLOCKED);
        assert_eq!(path_b.blocked.time, 2000);
        assert_eq!(host.step_away_events, vec![(50, 1)]);

        // GetSpecNodeC lowers stored specnode y by 0.3 when open.
        let mut path_c = AiPath::new();
        path_c.web_nodes = vec![AiWebNode {
            pos: Vec3::new(0.0, 1.0, 10.0),
            width: 100.0,
            conns: Vec::new(),
        }];
        path_c.nodes = vec![AiPathNode {
            web_node: 0,
            pos: Vec3::new(0.0, 1.0, 10.0),
            width: 1.0,
        }];
        host.static_blocked = false;
        path_c.get_spec_node_c(
            SpecNodeQuery {
                from: Vec3::new(0.0, 1.0, 0.0),
                to: Vec3::new(0.0, 0.0, 10.0),
                walker,
                depth: 0,
                ignore_actor: None,
            },
            &mut host,
        );
        assert!(path_c.spec_found);
        approx(path_c.specnodes[0].pos.y, 0.7, 1e-4);
    }

    // 13. ai_action_manager::DestroyAction
    #[test]
    fn ai_action_manager_destroy_action_handles_all_categories() {
        let mut mgr = AiActionManager::new();

        // Path-owning action.
        let mut path = AiPath::new();
        path.nodes.push(AiPathNode::default());
        let s1 = mgr.destroy_action(AiAction {
            uid: 1,
            action_type: AIACTION_MOVE,
            params: Some(AiActionParams::WithPath(Some(path))),
        });
        assert!(s1.path_destroyed && s1.params_freed && s1.action_freed);

        // HostileCoverage clears actors vector.
        let s2 = mgr.destroy_action(AiAction {
            uid: 2,
            action_type: AIACTION_HOSTILECOVERAGE,
            params: Some(AiActionParams::HostileCoverage {
                actors: Some(vec![10, 20, 30]),
            }),
        });
        assert_eq!(s2.actors_cleared, 3);
        assert!(s2.params_freed && s2.action_freed);

        // Plain param action.
        let s3 = mgr.destroy_action(AiAction {
            uid: 3,
            action_type: AIACTION_STRAFEBEWARE,
            params: Some(AiActionParams::Plain),
        });
        assert!(!s3.path_destroyed && s3.params_freed && s3.action_freed);

        assert_eq!(mgr.destroyed_actions, 3);
        assert_eq!(mgr.destroyed_paths, 1);
        assert_eq!(mgr.cleared_actor_refs, 3);
    }

    // 14. C_Break_plain_glass::CutMesh
    #[test]
    fn break_plain_glass_cut_mesh_filters_and_subdivides() {
        let glass = BreakPlainGlass::new();
        let src = GlassSourceMesh {
            material: GlassMaterial {
                name: "windshield".to_string(),
                diffuse: Vec3::new(0.8, 0.9, 1.0),
                opacity: 0.4,
            },
            vertices: vec![
                // Front-facing big triangle (perimeter > 0.7)
                GlassVertex {
                    pos: Vec3::new(0.0, 0.0, 0.0),
                    normal: Vec3::new(0.0, 0.0, 1.0),
                    u: 0.0,
                    v: 0.0,
                },
                GlassVertex {
                    pos: Vec3::new(2.0, 0.0, 0.0),
                    normal: Vec3::new(0.0, 0.0, 1.0),
                    u: 1.0,
                    v: 0.0,
                },
                GlassVertex {
                    pos: Vec3::new(0.0, 2.0, 0.0),
                    normal: Vec3::new(0.0, 0.0, 1.0),
                    u: 0.0,
                    v: 1.0,
                },
                // Back-facing triangle (should be filtered out)
                GlassVertex {
                    pos: Vec3::new(0.0, 0.0, 0.0),
                    normal: Vec3::new(0.0, 0.0, -1.0),
                    u: 0.0,
                    v: 0.0,
                },
                GlassVertex {
                    pos: Vec3::new(0.0, 2.0, 0.0),
                    normal: Vec3::new(0.0, 0.0, -1.0),
                    u: 0.0,
                    v: 1.0,
                },
                GlassVertex {
                    pos: Vec3::new(2.0, 0.0, 0.0),
                    normal: Vec3::new(0.0, 0.0, -1.0),
                    u: 1.0,
                    v: 0.0,
                },
            ],
            faces: vec![TriFace { vi: [0, 1, 2] }, TriFace { vi: [3, 4, 5] }],
        };
        let mut faces = Vec::new();
        let mut verts = Vec::new();
        let mut mat = GlassMaterial::default();
        let mut rng = 123u32;
        let ok = glass.cut_mesh(
            &src,
            &Mat4::identity(),
            &mut faces,
            &mut verts,
            &mut mat,
            || {
                rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                rng >> 16
            },
        );
        assert!(ok);
        assert_eq!(mat.name, "windshield");
        assert!(faces.len() > 1 && faces.len() <= GLASS_MAX_FACES + 1);
        for f in &faces {
            assert!((f.vi[0] as usize) < verts.len());
            assert!((f.vi[1] as usize) < verts.len());
            assert!((f.vi[2] as usize) < verts.len());
        }
    }

    // 15. G_IndicatorsClass::OutText
    #[test]
    fn indicators_out_text_accent_fit_and_underline() {
        let mut renderer = IndicatorsRenderer::new();
        let mut font = IndicatorFont::new();
        font.texture_id = 42;
        font.top = 0.1;
        font.height = 1.0;
        font.width = 1.0;
        font.spacing = 0.05;
        font.tex_height = 0.125;
        // Define glyph 'A' (65) and accent glyph 10, plus composite mapping for byte 193.
        font.chars[65] = FontGlyph {
            width: 0.6,
            u: 0.1,
            v: 0.2,
            u1: 0.2,
        };
        font.chars[10] = FontGlyph {
            width: 0.2,
            u: 0.3,
            v: 0.0,
            u1: 0.35,
        };
        font.transtable[193] = 0x8000 | (10 << 8) | 65;
        renderer.fonts.push(font);
        renderer.unicode_to_cp.insert('\u{00c1}', 193);

        // Render "A\u{00c1} " with underline and center alignment.
        let pen = renderer.out_text(
            Some("A\u{00c1} "),
            OutTextStyle {
                x: 100.0,
                y: 50.0,
                sx: 200.0,
                sy: 20.0,
                color: 0xffff_ffff,
                flags: OUTTEXT_CENTER | OUTTEXT_UNDERLINE,
                font: 0,
                stop_chars: None,
            },
        );
        assert!(pen.is_finite());
        // 1 main quad draw call + 2 underline line draw calls.
        assert_eq!(renderer.draw_calls.len(), 3);
        // 'A' (4 verts) + accent (4 verts) + base 'A' (4 verts) = 12 verts -> 6 triangles.
        assert_eq!(renderer.draw_calls[0].vertices.len(), 12);
        assert_eq!(renderer.draw_calls[0].primitive_count, 6);
        assert_eq!(renderer.draw_calls[0].texture_id, Some(42));
        // Accent quad has raised y: y - size * 0.12.
        let base_y = 50.0 - 20.0 * 0.1;
        approx(
            renderer.draw_calls[0].vertices[4].y,
            base_y - 20.0 * 0.12,
            1e-4,
        );
        assert!(renderer.draw_calls[1].is_line_list);
        assert_eq!(renderer.draw_calls[1].texture_id, None);
        assert_eq!(
            renderer.draw_calls[1].vertices[0].color,
            OUTTEXT_UNDERLINE_COLOR
        );

        // Null text returns starting x unchanged.
        let x0 = renderer.out_text(
            None,
            OutTextStyle {
                x: 77.0,
                ..Default::default()
            },
        );
        approx(x0, 77.0, 1e-6);

        // Fit + indent scales down long text and clamps to OUTTEXT_MAX_CHARS quads.
        renderer.draw_calls.clear();
        let long_text = "A".repeat(150);
        let pen_fit = renderer.out_text(
            Some(&long_text),
            OutTextStyle {
                x: 0.0,
                y: 0.0,
                sx: 100.0,
                sy: 20.0,
                color: 0xffff_ffff,
                flags: OUTTEXT_INDENT | OUTTEXT_FIT,
                font: 0,
                stop_chars: None,
            },
        );
        assert!(pen_fit.is_finite());
        assert_eq!(renderer.draw_calls[0].vertices.len(), OUTTEXT_MAX_CHARS * 4);
    }

    #[test]
    fn ai_path_door_and_three_way_lock_crossing_edge_cases() {
        // Locked door blocks human walker within radius; dog is blocked on any closed door.
        let mut path = AiPath::new();
        path.nodes.push(AiPathNode {
            web_node: 4,
            pos: Vec3::ZERO,
            width: 2.0,
        });
        let door_hit = AiDynamicHit {
            coll_id: 9,
            owner_id: Some(88),
            owner_type: Some(AiActorType::Door),
            door_state: Some(DoorState::Closed),
            door_locked: true,
            frame_world_pos: Vec3::new(0.0, 0.0, 1.0),
            hit_pos: Vec3::new(0.0, 0.5, 1.0),
            car_bsphere_radius: 0.0,
        };
        let mut host = MockAiHost {
            time: 5000,
            obstacle_hit: Some(door_hit),
            static_blocked: false,
            step_away_events: Vec::new(),
        };
        path.get_spec_node_c(
            SpecNodeQuery {
                from: Vec3::ZERO,
                to: Vec3::new(0.0, 0.0, 4.0),
                walker: AiWalkerActor {
                    id: 2,
                    actor_type: AiActorType::Dog,
                },
                depth: 0,
                ignore_actor: None,
            },
            &mut host,
        );
        assert_eq!(path.state, AIPATH_BLOCKED);
        assert_eq!(path.blocked.conn, BLOCKED_CON_NODE);
        assert_eq!(path.blocked.time, 35_000);

        // 3-way crossing LockCrossing test.
        let mut sys = TrafficCarSystem::new();
        sys.num_elems = 1;
        sys.slots = vec![Some(0)];
        let mut c0 = RoadCrossing::default();
        for k in 0..3 {
            c0.conns[k] = (k as u16) | NEARNODE_FLAG;
            c0.lanes[k].cross = (k + 1) as u16;
            c0.lanes[k].angle = FRAC_PI_2;
            c0.lanes[k].lane[0].lane_type = LANE_TRAFFIC;
        }
        sys.roads.crossings.push(c0);
        for _ in 1..=3 {
            let mut nb = RoadCrossing::default();
            nb.lanes[0].cross = 0;
            nb.lanes[0].lane[0].lane_type = LANE_TRAFFIC;
            sys.roads.crossings.push(nb);
        }
        let mut elem = TrafficElement::default();
        elem.driver.path = vec![
            CarPathNode {
                road_node: NEARNODE_FLAG,
                ..Default::default()
            },
            CarPathNode {
                road_node: 0,
                ..Default::default()
            },
        ];
        elem.driver.end_conn = 1;
        elem.driver.end_lane = 0;
        sys.elements.push(elem);
        sys.lock_crossing(0, 1);
        assert_eq!(sys.elements[0].driver.lock_crosses.len(), 1);
        assert!(sys.elements[0].driver.lock_crosses[0].first[2][0]);
    }

    // 16. DotProduct (GAME 0x523370 / RVA 0x123370)
    #[test]
    fn dot_product_orthogonal_vectors() {
        approx(dot_product([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]), 0.0, 1e-6);
        approx(dot_product([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]), 0.0, 1e-6);
        approx(dot_product([2.0, -3.0, 1.0], [1.0, 2.0, 4.0]), 0.0, 1e-6);
    }

    #[test]
    fn dot_product_parallel_vectors() {
        approx(dot_product([1.0, 2.0, 3.0], [2.0, 4.0, 6.0]), 28.0, 1e-6);
        approx(
            dot_product([1.0, 2.0, 3.0], [-2.0, -4.0, -6.0]),
            -28.0,
            1e-6,
        );
    }

    #[test]
    fn dot_product_negative_components() {
        approx(
            dot_product([-1.5, 2.0, -4.0], [-2.0, -3.5, 0.5]),
            -6.0,
            1e-6,
        );
        approx(
            dot_product([-1.0, -2.0, -3.0], [-4.0, -5.0, -6.0]),
            32.0,
            1e-6,
        );
    }

    #[test]
    fn dot_product_zero_vectors() {
        approx(dot_product([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]), 0.0, 1e-6);
        approx(dot_product([0.0, 0.0, 0.0], [3.5, -7.25, 9.0]), 0.0, 1e-6);
        approx(dot_product([3.5, -7.25, 9.0], [0.0, 0.0, 0.0]), 0.0, 1e-6);
    }
}
