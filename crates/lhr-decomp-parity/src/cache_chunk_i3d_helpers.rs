#![forbid(unsafe_code)]
//! Port of Game.exe helpers for `C_cache_base_block`, `C_chunk`,
//! `C_I3D_cache<I3D_model>`, and `I3D_frame` inline/out-of-line wrappers.
//!
//! All 51 functions in Wave 12 slice 88 are implemented as a self-contained,
//! safe Rust module derived from `mafia-re` (`game/mission/m_cache.*`,
//! `game/C_chunk.*`, `game/I3D_cache.h`, `ls3df/I3D/frames/I3d_frame.*`,
//! `ls3df/I3D/I3d_math.*`, and `common/C_str.h`).

use std::collections::BTreeMap;

// ---------------------------------------------------------------------------
// Engine & Cache Constants
// ---------------------------------------------------------------------------

/// Marginal zero threshold from `ls3df/ls3df.h`.
pub const MRG_ZERO: f32 = 1e-8;
/// Quaternion cosine identity limit (`1.0 - MRG_ZERO`).
const QUAT_ONE_LIMIT: f64 = 1.0 - 1e-8;
/// PI constant matching `ls3df/I3D/I3d_math.h` (`3.1415927f`).
const I3D_PI: f32 = std::f32::consts::PI;

/// Sentinel for no model set / no instance in `C_cache_base_block`.
pub const CACHE_NONE: u16 = 0xffff;
/// Cache chunk header constants (`m_cache.h`).
pub const CHUNK_CACHE: u16 = 500;
pub const CHUNK_CACHE_BLOCK: u16 = 1000;
pub const CHUNK_CACHE_MODEL: u16 = 2000;
pub const CACHE_VERSION: i32 = 1;

/// Invalid DTA file handle (`rw_data.h`).
pub const DTA_INVALID_HANDLE: i32 = -1;
/// Standard seek origins matching `SEEK_SET`, `SEEK_CUR`, `SEEK_END`.
pub const SEEK_SET: i32 = 0;
pub const SEEK_CUR: i32 = 1;
pub const SEEK_END: i32 = 2;

/// Maximum chunk nesting depth accepted by `ChunkStream::r_ascend`.
const MAX_CHUNK_STACK_DEPTH: usize = 4096;
/// Maximum hierarchy depth walked when resolving parent/child chains.
const MAX_HIERARCHY_DEPTH: usize = 1024;
/// Default `C_I3D_cache` capacity (`0x100`).
pub const DEFAULT_CACHE_SIZE: usize = 0x100;

/// `LS3D_RESULT` codes (`ls3df/ls3df.h`).
pub const I3D_OK: u32 = 0;
pub const I3DERR_NOFILE: u32 = 0x8000_0001;
pub const I3DERR_OUTOFMEM: u32 = 0x8000_0002;
pub const I3DERR_INVALIDPARAMS: u32 = 0x8000_0007;
pub const I3DERR_FILECORRUPTED: u32 = 0x8000_000a;
pub const I3DERR_CANCELED: u32 = 0x8000_000d;

/// Loader flags (`I3D_cache.h` / `I3d_common.h`).
pub const I3DLOAD_ERRORS: u32 = 0x4;
pub const I3DLOAD_BUILD_SECTORS: u32 = 0x10;

/// Link flags (`I3d_common.h`).
pub const I3DLINK_UPDMATRIX: u32 = 0x1;
pub const I3DLINK_DISCARD_BOUND: u32 = 0x2;
pub const I3DLINK_UPDATE: u32 = 0x4;

/// `I3D_frame::m_FrmFlags` bits (`I3d_common.h`).
pub const FRMFLAGS_ON: u32 = 0x1;
pub const FRMFLAGS_ROT_VALID: u32 = 0x4;
pub const FRMFLAGS_QUAT_VALID: u32 = 0x8;
pub const FRMFLAGS_MAT_VALID: u32 = 0x10;
pub const FRMFLAGS_WMAT_VALID: u32 = 0x20;
pub const FRMFLAGS_HR_BOUND_VALID: u32 = 0x40;
pub const FRMFLAGS_LOCKED: u32 = 0x80;
pub const FRMFLAGS_HR_BOUND_W_VALID: u32 = 0x100;
pub const FRMFLAGS_CHANGED: u32 = 0x2000;
pub const FRMFLAGS_UPDATE: u32 = 0x4000_0000;

/// Enumeration flags (`I3d_common.h`).
pub const ENUMF_VISUAL: u32 = 0x1;
pub const ENUMF_ALL: u32 = 0xffff;

/// `I3DENUMRET` callback result (`I3d_common.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnumRet {
    Ok,
    SkipChildren,
    Cancel,
}

/// `I3D_FRAME_TYPE` (`I3d_common.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u32)]
pub enum FrameType {
    #[default]
    Null = 0,
    Visual = 1,
    Light = 2,
    Camera = 3,
    Sound = 4,
    Sector = 5,
    Dummy = 6,
    Target = 7,
    User = 8,
    Model = 9,
    Joint = 10,
    Volume = 11,
    Occluder = 12,
    Scene = 13,
    Area = 14,
    Shadow = 15,
    Landscape = 16,
    Emitor = 17,
}

// ---------------------------------------------------------------------------
// Math Types (S_vector2, S_vector, S_quat, S_matrix, I3D_bbox, I3D_bvolume)
// ---------------------------------------------------------------------------

/// 2D vector (`S_vector2`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn sub_vec(self, rhs: Self) -> Self {
        Self {
            x: self.x - rhs.x,
            y: self.y - rhs.y,
        }
    }

    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y
    }

    pub fn magnitude(self) -> f32 {
        let sq = self.x * self.x + self.y * self.y;
        if !sq.is_finite() || sq <= 0.0 {
            0.0
        } else {
            sq.sqrt()
        }
    }

    pub fn normalize(&mut self) {
        let len = self.magnitude();
        if len.is_finite() && len > MRG_ZERO {
            self.x /= len;
            self.y /= len;
        }
    }

    /// Signed distance to the line through `p` along `dir` (`S_vector2::DistanceToLine`).
    pub fn distance_to_line(self, p: Self, dir: Self) -> f32 {
        let mut n = Self::new(-dir.y, dir.x);
        n.normalize();
        let d = self.dot(n) - p.dot(n);
        if d.is_finite() {
            d
        } else {
            0.0
        }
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
    pub const ONE: Self = Self {
        x: 1.0,
        y: 1.0,
        z: 1.0,
    };

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn add_vec(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }

    pub fn sub_vec(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }

    pub fn mul_scalar(self, f: f32) -> Self {
        Self::new(self.x * f, self.y * f, self.z * f)
    }

    pub fn negated(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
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

    /// Normalizes in place matching `S_vector::Normalize`.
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

    /// Sets `self` to `v` normalized matching `S_vector::SetNormalized`.
    pub fn set_normalized(&mut self, v: Self) {
        *self = v;
        self.normalize();
    }

    /// Row-vector affine transform `self * m`.
    pub fn transform_point(self, m: &Mat4) -> Self {
        Self::new(
            self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0] + m.m[3][0],
            self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1] + m.m[3][1],
            self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2] + m.m[3][2],
        )
    }
}

/// Quaternion (`S_quat`, scalar `s` first).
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

    pub const fn new(s: f32, x: f32, y: f32, z: f32) -> Self {
        Self {
            s,
            v: Vec3::new(x, y, z),
        }
    }

    pub fn mul_quat(self, q: Self) -> Self {
        Self {
            s: self.s * q.s - self.v.dot(q.v),
            v: q.v
                .mul_scalar(self.s)
                .add_vec(self.v.mul_scalar(q.s))
                .add_vec(self.v.cross(q.v)),
        }
    }

    /// Normalizes in place matching `S_quat::Normalize` (`I3d_math.cpp`).
    pub fn normalize(&mut self) {
        let sq = self.s * self.s + self.v.x * self.v.x + self.v.y * self.v.y + self.v.z * self.v.z;
        if !sq.is_finite() {
            *self = Self::IDENTITY;
            return;
        }
        if sq > MRG_ZERO {
            if (sq - 1.0).abs() < MRG_ZERO {
                return;
            }
            let inv = 1.0 / sq.sqrt();
            self.v.x *= inv;
            self.v.y *= inv;
            self.v.z *= inv;
            self.s *= inv;
            return;
        }
        if self.v.x != 0.0 {
            self.v.x = if self.v.x < 0.0 { -1.0 } else { 1.0 };
        } else if self.v.z != 0.0 {
            self.v.z = if self.v.z < 0.0 { -1.0 } else { 1.0 };
        } else {
            self.v.y = if self.v.y < 0.0 { -1.0 } else { 1.0 };
        }
        self.s = 0.0;
    }

    /// Builds quaternion from axis and angle (`S_quat::Make(axis, angle)`).
    pub fn from_axis_angle(axis: Vec3, angle: f32) -> Self {
        if !angle.is_finite() || !axis.x.is_finite() || !axis.y.is_finite() || !axis.z.is_finite() {
            return Self::IDENTITY;
        }
        let half = angle * 0.5;
        let mut s = half.cos();
        let mut v = axis.mul_scalar(half.sin());
        let sq = v.x * v.x + v.y * v.y + v.z * v.z + s * s;
        if !sq.is_finite() || sq < MRG_ZERO {
            return Self::IDENTITY;
        }
        if (sq - 1.0).abs() >= MRG_ZERO {
            let inv = 1.0 / sq.sqrt();
            v = v.mul_scalar(inv);
            s *= inv;
        }
        Self { s, v }
    }

    /// Builds quaternion from matrix rotation (`S_quat::Make(const S_matrix &)`).
    pub fn from_matrix(m: &Mat4) -> Self {
        Self::from_matrix_depth(m, 0)
    }

    fn from_matrix_depth(m: &Mat4, depth: u8) -> Self {
        let mut scale = m.get_scale();
        let sum = scale.x + scale.y + scale.z;
        if !sum.is_finite() || sum < MRG_ZERO {
            return Self::IDENTITY;
        }
        let prod = scale.x * scale.y * scale.z;
        if !prod.is_finite() || prod < MRG_ZERO {
            if depth >= 2 {
                return Self::IDENTITY;
            }
            let mut mm = *m;
            if scale.x < MRG_ZERO {
                let c = m.row(1).cross(m.row(2));
                mm.set_row3(0, c);
                scale.x = mm.row(0).magnitude();
                if scale.x < MRG_ZERO {
                    mm.set_row3(0, Vec3::new(1.0, 0.0, 0.0));
                }
            }
            if scale.y < MRG_ZERO {
                let c = m.row(0).cross(m.row(2));
                mm.set_row3(1, c);
                scale.y = mm.row(1).magnitude();
                if scale.y < MRG_ZERO {
                    mm.set_row3(1, Vec3::new(0.0, 1.0, 0.0));
                }
            }
            if scale.z < MRG_ZERO {
                let c = m.row(0).cross(m.row(1));
                mm.set_row3(2, c);
                scale.z = mm.row(2).magnitude();
                if scale.z < MRG_ZERO {
                    mm.set_row3(2, Vec3::new(0.0, 0.0, 1.0));
                }
            }
            let scale2 = mm.get_scale();
            if !(scale2.x * scale2.y * scale2.z).is_finite()
                || scale2.x * scale2.y * scale2.z < MRG_ZERO
            {
                return Self::IDENTITY;
            }
            return Self::from_matrix_depth(&mm, depth + 1);
        }

        let inv_scale = Vec3::new(1.0 / scale.x, 1.0 / scale.y, 1.0 / scale.z);
        let y_axis = Vec3::new(
            m.m[1][0] * inv_scale.y,
            m.m[1][1] * inv_scale.y,
            m.m[1][2] * inv_scale.y,
        );
        let diag = y_axis.add_vec(Vec3::new(
            m.m[0][0] * inv_scale.x,
            m.m[0][1] * inv_scale.x,
            m.m[0][2] * inv_scale.x,
        ));

        let q1 = if f64::from(y_axis.y).abs() >= QUAT_ONE_LIMIT {
            if y_axis.y > 0.0 {
                Self::new(1.0, 0.0, 0.0, 0.0)
            } else {
                Self::new(0.0, 0.0, 0.0, 1.0)
            }
        } else {
            let mut axis = Vec3::new(y_axis.z, 0.0, -y_axis.x);
            axis.normalize();
            Self::from_axis_angle(axis.negated(), y_axis.y.clamp(-1.0, 1.0).acos())
        };

        let rot = if f64::from(q1.s).abs() >= 1.0 {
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

        let d1 = rot.sub_vec(y_axis);
        let d2 = diag.sub_vec(y_axis);
        let d = d1.dot(d2);
        let q2 = if f64::from(d).abs() >= QUAT_ONE_LIMIT {
            let normal = y_axis.cross(d1);
            let angle = if d > 0.0 { 0.0 } else { I3D_PI };
            if normal.dot(diag) > 0.0 {
                Self::from_axis_angle(y_axis.negated(), angle)
            } else {
                Self::from_axis_angle(y_axis, angle)
            }
        } else {
            let mut axis = d1.cross(d2);
            axis.normalize();
            Self::from_axis_angle(axis.negated(), d.clamp(-1.0, 1.0).acos())
        };

        q1.mul_quat(q2)
    }
}

/// 4x4 row-major matrix (`S_matrix`, row-vector convention `v * m`).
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

    pub fn row(&self, r: usize) -> Vec3 {
        if r < 4 {
            Vec3::new(self.m[r][0], self.m[r][1], self.m[r][2])
        } else {
            Vec3::ZERO
        }
    }

    pub fn set_row3(&mut self, r: usize, v: Vec3) {
        if r < 4 {
            self.m[r][0] = v.x;
            self.m[r][1] = v.y;
            self.m[r][2] = v.z;
        }
    }

    pub fn scale_row3(&mut self, r: usize, f: f32) {
        if r < 4 {
            self.m[r][0] *= f;
            self.m[r][1] *= f;
            self.m[r][2] *= f;
        }
    }

    /// Affine matrix multiplication `self * rhs` (`S_matrix::Make`).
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

    /// Affine inverse (`S_matrix::Inverse`), returning `None` if singular.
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
        out.m[0][3] = 0.0;

        out.m[1][0] = -inv * c10;
        out.m[1][1] = (self.m[0][0] * self.m[2][2] - self.m[0][2] * self.m[2][0]) * inv;
        out.m[1][2] = -(self.m[0][0] * self.m[1][2] - self.m[0][2] * self.m[1][0]) * inv;
        out.m[1][3] = 0.0;

        out.m[2][0] = inv * c20;
        out.m[2][1] = -(self.m[2][1] * self.m[0][0] - self.m[2][0] * self.m[0][1]) * inv;
        out.m[2][2] = (self.m[1][1] * self.m[0][0] - self.m[1][0] * self.m[0][1]) * inv;
        out.m[2][3] = 0.0;

        out.m[3][0] =
            -(self.m[3][0] * out.m[0][0] + self.m[3][1] * out.m[1][0] + self.m[3][2] * out.m[2][0]);
        out.m[3][1] =
            -(self.m[3][0] * out.m[0][1] + self.m[3][1] * out.m[1][1] + self.m[3][2] * out.m[2][1]);
        out.m[3][2] =
            -(self.m[3][0] * out.m[0][2] + self.m[3][1] * out.m[1][2] + self.m[3][2] * out.m[2][2]);
        out.m[3][3] = 1.0;
        Some(out)
    }

    /// Sets the upper-left 3x3 rotation from `q` (`S_matrix::SetRot3`).
    pub fn set_rot3(&mut self, q: Quat) {
        if !q.s.is_finite()
            || !q.v.x.is_finite()
            || !q.v.y.is_finite()
            || !q.v.z.is_finite()
            || f64::from(q.s).abs() >= QUAT_ONE_LIMIT
        {
            self.set_row3(0, Vec3::new(1.0, 0.0, 0.0));
            self.set_row3(1, Vec3::new(0.0, 1.0, 0.0));
            self.set_row3(2, Vec3::new(0.0, 0.0, 1.0));
            return;
        }
        let x2 = q.v.x + q.v.x;
        let y2 = q.v.y + q.v.y;
        let z2 = q.v.z + q.v.z;
        let xx = q.v.x * x2;
        let xy = q.v.x * y2;
        let xz = q.v.x * z2;
        let yy = q.v.y * y2;
        let yz = q.v.y * z2;
        let zz = q.v.z * z2;
        let wx = q.s * x2;
        let wy = q.s * y2;
        let wz = q.s * z2;
        self.m[0][0] = 1.0 - (yy + zz);
        self.m[0][1] = xy - wz;
        self.m[0][2] = xz + wy;
        self.m[1][0] = xy + wz;
        self.m[1][1] = 1.0 - (xx + zz);
        self.m[1][2] = yz - wx;
        self.m[2][0] = xz - wy;
        self.m[2][1] = yz + wx;
        self.m[2][2] = 1.0 - (xx + yy);
    }

    /// Sets the upper-left 3x3 basis with z along `dir` and y towards `up` (`S_matrix::SetDir3`).
    pub fn set_dir3(&mut self, dir: Vec3, up: Vec3) {
        let mut z_axis = Vec3::ZERO;
        z_axis.set_normalized(dir);
        self.set_row3(2, z_axis);

        let mut u = up.sub_vec(z_axis.mul_scalar(up.dot(z_axis)));
        if !u.dot(u).is_finite() || u.dot(u) < MRG_ZERO {
            u = Vec3::new(0.0, 0.0, 1.0).sub_vec(z_axis.mul_scalar(z_axis.z));
            if !u.dot(u).is_finite() || u.dot(u) < MRG_ZERO {
                u = Vec3::new(0.0, 1.0, 0.0).sub_vec(z_axis.mul_scalar(z_axis.y));
                if !u.dot(u).is_finite() || u.dot(u) < MRG_ZERO {
                    u = Vec3::new(0.0, 1.0, 0.0);
                }
            }
        }
        let mut y_axis = Vec3::ZERO;
        y_axis.set_normalized(u);
        self.set_row3(1, y_axis);

        let mut x_axis = Vec3::ZERO;
        x_axis.set_normalized(u.cross(dir));
        self.set_row3(0, x_axis);
    }

    /// Returns row magnitudes (`S_matrix::GetScale`).
    pub fn get_scale(&self) -> Vec3 {
        Vec3::new(
            self.row(0).magnitude(),
            self.row(1).magnitude(),
            self.row(2).magnitude(),
        )
    }
}

/// Wrapper for the 8 corners of a bounding box (avoids raw array return type).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BBoxCorners {
    pub corners: [Vec3; 8],
}

/// Axis-aligned bounding box (`I3D_bbox`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BBox {
    pub min: Vec3,
    pub max: Vec3,
}

impl Default for BBox {
    fn default() -> Self {
        Self::invalid()
    }
}

impl BBox {
    pub const fn invalid() -> Self {
        Self {
            min: Vec3::new(1e16, 1e16, 1e16),
            max: Vec3::new(-1e16, -1e16, -1e16),
        }
    }

    pub const fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    pub fn invalidate(&mut self) {
        *self = Self::invalid();
    }

    pub fn is_valid(&self) -> bool {
        self.min.x <= self.max.x
    }

    pub fn absorb(&mut self, v: Vec3) {
        if !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite() {
            return;
        }
        if self.min.x > v.x {
            self.min.x = v.x;
        }
        if self.max.x < v.x {
            self.max.x = v.x;
        }
        if self.min.y > v.y {
            self.min.y = v.y;
        }
        if self.max.y < v.y {
            self.max.y = v.y;
        }
        if self.min.z > v.z {
            self.min.z = v.z;
        }
        if self.max.z < v.z {
            self.max.z = v.z;
        }
    }

    pub fn vertices(&self) -> BBoxCorners {
        BBoxCorners {
            corners: [
                Vec3::new(self.min.x, self.min.y, self.min.z),
                Vec3::new(self.max.x, self.min.y, self.min.z),
                Vec3::new(self.min.x, self.max.y, self.min.z),
                Vec3::new(self.max.x, self.max.y, self.min.z),
                Vec3::new(self.min.x, self.min.y, self.max.z),
                Vec3::new(self.max.x, self.min.y, self.max.z),
                Vec3::new(self.min.x, self.max.y, self.max.z),
                Vec3::new(self.max.x, self.max.y, self.max.z),
            ],
        }
    }
}

/// Bounding sphere (`I3D_bsphere`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BSphere {
    pub pos: Vec3,
    pub radius: f32,
}

/// Combined bounding box and bounding sphere (`I3D_bvolume`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BVolume {
    pub bbox: BBox,
    pub bsphere: BSphere,
}

// ---------------------------------------------------------------------------
// Wildcard & ASCII Case-Insensitive Helpers (`common/C_str.h`)
// ---------------------------------------------------------------------------

fn to_ascii_upper_byte(b: u8) -> u8 {
    if b.is_ascii_lowercase() {
        b - (b'a' - b'A')
    } else {
        b
    }
}

/// Wildcard string match faithful to `C_str::Match` (`common/C_str.h`):
/// `*` matches the rest of the string, `?` matches any single byte, other bytes
/// compare ASCII case-insensitively. Empty matches empty only.
pub fn c_str_match(text: &str, mask: &str) -> bool {
    let b1 = text.as_bytes();
    let b2 = mask.as_bytes();
    if b1.is_empty() || b2.is_empty() {
        return b1.len() == b2.len();
    }
    let mut i = 0usize;
    loop {
        let c2 = b2.get(i).copied().unwrap_or(0);
        let c1 = b1.get(i).copied().unwrap_or(0);
        match c2 {
            0 => return c1 == 0,
            b'*' => return true,
            b'?' => {
                if c1 == 0 {
                    return false;
                }
            }
            _ => {
                if to_ascii_upper_byte(c1) != to_ascii_upper_byte(c2) {
                    return false;
                }
            }
        }
        i += 1;
    }
}

fn starts_with_ascii_ci(text: &str, prefix: &str) -> bool {
    let tb = text.as_bytes();
    let pb = prefix.as_bytes();
    if tb.len() < pb.len() {
        return false;
    }
    tb[..pb.len()].eq_ignore_ascii_case(pb)
}

// ---------------------------------------------------------------------------
// Group 4: I3D_frame & FrameScene (21 Game.exe functions)
// ---------------------------------------------------------------------------

/// Handle identifying an `I3dFrame` slot inside a `FrameScene`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FrameId(pub usize);

/// Safe Rust representation of `I3D_frame` (`ls3df/I3D/frames/I3d_frame.h`).
#[derive(Debug, Clone)]
pub struct I3dFrame {
    pub ref_count: i32,
    pub user_data: u32,
    pub property: Option<String>,
    pub world_matrix: Mat4,
    pub local_matrix: Mat4,
    pub scale: Vec3,
    pub rot: Quat,
    pub frm_flags: u32,
    pub hr_bound_vol: BVolume,
    pub hr_bound_vol_w: BVolume,
    pub visual_bbox: Option<BBox>,
    pub name: Option<String>,
    pub frame_type: FrameType,
    pub world_scale: f32,
    pub update_count: u32,
    pub parent: Option<FrameId>,
    pub children: Vec<FrameId>,
    pub alive: bool,
}

impl Default for I3dFrame {
    fn default() -> Self {
        Self::new(FrameType::Null)
    }
}

impl I3dFrame {
    pub fn new(frame_type: FrameType) -> Self {
        Self {
            ref_count: 1,
            user_data: 0,
            property: None,
            world_matrix: Mat4::IDENTITY,
            local_matrix: Mat4::IDENTITY,
            scale: Vec3::ONE,
            rot: Quat::IDENTITY,
            frm_flags: FRMFLAGS_UPDATE
                | FRMFLAGS_WMAT_VALID
                | FRMFLAGS_MAT_VALID
                | FRMFLAGS_QUAT_VALID
                | FRMFLAGS_ROT_VALID
                | FRMFLAGS_ON,
            hr_bound_vol: BVolume::default(),
            hr_bound_vol_w: BVolume::default(),
            visual_bbox: None,
            name: None,
            frame_type,
            world_scale: 1.0,
            update_count: 0,
            parent: None,
            children: Vec::new(),
            alive: true,
        }
    }

    /// `I3D_frame::UpdateMatrix` (`Game.exe` RVA `0xde20`).
    /// Rebuilds the local matrix from rotation and scale, or extracts rotation
    /// from the local matrix before applying scale.
    pub fn update_matrix(&mut self) {
        if (self.frm_flags & FRMFLAGS_MAT_VALID) == 0 {
            self.frm_flags |= FRMFLAGS_MAT_VALID | FRMFLAGS_ROT_VALID;
            self.local_matrix.set_rot3(self.rot);
            self.local_matrix.scale_row3(0, self.scale.x);
            self.local_matrix.scale_row3(1, self.scale.y);
            self.local_matrix.scale_row3(2, self.scale.z);
        } else if (self.frm_flags & FRMFLAGS_ROT_VALID) == 0 {
            if (self.frm_flags & FRMFLAGS_QUAT_VALID) == 0 {
                self.rot = Quat::from_matrix(&self.local_matrix);
            }
            self.frm_flags |= FRMFLAGS_ROT_VALID | FRMFLAGS_QUAT_VALID;
            self.local_matrix.scale_row3(0, self.scale.x);
            self.local_matrix.scale_row3(1, self.scale.y);
            self.local_matrix.scale_row3(2, self.scale.z);
        }
    }

    /// `I3D_frame::SetRot` (`Game.exe` RVA `0x3bce0`).
    /// Note: Game.exe's compiled inline normalizes `m_Rot`, unlike `LS3DF_ENGINE`.
    pub fn set_rot(&mut self, q: Quat) {
        self.rot = q;
        self.rot.normalize();
        self.frm_flags = (self.frm_flags
            & !(FRMFLAGS_HR_BOUND_W_VALID
                | FRMFLAGS_WMAT_VALID
                | FRMFLAGS_MAT_VALID
                | FRMFLAGS_ROT_VALID))
            | FRMFLAGS_UPDATE
            | FRMFLAGS_QUAT_VALID;
    }

    /// `I3D_frame::SetPos(const S_vector &)` (`Game.exe` RVA `0x60980`).
    pub fn set_pos(&mut self, pos: Vec3) {
        if (self.frm_flags & FRMFLAGS_LOCKED) != 0 {
            return;
        }
        self.local_matrix.set_row3(3, pos);
        self.frm_flags =
            (self.frm_flags & !(FRMFLAGS_HR_BOUND_W_VALID | FRMFLAGS_WMAT_VALID)) | FRMFLAGS_UPDATE;
    }

    /// `I3D_frame::SetDir1(const S_vector &, const S_vector &)` (`Game.exe` RVA `0x609c0`).
    pub fn set_dir1(&mut self, dir: Vec3, up: Vec3) {
        self.local_matrix.set_dir3(dir, up);
        self.frm_flags = (self.frm_flags
            & !(FRMFLAGS_HR_BOUND_W_VALID
                | FRMFLAGS_WMAT_VALID
                | FRMFLAGS_QUAT_VALID
                | FRMFLAGS_ROT_VALID))
            | FRMFLAGS_UPDATE
            | FRMFLAGS_MAT_VALID;
    }

    /// `I3D_frame::GetType` (`Game.exe` RVA `0x7a6c0`).
    pub fn get_type(&self) -> FrameType {
        self.frame_type
    }

    /// `I3D_frame::SetPos(const float &, const float &, const float &)` (`Game.exe` RVA `0x7a6d0`).
    pub fn set_pos_xyz(&mut self, x: f32, y: f32, z: f32) {
        if (self.frm_flags & FRMFLAGS_LOCKED) != 0 {
            return;
        }
        self.local_matrix.m[3][0] = x;
        self.local_matrix.m[3][1] = y;
        self.local_matrix.m[3][2] = z;
        self.frm_flags =
            (self.frm_flags & !(FRMFLAGS_HR_BOUND_W_VALID | FRMFLAGS_WMAT_VALID)) | FRMFLAGS_UPDATE;
    }

    /// `I3D_frame::GetPos` (`Game.exe` RVA `0x7a720`).
    pub fn get_pos(&self) -> Vec3 {
        self.local_matrix.row(3)
    }

    /// `I3D_frame::SetScale` (`Game.exe` RVA `0x7a750`).
    pub fn set_scale(&mut self, s: Vec3) {
        self.scale = s;
        if (self.frm_flags & FRMFLAGS_QUAT_VALID) == 0 {
            self.rot = Quat::from_matrix(&self.local_matrix);
        }
        self.frm_flags = (self.frm_flags
            & !(FRMFLAGS_HR_BOUND_W_VALID
                | FRMFLAGS_WMAT_VALID
                | FRMFLAGS_MAT_VALID
                | FRMFLAGS_ROT_VALID))
            | FRMFLAGS_UPDATE
            | FRMFLAGS_QUAT_VALID;
    }

    /// `I3D_frame::GetRot` (`Game.exe` RVA `0x7a810`).
    pub fn get_rot(&mut self) -> Quat {
        if (self.frm_flags & FRMFLAGS_QUAT_VALID) == 0 {
            self.frm_flags |= FRMFLAGS_QUAT_VALID;
            self.rot = Quat::from_matrix(&self.local_matrix);
        }
        self.rot
    }

    /// `I3D_frame::GetDir` (`Game.exe` RVA `0x7a890`).
    /// Returns the local z axis, normalized unless rebuilt here from `m_Rot`.
    pub fn get_dir(&mut self) -> Vec3 {
        if (self.frm_flags & FRMFLAGS_MAT_VALID) == 0 {
            self.frm_flags |= FRMFLAGS_MAT_VALID;
            self.rot.normalize();
            self.local_matrix.set_rot3(self.rot);
            return self.local_matrix.row(2);
        }
        let mut dir = self.local_matrix.row(2);
        dir.normalize();
        dir
    }

    /// `I3D_frame::GetLocalMatrix` (`Game.exe` RVA `0x7abb0`).
    pub fn get_local_matrix(&mut self) -> &Mat4 {
        self.update_matrix();
        &self.local_matrix
    }

    /// `I3D_frame::IsOn` (`Game.exe` RVA `0x7acf0`).
    pub fn is_on(&self) -> bool {
        (self.frm_flags & FRMFLAGS_ON) != 0
    }

    /// `I3D_frame::GetName` (`Game.exe` RVA `0x7ad00`).
    pub fn get_name(&self) -> &str {
        self.name.as_deref().unwrap_or("")
    }

    /// `I3D_frame::GetParent` (`Game.exe` RVA `0x7ad10`).
    pub fn get_parent(&self) -> Option<FrameId> {
        self.parent
    }

    /// `I3D_frame::NumChildren` (`Game.exe` RVA `0x7ad20`).
    pub fn num_children(&self) -> usize {
        self.children.len()
    }

    pub fn set_on(&mut self, on: bool) {
        if on {
            self.frm_flags |= FRMFLAGS_ON;
        } else {
            self.frm_flags &= !FRMFLAGS_ON;
        }
    }

    pub fn set_name(&mut self, new_name: Option<&str>) {
        self.name = new_name.map(str::to_owned);
    }
}

/// Arena-backed scene graph hosting `I3dFrame` hierarchies safely.
#[derive(Debug, Clone, Default)]
pub struct FrameScene {
    frames: Vec<I3dFrame>,
    primary_sector: Option<FrameId>,
    root_frame: Option<FrameId>,
}

impl FrameScene {
    pub fn new() -> Self {
        let mut scene = Self {
            frames: Vec::new(),
            primary_sector: None,
            root_frame: None,
        };
        let root = scene.create_frame(FrameType::Scene, Some("scene_root"));
        let primary = scene.create_frame(FrameType::Sector, Some("primary_sector"));
        scene.root_frame = Some(root);
        scene.primary_sector = Some(primary);
        scene.link_to(primary, Some(root), 0);
        scene
    }

    pub fn primary_sector(&self) -> Option<FrameId> {
        self.primary_sector
    }

    pub fn root_frame(&self) -> Option<FrameId> {
        self.root_frame
    }

    pub fn create_frame(&mut self, frame_type: FrameType, name: Option<&str>) -> FrameId {
        let mut frame = I3dFrame::new(frame_type);
        frame.name = name.map(str::to_owned);
        let id = FrameId(self.frames.len());
        self.frames.push(frame);
        id
    }

    pub fn get(&self, id: FrameId) -> Option<&I3dFrame> {
        self.frames.get(id.0).filter(|f| f.alive)
    }

    pub fn get_mut(&mut self, id: FrameId) -> Option<&mut I3dFrame> {
        self.frames.get_mut(id.0).filter(|f| f.alive)
    }

    pub fn set_on(&mut self, id: FrameId, on: bool) {
        if let Some(f) = self.get_mut(id) {
            f.set_on(on);
        }
    }

    pub fn set_name(&mut self, id: FrameId, name: Option<&str>) {
        if let Some(f) = self.get_mut(id) {
            f.set_name(name);
        }
    }

    pub fn add_ref(&mut self, id: FrameId) {
        if let Some(f) = self.get_mut(id) {
            f.ref_count = f.ref_count.saturating_add(1);
        }
    }

    pub fn ref_count(&self, id: FrameId) -> i32 {
        self.get(id).map_or(0, |f| f.ref_count)
    }

    pub fn release_frame(&mut self, id: FrameId) -> i32 {
        let Some(alive) = self.frames.get(id.0).map(|f| f.alive) else {
            return 0;
        };
        if !alive {
            return 0;
        }
        let next_ref = self.frames[id.0].ref_count.saturating_sub(1);
        self.frames[id.0].ref_count = next_ref;
        if next_ref > 0 {
            return next_ref;
        }
        self.link_to(id, None, 0);
        let children = self.frames[id.0].children.clone();
        for child in children {
            if let Some(c) = self.frames.get_mut(child.0) {
                if c.parent == Some(id) {
                    c.parent = None;
                }
            }
        }
        self.frames[id.0].children.clear();
        self.frames[id.0].alive = false;
        0
    }

    /// Re-parents `child` under `new_parent`, faithfully supporting `I3DLINK_UPDMATRIX`.
    pub fn link_to(&mut self, child: FrameId, new_parent: Option<FrameId>, flags: u32) -> u32 {
        let Some(old_parent) = self.get(child).map(|f| f.parent) else {
            return I3DERR_INVALIDPARAMS;
        };
        if old_parent == new_parent {
            return I3D_OK;
        }
        // Verify new_parent is alive/in-bounds and prevent cyclic links before mutating.
        if let Some(np) = new_parent {
            if self.get(np).is_none() || np == child || self.is_descendant(np, child) {
                return I3DERR_INVALIDPARAMS;
            }
        }
        let keep_world = (flags & I3DLINK_UPDMATRIX) != 0;
        let saved_world = if keep_world {
            self.get_matrix(child)
        } else {
            None
        };

        if let Some(op) = old_parent {
            if let Some(pf) = self.frames.get_mut(op.0) {
                pf.children.retain(|&c| c != child);
                pf.frm_flags &= !(FRMFLAGS_HR_BOUND_W_VALID | FRMFLAGS_HR_BOUND_VALID);
            }
        }
        if let Some(np) = new_parent {
            if let Some(pf) = self.frames.get_mut(np.0) {
                if pf.alive {
                    pf.children.push(child);
                    pf.frm_flags &= !(FRMFLAGS_HR_BOUND_W_VALID | FRMFLAGS_HR_BOUND_VALID);
                }
            }
        }
        if let Some(cf) = self.frames.get_mut(child.0) {
            cf.parent = new_parent;
        }

        if let Some(world_m) = saved_world {
            let local_m = if let Some(np) = new_parent {
                if let Some(pm) = self.get_matrix(np) {
                    if let Some(inv_pm) = pm.inverse() {
                        world_m.mul_affine(&inv_pm)
                    } else {
                        world_m
                    }
                } else {
                    world_m
                }
            } else {
                world_m
            };
            if let Some(cf) = self.frames.get_mut(child.0) {
                cf.set_pos(local_m.row(3));
                cf.scale = local_m.get_scale();
                cf.local_matrix.set_dir3(local_m.row(2), local_m.row(1));
                cf.frm_flags = (cf.frm_flags
                    & !(FRMFLAGS_HR_BOUND_W_VALID
                        | FRMFLAGS_WMAT_VALID
                        | FRMFLAGS_QUAT_VALID
                        | FRMFLAGS_ROT_VALID))
                    | FRMFLAGS_UPDATE
                    | FRMFLAGS_MAT_VALID;
            }
        } else if let Some(cf) = self.frames.get_mut(child.0) {
            cf.frm_flags = (cf.frm_flags & !FRMFLAGS_WMAT_VALID) | FRMFLAGS_UPDATE;
        }
        I3D_OK
    }

    fn is_descendant(&self, mut node: FrameId, ancestor: FrameId) -> bool {
        for _ in 0..MAX_HIERARCHY_DEPTH {
            let Some(p) = self.frames.get(node.0).and_then(|f| f.parent) else {
                return false;
            };
            if p == ancestor {
                return true;
            }
            node = p;
        }
        false
    }

    /// Duplicates `src`'s transform, flags, name, and visual bbox into `dst`
    /// and clears `user_data` across the duplicated frame (`I3D_frame::Duplicate`).
    pub fn duplicate_frame_data(&mut self, dst: FrameId, src: FrameId) -> u32 {
        let Some(src_copy) = self.get(src).cloned() else {
            return I3DERR_INVALIDPARAMS;
        };
        let Some(dst_ref) = self.get_mut(dst) else {
            return I3DERR_INVALIDPARAMS;
        };
        dst_ref.local_matrix = src_copy.local_matrix;
        dst_ref.scale = src_copy.scale;
        dst_ref.rot = src_copy.rot;
        dst_ref.frm_flags = (src_copy.frm_flags
            & !(FRMFLAGS_WMAT_VALID | FRMFLAGS_HR_BOUND_VALID | FRMFLAGS_HR_BOUND_W_VALID))
            | FRMFLAGS_UPDATE;
        dst_ref.name = src_copy.name;
        dst_ref.property = src_copy.property;
        dst_ref.visual_bbox = src_copy.visual_bbox;
        dst_ref.user_data = 0;
        dst_ref.update_count = dst_ref.update_count.wrapping_add(1);
        I3D_OK
    }

    /// Enumerates frames matching `type_mask` under `root`, passing each to `cb`.
    pub fn enum_frames<F>(&mut self, root: FrameId, type_mask: u32, cb: &mut F) -> u32
    where
        F: FnMut(&mut Self, FrameId) -> EnumRet,
    {
        let children = match self.get(root) {
            Some(f) => f.children.clone(),
            None => return I3D_OK,
        };
        for child in children {
            if self.enum_subtree(child, type_mask, cb, 0) == I3DERR_CANCELED {
                return I3DERR_CANCELED;
            }
        }
        I3D_OK
    }

    fn enum_subtree<F>(&mut self, id: FrameId, type_mask: u32, cb: &mut F, depth: usize) -> u32
    where
        F: FnMut(&mut Self, FrameId) -> EnumRet,
    {
        if depth >= MAX_HIERARCHY_DEPTH {
            return I3D_OK;
        }
        let Some(frame_type) = self.get(id).map(|f| f.frame_type) else {
            return I3D_OK;
        };
        let type_bit = match frame_type {
            FrameType::Visual => ENUMF_VISUAL,
            _ => 0,
        };
        let matches = (type_mask & ENUMF_ALL) == ENUMF_ALL || (type_mask & type_bit) != 0;
        if matches {
            match cb(self, id) {
                EnumRet::Cancel => return I3DERR_CANCELED,
                EnumRet::SkipChildren => return I3D_OK,
                EnumRet::Ok => {}
            }
        }
        let children = match self.get(id) {
            Some(f) => f.children.clone(),
            None => return I3D_OK,
        };
        for child in children {
            if self.enum_subtree(child, type_mask, cb, depth + 1) == I3DERR_CANCELED {
                return I3DERR_CANCELED;
            }
        }
        I3D_OK
    }

    fn update_w_matrix_depth(&mut self, id: FrameId, depth: usize) -> Option<Mat4> {
        if depth >= MAX_HIERARCHY_DEPTH {
            return self.get(id).map(|f| f.world_matrix);
        }
        let (valid, parent) = {
            let f = self.get(id)?;
            ((f.frm_flags & FRMFLAGS_WMAT_VALID) != 0, f.parent)
        };
        if valid {
            return self.get(id).map(|f| f.world_matrix);
        }
        if let Some(f) = self.get_mut(id) {
            f.update_matrix();
        }
        let parent_info = if let Some(pid) = parent {
            self.update_w_matrix_depth(pid, depth + 1)?;
            self.get(pid).map(|pf| (pf.world_matrix, pf.world_scale))
        } else {
            None
        };
        let f = self.get_mut(id)?;
        if let Some((pm, pscale)) = parent_info {
            f.world_matrix = f.local_matrix.mul_affine(&pm);
            f.world_scale = (f.scale.x + f.scale.y + f.scale.z) * pscale / 3.0;
        } else {
            f.world_matrix = f.local_matrix;
            f.world_scale = (f.scale.x + f.scale.y + f.scale.z) / 3.0;
        }
        f.frm_flags |= FRMFLAGS_WMAT_VALID;
        Some(f.world_matrix)
    }

    fn update_hr_bound_vol_depth(&mut self, id: FrameId, depth: usize) {
        if depth >= MAX_HIERARCHY_DEPTH {
            return;
        }
        let (frame_type, visual_bbox, children) = match self.get(id) {
            Some(f) => (f.frame_type, f.visual_bbox, f.children.clone()),
            None => return,
        };
        if frame_type == FrameType::Sector {
            if let Some(f) = self.get_mut(id) {
                f.frm_flags |= FRMFLAGS_HR_BOUND_VALID;
            }
            return;
        }
        let mut bbox = if frame_type == FrameType::Visual {
            visual_bbox.unwrap_or_else(BBox::invalid)
        } else {
            BBox::invalid()
        };
        for child_id in children {
            let (child_type, child_on, child_valid) = match self.get(child_id) {
                Some(cf) => (
                    cf.frame_type,
                    (cf.frm_flags & FRMFLAGS_ON) != 0,
                    (cf.frm_flags & FRMFLAGS_HR_BOUND_VALID) != 0,
                ),
                None => continue,
            };
            if child_type == FrameType::Volume || !child_on {
                continue;
            }
            if !child_valid {
                self.update_hr_bound_vol_depth(child_id, depth + 1);
            }
            let (child_bbox, child_local) = match self.get_mut(child_id) {
                Some(cf) => {
                    let b = cf.hr_bound_vol.bbox;
                    let m = *cf.get_local_matrix();
                    (b, m)
                }
                None => continue,
            };
            if child_bbox.is_valid() {
                let verts = child_bbox.vertices();
                for v in &verts.corners {
                    bbox.absorb(v.transform_point(&child_local));
                }
            }
        }
        let bsphere = if bbox.is_valid() {
            let half = bbox.max.sub_vec(bbox.min).mul_scalar(0.5);
            let sq = half.square();
            let radius = if sq.is_finite() && sq > 0.0 {
                sq.sqrt()
            } else {
                0.0
            };
            BSphere {
                pos: bbox.min.add_vec(half),
                radius,
            }
        } else {
            BSphere {
                pos: Vec3::ZERO,
                radius: 0.0,
            }
        };
        if let Some(f) = self.get_mut(id) {
            f.hr_bound_vol = BVolume { bbox, bsphere };
            f.frm_flags |= FRMFLAGS_HR_BOUND_VALID;
        }
    }

    /// `I3D_frame::GetHRBoundVolume(I3D_bvolume &)` (`Game.exe` RVA `0x3bd30`).
    pub fn get_hr_bound_volume(&mut self, id: FrameId) -> Option<BVolume> {
        let valid = (self.get(id)?.frm_flags & FRMFLAGS_HR_BOUND_VALID) != 0;
        if !valid {
            self.update_hr_bound_vol_depth(id, 0);
        }
        self.get(id).map(|f| f.hr_bound_vol)
    }

    /// `I3D_frame::GetMatrix` (`Game.exe` RVA `0x7acd0`).
    pub fn get_matrix(&mut self, id: FrameId) -> Option<Mat4> {
        self.update_w_matrix_depth(id, 0)
    }

    /// `I3D_frame::GetWorldPos` (`Game.exe` RVA `0x7a730`).
    pub fn get_world_pos(&mut self, id: FrameId) -> Option<Vec3> {
        self.get_matrix(id).map(|m| m.row(3))
    }

    /// `I3D_frame::GetWorldScale` (`Game.exe` RVA `0x7a7b0`).
    pub fn get_world_scale(&mut self, id: FrameId) -> Option<Vec3> {
        let (has_parent, local_scale) = {
            let f = self.get(id)?;
            (f.parent.is_some(), f.scale)
        };
        if !has_parent {
            return Some(local_scale);
        }
        self.get_matrix(id).map(|m| m.get_scale())
    }

    /// `I3D_frame::GetWorldRot` (`Game.exe` RVA `0x7a840`).
    pub fn get_world_rot(&mut self, id: FrameId) -> Option<Quat> {
        self.get_matrix(id).map(|m| Quat::from_matrix(&m))
    }

    /// `I3D_frame::GetWorldDir` (`Game.exe` RVA `0x7aa40`).
    pub fn get_world_dir(&mut self, id: FrameId) -> Option<Vec3> {
        let m = self.get_matrix(id)?;
        let mut dir = m.row(2);
        dir.normalize();
        Some(dir)
    }
}

// ---------------------------------------------------------------------------
// Group 2: C_chunk (10 Game.exe functions)
// ---------------------------------------------------------------------------

/// Abstract DTA I/O backend mirroring `rw_data.dll`'s `dtaOpen*`/`dtaRead`/
/// `dtaWrite`/`dtaSeek`/`dtaClose` functions (`game/C_chunk.h`).
pub trait ChunkIo {
    fn dta_open(&mut self, name: &str, force_dta: bool) -> i32;
    fn dta_open_write(&mut self, name: &str, flags: u32) -> i32;
    fn dta_read(&mut self, handle: i32, buf: &mut [u8]) -> usize;
    fn dta_write(&mut self, handle: i32, buf: &[u8]) -> i32;
    fn dta_seek(&mut self, handle: i32, offset: i32, origin: i32) -> i32;
    fn dta_close(&mut self, handle: i32) -> bool;
}

#[derive(Debug, Clone)]
struct OpenMemoryHandle {
    name: String,
    pos: usize,
    writable: bool,
}

/// Deterministic in-memory `ChunkIo` implementation for tests and tools.
#[derive(Debug, Clone, Default)]
pub struct MemoryChunkIo {
    files: BTreeMap<String, Vec<u8>>,
    handles: BTreeMap<i32, OpenMemoryHandle>,
    next_handle: i32,
}

impl MemoryChunkIo {
    pub fn new() -> Self {
        Self {
            files: BTreeMap::new(),
            handles: BTreeMap::new(),
            next_handle: 1,
        }
    }

    pub fn insert_file(&mut self, name: impl Into<String>, data: Vec<u8>) {
        self.files.insert(name.into(), data);
    }

    pub fn file_bytes(&self, name: &str) -> Option<&[u8]> {
        self.files.get(name).map(Vec::as_slice)
    }
}

impl ChunkIo for MemoryChunkIo {
    fn dta_open(&mut self, name: &str, _force_dta: bool) -> i32 {
        if !self.files.contains_key(name) {
            return DTA_INVALID_HANDLE;
        }
        let h = self.next_handle;
        self.next_handle = self.next_handle.saturating_add(1);
        self.handles.insert(
            h,
            OpenMemoryHandle {
                name: name.to_owned(),
                pos: 0,
                writable: false,
            },
        );
        h
    }

    fn dta_open_write(&mut self, name: &str, _flags: u32) -> i32 {
        self.files.insert(name.to_owned(), Vec::new());
        let h = self.next_handle;
        self.next_handle = self.next_handle.saturating_add(1);
        self.handles.insert(
            h,
            OpenMemoryHandle {
                name: name.to_owned(),
                pos: 0,
                writable: true,
            },
        );
        h
    }

    fn dta_read(&mut self, handle: i32, buf: &mut [u8]) -> usize {
        let Some(entry) = self.handles.get_mut(&handle) else {
            return 0;
        };
        let Some(data) = self.files.get(&entry.name) else {
            return 0;
        };
        if entry.pos >= data.len() {
            return 0;
        }
        let avail = data.len() - entry.pos;
        let to_copy = avail.min(buf.len());
        buf[..to_copy].copy_from_slice(&data[entry.pos..entry.pos + to_copy]);
        entry.pos += to_copy;
        to_copy
    }

    fn dta_write(&mut self, handle: i32, buf: &[u8]) -> i32 {
        let Some(entry) = self.handles.get_mut(&handle) else {
            return -1;
        };
        if !entry.writable {
            return -1;
        }
        let Some(data) = self.files.get_mut(&entry.name) else {
            return -1;
        };
        let end = match entry.pos.checked_add(buf.len()) {
            Some(v) => v,
            None => return -1,
        };
        if end > data.len() {
            data.resize(end, 0);
        }
        data[entry.pos..end].copy_from_slice(buf);
        entry.pos = end;
        i32::try_from(buf.len()).unwrap_or(i32::MAX)
    }

    fn dta_seek(&mut self, handle: i32, offset: i32, origin: i32) -> i32 {
        let Some(entry) = self.handles.get_mut(&handle) else {
            return -1;
        };
        let Some(data) = self.files.get(&entry.name) else {
            return -1;
        };
        let base: i64 = match origin {
            SEEK_SET => 0,
            SEEK_CUR => entry.pos as i64,
            SEEK_END => data.len() as i64,
            _ => return -1,
        };
        let target = base + i64::from(offset);
        if target < 0 {
            return -1;
        }
        let Ok(new_pos) = usize::try_from(target) else {
            return -1;
        };
        entry.pos = new_pos;
        i32::try_from(new_pos).unwrap_or(-1)
    }

    fn dta_close(&mut self, handle: i32) -> bool {
        self.handles.remove(&handle).is_some()
    }
}

/// Chunked binary file reader/writer (`C_chunk` from `game/C_chunk.h`, `C_chunk.cpp`).
#[derive(Debug, Clone)]
pub struct ChunkStream {
    stack: Vec<i32>,
    open: bool,
    handle: i32,
    write: bool,
    file_size: i32,
}

impl Default for ChunkStream {
    fn default() -> Self {
        Self::new()
    }
}

impl ChunkStream {
    pub fn new() -> Self {
        Self {
            stack: Vec::new(),
            open: false,
            handle: DTA_INVALID_HANDLE,
            write: false,
            file_size: -1,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn is_write(&self) -> bool {
        self.write
    }

    pub fn file_size(&self) -> i32 {
        self.file_size
    }

    /// Writes a 6-byte chunk header placeholder and pushes its start offset onto `stack`.
    pub fn w_ascend(&mut self, io: &mut dyn ChunkIo, chunk_type: u16) -> bool {
        if !self.open || !self.write || self.stack.len() >= MAX_CHUNK_STACK_DEPTH {
            return false;
        }
        let pos = io.dta_seek(self.handle, 0, SEEK_CUR);
        if pos < 0 {
            return false;
        }
        let mut hdr = [0u8; 6];
        hdr[0..2].copy_from_slice(&chunk_type.to_le_bytes());
        if io.dta_write(self.handle, &hdr) != 6 {
            return false;
        }
        self.stack.push(pos);
        true
    }

    /// Writes raw bytes when open in write mode (`C_chunk::Write`).
    pub fn write(&mut self, io: &mut dyn ChunkIo, data: &[u8]) {
        if self.open && self.write {
            let _ = io.dta_write(self.handle, data);
        }
    }

    /// `C_chunk::OpenFile` (`Game.exe` RVA `0x11be0`).
    pub fn open_file(&mut self, io: &mut dyn ChunkIo, name: &str, for_write: bool) -> bool {
        if self.open {
            return false;
        }
        self.file_size = -1;
        self.handle = if for_write {
            io.dta_open_write(name, 0)
        } else {
            io.dta_open(name, false)
        };
        if self.handle != DTA_INVALID_HANDLE {
            self.write = for_write;
            if !for_write {
                self.file_size = io.dta_seek(self.handle, 0, SEEK_END);
            }
            let _ = io.dta_seek(self.handle, 0, SEEK_SET);
            self.stack.clear();
            self.open = true;
            return true;
        }
        false
    }

    /// `C_chunk::Descend` (`Game.exe` RVA `0x4ce0`).
    /// Leaves the current chunk: seeks to chunk end when reading, or backpatches
    /// the chunk size header when writing.
    pub fn descend(&mut self, io: &mut dyn ChunkIo) -> bool {
        if !self.open {
            return false;
        }
        let Some(&top) = self.stack.last() else {
            return false;
        };
        if !self.write {
            let _ = io.dta_seek(self.handle, top, SEEK_SET);
        } else {
            let pos = io.dta_seek(self.handle, 0, SEEK_CUR);
            if pos < 0 {
                return false;
            }
            let size = pos.saturating_sub(top);
            let _ = io.dta_seek(self.handle, top.saturating_add(2), SEEK_SET);
            let _ = io.dta_write(self.handle, &size.to_le_bytes());
            let _ = io.dta_seek(self.handle, pos, SEEK_SET);
        }
        self.stack.pop();
        true
    }

    /// `C_chunk::Read` (`Game.exe` RVA `0x4d80`).
    /// Reads `buffer.len()` bytes if open for reading and the current chunk has enough left.
    pub fn read(&mut self, io: &mut dyn ChunkIo, buffer: &mut [u8]) -> bool {
        if !self.open || self.write {
            return false;
        }
        let Ok(len) = i32::try_from(buffer.len()) else {
            return false;
        };
        if let Some(&end) = self.stack.last() {
            let pos = io.dta_seek(self.handle, 0, SEEK_CUR);
            if pos < 0 {
                return false;
            }
            let remaining = end.saturating_sub(pos).max(0);
            if len > remaining {
                return false;
            }
        }
        io.dta_read(self.handle, buffer) >= buffer.len()
    }

    /// `C_chunk::Close` (`Game.exe` RVA `0x11d40`).
    /// Descends all open chunks when writing, then closes the handle.
    pub fn close(&mut self, io: &mut dyn ChunkIo) -> bool {
        if self.open {
            if self.write {
                while !self.stack.is_empty() {
                    if !self.descend(io) {
                        break;
                    }
                }
            }
            let _ = io.dta_close(self.handle);
            self.handle = DTA_INVALID_HANDLE;
            self.open = false;
            self.stack.clear();
            return true;
        }
        false
    }

    /// `C_chunk::~C_chunk` (`Game.exe` RVA `0x11c50`).
    pub fn destroy(&mut self, io: &mut dyn ChunkIo) {
        let _ = self.close(io);
    }

    /// `C_chunk::RAscend` (`Game.exe` RVA `0x4b4d0`).
    /// Reads a 6-byte chunk header `(type: u16, size: i32)`, pushes the chunk end
    /// position, and returns `Some(chunk_type)`.
    pub fn r_ascend(&mut self, io: &mut dyn ChunkIo) -> Option<u16> {
        if !self.open || self.write || self.stack.len() >= MAX_CHUNK_STACK_DEPTH {
            return None;
        }
        let parent_end = self.stack.last().copied();
        if let Some(p_end) = parent_end {
            let start_pos = io.dta_seek(self.handle, 0, SEEK_CUR);
            if start_pos < 0 || p_end.saturating_sub(start_pos) < 6 {
                return None;
            }
        }
        let mut hdr = [0u8; 6];
        if io.dta_read(self.handle, &mut hdr) == 6 {
            let chunk_type = u16::from_le_bytes([hdr[0], hdr[1]]);
            let chunk_size = i32::from_le_bytes([hdr[2], hdr[3], hdr[4], hdr[5]]);
            if chunk_size < 6 {
                return None;
            }
            let pos = io.dta_seek(self.handle, 0, SEEK_CUR);
            if pos < 0 {
                return None;
            }
            let end = pos.checked_add(chunk_size - 6)?;
            if let Some(p_end) = parent_end {
                if end > p_end {
                    return None;
                }
            }
            if self.file_size >= 0 && end > self.file_size {
                return None;
            }
            self.stack.push(end);
            return Some(chunk_type);
        }
        None
    }

    /// `C_chunk::Size` (`Game.exe` RVA `0x4b6a0`).
    /// Returns bytes remaining in the current chunk.
    pub fn size(&self, io: &mut dyn ChunkIo) -> i32 {
        if !self.open {
            return 0;
        }
        let Some(&end) = self.stack.last() else {
            return 0;
        };
        let pos = io.dta_seek(self.handle, 0, SEEK_CUR);
        if pos == -1 {
            return 0;
        }
        end.saturating_sub(pos)
    }

    /// `C_chunk::ReadString` (`Game.exe` RVA `0x4b6d0`).
    /// Reads up to 999 bytes of the current chunk as a NUL-terminated string and descends.
    pub fn read_string(&mut self, io: &mut dyn ChunkIo) -> Option<String> {
        if !self.open || self.write {
            return None;
        }
        let end = *self.stack.last()?;
        let pos = io.dta_seek(self.handle, 0, SEEK_CUR);
        if pos < 0 {
            return None;
        }
        let to_read = end.saturating_sub(pos).clamp(0, 999) as usize;
        let mut buf = [0u8; 1000];
        let _ = self.read(io, &mut buf[..to_read]);
        let nul_pos = buf[..to_read]
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(to_read);
        let s = String::from_utf8_lossy(&buf[..nul_pos]).into_owned();
        let _ = self.descend(io);
        Some(s)
    }

    /// `C_chunk::GetHandle` (`Game.exe` RVA `0x148480`).
    pub fn get_handle(&self) -> i32 {
        if self.open {
            self.handle
        } else {
            DTA_INVALID_HANDLE
        }
    }

    /// `C_chunk::ReadDword` (`Game.exe` RVA `0x148490`).
    /// Reads a 32-bit little-endian integer from the current chunk and descends.
    pub fn read_dword(&mut self, io: &mut dyn ChunkIo) -> i32 {
        if !self.open || self.write {
            return 0;
        }
        let mut buf = [0u8; 4];
        let _ = self.read(io, &mut buf);
        let _ = self.descend(io);
        i32::from_le_bytes(buf)
    }
}

// ---------------------------------------------------------------------------
// Group 3: C_I3D_cache<I3D_model> (10 Game.exe functions)
// ---------------------------------------------------------------------------

/// Backend interface used by `I3dModelCache` and `CacheBaseBlock::open_model`.
pub trait ModelCacheBackend {
    fn create_new_model(&mut self) -> Option<FrameId>;
    fn open_model(
        &mut self,
        obj: FrameId,
        full_path: &str,
        flags: u32,
        error_cb: Option<&mut (dyn FnMut(&str) + '_)>,
    ) -> u32;
    fn duplicate_model(&mut self, dst: FrameId, src: FrameId);
    fn get_ref_count(&self, obj: FrameId) -> i32;
    fn add_ref_model(&mut self, obj: FrameId);
    fn release_model(&mut self, obj: FrameId);
    fn set_model_name(&mut self, obj: FrameId, name: &str);
}

/// Concrete in-memory `ModelCacheBackend` backed by a `FrameScene`.
#[derive(Debug, Default)]
pub struct SceneModelBackend {
    pub scene: FrameScene,
    /// Map from full path (case-insensitive key stored lowercased) to result code.
    pub files: BTreeMap<String, u32>,
    /// Records every `(full_path, flags)` open attempt in order.
    pub open_log: Vec<(String, u32)>,
    /// Optional toggle to simulate `CreateNew()` returning `NULL`.
    pub fail_create_new: bool,
}

impl SceneModelBackend {
    pub fn new() -> Self {
        Self {
            scene: FrameScene::new(),
            files: BTreeMap::new(),
            open_log: Vec::new(),
            fail_create_new: false,
        }
    }

    pub fn register_file(&mut self, full_path: &str, result: u32) {
        self.files.insert(full_path.to_ascii_lowercase(), result);
    }
}

impl ModelCacheBackend for SceneModelBackend {
    fn create_new_model(&mut self) -> Option<FrameId> {
        if self.fail_create_new {
            return None;
        }
        Some(self.scene.create_frame(FrameType::Model, None))
    }

    fn open_model(
        &mut self,
        obj: FrameId,
        full_path: &str,
        flags: u32,
        error_cb: Option<&mut (dyn FnMut(&str) + '_)>,
    ) -> u32 {
        self.open_log.push((full_path.to_owned(), flags));
        let key = full_path.to_ascii_lowercase();
        let res = self.files.get(&key).copied().unwrap_or(I3DERR_NOFILE);
        if res == I3D_OK {
            self.scene.set_name(obj, Some(full_path));
        } else if (flags & I3DLOAD_ERRORS) != 0 && res != I3DERR_NOFILE {
            if let Some(cb) = error_cb {
                cb(&format!("Loader error {res:#x} for {full_path}"));
            }
        }
        res
    }

    fn duplicate_model(&mut self, dst: FrameId, src: FrameId) {
        let _ = self.scene.duplicate_frame_data(dst, src);
    }

    fn get_ref_count(&self, obj: FrameId) -> i32 {
        self.scene.ref_count(obj)
    }

    fn add_ref_model(&mut self, obj: FrameId) {
        self.scene.add_ref(obj);
    }

    fn release_model(&mut self, obj: FrameId) {
        let _ = self.scene.release_frame(obj);
    }

    fn set_model_name(&mut self, obj: FrameId, name: &str) {
        self.scene.set_name(obj, Some(name));
    }
}

/// Cache entry (`C_I3D_cache<I3D_model>::S_itm` in `game/I3D_cache.h`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelCacheItem {
    pub obj: Option<FrameId>,
    pub name: String,
}

impl Default for ModelCacheItem {
    fn default() -> Self {
        Self::new()
    }
}

impl ModelCacheItem {
    /// `C_I3D_cache<I3D_model>::S_itm::S_itm` (`Game.exe` RVA `0x3730`).
    pub fn new() -> Self {
        Self {
            obj: None,
            name: String::new(),
        }
    }

    /// `C_I3D_cache<I3D_model>::S_itm::operator=` (`Game.exe` RVA `0x1c2540`).
    pub fn assign_from(&mut self, other: &Self) {
        self.obj = other.obj;
        self.name.clear();
        self.name.push_str(&other.name);
    }

    /// `C_I3D_cache<I3D_model>::S_itm::~S_itm` (`Game.exe` RVA `0x10c30`).
    pub fn destroy(&mut self) {
        self.name.clear();
        self.obj = None;
    }
}

/// Model cache (`C_I3D_cache<I3D_model>` in `game/I3D_cache.h`).
#[derive(Debug, Clone)]
pub struct I3dModelCache {
    pub items: Vec<ModelCacheItem>,
    pub dirs: Vec<String>,
    pub cache_size: usize,
}

impl Default for I3dModelCache {
    fn default() -> Self {
        Self::new()
    }
}

impl I3dModelCache {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            dirs: Vec::new(),
            cache_size: DEFAULT_CACHE_SIZE,
        }
    }

    pub fn set_cache_size(&mut self, size: usize) {
        self.cache_size = size;
    }

    /// Releases every cached object in reverse order (`C_I3D_cache::Clear`).
    pub fn clear<B: ModelCacheBackend>(&mut self, backend: &mut B) {
        for item in self.items.iter_mut().rev() {
            if let Some(obj) = item.obj {
                backend.release_model(obj);
            }
            item.destroy();
        }
        self.items.clear();
    }

    fn normalize_dir(dir: &str) -> String {
        let mut d = dir.to_owned();
        if !d.ends_with('\\') {
            d.push('\\');
        }
        d
    }

    fn evict_one_if_full<B: ModelCacheBackend>(&mut self, backend: &mut B) {
        if self.items.len() >= self.cache_size {
            if let Some(pos) = self.items.iter().position(|it| {
                it.obj
                    .map(|id| backend.get_ref_count(id) == 1)
                    .unwrap_or(false)
            }) {
                if let Some(obj) = self.items[pos].obj {
                    backend.release_model(obj);
                }
                self.items[pos].destroy();
                self.items.remove(pos);
            }
        }
    }

    /// `C_I3D_cache<I3D_model>::AddDir` (`Game.exe` RVA `0x1665a0`).
    pub fn add_dir(&mut self, dir: &str) {
        self.del_dir(dir);
        self.dirs.push(Self::normalize_dir(dir));
    }

    /// `C_I3D_cache<I3D_model>::DelDir` (`Game.exe` RVA `0x1c06a0`).
    pub fn del_dir(&mut self, dir: &str) {
        let target = Self::normalize_dir(dir);
        for i in (0..self.dirs.len()).rev() {
            if self.dirs[i] == target {
                self.dirs.remove(i);
                break;
            }
        }
    }

    /// `C_I3D_cache<I3D_model>::MakeRelative` (`Game.exe` RVA `0x1c0930`).
    /// Strips `cwd\` if matched, then strips the first matching search directory
    /// in place, returning `true` on match or leaving `name` untouched on `false`.
    pub fn make_relative(&self, name: &mut String, cwd: &str) -> bool {
        let mask = format!("{cwd}\\*");
        let mut s = name.clone();
        if c_str_match(&s, &mask) {
            let strip_len = mask.len().saturating_sub(1);
            if let Some(rest) = s.get(strip_len..) {
                s = rest.to_owned();
            }
        }
        for dir in &self.dirs {
            let d = format!("{dir}*");
            if c_str_match(&s, &d) {
                if let Some(rest) = s.get(dir.len()..) {
                    *name = rest.to_owned();
                    return true;
                }
            }
        }
        false
    }

    /// `C_I3D_cache<I3D_model>::Open` (`Game.exe` RVA `0x87e0`).
    pub fn open<B: ModelCacheBackend>(
        &mut self,
        backend: &mut B,
        obj: FrameId,
        name: &str,
        flags: u32,
        mut cb: Option<&mut (dyn FnMut(&str) + '_)>,
    ) -> u32 {
        if let Some(pos) = self.items.iter().rposition(|it| it.obj == Some(obj)) {
            self.items[pos].destroy();
            self.items.remove(pos);
        }
        for item in &self.items {
            if !c_str_match(&item.name, name) {
                continue;
            }
            if let Some(cached) = item.obj {
                backend.duplicate_model(obj, cached);
                return I3D_OK;
            }
        }
        let mut ret = I3DERR_NOFILE;
        let mut fl = flags | I3DLOAD_BUILD_SECTORS;
        if cb.is_some() {
            fl |= I3DLOAD_ERRORS;
        }
        for dir in self.dirs.clone() {
            let full_path = format!("{dir}{name}");
            let iter_cb = cb.as_mut().map(|f| &mut **f as &mut dyn FnMut(&str));
            ret = backend.open_model(obj, &full_path, fl, iter_cb);
            match ret {
                I3DERR_NOFILE => continue,
                I3DERR_OUTOFMEM | I3DERR_FILECORRUPTED => return ret,
                r if (r as i32) < 0 => continue,
                _ => {}
            }
            self.evict_one_if_full(backend);
            let mut item = ModelCacheItem::new();
            item.name = name.to_owned();
            let copy = backend.create_new_model();
            if let Some(copy_id) = copy {
                backend.duplicate_model(copy_id, obj);
            }
            item.obj = copy;
            self.items.push(item);
            return ret;
        }
        if let Some(cb_fn) = cb {
            let msg = format!("Failed to open file: {name}");
            cb_fn(&msg);
        }
        ret
    }

    /// `C_I3D_cache<I3D_model>::Create` (`Game.exe` RVA `0x1c0290`).
    pub fn create<B: ModelCacheBackend>(
        &mut self,
        backend: &mut B,
        name: &str,
        mut cb: Option<&mut (dyn FnMut(&str) + '_)>,
    ) -> (u32, Option<FrameId>) {
        for item in &self.items {
            if !c_str_match(&item.name, name) {
                continue;
            }
            if let Some(cached) = item.obj {
                backend.add_ref_model(cached);
                return (I3D_OK, Some(cached));
            }
        }
        let mut ret = I3DERR_NOFILE;
        let Some(o) = backend.create_new_model() else {
            return (I3D_OK, None);
        };
        let fl = if cb.is_some() { I3DLOAD_ERRORS } else { 0 };
        for dir in self.dirs.clone() {
            let full_path = format!("{dir}{name}");
            let iter_cb = cb.as_mut().map(|f| &mut **f as &mut dyn FnMut(&str));
            ret = backend.open_model(o, &full_path, fl, iter_cb);
            if ret == I3DERR_NOFILE {
                continue;
            }
            if ret == I3DERR_OUTOFMEM || ret == I3DERR_FILECORRUPTED {
                backend.release_model(o);
                return (ret, None);
            }
            if (ret as i32) < 0 {
                continue;
            }
            self.evict_one_if_full(backend);
            let mut item = ModelCacheItem::new();
            item.obj = Some(o);
            item.name = name.to_owned();
            self.items.push(item);
            backend.add_ref_model(o);
            return (ret, Some(o));
        }
        backend.release_model(o);
        if let Some(cb_fn) = cb {
            let msg = format!("Failed to load file: {name}");
            cb_fn(&msg);
        }
        (ret, None)
    }

    /// `C_I3D_cache<I3D_model>::~C_I3D_cache<I3D_model>` (`Game.exe` RVA `0x1c1fd0`).
    pub fn destroy<B: ModelCacheBackend>(&mut self, backend: &mut B) {
        self.clear(backend);
    }

    /// `C_I3D_cache<I3D_model>::scalar deleting destructor` (`Game.exe` RVA `0x1c1fb0`).
    /// Runs `destroy`, then deallocates when `delete_flag & 1 != 0`.
    pub fn scalar_deleting_destroy<B: ModelCacheBackend>(
        mut this: Box<Self>,
        backend: &mut B,
        delete_flag: u32,
    ) -> Option<Box<Self>> {
        this.destroy(backend);
        if (delete_flag & 1) != 0 {
            drop(this);
            None
        } else {
            Some(this)
        }
    }
}

// ---------------------------------------------------------------------------
// Group 1: C_cache_base_block & S_hlp (10 Game.exe functions)
// ---------------------------------------------------------------------------

/// A single instance of a cached model set (`S_cache_model_one`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheModelOne {
    pub frame: Option<FrameId>,
    pub used: bool,
}

/// A model set shared across base blocks (`S_cache_model_set`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheModelSet {
    pub name: String,
    pub instances: Vec<CacheModelOne>,
}

/// A model placement inside a base block (`S_cache_model_inbb`).
#[derive(Debug, Clone, PartialEq)]
pub struct CacheModelInBlock {
    pub block: u16,
    pub model: u16,
    pub instance: u16,
    pub pos: Vec3,
    pub rot: Quat,
    pub scale: Vec3,
    pub unknown_30: u32,
    pub visible: bool,
    pub visual_scale: Vec3,
}

impl Default for CacheModelInBlock {
    fn default() -> Self {
        Self {
            block: 0,
            model: CACHE_NONE,
            instance: CACHE_NONE,
            pos: Vec3::ZERO,
            rot: Quat::IDENTITY,
            scale: Vec3::ONE,
            unknown_30: 0,
            visible: true,
            visual_scale: Vec3::ONE,
        }
    }
}

/// A single city base block (`S_cache_base_block`).
#[derive(Debug, Clone, PartialEq)]
pub struct CacheBaseBlockEntry {
    pub frame: Option<FrameId>,
    pub active: bool,
    pub visuals: Vec<FrameId>,
    pub pos: Vec2,
    pub radius: f32,
    pub points: [Vec2; 4],
    pub dirs: [Vec2; 4],
    pub models: Vec<CacheModelInBlock>,
}

impl Default for CacheBaseBlockEntry {
    fn default() -> Self {
        Self {
            frame: None,
            active: false,
            visuals: Vec::new(),
            pos: Vec2::ZERO,
            radius: 0.0,
            points: [Vec2::ZERO; 4],
            dirs: [Vec2::ZERO; 4],
            models: Vec::new(),
        }
    }
}

/// Scene callback helper (`C_cache_base_block::S_hlp` in `game/mission/m_cache.cpp`).
pub struct CacheBaseBlockHlp;

impl CacheBaseBlockHlp {
    /// `C_cache_base_block::S_hlp::cbDupl` (`Game.exe` RVA `0x1310`).
    /// Links visuals named `LLwcol*` or `wcol*` (ASCII case-insensitive) to the
    /// first such frame, placing that first frame under the primary sector and
    /// switching it off.
    pub fn cb_dupl(scene: &mut FrameScene, frm: FrameId, first: &mut Option<FrameId>) -> EnumRet {
        let name = match scene.get(frm) {
            Some(f) => f.get_name().to_owned(),
            None => return EnumRet::Ok,
        };
        if starts_with_ascii_ci(&name, "LLwcol") {
            if let Some(first_id) = *first {
                scene.link_to(frm, Some(first_id), I3DLINK_UPDMATRIX);
            } else {
                let primary = scene.primary_sector();
                scene.link_to(frm, primary, I3DLINK_UPDMATRIX);
                scene.set_on(frm, false);
                *first = Some(frm);
            }
        }
        if starts_with_ascii_ci(&name, "wcol") {
            if let Some(first_id) = *first {
                scene.link_to(frm, Some(first_id), I3DLINK_UPDMATRIX);
            } else {
                let primary = scene.primary_sector();
                scene.link_to(frm, primary, I3DLINK_UPDMATRIX);
                scene.set_on(frm, false);
                *first = Some(frm);
            }
        }
        EnumRet::Ok
    }
}

/// City base block streaming cache (`C_cache_base_block` in `game/mission/m_cache.*`).
#[derive(Debug, Clone)]
pub struct CacheBaseBlock {
    pub blocks: Vec<CacheBaseBlockEntry>,
    pub model_sets: Vec<CacheModelSet>,
    pub tick_set: u32,
    pub open: bool,
    pub timer: u32,
    pub cam_pos: Vec3,
}

impl Default for CacheBaseBlock {
    fn default() -> Self {
        Self::new()
    }
}

impl CacheBaseBlock {
    /// `C_cache_base_block::C_cache_base_block` (`Game.exe` RVA `0x1070`).
    pub fn new() -> Self {
        Self {
            blocks: Vec::new(),
            model_sets: Vec::new(),
            tick_set: 0,
            open: false,
            timer: 0,
            cam_pos: Vec3::ZERO,
        }
    }

    /// Closes all blocks and releases all model-set instances (`C_cache_base_block::Close`).
    pub fn close(&mut self, scene: &mut FrameScene) {
        self.open = false;
        self.blocks.clear();
        for set in self.model_sets.iter_mut().rev() {
            for inst in set.instances.iter_mut().rev() {
                if let Some(fid) = inst.frame.take() {
                    scene.link_to(fid, None, 0);
                    scene.release_frame(fid);
                }
            }
        }
        self.model_sets.clear();
    }

    /// `C_cache_base_block::~C_cache_base_block` (`Game.exe` RVA `0x10a0`).
    pub fn destroy(&mut self, scene: &mut FrameScene) {
        self.close(scene);
    }

    /// `C_cache_base_block::PrepareScene` (`Game.exe` RVA `0x12e0`).
    pub fn prepare_scene(&self, scene: &mut FrameScene) {
        let Some(root) = scene.root_frame() else {
            return;
        };
        let mut first: Option<FrameId> = None;
        scene.enum_frames(root, ENUMF_VISUAL, &mut |sc, frm| {
            CacheBaseBlockHlp::cb_dupl(sc, frm, &mut first)
        });
    }

    /// `C_cache_base_block::OpenModel` (`Game.exe` RVA `0x1ca0`).
    /// Looks up a model set by name (ASCII case-insensitive), or opens a new
    /// model via `model_cache`, naming it `off{index}seg0`. Returns `CACHE_NONE` on failure.
    pub fn open_model<B: ModelCacheBackend>(
        &mut self,
        model_cache: &mut I3dModelCache,
        backend: &mut B,
        name: &str,
    ) -> u16 {
        for i in (0..self.model_sets.len()).rev() {
            if self.model_sets[i].name.eq_ignore_ascii_case(name) {
                return i as u16;
            }
        }
        if self.model_sets.len() >= CACHE_NONE as usize {
            return CACHE_NONE;
        }
        let index = self.model_sets.len() as u16;
        let Some(model) = backend.create_new_model() else {
            return CACHE_NONE;
        };
        if model_cache.open(backend, model, name, 0, None) == I3D_OK {
            let label = format!("off{index}seg0");
            backend.set_model_name(model, &label);
            self.model_sets.push(CacheModelSet {
                name: name.to_owned(),
                instances: vec![CacheModelOne {
                    frame: Some(model),
                    used: false,
                }],
            });
            index
        } else {
            backend.release_model(model);
            CACHE_NONE
        }
    }

    fn hide_model(&mut self, scene: &mut FrameScene, model: u16, instance: u16) {
        if model == CACHE_NONE || instance == CACHE_NONE {
            return;
        }
        let Some(set) = self.model_sets.get_mut(model as usize) else {
            return;
        };
        let Some(inst) = set.instances.get_mut(instance as usize) else {
            return;
        };
        if inst.used {
            inst.used = false;
            if let Some(fid) = inst.frame {
                scene.link_to(fid, None, 0);
            }
        }
    }

    fn deactivate_block(&mut self, scene: &mut FrameScene, index: usize) {
        let Some(block) = self.blocks.get_mut(index) else {
            return;
        };
        if let Some(fid) = block.frame {
            scene.set_on(fid, false);
        }
        block.active = false;
        let visuals = block.visuals.clone();
        for vis in visuals.into_iter().rev() {
            scene.set_on(vis, false);
        }
        let to_hide: Vec<(u16, u16)> = block
            .models
            .iter()
            .rev()
            .filter(|m| m.visible)
            .map(|m| (m.model, m.instance))
            .collect();
        for (model, instance) in to_hide {
            self.hide_model(scene, model, instance);
        }
    }

    /// `C_cache_base_block::FindModel` (`Game.exe` RVA `0x2cb0`).
    pub fn find_model(&self, model: u16, instance: u16) -> Option<FrameId> {
        if model == CACHE_NONE || instance == CACHE_NONE {
            return None;
        }
        self.model_sets
            .get(model as usize)?
            .instances
            .get(instance as usize)?
            .frame
    }

    /// `C_cache_base_block::DestroyFrame` (`Game.exe` RVA `0x2cf0`).
    /// Marks a placed model invisible and hides its active instance immediately.
    pub fn destroy_frame(
        &mut self,
        scene: &mut FrameScene,
        model_ref: Option<&mut CacheModelInBlock>,
    ) -> bool {
        let Some(m) = model_ref else {
            return false;
        };
        if !m.visible {
            return false;
        }
        m.visible = false;
        let index = m.block as usize;
        let is_active = self.blocks.get(index).is_some_and(|b| b.active);
        if is_active {
            self.hide_model(scene, m.model, m.instance);
        }
        true
    }

    /// `C_cache_base_block::VisibleAllFrames` (`Game.exe` RVA `0x2dc0`).
    /// Restores visibility on all block models, deactivating active blocks and
    /// priming `timer = 10000` so the next tick immediately re-evaluates them.
    pub fn visible_all_frames(&mut self, scene: &mut FrameScene) {
        for i in (0..self.blocks.len()).rev() {
            let model_count = self.blocks[i].models.len();
            for j in (0..model_count).rev() {
                self.blocks[i].models[j].visible = true;
                if self.blocks[i].active {
                    self.deactivate_block(scene, i);
                }
            }
        }
        self.timer = 10000;
    }

    /// `C_cache_base_block::IsBlockInRange` (`Game.exe` RVA `0x2f90`).
    /// Tests bounding circle, then edge strips (`points[3], points[2], points[3],
    /// points[1]` matching the original), and finally the 4 corners against `radius`.
    pub fn is_block_in_range(&self, index: usize, pos: Vec2, radius: f32) -> bool {
        let Some(block) = self.blocks.get(index) else {
            return false;
        };
        if !pos.x.is_finite() || !pos.y.is_finite() || !radius.is_finite() || radius < 0.0 {
            return false;
        }
        let d = block.pos.sub_vec(pos);
        let r = radius + block.radius;
        let dist_sq = d.x * d.x + d.y * d.y;
        let rad_sq = r * r;
        if !dist_sq.is_finite() || !rad_sq.is_finite() || dist_sq > rad_sq {
            return false;
        }
        let mut in_range = false;
        let dist = [
            pos.distance_to_line(block.points[3], block.dirs[0]),
            pos.distance_to_line(block.points[2], block.dirs[1]),
            pos.distance_to_line(block.points[3], block.dirs[2]),
            pos.distance_to_line(block.points[1], block.dirs[3]),
        ];
        let between01 = (dist[0] < 0.0 && dist[1] >= 0.0) || (dist[0] >= 0.0 && dist[1] < 0.0);
        let between23 = (dist[2] < 0.0 && dist[3] >= 0.0) || (dist[2] >= 0.0 && dist[3] < 0.0);
        if between01 {
            if between23 || dist[2].abs() <= radius || dist[3].abs() <= radius {
                in_range = true;
            }
        } else if between23 {
            if dist[0].abs() <= radius || dist[1].abs() <= radius {
                in_range = true;
            }
        } else {
            for pt in &block.points {
                let c = pos.sub_vec(*pt);
                if c.magnitude() <= radius {
                    in_range = true;
                    break;
                }
            }
        }
        in_range
    }

    /// `C_cache_base_block::IsOpen` (`Game.exe` RVA `0x7a3a0`).
    pub fn is_open(&self) -> bool {
        self.open
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    fn approx_vec3(a: Vec3, b: Vec3, eps: f32) -> bool {
        approx(a.x, b.x, eps) && approx(a.y, b.y, eps) && approx(a.z, b.z, eps)
    }

    #[test]
    fn chunk_write_read_descend_size_string_dword() {
        let mut io = MemoryChunkIo::new();
        let mut writer = ChunkStream::new();
        assert_eq!(writer.get_handle(), DTA_INVALID_HANDLE);
        assert!(writer.open_file(&mut io, "test.bin", true));
        assert!(writer.is_open());
        assert!(writer.is_write());
        assert_ne!(writer.get_handle(), DTA_INVALID_HANDLE);
        // Opening while already open fails.
        assert!(!writer.open_file(&mut io, "other.bin", true));

        assert!(writer.w_ascend(&mut io, CHUNK_CACHE));
        assert!(writer.w_ascend(&mut io, 100));
        writer.write(&mut io, &0x1234_5678i32.to_le_bytes());
        assert!(writer.descend(&mut io));

        assert!(writer.w_ascend(&mut io, 200));
        writer.write(&mut io, b"LostHeaven\0extra");
        assert!(writer.descend(&mut io));

        assert!(writer.w_ascend(&mut io, 300));
        writer.write(&mut io, &[1, 2, 3, 4, 5, 6]);
        // Deliberately leave chunks 300 and CHUNK_CACHE open so close() auto-descends them.
        writer.destroy(&mut io);
        assert!(!writer.is_open());
        assert_eq!(writer.get_handle(), DTA_INVALID_HANDLE);
        assert!(!writer.close(&mut io));

        // Now read back.
        let mut reader = ChunkStream::new();
        assert!(!reader.open_file(&mut io, "missing.bin", false));
        assert!(reader.open_file(&mut io, "test.bin", false));
        assert!(reader.file_size() > 0);
        assert_eq!(reader.r_ascend(&mut io), Some(CHUNK_CACHE));
        assert!(reader.size(&mut io) > 0);

        assert_eq!(reader.r_ascend(&mut io), Some(100));
        assert_eq!(reader.size(&mut io), 4);
        assert_eq!(reader.read_dword(&mut io), 0x1234_5678);

        assert_eq!(reader.r_ascend(&mut io), Some(200));
        assert_eq!(reader.read_string(&mut io).as_deref(), Some("LostHeaven"));

        assert_eq!(reader.r_ascend(&mut io), Some(300));
        let mut over = [0u8; 7];
        assert!(!reader.read(&mut io, &mut over));
        let mut exact = [0u8; 6];
        assert!(reader.read(&mut io, &mut exact));
        assert_eq!(exact, [1, 2, 3, 4, 5, 6]);
        assert_eq!(reader.size(&mut io), 0);
        assert!(reader.descend(&mut io));

        assert_eq!(reader.size(&mut io), 0);
        assert!(reader.descend(&mut io));
        assert!(reader.close(&mut io));
        assert_eq!(reader.size(&mut io), 0);
        assert!(!reader.descend(&mut io));
    }

    #[test]
    fn model_cache_dirs_relative_open_create_evict_and_destroy() {
        let mut backend = SceneModelBackend::new();
        backend.register_file("models\\hero.4ds", I3D_OK);
        backend.register_file("alt\\car.4ds", I3D_OK);
        backend.register_file("models\\bad.4ds", I3DERR_FILECORRUPTED);
        backend.register_file("alt\\bad.4ds", I3D_OK);
        backend.register_file("models\\m1.4ds", I3D_OK);
        backend.register_file("models\\m2.4ds", I3D_OK);

        let mut cache = Box::new(I3dModelCache::new());
        cache.add_dir("models");
        cache.add_dir("alt\\");
        cache.add_dir("models\\");
        assert_eq!(cache.dirs, vec!["alt\\", "models\\"]);

        // MakeRelative strips cwd and matching dir prefix.
        let mut p = "C:\\Game\\models\\hero.4ds".to_owned();
        assert!(cache.make_relative(&mut p, "C:\\Game"));
        assert_eq!(p, "hero.4ds");

        let mut unmatched = "C:\\Other\\foo.4ds".to_owned();
        assert!(!cache.make_relative(&mut unmatched, "C:\\Game"));
        assert_eq!(unmatched, "C:\\Other\\foo.4ds");

        // DelDir removes normalized directory.
        cache.del_dir("alt");
        assert_eq!(cache.dirs, vec!["models\\"]);
        cache.add_dir("alt");

        // S_itm constructors, assignment, and destroy.
        let mut it1 = ModelCacheItem::new();
        it1.obj = Some(FrameId(99));
        it1.name = "sample.4ds".to_owned();
        let mut it2 = ModelCacheItem::new();
        it2.assign_from(&it1);
        assert_eq!(it2, it1);
        it2.destroy();
        assert_eq!(it2.obj, None);
        assert!(it2.name.is_empty());

        // Open caches a duplicate; second Open hits cache without re-opening.
        let m_a = backend.create_new_model().unwrap();
        let m_b = backend.create_new_model().unwrap();
        assert_eq!(cache.open(&mut backend, m_a, "hero.4ds", 0, None), I3D_OK);
        assert_eq!(cache.items.len(), 1);
        let opens_before = backend.open_log.len();
        assert_eq!(cache.open(&mut backend, m_b, "HERO.*", 0, None), I3D_OK);
        assert_eq!(backend.open_log.len(), opens_before);

        // Corrupted file stops dir search immediately without reporting cb.
        let mut errors = Vec::new();
        let m_bad = backend.create_new_model().unwrap();
        assert_eq!(
            cache.open(
                &mut backend,
                m_bad,
                "bad.4ds",
                0,
                Some(&mut |msg| errors.push(msg.to_owned())),
            ),
            I3DERR_FILECORRUPTED
        );
        // Loader received I3DLOAD_ERRORS callback, cache itself didn't emit "Failed to open".
        assert!(!errors.iter().any(|e| e.starts_with("Failed to open file:")));

        // Missing file calls callback with exact message.
        errors.clear();
        let m_miss = backend.create_new_model().unwrap();
        assert_eq!(
            cache.open(
                &mut backend,
                m_miss,
                "nope.4ds",
                0,
                Some(&mut |msg| errors.push(msg.to_owned())),
            ),
            I3DERR_NOFILE
        );
        assert_eq!(errors, vec!["Failed to open file: nope.4ds"]);

        // Create hits cache and increments ref_count, or loads and caches.
        let (res, created_hit) = cache.create(&mut backend, "hero.4ds", None);
        assert_eq!(res, I3D_OK);
        let hit_id = created_hit.unwrap();
        assert_eq!(backend.get_ref_count(hit_id), 2);

        let (res_car, created_car) = cache.create(&mut backend, "car.4ds", None);
        assert_eq!(res_car, I3D_OK);
        let car_id = created_car.unwrap();
        assert_eq!(backend.get_ref_count(car_id), 2);

        // Cache eviction when full: release car_id external ref so ref_count == 1.
        backend.release_model(car_id);
        assert_eq!(backend.get_ref_count(car_id), 1);
        cache.set_cache_size(2);
        let (res_m1, created_m1) = cache.create(&mut backend, "m1.4ds", None);
        assert_eq!(res_m1, I3D_OK);
        assert!(created_m1.is_some());
        assert_eq!(cache.items.len(), 2);
        assert!(!cache.items.iter().any(|it| it.name == "car.4ds"));

        // Create missing emits "Failed to load file:".
        errors.clear();
        let (res_miss, obj_miss) = cache.create(
            &mut backend,
            "missing.4ds",
            Some(&mut |msg| errors.push(msg.to_owned())),
        );
        assert_eq!(res_miss, I3DERR_NOFILE);
        assert!(obj_miss.is_none());
        assert_eq!(errors, vec!["Failed to load file: missing.4ds"]);

        // Scalar deleting destructor with flag 0 keeps allocation, flag 1 frees it.
        let kept = I3dModelCache::scalar_deleting_destroy(cache, &mut backend, 0);
        let kept_box = kept.expect("flag 0 keeps box");
        assert!(kept_box.items.is_empty());
        assert!(I3dModelCache::scalar_deleting_destroy(kept_box, &mut backend, 1).is_none());
    }

    #[test]
    fn cache_base_block_prepare_open_find_destroy_visible_and_range() {
        let mut backend = SceneModelBackend::new();
        backend.register_file("models\\lamp.i3d", I3D_OK);
        let mut model_cache = I3dModelCache::new();
        model_cache.add_dir("models");

        let mut base = CacheBaseBlock::new();
        assert!(!base.is_open());
        assert_eq!(base.timer, 0);

        // PrepareScene + cbDupl links LLwcol* and wcol* under first match in primary sector.
        let root = backend.scene.root_frame().unwrap();
        let primary = backend.scene.primary_sector().unwrap();
        let v1 = backend
            .scene
            .create_frame(FrameType::Visual, Some("LLwcol_01"));
        let v2 = backend
            .scene
            .create_frame(FrameType::Visual, Some("wcol_02"));
        let v3 = backend
            .scene
            .create_frame(FrameType::Visual, Some("building"));
        backend.scene.link_to(v1, Some(root), 0);
        backend.scene.link_to(v2, Some(root), 0);
        backend.scene.link_to(v3, Some(root), 0);

        base.prepare_scene(&mut backend.scene);
        assert_eq!(backend.scene.get(v1).unwrap().get_parent(), Some(primary));
        assert!(!backend.scene.get(v1).unwrap().is_on());
        assert_eq!(backend.scene.get(v2).unwrap().get_parent(), Some(v1));
        assert_eq!(backend.scene.get(v3).unwrap().get_parent(), Some(root));
        assert!(backend.scene.get(v3).unwrap().is_on());

        // OpenModel loads once and reuses case-insensitively.
        let idx1 = base.open_model(&mut model_cache, &mut backend, "lamp.i3d");
        assert_eq!(idx1, 0);
        let idx2 = base.open_model(&mut model_cache, &mut backend, "LAMP.I3D");
        assert_eq!(idx2, 0);
        assert_eq!(
            base.open_model(&mut model_cache, &mut backend, "missing.i3d"),
            CACHE_NONE
        );

        let lamp_frame = base.find_model(0, 0).expect("model 0 inst 0");
        assert_eq!(
            backend.scene.get(lamp_frame).unwrap().get_name(),
            "off0seg0"
        );
        assert_eq!(base.find_model(CACHE_NONE, 0), None);
        assert_eq!(base.find_model(0, CACHE_NONE), None);
        assert_eq!(base.find_model(99, 0), None);

        // Build an active block with one model instance in use.
        base.model_sets[0].instances[0].used = true;
        backend.scene.link_to(lamp_frame, Some(primary), 0);
        let block_frame = backend.scene.create_frame(FrameType::Dummy, Some("blk0"));
        let vis_child = backend.scene.create_frame(FrameType::Visual, Some("vis0"));

        // Square block [0..10] x [0..10], centered at (5, 5), radius 8.
        let pts = [
            Vec2::new(0.0, 0.0),
            Vec2::new(10.0, 0.0),
            Vec2::new(10.0, 10.0),
            Vec2::new(0.0, 10.0),
        ];
        // Edge directions:
        // dir[0]: through pts[3]=(0,10) along (0,-1) -> left is +x, right is -x
        // dir[1]: through pts[2]=(10,10) along (0,-1) -> left is x>10 (pos), x<10 (neg)
        // dir[2]: through pts[3]=(0,10) along (1,0) -> y>10 pos, y<10 neg
        // dir[3]: through pts[1]=(10,0) along (1,0) -> y>0 pos, y<0 neg
        let dirs = [
            Vec2::new(0.0, -1.0),
            Vec2::new(0.0, -1.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(1.0, 0.0),
        ];
        base.blocks.push(CacheBaseBlockEntry {
            frame: Some(block_frame),
            active: true,
            visuals: vec![vis_child],
            pos: Vec2::new(5.0, 5.0),
            radius: 8.0,
            points: pts,
            dirs,
            models: vec![CacheModelInBlock {
                block: 0,
                model: 0,
                instance: 0,
                visible: true,
                ..CacheModelInBlock::default()
            }],
        });
        base.open = true;
        assert!(base.is_open());

        // IsBlockInRange: interior, near edge, near corner, far away, OOB, NaN.
        assert!(base.is_block_in_range(0, Vec2::new(5.0, 5.0), 1.0));
        assert!(base.is_block_in_range(0, Vec2::new(11.5, 5.0), 2.0));
        assert!(base.is_block_in_range(0, Vec2::new(-1.0, -1.0), 2.0));
        assert!(!base.is_block_in_range(0, Vec2::new(50.0, 50.0), 2.0));
        assert!(!base.is_block_in_range(99, Vec2::new(5.0, 5.0), 1.0));
        assert!(!base.is_block_in_range(0, Vec2::new(f32::NAN, 5.0), 1.0));

        // DestroyFrame hides model and marks invisible; second call returns false.
        let mut placed = base.blocks[0].models[0].clone();
        assert!(base.destroy_frame(&mut backend.scene, Some(&mut placed)));
        assert!(!placed.visible);
        assert!(!base.model_sets[0].instances[0].used);
        assert_eq!(backend.scene.get(lamp_frame).unwrap().get_parent(), None);
        assert!(!base.destroy_frame(&mut backend.scene, Some(&mut placed)));
        assert!(!base.destroy_frame(&mut backend.scene, None));

        // VisibleAllFrames restores visibility, deactivates active block, sets timer = 10000.
        base.blocks[0].models[0].visible = false;
        base.model_sets[0].instances[0].used = true;
        base.visible_all_frames(&mut backend.scene);
        assert!(base.blocks[0].models[0].visible);
        assert!(!base.blocks[0].active);
        assert!(!backend.scene.get(block_frame).unwrap().is_on());
        assert!(!backend.scene.get(vis_child).unwrap().is_on());
        assert!(!base.model_sets[0].instances[0].used);
        assert_eq!(base.timer, 10000);

        // Destroy cleans up everything.
        base.destroy(&mut backend.scene);
        assert!(!base.is_open());
        assert!(base.blocks.is_empty());
        assert!(base.model_sets.is_empty());
    }

    #[test]
    fn i3d_frame_transform_hierarchy_and_hr_bounds() {
        let mut scene = FrameScene::new();
        let parent = scene.create_frame(FrameType::Dummy, Some("parent"));
        let child = scene.create_frame(FrameType::Visual, Some("child"));
        scene.link_to(child, Some(parent), 0);

        {
            let pf = scene.get_mut(parent).unwrap();
            assert_eq!(pf.get_type(), FrameType::Dummy);
            assert_eq!(pf.get_name(), "parent");
            assert_eq!(pf.get_parent(), None);
            assert_eq!(pf.num_children(), 1);
            assert!(pf.is_on());

            pf.set_pos(Vec3::new(10.0, 20.0, 30.0));
            assert_eq!(pf.get_pos(), Vec3::new(10.0, 20.0, 30.0));
            pf.set_pos_xyz(1.0, 2.0, 3.0);
            assert_eq!(pf.get_pos(), Vec3::new(1.0, 2.0, 3.0));

            // Locked position ignores SetPos.
            pf.frm_flags |= FRMFLAGS_LOCKED;
            pf.set_pos(Vec3::new(99.0, 99.0, 99.0));
            pf.set_pos_xyz(88.0, 88.0, 88.0);
            assert_eq!(pf.get_pos(), Vec3::new(1.0, 2.0, 3.0));
            pf.frm_flags &= !FRMFLAGS_LOCKED;

            // Game.exe SetRot normalizes non-unit quaternion.
            pf.set_rot(Quat::new(2.0, 0.0, 0.0, 0.0));
            let rot = pf.get_rot();
            assert!(approx(rot.s, 1.0, 1e-5));
            assert_eq!(rot.v, Vec3::ZERO);

            // GetDir when MAT_VALID is clear rebuilds matrix from m_Rot.
            let dir = pf.get_dir();
            assert!(approx_vec3(dir, Vec3::new(0.0, 0.0, 1.0), 1e-5));

            // SetScale and GetLocalMatrix (UpdateMatrix path).
            pf.set_scale(Vec3::new(2.0, 3.0, 4.0));
            let lm = *pf.get_local_matrix();
            assert!(approx(lm.m[0][0], 2.0, 1e-5));
            assert!(approx(lm.m[1][1], 3.0, 1e-5));
            assert!(approx(lm.m[2][2], 4.0, 1e-5));

            // SetDir1 sets z along (1, 0, 0) with up (0, 1, 0), then UpdateMatrix scales it.
            pf.set_dir1(Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
            pf.update_matrix();
            let d_after = pf.get_dir();
            assert!(approx_vec3(d_after, Vec3::new(1.0, 0.0, 0.0), 1e-5));
        }

        // World queries on root vs child.
        let p_wscale = scene.get_world_scale(parent).unwrap();
        assert!(approx_vec3(p_wscale, Vec3::new(2.0, 3.0, 4.0), 1e-5));

        {
            let cf = scene.get_mut(child).unwrap();
            assert_eq!(cf.get_parent(), Some(parent));
            assert_eq!(cf.num_children(), 0);
            cf.set_pos(Vec3::new(0.0, 0.0, 5.0));
            cf.set_scale(Vec3::new(1.0, 1.0, 1.0));
            cf.visual_bbox = Some(BBox::new(
                Vec3::new(-1.0, -1.0, -1.0),
                Vec3::new(1.0, 1.0, 1.0),
            ));
        }

        // Parent has pos (1,2,3), z-axis along +x with scale 4 -> child local (0,0,5) -> world (21,2,3).
        let c_wpos = scene.get_world_pos(child).unwrap();
        assert!(approx_vec3(c_wpos, Vec3::new(21.0, 2.0, 3.0), 1e-4));

        let c_wdir = scene.get_world_dir(child).unwrap();
        assert!(approx_vec3(c_wdir, Vec3::new(1.0, 0.0, 0.0), 1e-5));

        let c_wscale = scene.get_world_scale(child).unwrap();
        assert!(approx_vec3(c_wscale, Vec3::new(2.0, 3.0, 4.0), 1e-4));

        let c_wrot = scene.get_world_rot(child).unwrap();
        let mut check_m = Mat4::IDENTITY;
        check_m.set_rot3(c_wrot);
        assert!(approx_vec3(check_m.row(2), Vec3::new(1.0, 0.0, 0.0), 1e-4));

        // Hierarchical bound volume absorbs child visual box in parent's local space.
        let hr = scene.get_hr_bound_volume(parent).unwrap();
        assert!(hr.bbox.is_valid());
        assert!(approx_vec3(hr.bbox.min, Vec3::new(-1.0, -1.0, 4.0), 1e-5));
        assert!(approx_vec3(hr.bbox.max, Vec3::new(1.0, 1.0, 6.0), 1e-5));
        assert!(approx_vec3(hr.bsphere.pos, Vec3::new(0.0, 0.0, 5.0), 1e-5));
        assert!(approx(hr.bsphere.radius, 3.0f32.sqrt(), 1e-5));
    }

    #[test]
    fn chunk_edge_cases_and_defensive_guards() {
        let mut io = MemoryChunkIo::new();
        // Truncated 3-byte file cannot ascend.
        io.insert_file("short.bin", vec![1, 2, 3]);
        let mut s = ChunkStream::new();
        assert!(s.open_file(&mut io, "short.bin", false));
        assert_eq!(s.r_ascend(&mut io), None);
        assert_eq!(s.size(&mut io), 0);
        assert!(!s.descend(&mut io));
        assert_eq!(s.read_string(&mut io), None);
        assert!(s.close(&mut io));

        // Long string > 999 bytes is clamped safely to 999 bytes and descends cleanly.
        let mut w = ChunkStream::new();
        assert!(w.open_file(&mut io, "longstr.bin", true));
        assert!(w.w_ascend(&mut io, 42));
        let long_payload = vec![b'A'; 1200];
        w.write(&mut io, &long_payload);
        // Reading in write mode fails safely.
        let mut tmp = [0u8; 4];
        assert!(!w.read(&mut io, &mut tmp));
        assert!(w.close(&mut io));

        let mut r = ChunkStream::new();
        assert!(r.open_file(&mut io, "longstr.bin", false));
        assert_eq!(r.r_ascend(&mut io), Some(42));
        let read_back = r.read_string(&mut io).unwrap();
        assert_eq!(read_back.len(), 999);
        assert!(read_back.bytes().all(|b| b == b'A'));
        assert_eq!(r.size(&mut io), 0);
        r.destroy(&mut io);
    }

    #[test]
    fn model_cache_edge_cases_utf8_and_self_removal() {
        assert!(c_str_match("", ""));
        assert!(!c_str_match("a", ""));
        assert!(!c_str_match("", "a"));
        assert!(c_str_match("AbCd", "a?c?"));
        assert!(!c_str_match("Ab", "a?c"));
        assert!(c_str_match("models\\car.4ds", "MODELS\\*"));

        let mut backend = SceneModelBackend::new();
        backend.register_file("d1\\a.4ds", I3D_OK);
        backend.register_file("d1\\oom.4ds", I3DERR_OUTOFMEM);

        let mut cache = I3dModelCache::new();
        cache.add_dir("d1");
        let mut utf8_path = "C:\\dir\\d1\\cafe_\u{00e9}.4ds".to_owned();
        assert!(cache.make_relative(&mut utf8_path, "C:\\dir"));
        assert_eq!(utf8_path, "cafe_\u{00e9}.4ds");

        // When caller's obj is itself stored in cache, Open removes it before lookup.
        let id = backend.create_new_model().unwrap();
        cache.items.push(ModelCacheItem {
            obj: Some(id),
            name: "a.4ds".to_owned(),
        });
        assert_eq!(cache.open(&mut backend, id, "a.4ds", 0, None), I3D_OK);
        assert_eq!(cache.items.len(), 1);
        assert_ne!(cache.items[0].obj, Some(id));

        // OOM stops search immediately in both Open and Create.
        let id2 = backend.create_new_model().unwrap();
        assert_eq!(
            cache.open(&mut backend, id2, "oom.4ds", 0, None),
            I3DERR_OUTOFMEM
        );
        let (r_oom, o_oom) = cache.create(&mut backend, "oom.4ds", None);
        assert_eq!(r_oom, I3DERR_OUTOFMEM);
        assert!(o_oom.is_none());

        // CreateNew returning None yields (I3D_OK, None) per C_I3D_cache::Create.
        backend.fail_create_new = true;
        let (r_null, o_null) = cache.create(&mut backend, "new.4ds", None);
        assert_eq!(r_null, I3D_OK);
        assert!(o_null.is_none());
        backend.fail_create_new = false;

        cache.destroy(&mut backend);
        assert!(cache.items.is_empty());
    }

    #[test]
    fn base_block_range_branches_and_frame_edge_cases() {
        let mut backend = SceneModelBackend::new();
        let mut base = CacheBaseBlock::new();
        let pts = [
            Vec2::new(0.0, 0.0),
            Vec2::new(10.0, 0.0),
            Vec2::new(10.0, 10.0),
            Vec2::new(0.0, 10.0),
        ];
        let dirs = [
            Vec2::new(0.0, -1.0),
            Vec2::new(0.0, -1.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(1.0, 0.0),
        ];
        base.blocks.push(CacheBaseBlockEntry {
            frame: None,
            active: false,
            visuals: Vec::new(),
            pos: Vec2::new(5.0, 5.0),
            radius: 10.0,
            points: pts,
            dirs,
            models: Vec::new(),
        });

        // between01 && !between23: near top edge (y=11.5) and near bottom edge (y=-1.5).
        assert!(base.is_block_in_range(0, Vec2::new(5.0, 11.5), 2.0));
        assert!(base.is_block_in_range(0, Vec2::new(5.0, -1.5), 2.0));
        assert!(!base.is_block_in_range(0, Vec2::new(5.0, 13.0), 2.0));

        // !between01 && between23: near left edge (x=-1.5) and right edge (x=11.5).
        assert!(base.is_block_in_range(0, Vec2::new(-1.5, 5.0), 2.0));
        assert!(base.is_block_in_range(0, Vec2::new(11.5, 5.0), 2.0));
        assert!(!base.is_block_in_range(0, Vec2::new(-3.0, 5.0), 2.0));

        // !between01 && !between23: inside circle, near corner vs outside corner radius.
        assert!(base.is_block_in_range(0, Vec2::new(-1.0, -1.0), 2.0));
        assert!(!base.is_block_in_range(0, Vec2::new(-2.0, -2.0), 2.0));
        assert!(!base.is_block_in_range(0, Vec2::new(5.0, 5.0), -1.0));
        assert!(!base.is_block_in_range(0, Vec2::new(5.0, 5.0), f32::INFINITY));

        // DestroyFrame on inactive block sets visible=false and returns true without panic.
        let mut m = CacheModelInBlock {
            block: 0,
            model: 0,
            instance: 0,
            visible: true,
            ..CacheModelInBlock::default()
        };
        assert!(base.destroy_frame(&mut backend.scene, Some(&mut m)));
        assert!(!m.visible);

        // Frame edge cases: UpdateMatrix when MAT_VALID set & ROT_VALID clear,
        // SetScale with QUAT_VALID clear, cyclic link_to rejection, HRBound skips Volume & off frames.
        let mut scene = FrameScene::new();
        let a = scene.create_frame(FrameType::Dummy, Some("a"));
        let b = scene.create_frame(FrameType::Visual, Some("b"));
        let vol = scene.create_frame(FrameType::Volume, Some("v"));
        let off = scene.create_frame(FrameType::Visual, Some("off"));
        assert_eq!(scene.link_to(b, Some(a), 0), I3D_OK);
        assert_eq!(scene.link_to(a, Some(b), 0), I3DERR_INVALIDPARAMS);
        scene.link_to(vol, Some(a), 0);
        scene.link_to(off, Some(a), 0);
        scene.get_mut(vol).unwrap().visual_bbox = Some(BBox::new(
            Vec3::new(-100.0, -100.0, -100.0),
            Vec3::new(100.0, 100.0, 100.0),
        ));
        scene.get_mut(off).unwrap().visual_bbox = Some(BBox::new(
            Vec3::new(-50.0, -50.0, -50.0),
            Vec3::new(50.0, 50.0, 50.0),
        ));
        scene.set_on(off, false);
        scene.get_mut(b).unwrap().visual_bbox = Some(BBox::new(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(2.0, 2.0, 2.0),
        ));

        let hr = scene.get_hr_bound_volume(a).unwrap();
        assert_eq!(hr.bbox.min, Vec3::ZERO);
        assert_eq!(hr.bbox.max, Vec3::new(2.0, 2.0, 2.0));

        // Sector returns immediately from UpdateHRBoundVol with HR_BOUND_VALID set.
        let sec = scene.primary_sector().unwrap();
        let _ = scene.get_hr_bound_volume(sec).unwrap();
        assert!((scene.get(sec).unwrap().frm_flags & FRMFLAGS_HR_BOUND_VALID) != 0);

        // NaN quaternion/vector normalization stays finite.
        let mut q = Quat::new(f32::NAN, 0.0, 0.0, 0.0);
        q.normalize();
        assert_eq!(q, Quat::IDENTITY);
        let mut v = Vec3::new(f32::INFINITY, 0.0, 0.0);
        v.normalize();
        assert!(v.x.is_finite() && v.y.is_finite() && v.z.is_finite());
    }

    #[test]
    fn m18_round1_chunk_bounds_and_link_to_regressions() {
        let mut io = MemoryChunkIo::new();

        // #3: Write mode rejects r_ascend, read_string, and read_dword without corrupting stack.
        let mut w = ChunkStream::new();
        assert!(w.open_file(&mut io, "write_guard.bin", true));
        assert!(w.w_ascend(&mut io, 10));
        w.write(&mut io, &0x1234_5678i32.to_le_bytes());
        assert_eq!(w.r_ascend(&mut io), None);
        assert_eq!(w.read_string(&mut io), None);
        assert_eq!(w.read_dword(&mut io), 0);
        // Stack entry must still be intact so descend succeeds cleanly.
        assert!(w.descend(&mut io));
        assert!(w.close(&mut io));

        // #3: r_ascend rejects chunk_size < 6, overflow, past-EOF, and child exceeding parent.
        let mut bad_small = Vec::new();
        bad_small.extend_from_slice(&1u16.to_le_bytes());
        bad_small.extend_from_slice(&4i32.to_le_bytes()); // < 6
        io.insert_file("bad_small.bin", bad_small);
        let mut r = ChunkStream::new();
        assert!(r.open_file(&mut io, "bad_small.bin", false));
        assert_eq!(r.r_ascend(&mut io), None);
        assert!(r.close(&mut io));

        let mut bad_overflow = Vec::new();
        bad_overflow.extend_from_slice(&2u16.to_le_bytes());
        bad_overflow.extend_from_slice(&i32::MAX.to_le_bytes());
        io.insert_file("bad_overflow.bin", bad_overflow);
        assert!(r.open_file(&mut io, "bad_overflow.bin", false));
        assert_eq!(r.r_ascend(&mut io), None);
        assert!(r.close(&mut io));

        // Parent chunk of 10 bytes (6 hdr + 4 payload) cannot contain a nested 6-byte child header.
        let mut short_parent = Vec::new();
        short_parent.extend_from_slice(&3u16.to_le_bytes());
        short_parent.extend_from_slice(&10i32.to_le_bytes());
        short_parent.extend_from_slice(&[0u8; 4]);
        short_parent.extend_from_slice(&[0u8; 16]); // trailing file bytes outside parent
        io.insert_file("short_parent.bin", short_parent);
        assert!(r.open_file(&mut io, "short_parent.bin", false));
        assert_eq!(r.r_ascend(&mut io), Some(3));
        assert_eq!(r.r_ascend(&mut io), None);
        assert!(r.descend(&mut io));
        assert!(r.close(&mut io));

        // Parent chunk of 14 bytes (6 hdr + 8 payload) with child claiming size 12 (> 8 payload).
        let mut child_escape = Vec::new();
        child_escape.extend_from_slice(&4u16.to_le_bytes());
        child_escape.extend_from_slice(&14i32.to_le_bytes());
        child_escape.extend_from_slice(&5u16.to_le_bytes());
        child_escape.extend_from_slice(&12i32.to_le_bytes());
        child_escape.extend_from_slice(&[0u8; 16]);
        io.insert_file("child_escape.bin", child_escape);
        assert!(r.open_file(&mut io, "child_escape.bin", false));
        assert_eq!(r.r_ascend(&mut io), Some(4));
        assert_eq!(r.r_ascend(&mut io), None);
        assert!(r.descend(&mut io));
        assert!(r.close(&mut io));

        // #21: FrameScene::link_to rejects dead or OOB new_parent BEFORE detaching old_parent.
        let mut scene = FrameScene::new();
        let old_p = scene.create_frame(FrameType::Dummy, Some("old_parent"));
        let child = scene.create_frame(FrameType::Visual, Some("child"));
        let dead_p = scene.create_frame(FrameType::Dummy, Some("dead_parent"));
        assert_eq!(scene.link_to(child, Some(old_p), 0), I3D_OK);
        assert_eq!(scene.release_frame(dead_p), 0);

        // Linking to dead parent fails and leaves child attached to old_p.
        assert_eq!(scene.link_to(child, Some(dead_p), 0), I3DERR_INVALIDPARAMS);
        assert_eq!(scene.get(child).unwrap().parent, Some(old_p));
        assert_eq!(scene.get(old_p).unwrap().children, vec![child]);

        // Linking to OOB parent fails and leaves child attached to old_p.
        assert_eq!(
            scene.link_to(child, Some(FrameId(9999)), 0),
            I3DERR_INVALIDPARAMS
        );
        assert_eq!(scene.get(child).unwrap().parent, Some(old_p));
        assert_eq!(scene.get(old_p).unwrap().children, vec![child]);
    }
}
