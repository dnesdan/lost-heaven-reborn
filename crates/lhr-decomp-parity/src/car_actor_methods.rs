#![forbid(unsafe_code)]
//! Port of `C_car` (19 methods) and `C_actor` (14 methods) from `mafia-re`.
//!
//! Reference sources:
//! - `game/vehicles/C_car.cpp`, `game/vehicles/C_car.h`
//! - `game/actors/C_actor.cpp`, `game/actors/C_actor.h`
//! - `game/mission/C_cutscene_records.cpp`, `game/mission/C_recorder.h`, `game/mission/C_recorder.cpp`
//! - `game/RamCompress.cpp`

use std::f32::consts::{PI, TAU};
use std::ops::{Add, Neg, Sub};

// ============================================================================
// Constants (exact Game.exe / mafia-re values)
// ============================================================================

pub const MRG_ZERO: f32 = 1e-6;
pub const SLERP_DELTA: f32 = 0.0001;

// Actor types (`C_actor.h`)
pub const ACTOR_ACTOR: i32 = 1;
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_HUMAN: i32 = 3;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_DROP_OUT: i32 = 0x11;
pub const ACTOR_ENTITY: i32 = 0x1b;

// Actor states (`C_actor.h`)
pub const ACTSTATE_ACTIVE: i32 = 0;
pub const ACTSTATE_INACTIVE: i32 = 1;
pub const ACTSTATE_NONE: i32 = 2;

// Actor cutscene flags (`C_actor.h`)
pub const ACTF_CUTSCENE_PLAYED: i32 = 0x1;
pub const ACTF_CUTSCENE_RECORDED: i32 = 0x2;
pub const ACTF_CUTSCENE_PLAY: i32 = 0x4;
pub const ACTF_CUTSCENE_RECORD: i32 = 0x8;
pub const ACTF_CUTSCENE: i32 = 0x10;

// Actor record animation flags (`C_actor.h`)
pub const ACTOR_REC_ANIM: u32 = 0x7ff;
pub const ACTOR_REC_ANIMATED: u32 = 0x1000;
pub const ACTOR_REC_LOOP: u32 = 0x2000;
pub const ACTOR_REC_CAMERA: u32 = 0x4000;
pub const ACTOR_REC_NO_BLEND: u32 = 0x8000;
pub const ACTOR_REC_ANIM_TIME_SHIFT: u32 = 16;

// Frame types
pub const FRAME_VISUAL: u32 = 1;
pub const FRAME_LIGHT: u32 = 2;
pub const FRAME_CAMERA: u32 = 3;
pub const FRAME_SOUND: u32 = 4;
pub const FRAME_SECTOR: u32 = 5;
pub const FRAME_DUMMY: u32 = 6;
pub const FRAME_MODEL: u32 = 9;

// Visual types
pub const I3D_VISUAL_OBJECT: u32 = 0x4f42_4a45;
pub const I3D_VISUAL_SINGLEMESH: u32 = 0x534d_5348;

// Shadow modes
pub const SHADOW_MODE_0: u32 = 0;

// Actor savegame constants (`C_actor.h`)
pub const ACTOR_SAVEGAME_VERSION: u8 = 3;
pub const ACTOR_SAVEGAME_HEADER_SIZE: usize = 13;

// Cutscene record block constants (`C_recorder.h`)
pub const RECORDS_NO_KEY: i32 = -666;
pub const RECORDS_BLOCK_SIZE: usize = 0x1800;
pub const RECORDS_BLOCK_LIMIT: usize = 0xff0;
pub const RECORDS_BLOCK_HEADER: usize = 8;
pub const RECORDS_BLOCK_END: u32 = 0xeeee_eeee;

// Vehicle detail flags (`C_Vehicle.h`)
pub const VEHDETAIL_AXLES: u32 = 0x1;
pub const VEHDETAIL_STEERING_WHEEL: u32 = 0x2;
pub const VEHDETAIL_ROTATION_WHEELS: u32 = 0x4;
pub const VEHDETAIL_DOWNFORCE: u32 = 0x8;
pub const VEHDETAIL_BODY_COLLS: u32 = 0x10;
pub const VEHDETAIL_PLAYER: u32 = 0x20;
pub const VEHDETAIL_SLAIF: u32 = 0x40;
pub const VEHDETAIL_LIGHTS: u32 = 0x80;
pub const VEHDETAIL_PROJECTORS: u32 = 0x100;
pub const VEHDETAIL_PARTICLES: u32 = 0x200;
pub const VEHDETAIL_BODY_COLLS_EACH_STEP: u32 = 0x400;
pub const VEHDETAIL_WHEEL_RAYS: u32 = 0x800;
pub const VEHDETAIL_PROJECTOR_LIGHTS: u32 = 0x1000;
pub const VEHDETAIL_DAMAGE: u32 = 0x4000;
pub const VEHDETAIL_DEFORM: u32 = 0x8000;
pub const VEHDETAIL_ALL: u32 = 0xdfff;

// Wheel flags (`C_Vehicle.h`)
pub const WHEELF_COLLISION: u32 = 0x8;
pub const WHEELF_SKIDDING: u32 = 0x10;
pub const WHEELF_RECORDED_SKID: u32 = 0x0100_0000;
pub const WHEELF_DROPPED_OUT: u32 = 0x4000_0000;

// Deform zone types & flags (`C_Vehicle.h`)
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

// Dropout kinds & hit sounds (`C_DropOut.h`)
pub const DROPOUT_WHEEL: i32 = 1;
pub const DROPOUT_BUMPER: i32 = 2;
pub const DROPOUT_LIGHT: i32 = 3;
pub const DROPOUT_SPZ: i32 = 4;
pub const DROPOUT_MIRROR: i32 = 5;
pub const DROPOUT_WING: i32 = 6;
pub const DROPOUT_DOOR: i32 = 7;
pub const DROPOUT_LIGHT_WEIGHT: f32 = 5.0;
pub const DROPOUT_SOUND_LIGHT: i32 = 13;
pub const DROPOUT_SOUND_HEAVY: i32 = 7;

// Materials (`g_material.h`)
pub const MAT_ASPHALT: i32 = 1;
pub const MAT_PAVING: i32 = 2;
pub const MAT_GRASS: i32 = 5;
pub const MAT_SAND: i32 = 6;
pub const MAT_SOIL: i32 = 7;
pub const MAT_GRAVEL: i32 = 8;
pub const MAT_RAILS: i32 = 10;
pub const MAT_WOOD_0: i32 = 13;
pub const MAT_WOOD_30: i32 = 14;
pub const MAT_WOOD_70: i32 = 15;
pub const MAT_SHEET_METAL: i32 = 20;
pub const MAT_WATER_DEATH: i32 = 31;
pub const MAT_DIRTY_ALLEY: i32 = 37;
pub const MAT_DEATH: i32 = 40;

// Car constants (`C_car.h` / `C_car.cpp`)
pub const CAR_SAVE_SIZE: usize = 0x111d;
pub const CAR_MAX_STEP: u32 = 83;
pub const CARCACHE_ON_ROAD: i32 = 1;
pub const CAR_REC_MAX_WHEELS: usize = 8;
pub const CAR_REC_GEAR_SHIFT: u32 = 24;
pub const CAR_REC_STEER_SHIFT: u32 = 16;
pub const CAR_PART_INDEX_SHIFT: u32 = 8;
pub const CARUSABLE_ORDER: u32 = 0x1;
pub const CARUSABLE_WHEELS: u32 = 0x2;
pub const CARUSABLE_SIDES: u32 = 0x4;
pub const COLF2_PLAYER_ONLY: u32 = 0x1;
pub const VLIGHT_PROJECTORS: u32 = 0x0ff0_0000;

// Using actions (`tools.h`)
pub const USING_ACTION_GET_IN_FRONT: i32 = 2003;
pub const USING_ACTION_GET_IN_BACK: i32 = 2004;
pub const USING_ACTION_HIJACK_CAR: i32 = 2009;
pub const USING_ACTION_GET_IN_AS_DRIVER: i32 = 2015;

// Hit types (`C_actor.h`)
pub const HIT_IN_CAR: i32 = 5;
pub const HIT_PART_BODY: u32 = 0;

// RamCompress constants (`RamCompress.cpp`)
pub const COMPRESS_MAGIC: u32 = 0x504d_4f43; // "COMP"
pub const COMPRESS_HEADER_SIZE: usize = 13;
pub const COMPRESS_MAX_RUN: usize = 0xff;

// Deserialization safety caps
pub const MAX_SAVE_MODELS: usize = 4096;
pub const MAX_SAVE_STRING_LEN: usize = 255;
pub const MAX_CAR_COMPRESSED_SIZE: usize = 128 * 1024;
pub const MAX_CAR_DECOMPRESSED_SIZE: usize = 64 * 1024;
pub const MAX_RECORD_BLOCKS: usize = 4096;

// ============================================================================
// Math primitives (self-contained, safe, guarded against NaN/Inf/0)
// ============================================================================

#[inline]
pub fn sanitize_f32(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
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

    pub fn scale(self, f: f32) -> Self {
        Self::new(self.x * f, self.y * f, self.z * f)
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn square(self) -> f32 {
        self.dot(self)
    }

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

    pub fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    pub fn angle_to(self, other: Self) -> f32 {
        let denom = self.magnitude() * other.magnitude();
        if !denom.is_finite() || denom < MRG_ZERO {
            return 0.0;
        }
        let cos_val = sanitize_f32(self.dot(other) / denom).clamp(-1.0, 1.0);
        cos_val.acos()
    }

    /// Row-vector affine transform `self * m` matching `S_vector::operator*(const S_matrix&)`.
    pub fn mul_matrix(self, m: &Mat4) -> Self {
        Self::new(
            self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0] + m.m[3][0],
            self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1] + m.m[3][1],
            self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2] + m.m[3][2],
        )
    }

    pub fn rotate_by_matrix(self, m: &Mat4) -> Self {
        Self::new(
            self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0],
            self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1],
            self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2],
        )
    }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub s: f32,
    pub v: Vec3,
}

impl Default for Quat {
    fn default() -> Self {
        Self::identity()
    }
}

impl Quat {
    pub const fn identity() -> Self {
        Self {
            s: 1.0,
            v: Vec3::ZERO,
        }
    }

    pub const fn new(s: f32, x: f32, y: f32, z: f32) -> Self {
        Self {
            s,
            v: Vec3::new(x, y, z),
        }
    }

    /// Exact port of `S_quat::Slerp` (`ls3df/I3D/I3d_math.cpp:1188`).
    pub fn slerp(self, q: Self, t: f32, _shorten: bool) -> Self {
        let t = sanitize_f32(t);
        let mut cosom = self.v.x * q.v.x + self.v.y * q.v.y + self.v.z * q.v.z + self.s * q.s;
        let to1 = if cosom < 0.0 {
            cosom = -cosom;
            [-q.v.x, -q.v.y, -q.v.z, -q.s]
        } else {
            [q.v.x, q.v.y, q.v.z, q.s]
        };
        let cosom = sanitize_f32(cosom).clamp(-1.0, 1.0);
        let (scale0, scale1) = if (1.0 - cosom) > SLERP_DELTA {
            let omega = cosom.acos();
            let sinom = omega.sin();
            if sinom.abs() < MRG_ZERO || !sinom.is_finite() {
                (1.0 - t, t)
            } else {
                (((1.0 - t) * omega).sin() / sinom, (t * omega).sin() / sinom)
            }
        } else {
            (1.0 - t, t)
        };
        Self {
            v: Vec3::new(
                scale0 * self.v.x + scale1 * to1[0],
                scale0 * self.v.y + scale1 * to1[1],
                scale0 * self.v.z + scale1 * to1[2],
            ),
            s: scale0 * self.s + scale1 * to1[3],
        }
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

    pub fn from_translation(t: Vec3) -> Self {
        let mut mat = Self::identity();
        mat.m[3][0] = t.x;
        mat.m[3][1] = t.y;
        mat.m[3][2] = t.z;
        mat
    }

    /// Affine matrix inverse matching `S_matrix::Inverse` (`ls3df/I3D/I3d_math.cpp:221`).
    pub fn inverse(&self) -> Option<Self> {
        let c00 = self.m[1][1] * self.m[2][2] - self.m[2][1] * self.m[1][2];
        let c10 = self.m[2][2] * self.m[1][0] - self.m[2][0] * self.m[1][2];
        let c20 = self.m[2][1] * self.m[1][0] - self.m[1][1] * self.m[2][0];
        let det = self.m[0][0] * c00 - c10 * self.m[0][1] + c20 * self.m[0][2];
        if !det.is_finite() || det.abs() < MRG_ZERO {
            return None;
        }
        let inv_det = 1.0 / det;
        let mut out = Self::identity();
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
        Some(out)
    }
}

/// Exact port of `Ease(float u, float a, float b)` (`game/mission/C_recorder.cpp:51`).
pub fn ease(u: f32, mut a: f32, mut b: f32) -> f32 {
    let u = sanitize_f32(u);
    a = sanitize_f32(a);
    b = sanitize_f32(b);
    let s = a + b;
    if s < 0.001 {
        return u;
    }
    if s > 1.0 {
        a /= s;
        b /= s;
    }
    let denom = 2.0 - a - b;
    if denom.abs() < MRG_ZERO {
        return u;
    }
    let k = 1.0 / denom;
    if u < a {
        if a.abs() < MRG_ZERO {
            return 0.0;
        }
        return k / a * u * u;
    }
    if u < 1.0 - b {
        return k * (2.0 * u - a);
    }
    let rem = 1.0 - u;
    if b.abs() < MRG_ZERO {
        return 1.0;
    }
    1.0 - k / b * rem * rem
}

/// Exact port of `AngleTo2` (`game/actors/C_actor.cpp:1758`).
pub fn angle_to_2(a: Vec2, b: Vec2) -> f32 {
    let aa = sanitize_f32(a.y).atan2(sanitize_f32(a.x));
    let ab = sanitize_f32(b.y).atan2(sanitize_f32(b.x));
    let mut angle = ab - aa;
    if angle < -PI {
        angle += TAU;
    }
    if angle > PI {
        angle -= TAU;
    }
    angle
}

/// Exact port of `PossibleCollSphere` (`game/actors/C_actor.cpp:1392`).
pub fn possible_coll_sphere(add: f32, center: Vec3, pos: Vec3, dir: Vec3, radius: f32) -> f32 {
    let d = center.sub(pos);
    let v = Vec3::ZERO.sub(dir);
    let r = sanitize_f32(radius) + sanitize_f32(add);
    let rr = r * r;
    let d_sq = d.dot(d);
    if !d_sq.is_finite() || !rr.is_finite() {
        return -1.0;
    }
    if d_sq <= rr {
        return 0.0;
    }
    let a = v.dot(v);
    if !a.is_finite() || a <= 0.0 {
        return -1.0;
    }
    let b = v.dot(d) * 2.0;
    let disc = b * b - (d_sq - rr) * a * 4.0;
    if !disc.is_finite() || disc < 0.0 {
        return disc;
    }
    let s = disc.sqrt();
    let inv = 1.0 / (a * 2.0);
    let t1 = (s - b) * inv;
    let t0 = (-b - s) * inv;
    if t1 < t0 {
        t1
    } else {
        t0
    }
}

// ============================================================================
// RamCompress ("COMP") RLE codec (`game/RamCompress.cpp`)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompressError {
    EmptyInput,
    BadMagic,
    Truncated,
    Overflow,
    ExceedsCap,
}

/// Faithful port of `Compress(..., decompress = false)` (`RamCompress.cpp:29`).
pub fn ram_compress(src: &[u8]) -> Result<Vec<u8>, CompressError> {
    if src.is_empty() {
        return Err(CompressError::EmptyInput);
    }
    let mut counts = [0u32; 256];
    for &b in src {
        counts[b as usize] = counts[b as usize].saturating_add(1);
    }
    let mut least = u32::MAX;
    let mut esc = 0u8;
    for (i, &c) in counts.iter().enumerate() {
        if c < least {
            esc = i as u8;
            least = c;
        }
    }

    let mut body = Vec::with_capacity(src.len());
    let mut last = src[0];
    let mut run: usize = 0;

    let flush_run = |out: &mut Vec<u8>, byte: u8, count: usize, esc_byte: u8| {
        if count == 0 {
            return;
        }
        if count > 3 || byte == esc_byte {
            out.push(esc_byte);
            out.push(byte);
            out.push(count as u8);
        } else {
            for _ in 0..count {
                out.push(byte);
            }
        }
    };

    for &b in src {
        if b == last {
            run += 1;
            if run == COMPRESS_MAX_RUN {
                body.push(esc);
                body.push(last);
                body.push(COMPRESS_MAX_RUN as u8);
                run = 0;
            }
        } else {
            flush_run(&mut body, last, run, esc);
            last = b;
            run = 1;
        }
    }
    flush_run(&mut body, last, run, esc);

    let packed_size = COMPRESS_HEADER_SIZE
        .checked_add(body.len())
        .ok_or(CompressError::Overflow)?;
    let mut out = Vec::with_capacity(packed_size);
    out.extend_from_slice(&COMPRESS_MAGIC.to_le_bytes());
    out.extend_from_slice(&(src.len() as u32).to_le_bytes());
    out.extend_from_slice(&(packed_size as u32).to_le_bytes());
    out.push(esc);
    out.extend_from_slice(&body);
    Ok(out)
}

/// Faithful port of `Compress(..., decompress = true)` with safety caps (`RamCompress.cpp:184`).
pub fn ram_decompress(src: &[u8], max_out_size: usize) -> Result<Vec<u8>, CompressError> {
    if src.len() < COMPRESS_HEADER_SIZE {
        return Err(CompressError::Truncated);
    }
    let magic = u32::from_le_bytes([src[0], src[1], src[2], src[3]]);
    if magic != COMPRESS_MAGIC {
        return Err(CompressError::BadMagic);
    }
    let size = u32::from_le_bytes([src[4], src[5], src[6], src[7]]) as usize;
    let packed_size = u32::from_le_bytes([src[8], src[9], src[10], src[11]]) as usize;
    let esc = src[12];
    if size > max_out_size {
        return Err(CompressError::ExceedsCap);
    }
    if packed_size < COMPRESS_HEADER_SIZE || packed_size > src.len() {
        return Err(CompressError::Truncated);
    }
    let payload_len = packed_size - COMPRESS_HEADER_SIZE;
    let max_producible = (payload_len / 3)
        .saturating_mul(u8::MAX as usize)
        .saturating_add(payload_len % 3);
    if size > max_producible {
        return Err(CompressError::Truncated);
    }

    let mut out = Vec::with_capacity(size);
    let mut pos = COMPRESS_HEADER_SIZE;
    while pos < packed_size {
        if src[pos] == esc {
            if pos + 2 >= packed_size {
                return Err(CompressError::Truncated);
            }
            let c = src[pos + 1];
            let n = src[pos + 2] as usize;
            pos += 3;
            if out.len().saturating_add(n) > size {
                return Err(CompressError::Overflow);
            }
            out.resize(out.len() + n, c);
        } else {
            if out.len() >= size {
                return Err(CompressError::Overflow);
            }
            out.push(src[pos]);
            pos += 1;
        }
    }
    if out.len() != size {
        return Err(CompressError::Truncated);
    }
    Ok(out)
}

// ============================================================================
// Binary read/write helpers
// ============================================================================

fn read_u8(buf: &[u8], cursor: &mut usize) -> Option<u8> {
    let v = *buf.get(*cursor)?;
    *cursor += 1;
    Some(v)
}

fn read_u16_le(buf: &[u8], cursor: &mut usize) -> Option<u16> {
    let end = cursor.checked_add(2)?;
    let slice = buf.get(*cursor..end)?;
    *cursor = end;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_i32_le(buf: &[u8], cursor: &mut usize) -> Option<i32> {
    let end = cursor.checked_add(4)?;
    let slice = buf.get(*cursor..end)?;
    *cursor = end;
    Some(i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u32_le(buf: &[u8], cursor: &mut usize) -> Option<u32> {
    let end = cursor.checked_add(4)?;
    let slice = buf.get(*cursor..end)?;
    *cursor = end;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_f32_le(buf: &[u8], cursor: &mut usize) -> Option<f32> {
    Some(f32::from_bits(read_u32_le(buf, cursor)?))
}

fn read_vec3_le(buf: &[u8], cursor: &mut usize) -> Option<Vec3> {
    Some(Vec3::new(
        read_f32_le(buf, cursor)?,
        read_f32_le(buf, cursor)?,
        read_f32_le(buf, cursor)?,
    ))
}

fn read_quat_le(buf: &[u8], cursor: &mut usize) -> Option<Quat> {
    let s = read_f32_le(buf, cursor)?;
    let v = read_vec3_le(buf, cursor)?;
    Some(Quat { s, v })
}

fn write_vec3_le(out: &mut Vec<u8>, v: Vec3) {
    out.extend_from_slice(&v.x.to_le_bytes());
    out.extend_from_slice(&v.y.to_le_bytes());
    out.extend_from_slice(&v.z.to_le_bytes());
}

fn write_quat_le(out: &mut Vec<u8>, q: Quat) {
    out.extend_from_slice(&q.s.to_le_bytes());
    write_vec3_le(out, q.v);
}

fn save_game_save_string(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    let len = bytes.len().min(u16::MAX as usize) as u16;
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&bytes[..len as usize]);
}

fn save_game_load_string(buf: &[u8], cursor: &mut usize) -> Option<String> {
    let len = read_u16_le(buf, cursor)? as usize;
    if len > MAX_SAVE_STRING_LEN {
        return None;
    }
    let end = cursor.checked_add(len)?;
    let slice = buf.get(*cursor..end)?;
    *cursor = end;
    Some(String::from_utf8_lossy(slice).into_owned())
}

// ============================================================================
// C_actor types & methods (ALL 14 assigned functions)
// ============================================================================

/// Fixed-length 16-byte C string slot used in `STCars` / `S_CARINIT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FixedStr16 {
    pub bytes: [u8; 16],
}

impl FixedStr16 {
    pub fn from_str_lossy(s: &str) -> Self {
        let mut out = Self::default();
        let src = s.as_bytes();
        let n = src.len().min(15);
        out.bytes[..n].copy_from_slice(&src[..n]);
        out
    }

    pub fn as_str(&self) -> &str {
        let end = self.bytes.iter().position(|&b| b == 0).unwrap_or(16);
        std::str::from_utf8(&self.bytes[..end]).unwrap_or("")
    }

    pub fn copy_cstr_from(&mut self, src: &Self) {
        let end = src.bytes.iter().position(|&b| b == 0).unwrap_or(15).min(15);
        self.bytes[..end].copy_from_slice(&src.bytes[..end]);
        self.bytes[end] = 0;
    }
}

/// One child model frame attached to a car model (for `SaveGameGetSize`/`Save`/`Load`).
#[derive(Debug, Clone, PartialEq)]
pub struct ChildModelFrame {
    pub frame_type: u32,
    pub file_name: String,
    pub name: String,
    pub parent_name: Option<String>,
    pub scale: Vec3,
    pub pos: Vec3,
    pub rot: Quat,
    pub updated: bool,
}

impl Default for ChildModelFrame {
    fn default() -> Self {
        Self {
            frame_type: FRAME_MODEL,
            file_name: String::new(),
            name: String::new(),
            parent_name: None,
            scale: Vec3::new(1.0, 1.0, 1.0),
            pos: Vec3::ZERO,
            rot: Quat::identity(),
            updated: false,
        }
    }
}

/// Representation of `I3D_frame` / `I3D_model` owned or referenced by an actor.
#[derive(Debug, Clone, PartialEq)]
pub struct ActorFrame {
    pub id: u32,
    pub name: String,
    pub frame_type: u32,
    pub parent_type: Option<u32>,
    pub on: bool,
    pub pos: Vec3,
    pub rot: Quat,
    pub world_pos: Vec3,
    pub world_rot: Quat,
    pub ticked_time: i32,
    pub update_count: u32,
    pub child_frames: Vec<ChildModelFrame>,
}

impl Default for ActorFrame {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            frame_type: FRAME_MODEL,
            parent_type: Some(FRAME_SECTOR),
            on: true,
            pos: Vec3::ZERO,
            rot: Quat::identity(),
            world_pos: Vec3::ZERO,
            world_rot: Quat::identity(),
            ticked_time: 0,
            update_count: 0,
            child_frames: Vec::new(),
        }
    }
}

impl ActorFrame {
    pub fn update(&mut self) {
        self.world_pos = self.pos;
        self.world_rot = self.rot;
        self.update_count = self.update_count.saturating_add(1);
    }
}

/// Cutscene keyframe record (`S_actor_record`, 0x5c bytes in `C_actor.h`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActorRecord {
    pub time: i32,
    pub rec_type: i32,
    pub pos: Vec3,
    pub rot: Quat,
    pub tangent_out: Vec3,
    pub tangent_in: Vec3,
    pub ease_to: f32,
    pub ease_from: f32,
    pub rot_ease_to: f32,
    pub rot_ease_from: f32,
    pub anim: u32,
}

impl Default for ActorRecord {
    fn default() -> Self {
        Self {
            time: 0,
            rec_type: 1,
            pos: Vec3::ZERO,
            rot: Quat::identity(),
            tangent_out: Vec3::ZERO,
            tangent_in: Vec3::ZERO,
            ease_to: 0.0,
            ease_from: 0.0,
            rot_ease_to: 0.0,
            rot_ease_from: 0.0,
            anim: 0,
        }
    }
}

/// A 0x1800-byte cutscene record block (`C_actor::NewRecordBlock`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordBlock {
    pub data: Vec<u8>,
    pub next_block: Option<usize>,
    pub limit: usize,
}

impl RecordBlock {
    pub fn new() -> Self {
        let mut data = vec![0u8; RECORDS_BLOCK_SIZE];
        data[4..8].copy_from_slice(&(RECORDS_BLOCK_LIMIT as u32).to_le_bytes());
        Self {
            data,
            next_block: None,
            limit: RECORDS_BLOCK_LIMIT,
        }
    }
}

impl Default for RecordBlock {
    fn default() -> Self {
        Self::new()
    }
}

/// Cursor pointing to a record inside `CutsceneRecords::blocks`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordCursor {
    pub block: usize,
    pub offset: usize,
}

/// Safe Rust representation of `C_cutscene_records` (`C_recorder.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct CutsceneRecords {
    pub blocks: Vec<RecordBlock>,
    pub first_block: Option<usize>,
    pub last_block: Option<usize>,
    pub cur: Option<RecordCursor>,
    pub next: Option<RecordCursor>,
    pub last_key_time: i32,
    pub record_sizes: [usize; 4],
    pub cur_actor_record: ActorRecord,
    pub next_actor_record: ActorRecord,
    pub has_distinct_next: bool,
}

impl Default for CutsceneRecords {
    fn default() -> Self {
        Self {
            blocks: Vec::new(),
            first_block: None,
            last_block: None,
            cur: None,
            next: None,
            last_key_time: RECORDS_NO_KEY,
            record_sizes: [8, 0x5c, 0x5c, 0x5c],
            cur_actor_record: ActorRecord::default(),
            next_actor_record: ActorRecord::default(),
            has_distinct_next: false,
        }
    }
}

impl CutsceneRecords {
    pub fn get_record_size(&self, rec_type: usize) -> usize {
        self.record_sizes.get(rec_type).copied().unwrap_or(8).max(8)
    }
}

/// Active camera snapshot updated when `PlayStep` hits `ACTOR_REC_CAMERA`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ActiveCameraState {
    pub pos: Vec3,
    pub rot: Quat,
    pub update_count: u32,
}

/// Context passed into `Actor::play_step`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ActorPlayContext {
    pub cutscene_scaled_time: i32,
    pub set_frame_sector_calls: u32,
    pub active_camera: ActiveCameraState,
}

/// Scene context for `Actor::save_game_load`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SaveLoadScene {
    pub act_state_changed: bool,
    pub opened_models: Vec<String>,
    pub known_scene_frames: Vec<String>,
}

/// Entry representing an actor candidate for `Actor::is_possible_coll_all`.
#[derive(Debug, Clone, PartialEq)]
pub struct CollActorCandidate {
    pub id: u32,
    pub actor_type: i32,
    pub sphere_center: Vec3,
    pub sphere_radius: f32,
    pub forced_hit: Option<(f32, Option<u32>)>,
}

impl CollActorCandidate {
    pub fn test_possible_coll(
        &self,
        pos: Vec3,
        dir: Vec3,
        radius: f32,
    ) -> (bool, f32, Option<u32>) {
        if let Some((dist, coll)) = self.forced_hit {
            return (true, dist, coll);
        }
        let t = possible_coll_sphere(self.sphere_radius, self.sphere_center, pos, dir, radius);
        if t.is_finite() && t >= 0.0 {
            (true, t, Some(self.id))
        } else {
            (false, f32::MAX, None)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoadBlockNode {
    pub active: bool,
    pub node_pos: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PossCollFrame {
    pub world_pos: Vec3,
    pub radius: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PossibleCollWorld {
    pub active_actors: Vec<CollActorCandidate>,
    pub inactive_actors: Vec<CollActorCandidate>,
    pub don_ocas: Option<CollActorCandidate>,
    pub shvestky_active: bool,
    pub road_blocks: Vec<RoadBlockNode>,
    pub posscoll_frames: Vec<PossCollFrame>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PossibleCollResult {
    pub hit: bool,
    pub out: Vec3,
    pub coll_actor_id: Option<u32>,
    pub best_t: f32,
}

/// Safe Rust representation of `C_actor` (`game/actors/C_actor.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct Actor {
    pub id: u32,
    pub act_flags: i32,
    pub records: Option<CutsceneRecords>,
    pub ref_count: u16,
    pub actor_type: i32,
    pub subtype: i32,
    pub number: i32,
    pub act_state: i32,
    pub net_direct: bool,
    pub pos: Vec3,
    pub dir: Vec3,
    pub alive: bool,
    pub dead: bool,
    pub rendered: bool,
    pub not_saved: bool,
    pub from_mission: bool,
    pub frame: Option<ActorFrame>,
    pub own_frame: bool,
    pub death_calls: u32,
    pub duplicate_from_calls: u32,
}

impl Default for Actor {
    fn default() -> Self {
        Self {
            id: 0,
            act_flags: 0,
            records: None,
            ref_count: 1,
            actor_type: ACTOR_ACTOR,
            subtype: 1,
            number: 0,
            act_state: ACTSTATE_ACTIVE,
            net_direct: false,
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            alive: true,
            dead: false,
            rendered: false,
            not_saved: false,
            from_mission: false,
            frame: None,
            own_frame: false,
            death_calls: 0,
            duplicate_from_calls: 0,
        }
    }
}

impl Actor {
    pub fn set_act_state(&mut self, state: i32, act_state_changed: &mut bool) {
        if self.act_state == ACTSTATE_NONE || self.act_state == state {
            return;
        }
        *act_state_changed = true;
        self.act_state = state;
    }

    /// Port of `C_actor::PlayStep` (GAME `0x00405010`, `game/actors/C_actor.cpp:717`).
    pub fn play_step(&mut self, time: i32, ctx: &mut ActorPlayContext) {
        let Some(records) = self.records.as_ref() else {
            return;
        };
        let Some(frame) = self.frame.as_mut() else {
            return;
        };
        let rec = records.cur_actor_record;
        let next = if records.has_distinct_next {
            records.next_actor_record
        } else {
            rec
        };

        if ctx.cutscene_scaled_time > rec.time && (rec.anim & ACTOR_REC_NO_BLEND) == 0 {
            if records.has_distinct_next && ctx.cutscene_scaled_time <= next.time {
                let dt = (next.time as i64) - (rec.time as i64);
                let f = if dt > 0 {
                    ((ctx.cutscene_scaled_time as i64 - rec.time as i64) as f32) / (dt as f32)
                } else {
                    0.0
                };
                let t = ease(f, rec.rot_ease_from, next.rot_ease_to);
                let s = ease(f, rec.ease_from, next.ease_to);
                let s2 = s * s;
                let s3 = s2 * s;
                let pos = rec
                    .pos
                    .scale(2.0 * s3 - 3.0 * s2 + 1.0)
                    .add(next.pos.scale(3.0 * s2 - 2.0 * s3))
                    .add(rec.tangent_out.scale(s3 - 2.0 * s2 + s))
                    .add(next.tangent_in.scale(s3 - s2));
                frame.pos = pos;
                frame.rot = rec.rot.slerp(next.rot, t, true);
            } else {
                frame.pos = next.pos;
                frame.rot = next.rot;
            }
        } else {
            frame.pos = rec.pos;
            frame.rot = rec.rot;
        }

        if frame.frame_type == FRAME_MODEL {
            frame.ticked_time = frame.ticked_time.saturating_add(time);
        }
        frame.update();

        if frame.parent_type.is_none() || frame.parent_type == Some(FRAME_SECTOR) {
            ctx.set_frame_sector_calls = ctx.set_frame_sector_calls.saturating_add(1);
        }

        if (rec.anim & ACTOR_REC_CAMERA) != 0 {
            ctx.active_camera.pos = frame.world_pos;
            ctx.active_camera.rot = frame.world_rot;
            ctx.active_camera.update_count = ctx.active_camera.update_count.saturating_add(1);
        }
    }

    /// Port of `C_actor::Actor_SaveGameSave` (GAME `0x004065f0`, `game/actors/C_actor.cpp:1152`).
    pub fn actor_save_game_save(buf: &mut Vec<u8>, act: Option<&Actor>) -> bool {
        let Some(actor) = act else {
            buf.extend_from_slice(&0i32.to_le_bytes());
            buf.extend_from_slice(&0i32.to_le_bytes());
            return true;
        };
        let Some(frame) = actor.frame.as_ref() else {
            buf.extend_from_slice(&0i32.to_le_bytes());
            buf.extend_from_slice(&0i32.to_le_bytes());
            return true;
        };
        if frame.name.is_empty() {
            buf.extend_from_slice(&0i32.to_le_bytes());
            buf.extend_from_slice(&0i32.to_le_bytes());
            return true;
        }
        let name_bytes = frame.name.as_bytes();
        let len = (name_bytes.len().saturating_add(1)).min(i32::MAX as usize) as i32;
        buf.extend_from_slice(&len.to_le_bytes());
        buf.extend_from_slice(&actor.actor_type.to_le_bytes());
        buf.extend_from_slice(&name_bytes[..(len as usize - 1)]);
        buf.push(0);
        true
    }

    /// Port of `C_actor::Actor_SaveGameLoad` (GAME `0x004066a0`, `game/actors/C_actor.cpp:1175`).
    pub fn actor_save_game_load<'a>(
        buf: &[u8],
        cursor: &mut usize,
        global_actors: &'a [Actor],
    ) -> Option<&'a Actor> {
        let start = *cursor;
        if start.checked_add(8)? > buf.len() {
            return None;
        }
        let mut pos = start;
        let len = read_i32_le(buf, &mut pos)?;
        if len == 0 {
            *cursor = start + 8;
            return None;
        }
        if len < 0 || (len as usize) > MAX_SAVE_STRING_LEN + 1 {
            return None;
        }
        let actor_type = read_i32_le(buf, &mut pos)?;
        let end = pos.checked_add(len as usize)?;
        let raw_name = buf.get(pos..end)?;
        let nul_pos = raw_name
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(raw_name.len());
        let name = std::str::from_utf8(&raw_name[..nul_pos]).ok()?;
        *cursor = end;

        for candidate in global_actors {
            if let Some(frame) = candidate.frame.as_ref() {
                if frame.name == name && candidate.actor_type == actor_type {
                    return Some(candidate);
                }
            }
        }
        None
    }

    /// Port of `C_actor::SaveGameGetSize` (GAME `0x00406770`, `game/actors/C_actor.cpp:1205`).
    pub fn save_game_get_size(&self) -> usize {
        let mut size = ACTOR_SAVEGAME_HEADER_SIZE;
        if let Some(frame) = self.frame.as_ref() {
            if self.actor_type == ACTOR_CAR {
                for child in frame.child_frames.iter().rev() {
                    if child.frame_type != FRAME_MODEL {
                        continue;
                    }
                    let base = child
                        .file_name
                        .rfind('\\')
                        .map(|idx| &child.file_name[idx + 1..]);
                    size = size.saturating_add(2);
                    if let Some(s) = base {
                        size = size.saturating_add(s.len());
                    }
                    size = size.saturating_add(2).saturating_add(child.name.len());
                    size = size.saturating_add(2);
                    if let Some(parent) = child.parent_name.as_ref() {
                        size = size.saturating_add(parent.len());
                    }
                    // sizeof(S_vector) * 2 + sizeof(S_quat) = 12 * 2 + 16 = 40
                    size = size.saturating_add(40);
                }
            }
        }
        size
    }

    /// Port of `C_actor::SaveGameSave` (GAME `0x00406870`, `game/actors/C_actor.cpp:1239`).
    pub fn save_game_save(&self, buf: &mut Vec<u8>) -> bool {
        let start = buf.len();
        buf.push(ACTOR_SAVEGAME_VERSION);
        buf.push(self.act_state as u8);
        buf.extend_from_slice(&self.number.to_le_bytes());
        buf.push(u8::from(self.alive));
        buf.push(u8::from(self.dead));
        let frame_on = self.frame.as_ref().is_some_and(|f| f.on);
        buf.push(u8::from(frame_on));
        let num_models_pos = buf.len();
        buf.extend_from_slice(&0i32.to_le_bytes());

        let mut num_models: i32 = 0;
        if let Some(frame) = self.frame.as_ref() {
            if self.actor_type == ACTOR_CAR {
                for child in frame.child_frames.iter().rev() {
                    if child.frame_type != FRAME_MODEL {
                        continue;
                    }
                    num_models = num_models.saturating_add(1);
                    let base = child
                        .file_name
                        .rfind('\\')
                        .map(|idx| &child.file_name[idx + 1..])
                        .unwrap_or("");
                    save_game_save_string(buf, base);
                    save_game_save_string(buf, &child.name);
                    if let Some(parent) = child.parent_name.as_ref() {
                        save_game_save_string(buf, parent);
                    } else {
                        buf.extend_from_slice(&0u16.to_le_bytes());
                    }
                    write_vec3_le(buf, child.scale);
                    write_vec3_le(buf, child.pos);
                    write_quat_le(buf, child.rot);
                }
            }
        }
        debug_assert_eq!(num_models_pos, start + 9);
        buf[num_models_pos..num_models_pos + 4].copy_from_slice(&num_models.to_le_bytes());
        true
    }

    /// Port of `C_actor::SaveGameLoad` (GAME `0x00406b00`, `game/actors/C_actor.cpp:1293`).
    /// Stages all decoded fields and models before committing to `self`.
    pub fn save_game_load(
        &mut self,
        buf: &[u8],
        cursor: &mut usize,
        scene: &mut SaveLoadScene,
    ) -> bool {
        let mut pos = *cursor;
        let Some(version) = read_u8(buf, &mut pos) else {
            return false;
        };
        if version != ACTOR_SAVEGAME_VERSION {
            return false;
        }
        let Some(act_state_raw) = read_u8(buf, &mut pos) else {
            return false;
        };
        let Some(number) = read_i32_le(buf, &mut pos) else {
            return false;
        };
        let Some(alive_raw) = read_u8(buf, &mut pos) else {
            return false;
        };
        let Some(dead_raw) = read_u8(buf, &mut pos) else {
            return false;
        };
        let Some(frame_on_raw) = read_u8(buf, &mut pos) else {
            return false;
        };
        let Some(num_models) = read_i32_le(buf, &mut pos) else {
            return false;
        };
        if num_models < 0 || (num_models as usize) > MAX_SAVE_MODELS {
            return false;
        }
        let num_models_usize = num_models as usize;
        if buf.len().saturating_sub(pos) < num_models_usize.saturating_mul(2) {
            return false;
        }

        let mut staged_models = Vec::with_capacity(num_models_usize);
        let mut staged_opened = Vec::new();
        for _ in 0..num_models {
            let Some(len) = read_u16_le(buf, &mut pos) else {
                return false;
            };
            if len < 1 {
                continue;
            }
            let len_usize = len as usize;
            if len_usize > MAX_SAVE_STRING_LEN {
                return false;
            }
            let Some(end) = pos.checked_add(len_usize) else {
                return false;
            };
            let Some(file_slice) = buf.get(pos..end) else {
                return false;
            };
            let file_name = String::from_utf8_lossy(file_slice).into_owned();
            pos = end;

            let Some(model_name) = save_game_load_string(buf, &mut pos) else {
                return false;
            };
            let Some(parent_name_raw) = save_game_load_string(buf, &mut pos) else {
                return false;
            };
            let Some(scale) = read_vec3_le(buf, &mut pos) else {
                return false;
            };
            let Some(model_pos) = read_vec3_le(buf, &mut pos) else {
                return false;
            };
            let Some(rot) = read_quat_le(buf, &mut pos) else {
                return false;
            };

            let linked_parent = if !parent_name_raw.is_empty()
                && (scene.known_scene_frames.is_empty()
                    || scene
                        .known_scene_frames
                        .iter()
                        .any(|n| n == &parent_name_raw))
            {
                Some(parent_name_raw)
            } else {
                None
            };
            staged_opened.push(file_name.clone());
            staged_models.push(ChildModelFrame {
                frame_type: FRAME_MODEL,
                file_name,
                name: model_name,
                parent_name: linked_parent,
                scale,
                pos: model_pos,
                rot,
                updated: true,
            });
        }

        // Atomic commit
        self.number = number;
        self.dead = dead_raw != 0;
        self.alive = alive_raw != 0;
        if let Some(frame) = self.frame.as_mut() {
            frame.on = frame_on_raw != 0;
            frame.child_frames.extend(staged_models);
        }
        self.set_act_state(act_state_raw as i32, &mut scene.act_state_changed);
        scene.opened_models.extend(staged_opened);
        *cursor = pos;
        true
    }

    /// Port of `C_actor::IsPossibleCollAll` (GAME `0x00406df0`, `game/actors/C_actor.cpp:1438`).
    pub fn is_possible_coll_all(
        &self,
        pos: Vec3,
        dir: Vec3,
        radius: f32,
        world: &PossibleCollWorld,
    ) -> PossibleCollResult {
        let mut best = f32::MAX;
        let mut ret = false;
        let mut coll: Option<u32> = None;

        for candidate in world.active_actors.iter().rev() {
            if candidate.id == self.id {
                continue;
            }
            let (mut hit, dist, act) = candidate.test_possible_coll(pos, dir, radius);
            if hit && (!dist.is_finite() || dist > 1.0) {
                hit = false;
            }
            ret |= hit;
            if hit && dist < best {
                best = dist;
                coll = act;
            }
        }

        for candidate in world.inactive_actors.iter().rev() {
            if candidate.actor_type == ACTOR_CAR && candidate.id != self.id {
                let (mut hit, dist, act) = candidate.test_possible_coll(pos, dir, radius);
                if hit && (!dist.is_finite() || dist > 1.0) {
                    hit = false;
                }
                ret |= hit;
                if hit && dist < best {
                    best = dist;
                    coll = act;
                }
            }
        }

        let don_ocas_id = world.don_ocas.as_ref().map(|d| d.id);
        if let Some(don) = world.don_ocas.as_ref() {
            let (mut hit, dist, _) = don.test_possible_coll(pos, dir, radius);
            if hit && (!dist.is_finite() || dist > 1.0) {
                hit = false;
            }
            ret |= hit;
            if hit && dist < best {
                best = dist;
                coll = Some(don.id);
            }
        }

        if world.shvestky_active {
            for rb in world.road_blocks.iter().rev() {
                if !rb.active {
                    continue;
                }
                let t = possible_coll_sphere(40.0, rb.node_pos, pos, dir, radius);
                if t.is_finite() && t < best && t >= 0.0 {
                    best = t;
                    ret = true;
                    coll = don_ocas_id;
                }
            }
        }

        for pf in world.posscoll_frames.iter().rev() {
            let t = possible_coll_sphere(pf.radius, pf.world_pos, pos, dir, radius);
            if t.is_finite() && t < best && t >= 0.0 {
                best = t;
                ret = true;
                coll = don_ocas_id;
            }
        }

        let out = if ret {
            pos.add(dir.scale(best))
        } else {
            Vec3::ZERO
        };
        PossibleCollResult {
            hit: ret,
            out,
            coll_actor_id: coll,
            best_t: best,
        }
    }

    /// Port of `C_actor::GetRendered` (GAME `0x004a9990`, `game/actors/C_actor.h:431`).
    pub fn get_rendered(&self) -> bool {
        self.rendered
    }

    /// Port of `C_actor::Death` (GAME `0x004aabe0`, `game/actors/C_actor.cpp:1346` / `C_trf_c.cpp` folded).
    pub fn death(&mut self) {
        self.death_calls = self.death_calls.saturating_add(1);
    }

    /// Port of `C_actor::DuplicateFrom` (GAME `0x004ab130`, `game/actors/C_actor.cpp:929` / `C_wagon.cpp` folded).
    pub fn duplicate_from(&mut self, _src: &Actor) {
        self.duplicate_from_calls = self.duplicate_from_calls.saturating_add(1);
    }

    /// Port of `C_actor::SetFromMission` (GAME `0x00547220`, `game/actors/C_actor.h:284`).
    pub fn set_from_mission(&mut self) {
        self.from_mission = true;
    }

    /// Port of `C_actor::NewRecordBlock` (GAME `0x005c2700`, `game/mission/C_cutscene_records.cpp:84`).
    pub fn new_record_block(
        blocks: &mut Vec<RecordBlock>,
        prev_index: Option<usize>,
    ) -> Option<usize> {
        if blocks.len() >= MAX_RECORD_BLOCKS {
            return None;
        }
        let new_idx = blocks.len();
        blocks.push(RecordBlock::new());
        if let Some(prev) = prev_index {
            if let Some(prev_blk) = blocks.get_mut(prev) {
                prev_blk.next_block = Some(new_idx);
                prev_blk.data[0..4].copy_from_slice(&(new_idx as u32 + 1).to_le_bytes());
            }
        }
        Some(new_idx)
    }

    /// Port of `C_actor::AddRecord` (GAME `0x005c2730`, `game/mission/C_cutscene_records.cpp:97`).
    pub fn add_record(
        &mut self,
        rec: &mut CutsceneRecords,
        rec_type: usize,
    ) -> Option<RecordCursor> {
        if rec.first_block.is_none() {
            let blk = Self::new_record_block(&mut rec.blocks, None)?;
            rec.first_block = Some(blk);
            rec.last_block = Some(blk);
            let cursor = RecordCursor {
                block: blk,
                offset: RECORDS_BLOCK_HEADER,
            };
            // First record in first block always gets type = 1 (`C_cutscene_records.cpp:104`).
            let data = &mut rec.blocks[blk].data;
            data[cursor.offset + 4..cursor.offset + 8].copy_from_slice(&1i32.to_le_bytes());
            rec.cur = Some(cursor);
            rec.next = Some(cursor);
            return Some(cursor);
        }

        let cur = rec.cur?;
        let last_block_idx = rec.last_block?;
        if cur.block >= rec.blocks.len() || last_block_idx >= rec.blocks.len() {
            return None;
        }
        let cur_type_offset = cur.offset.checked_add(4)?;
        if cur_type_offset.checked_add(4)? > rec.blocks[cur.block].data.len() {
            return None;
        }
        let cur_type_raw = i32::from_le_bytes([
            rec.blocks[cur.block].data[cur_type_offset],
            rec.blocks[cur.block].data[cur_type_offset + 1],
            rec.blocks[cur.block].data[cur_type_offset + 2],
            rec.blocks[cur.block].data[cur_type_offset + 3],
        ]);
        let cur_size = rec.get_record_size(cur_type_raw.max(0) as usize);
        let p_offset = cur.offset.saturating_add(cur_size);
        let mut cursor = RecordCursor {
            block: cur.block,
            offset: p_offset,
        };
        rec.next = Some(cursor);
        rec.cur = Some(cursor);

        let next_size = rec.get_record_size(rec_type);
        let limit = rec.blocks[last_block_idx].limit;
        if p_offset.saturating_add(next_size) >= limit {
            let new_blk = Self::new_record_block(&mut rec.blocks, Some(last_block_idx))?;
            rec.last_block = Some(new_blk);
            if p_offset.saturating_add(4) <= rec.blocks[cur.block].data.len() {
                rec.blocks[cur.block].data[p_offset..p_offset + 4]
                    .copy_from_slice(&RECORDS_BLOCK_END.to_le_bytes());
            }
            cursor = RecordCursor {
                block: new_blk,
                offset: RECORDS_BLOCK_HEADER,
            };
            rec.next = Some(cursor);
            rec.cur = Some(cursor);
        }
        rec.cur
    }

    /// Port of `C_actor::GetActFlags` (GAME `0x00604d80`, `game/actors/C_actor.h:456`).
    pub fn get_act_flags(&self) -> i32 {
        self.act_flags
    }
}

// ============================================================================
// STCars & S_CARINIT exact packed serialization (`C_car.h`, `C_Vehicle.h`)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StCarsGear {
    pub gear_ratio: f32,
    pub upshift_rotations_pct: f32,
    pub downshift_rotations_pct: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StCarsWheel {
    pub spring_stiffness: f32,
    pub spring_length: f32,
    pub damping_extend: f32,
    pub damping_compress: f32,
    pub tyre_id: i32,
    pub grip_max: f32,
    pub slip_angle: f32,
    pub skid_factor: f32,
    pub spin_speed: f32,
    pub grip_long_min: f32,
    pub grip_long_max: f32,
    pub grip_lat_min: f32,
    pub grip_lat_max: f32,
    pub rolling_friction: f32,
    pub flat_grip_max: f32,
    pub flat_slip_angle: f32,
    pub flat_skid_factor: f32,
    pub flat_spin_speed: f32,
    pub flat_grip_long_min: f32,
    pub flat_grip_long_max: f32,
    pub flat_grip_lat_min: f32,
    pub flat_grip_lat_max: f32,
    pub flat_rolling_friction: f32,
    pub steer_pct: f32,
    pub axle_drive: u8,
    pub axle_steered: u8,
    pub axle_handbrake: u8,
    pub brake_pct_left: f32,
    pub brake_pct_right: f32,
    pub skid_angle: f32,
    pub skid_snd_angle_min: f32,
    pub skid_snd_angle_max: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StCarsSlot {
    pub name: FixedStr16,
    pub pitch_min: f32,
    pub pitch_max: f32,
    pub rev_a_min: f32,
    pub rev_a_max: f32,
    pub rev_b_min: f32,
    pub rev_b_max: f32,
    pub vol_min: f32,
    pub vol_max: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StCarsSlotF {
    pub slot: StCarsSlot,
    pub flag: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StCarsRec {
    pub crash_1_names: FixedStr16,
    pub crash_2_names: FixedStr16,
    pub crash_speeds: f32,
    pub crash_airborne: u8,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StCarsSnd {
    pub set0: [StCarsSlotF; 5],
    pub set1: [StCarsSlotF; 5],
    pub set2: [StCarsSlot; 5],
    pub idle_name: FixedStr16,
    pub idle_rotations_max_pct: f32,
    pub idle_volume: f32,
    pub environment_name: FixedStr16,
    pub environment_pitch_min: f32,
    pub environment_pitch_max: f32,
    pub environment_speed_min_pct: f32,
    pub environment_speed_full_pct: f32,
    pub environment_volume: f32,
    pub sound_names: [FixedStr16; 10],
    pub recs: [StCarsRec; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CarSndCurves {
    pub pitch_min: [f32; 5],
    pub pitch_max: [f32; 5],
    pub rev_a_min: [f32; 5],
    pub rev_a_max: [f32; 5],
    pub rev_b_min: [f32; 5],
    pub rev_b_max: [f32; 5],
    pub vol_min: [f32; 5],
    pub vol_max: [f32; 5],
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CarSndCurvesF {
    pub curves: CarSndCurves,
    pub flag: [u8; 5],
}

/// Complete `S_CARINIT` parameter block (`game/vehicles/C_Vehicle.h:385`).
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
    pub axle_drive: [u8; 10],
    pub axle_steered: [u8; 10],
    pub axle_handbrake: [u8; 10],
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
    pub glass_texture: FixedStr16,
    pub glass_alpha_texture: FixedStr16,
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
    pub engine_switch_names_a: [FixedStr16; 3],
    pub curve_names_a: [[FixedStr16; 5]; 3],
    pub idle_name_a: FixedStr16,
    pub environment_name_a: FixedStr16,
    pub sound_names_a: [FixedStr16; 10],
    pub crash_1_names_a: [FixedStr16; 4],
    pub crash_2_names_a: [FixedStr16; 4],
    pub door_names_a: [FixedStr16; 2],
    pub curves_a: [CarSndCurvesF; 2],
    pub curves_a2: CarSndCurves,
    pub idle_rotations_max_pct_a: f32,
    pub idle_volume_a: f32,
    pub environment_pitch_min_a: f32,
    pub environment_pitch_max_a: f32,
    pub environment_speed_min_pct_a: f32,
    pub environment_speed_full_pct_a: f32,
    pub environment_volume_a: f32,
    pub crash_speeds_a: [f32; 4],
    pub crash_airborne_a: [u8; 4],
    pub engine_switch_names_b: [FixedStr16; 3],
    pub engine_ai_name_b: FixedStr16,
    pub curve_names_b: [[FixedStr16; 5]; 3],
    pub idle_name_b: FixedStr16,
    pub environment_name_b: FixedStr16,
    pub sound_names_b: [FixedStr16; 10],
    pub crash_1_names_b: [FixedStr16; 4],
    pub crash_2_names_b: [FixedStr16; 4],
    pub door_names_b: [FixedStr16; 2],
    pub engine_ai_pitch_min_b: f32,
    pub engine_ai_pitch_max_b: f32,
    pub engine_ai_rotations_full_pct_b: f32,
    pub engine_ai_volume_b: f32,
    pub curves_b: [CarSndCurvesF; 2],
    pub curves_b2: CarSndCurves,
    pub idle_rotations_max_pct_b: f32,
    pub idle_volume_b: f32,
    pub environment_pitch_min_b: f32,
    pub environment_pitch_max_b: f32,
    pub environment_speed_min_pct_b: f32,
    pub environment_speed_full_pct_b: f32,
    pub environment_volume_b: f32,
    pub crash_speeds_b: [f32; 4],
    pub crash_airborne_b: [u8; 4],
}

impl Default for CarInit {
    fn default() -> Self {
        Self {
            mass: 1200.0,
            engine_power: 50.0,
            power_pct: 100.0,
            power_rotations: 4000.0,
            max_rotations: 5000.0,
            min_rotations: 800.0,
            moment_peak: 150.0,
            moment_at_idle: 80.0,
            moment_at_max: 100.0,
            peak_start_rotations: 2000.0,
            peak_end_rotations: 3500.0,
            engine_braking: 20.0,
            engine_inertia: 0.3,
            clutch_moment: 200.0,
            clutch_disengage_time: 0.2,
            clutch_engage_time: 0.2,
            clutch_slip_rotations: 1200.0,
            clutch_bite_rotations: 900.0,
            clutch_full_rotations: 1800.0,
            num_gears: 4.0,
            gear_ratios: [0.0; 11],
            upshift_rotations_pct: [0.0; 11],
            downshift_rotations_pct: [0.0; 11],
            drag_coef: 0.5,
            drag_area: 2.0,
            downforce_front_coef: 0.0,
            downforce_front_area: 0.0,
            downforce_rear_coef: 0.0,
            downforce_rear_area: 0.0,
            steer_max_slow: 0.6,
            steer_max_fast: 0.2,
            steer_diff_max: 5.0,
            steer_speed_slow: 2.0,
            steer_back_speed_slow: 2.0,
            steer_speed_fast: 1.0,
            steer_back_speed_fast: 1.0,
            center_of_mass_frac_x: 0.5,
            center_of_mass_frac_y: 0.3,
            center_of_mass_frac_z: 0.5,
            gravity: 9.81,
            tank_size: 50.0,
            fuel_consumption: 10.0,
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
            axle_drive: [0; 10],
            axle_steered: [0; 10],
            axle_handbrake: [0; 10],
            brake_pct_left: [0.0; 10],
            brake_pct_right: [0.0; 10],
            skid_angle: [0.0; 10],
            skid_snd_angle_min: [0.0; 10],
            skid_snd_angle_max: [0.0; 10],
            inertia_y: 1.0,
            inertia_z: 1.0,
            inertia_x: 1.0,
            brake_force: 4000.0,
            brake_ramp_time: 0.2,
            handbrake_force: 2000.0,
            handbrake_ramp_time: 0.2,
            own_body_material: false,
            body_friction: 0.5,
            body_bounce: 1.0,
            traction_control_gear: 20,
            antilock: false,
            stability_control: false,
            fixed_steering: false,
            strip_speed: 0.0,
            has_roof: true,
            exhaust_particle: 0,
            max_speed: 120.0,
            exhaust_speed_min: 1.0,
            exhaust_speed_max: 5.0,
            unknown_610: 0.0,
            unknown_614: 0.0,
            unknown_618: 0.0,
            unknown_61c: 0.0,
            own_bumps: false,
            bump_flat_max: 100.0,
            bump_flat_min: 100.0,
            bump_len_max: 100.0,
            bump_len_min: 100.0,
            bump_height_max: 0.0,
            motor_full_speed: 60.0,
            motor_min_speed: 10.0,
            motor_max_energy: 100.0,
            motor_absorb_pct: 10.0,
            motor_min_power_factor: 0.5,
            smoke_energy: 50.0,
            heavy_smoke_energy: 25.0,
            smoke_max_speed: 10.0,
            smoke_particle: 0,
            heavy_smoke_particle: 0,
            gearbox_full_speed: 60.0,
            gearbox_min_speed: 10.0,
            gearbox_max_energy: 100.0,
            gearbox_absorb_pct: 10.0,
            wheel_full_speed: 60.0,
            wheel_min_speed: 10.0,
            wheel_max_energy: 100.0,
            wheel_absorb_pct: 10.0,
            wheel_bend_angle_max: 0.3,
            wheel_bend_energy: 50.0,
            body_full_speed: 60.0,
            body_min_speed: 10.0,
            body_absorb_pct: 10.0,
            body_max_deform_x: 0.2,
            body_max_deform_y: 0.2,
            body_max_deform_z: 0.2,
            bumper_full_speed: 60.0,
            bumper_min_speed: 10.0,
            bumper_max_energy: 100.0,
            bumper_absorb_pct: 10.0,
            bumper_max_deform_x: 0.2,
            bumper_max_deform_y: 0.2,
            bumper_max_deform_z: 0.2,
            glass_full_speed: 60.0,
            glass_min_speed: 10.0,
            glass_max_energy: 100.0,
            glass_absorb_pct: 10.0,
            glass_max_deform_x: 0.1,
            glass_max_deform_y: 0.1,
            glass_max_deform_z: 0.1,
            glass_break_energy: 50.0,
            glass_texture: FixedStr16::default(),
            glass_alpha_texture: FixedStr16::default(),
            light_full_speed: 60.0,
            light_min_speed: 10.0,
            light_max_energy: 100.0,
            light_break_energy: 50.0,
            light_absorb_pct: 10.0,
            light_max_deform_x: 0.1,
            light_max_deform_y: 0.1,
            light_max_deform_z: 0.1,
            spz_full_speed: 60.0,
            spz_min_speed: 10.0,
            spz_max_energy: 100.0,
            spz_absorb_pct: 10.0,
            spz_max_deform_x: 0.1,
            spz_max_deform_y: 0.1,
            spz_max_deform_z: 0.1,
            mirror_full_speed: 60.0,
            mirror_min_speed: 10.0,
            mirror_max_energy: 100.0,
            mirror_absorb_pct: 10.0,
            mirror_max_deform_x: 0.1,
            mirror_max_deform_y: 0.1,
            mirror_max_deform_z: 0.1,
            wing_full_speed: 60.0,
            wing_min_speed: 10.0,
            wing_max_energy: 100.0,
            wing_absorb_pct: 10.0,
            wing_max_deform_x: 0.1,
            wing_max_deform_y: 0.1,
            wing_max_deform_z: 0.1,
            door_full_speed: 60.0,
            door_min_speed: 10.0,
            door_max_energy: 100.0,
            door_absorb_pct: 10.0,
            door_max_deform_x: 0.1,
            door_max_deform_y: 0.1,
            door_max_deform_z: 0.1,
            roof_full_speed: 60.0,
            roof_min_speed: 10.0,
            roof_max_energy: 100.0,
            roof_absorb_pct: 10.0,
            roof_max_deform_x: 0.1,
            roof_max_deform_y: 0.1,
            roof_max_deform_z: 0.1,
            skid_spin_speed: 2.0,
            skid_spin_range: 5.0,
            skid_volume_rate: 1.0,
            load_moment_min_pct: -50.0,
            load_moment_max_pct: 100.0,
            load_rise_rate: 5.0,
            load_fall_rate: 5.0,
            engine_switch_names_a: [FixedStr16::default(); 3],
            curve_names_a: [[FixedStr16::default(); 5]; 3],
            idle_name_a: FixedStr16::default(),
            environment_name_a: FixedStr16::default(),
            sound_names_a: [FixedStr16::default(); 10],
            crash_1_names_a: [FixedStr16::default(); 4],
            crash_2_names_a: [FixedStr16::default(); 4],
            door_names_a: [FixedStr16::default(); 2],
            curves_a: [CarSndCurvesF::default(); 2],
            curves_a2: CarSndCurves::default(),
            idle_rotations_max_pct_a: 0.0,
            idle_volume_a: 0.0,
            environment_pitch_min_a: 0.0,
            environment_pitch_max_a: 0.0,
            environment_speed_min_pct_a: 0.0,
            environment_speed_full_pct_a: 0.0,
            environment_volume_a: 0.0,
            crash_speeds_a: [0.0; 4],
            crash_airborne_a: [0; 4],
            engine_switch_names_b: [FixedStr16::default(); 3],
            engine_ai_name_b: FixedStr16::default(),
            curve_names_b: [[FixedStr16::default(); 5]; 3],
            idle_name_b: FixedStr16::default(),
            environment_name_b: FixedStr16::default(),
            sound_names_b: [FixedStr16::default(); 10],
            crash_1_names_b: [FixedStr16::default(); 4],
            crash_2_names_b: [FixedStr16::default(); 4],
            door_names_b: [FixedStr16::default(); 2],
            engine_ai_pitch_min_b: 0.0,
            engine_ai_pitch_max_b: 0.0,
            engine_ai_rotations_full_pct_b: 0.0,
            engine_ai_volume_b: 0.0,
            curves_b: [CarSndCurvesF::default(); 2],
            curves_b2: CarSndCurves::default(),
            idle_rotations_max_pct_b: 0.0,
            idle_volume_b: 0.0,
            environment_pitch_min_b: 0.0,
            environment_pitch_max_b: 0.0,
            environment_speed_min_pct_b: 0.0,
            environment_speed_full_pct_b: 0.0,
            environment_volume_b: 0.0,
            crash_speeds_b: [0.0; 4],
            crash_airborne_b: [0; 4],
        }
    }
}

/// Complete packed `STCars` struct (`0x111d` = 4381 bytes, `game/vehicles/C_car.h:107`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StCars {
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
    pub gears: [StCarsGear; 11],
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
    pub wheels: [StCarsWheel; 10],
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
    pub unknown_607: f32,
    pub unknown_60b: f32,
    pub unknown_60f: f32,
    pub unknown_613: f32,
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
    pub car_full_speed: f32,
    pub car_min_speed: f32,
    pub car_max_energy: f32,
    pub car_absorb_pct: f32,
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
    pub glass_texture: FixedStr16,
    pub glass_alpha_texture: FixedStr16,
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
    pub ai_car: bool,
    pub engine_switch_names_a: [FixedStr16; 3],
    pub snd_a: StCarsSnd,
    pub door_names_a: [FixedStr16; 2],
    pub engine_switch_names_b: [FixedStr16; 3],
    pub engine_ai_name_b: FixedStr16,
    pub engine_ai_pitch_min_b: f32,
    pub engine_ai_pitch_max_b: f32,
    pub engine_ai_rotations_full_pct_b: f32,
    pub engine_ai_volume_b: f32,
    pub snd_b: StCarsSnd,
    pub door_names_b: [FixedStr16; 2],
}

fn write_slot(out: &mut Vec<u8>, s: &StCarsSlot) {
    out.extend_from_slice(&s.name.bytes);
    out.extend_from_slice(&s.pitch_min.to_le_bytes());
    out.extend_from_slice(&s.pitch_max.to_le_bytes());
    out.extend_from_slice(&s.rev_a_min.to_le_bytes());
    out.extend_from_slice(&s.rev_a_max.to_le_bytes());
    out.extend_from_slice(&s.rev_b_min.to_le_bytes());
    out.extend_from_slice(&s.rev_b_max.to_le_bytes());
    out.extend_from_slice(&s.vol_min.to_le_bytes());
    out.extend_from_slice(&s.vol_max.to_le_bytes());
}

fn read_fixed16(buf: &[u8], cursor: &mut usize) -> Option<FixedStr16> {
    let end = cursor.checked_add(16)?;
    let slice = buf.get(*cursor..end)?;
    *cursor = end;
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(slice);
    Some(FixedStr16 { bytes })
}

fn read_slot(buf: &[u8], cursor: &mut usize) -> Option<StCarsSlot> {
    Some(StCarsSlot {
        name: read_fixed16(buf, cursor)?,
        pitch_min: read_f32_le(buf, cursor)?,
        pitch_max: read_f32_le(buf, cursor)?,
        rev_a_min: read_f32_le(buf, cursor)?,
        rev_a_max: read_f32_le(buf, cursor)?,
        rev_b_min: read_f32_le(buf, cursor)?,
        rev_b_max: read_f32_le(buf, cursor)?,
        vol_min: read_f32_le(buf, cursor)?,
        vol_max: read_f32_le(buf, cursor)?,
    })
}

fn write_snd(out: &mut Vec<u8>, snd: &StCarsSnd) {
    for sf in &snd.set0 {
        write_slot(out, &sf.slot);
        out.push(sf.flag);
    }
    for sf in &snd.set1 {
        write_slot(out, &sf.slot);
        out.push(sf.flag);
    }
    for s in &snd.set2 {
        write_slot(out, s);
    }
    out.extend_from_slice(&snd.idle_name.bytes);
    out.extend_from_slice(&snd.idle_rotations_max_pct.to_le_bytes());
    out.extend_from_slice(&snd.idle_volume.to_le_bytes());
    out.extend_from_slice(&snd.environment_name.bytes);
    out.extend_from_slice(&snd.environment_pitch_min.to_le_bytes());
    out.extend_from_slice(&snd.environment_pitch_max.to_le_bytes());
    out.extend_from_slice(&snd.environment_speed_min_pct.to_le_bytes());
    out.extend_from_slice(&snd.environment_speed_full_pct.to_le_bytes());
    out.extend_from_slice(&snd.environment_volume.to_le_bytes());
    for n in &snd.sound_names {
        out.extend_from_slice(&n.bytes);
    }
    for r in &snd.recs {
        out.extend_from_slice(&r.crash_1_names.bytes);
        out.extend_from_slice(&r.crash_2_names.bytes);
        out.extend_from_slice(&r.crash_speeds.to_le_bytes());
        out.push(r.crash_airborne);
    }
}

fn read_snd(buf: &[u8], cursor: &mut usize) -> Option<StCarsSnd> {
    let mut snd = StCarsSnd::default();
    for sf in &mut snd.set0 {
        sf.slot = read_slot(buf, cursor)?;
        sf.flag = read_u8(buf, cursor)?;
    }
    for sf in &mut snd.set1 {
        sf.slot = read_slot(buf, cursor)?;
        sf.flag = read_u8(buf, cursor)?;
    }
    for s in &mut snd.set2 {
        *s = read_slot(buf, cursor)?;
    }
    snd.idle_name = read_fixed16(buf, cursor)?;
    snd.idle_rotations_max_pct = read_f32_le(buf, cursor)?;
    snd.idle_volume = read_f32_le(buf, cursor)?;
    snd.environment_name = read_fixed16(buf, cursor)?;
    snd.environment_pitch_min = read_f32_le(buf, cursor)?;
    snd.environment_pitch_max = read_f32_le(buf, cursor)?;
    snd.environment_speed_min_pct = read_f32_le(buf, cursor)?;
    snd.environment_speed_full_pct = read_f32_le(buf, cursor)?;
    snd.environment_volume = read_f32_le(buf, cursor)?;
    for n in &mut snd.sound_names {
        *n = read_fixed16(buf, cursor)?;
    }
    for r in &mut snd.recs {
        r.crash_1_names = read_fixed16(buf, cursor)?;
        r.crash_2_names = read_fixed16(buf, cursor)?;
        r.crash_speeds = read_f32_le(buf, cursor)?;
        r.crash_airborne = read_u8(buf, cursor)?;
    }
    Some(snd)
}

impl StCars {
    /// Serializes into the exact `CAR_SAVE_SIZE` (`0x111d` = 4381 bytes) packed layout.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(CAR_SAVE_SIZE);
        for v in [
            self.mass,
            self.engine_power,
            self.power_pct,
            self.power_rotations,
            self.max_rotations,
            self.min_rotations,
            self.moment_peak,
            self.moment_at_idle,
            self.moment_at_max,
            self.peak_start_rotations,
            self.peak_end_rotations,
            self.engine_braking,
            self.engine_inertia,
            self.clutch_moment,
            self.clutch_disengage_time,
            self.clutch_engage_time,
            self.clutch_slip_rotations,
            self.clutch_bite_rotations,
            self.clutch_full_rotations,
            self.num_gears,
        ] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for g in &self.gears {
            out.extend_from_slice(&g.gear_ratio.to_le_bytes());
            out.extend_from_slice(&g.upshift_rotations_pct.to_le_bytes());
            out.extend_from_slice(&g.downshift_rotations_pct.to_le_bytes());
        }
        for v in [
            self.drag_coef,
            self.drag_area,
            self.downforce_front_coef,
            self.downforce_front_area,
            self.downforce_rear_coef,
            self.downforce_rear_area,
            self.steer_max_slow,
            self.steer_max_fast,
            self.steer_diff_max,
            self.steer_speed_slow,
            self.steer_back_speed_slow,
            self.steer_speed_fast,
            self.steer_back_speed_fast,
            self.center_of_mass_frac_x,
            self.center_of_mass_frac_y,
            self.center_of_mass_frac_z,
            self.gravity,
            self.tank_size,
            self.fuel_consumption,
        ] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for w in &self.wheels {
            out.extend_from_slice(&w.spring_stiffness.to_le_bytes());
            out.extend_from_slice(&w.spring_length.to_le_bytes());
            out.extend_from_slice(&w.damping_extend.to_le_bytes());
            out.extend_from_slice(&w.damping_compress.to_le_bytes());
            out.extend_from_slice(&w.tyre_id.to_le_bytes());
            for v in [
                w.grip_max,
                w.slip_angle,
                w.skid_factor,
                w.spin_speed,
                w.grip_long_min,
                w.grip_long_max,
                w.grip_lat_min,
                w.grip_lat_max,
                w.rolling_friction,
                w.flat_grip_max,
                w.flat_slip_angle,
                w.flat_skid_factor,
                w.flat_spin_speed,
                w.flat_grip_long_min,
                w.flat_grip_long_max,
                w.flat_grip_lat_min,
                w.flat_grip_lat_max,
                w.flat_rolling_friction,
                w.steer_pct,
            ] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            out.push(w.axle_drive);
            out.push(w.axle_steered);
            out.push(w.axle_handbrake);
            for v in [
                w.brake_pct_left,
                w.brake_pct_right,
                w.skid_angle,
                w.skid_snd_angle_min,
                w.skid_snd_angle_max,
            ] {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        for v in [
            self.inertia_y,
            self.inertia_z,
            self.inertia_x,
            self.brake_force,
            self.brake_ramp_time,
            self.handbrake_force,
            self.handbrake_ramp_time,
        ] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.push(u8::from(self.own_body_material));
        out.extend_from_slice(&self.body_friction.to_le_bytes());
        out.extend_from_slice(&self.body_bounce.to_le_bytes());
        out.extend_from_slice(&self.traction_control_gear.to_le_bytes());
        out.push(u8::from(self.antilock));
        out.push(u8::from(self.stability_control));
        out.push(u8::from(self.fixed_steering));
        out.extend_from_slice(&self.strip_speed.to_le_bytes());
        out.push(u8::from(self.has_roof));
        out.extend_from_slice(&self.exhaust_particle.to_le_bytes());
        for v in [
            self.max_speed,
            self.exhaust_speed_min,
            self.exhaust_speed_max,
            self.unknown_607,
            self.unknown_60b,
            self.unknown_60f,
            self.unknown_613,
        ] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.push(u8::from(self.own_bumps));
        for v in [
            self.bump_flat_max,
            self.bump_flat_min,
            self.bump_len_max,
            self.bump_len_min,
            self.bump_height_max,
            self.motor_full_speed,
            self.motor_min_speed,
            self.motor_max_energy,
            self.motor_absorb_pct,
            self.motor_min_power_factor,
            self.smoke_energy,
            self.heavy_smoke_energy,
            self.smoke_max_speed,
        ] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&self.smoke_particle.to_le_bytes());
        out.extend_from_slice(&self.heavy_smoke_particle.to_le_bytes());
        for v in [
            self.gearbox_full_speed,
            self.gearbox_min_speed,
            self.gearbox_max_energy,
            self.gearbox_absorb_pct,
            self.wheel_full_speed,
            self.wheel_min_speed,
            self.wheel_max_energy,
            self.wheel_absorb_pct,
            self.wheel_bend_angle_max,
            self.wheel_bend_energy,
            self.car_full_speed,
            self.car_min_speed,
            self.car_max_energy,
            self.car_absorb_pct,
            self.body_full_speed,
            self.body_min_speed,
            self.body_absorb_pct,
            self.body_max_deform_x,
            self.body_max_deform_y,
            self.body_max_deform_z,
            self.bumper_full_speed,
            self.bumper_min_speed,
            self.bumper_max_energy,
            self.bumper_absorb_pct,
            self.bumper_max_deform_x,
            self.bumper_max_deform_y,
            self.bumper_max_deform_z,
            self.glass_full_speed,
            self.glass_min_speed,
            self.glass_max_energy,
            self.glass_absorb_pct,
            self.glass_max_deform_x,
            self.glass_max_deform_y,
            self.glass_max_deform_z,
            self.glass_break_energy,
        ] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&self.glass_texture.bytes);
        out.extend_from_slice(&self.glass_alpha_texture.bytes);
        for v in [
            self.light_full_speed,
            self.light_min_speed,
            self.light_max_energy,
            self.light_break_energy,
            self.light_absorb_pct,
            self.light_max_deform_x,
            self.light_max_deform_y,
            self.light_max_deform_z,
            self.spz_full_speed,
            self.spz_min_speed,
            self.spz_max_energy,
            self.spz_absorb_pct,
            self.spz_max_deform_x,
            self.spz_max_deform_y,
            self.spz_max_deform_z,
            self.mirror_full_speed,
            self.mirror_min_speed,
            self.mirror_max_energy,
            self.mirror_absorb_pct,
            self.mirror_max_deform_x,
            self.mirror_max_deform_y,
            self.mirror_max_deform_z,
            self.wing_full_speed,
            self.wing_min_speed,
            self.wing_max_energy,
            self.wing_absorb_pct,
            self.wing_max_deform_x,
            self.wing_max_deform_y,
            self.wing_max_deform_z,
            self.door_full_speed,
            self.door_min_speed,
            self.door_max_energy,
            self.door_absorb_pct,
            self.door_max_deform_x,
            self.door_max_deform_y,
            self.door_max_deform_z,
            self.roof_full_speed,
            self.roof_min_speed,
            self.roof_max_energy,
            self.roof_absorb_pct,
            self.roof_max_deform_x,
            self.roof_max_deform_y,
            self.roof_max_deform_z,
            self.skid_spin_speed,
            self.skid_spin_range,
            self.skid_volume_rate,
            self.load_moment_min_pct,
            self.load_moment_max_pct,
            self.load_rise_rate,
            self.load_fall_rate,
        ] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.push(u8::from(self.ai_car));
        for n in &self.engine_switch_names_a {
            out.extend_from_slice(&n.bytes);
        }
        write_snd(&mut out, &self.snd_a);
        for n in &self.door_names_a {
            out.extend_from_slice(&n.bytes);
        }
        for n in &self.engine_switch_names_b {
            out.extend_from_slice(&n.bytes);
        }
        out.extend_from_slice(&self.engine_ai_name_b.bytes);
        for v in [
            self.engine_ai_pitch_min_b,
            self.engine_ai_pitch_max_b,
            self.engine_ai_rotations_full_pct_b,
            self.engine_ai_volume_b,
        ] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        write_snd(&mut out, &self.snd_b);
        for n in &self.door_names_b {
            out.extend_from_slice(&n.bytes);
        }
        out
    }

    pub fn from_bytes(buf: &[u8]) -> Option<Self> {
        if buf.len() != CAR_SAVE_SIZE {
            return None;
        }
        let mut c = 0usize;
        let mut s = Self {
            mass: read_f32_le(buf, &mut c)?,
            engine_power: read_f32_le(buf, &mut c)?,
            power_pct: read_f32_le(buf, &mut c)?,
            power_rotations: read_f32_le(buf, &mut c)?,
            max_rotations: read_f32_le(buf, &mut c)?,
            min_rotations: read_f32_le(buf, &mut c)?,
            moment_peak: read_f32_le(buf, &mut c)?,
            moment_at_idle: read_f32_le(buf, &mut c)?,
            moment_at_max: read_f32_le(buf, &mut c)?,
            peak_start_rotations: read_f32_le(buf, &mut c)?,
            peak_end_rotations: read_f32_le(buf, &mut c)?,
            engine_braking: read_f32_le(buf, &mut c)?,
            engine_inertia: read_f32_le(buf, &mut c)?,
            clutch_moment: read_f32_le(buf, &mut c)?,
            clutch_disengage_time: read_f32_le(buf, &mut c)?,
            clutch_engage_time: read_f32_le(buf, &mut c)?,
            clutch_slip_rotations: read_f32_le(buf, &mut c)?,
            clutch_bite_rotations: read_f32_le(buf, &mut c)?,
            clutch_full_rotations: read_f32_le(buf, &mut c)?,
            num_gears: read_f32_le(buf, &mut c)?,
            ..Self::default()
        };
        for g in &mut s.gears {
            g.gear_ratio = read_f32_le(buf, &mut c)?;
            g.upshift_rotations_pct = read_f32_le(buf, &mut c)?;
            g.downshift_rotations_pct = read_f32_le(buf, &mut c)?;
        }
        s.drag_coef = read_f32_le(buf, &mut c)?;
        s.drag_area = read_f32_le(buf, &mut c)?;
        s.downforce_front_coef = read_f32_le(buf, &mut c)?;
        s.downforce_front_area = read_f32_le(buf, &mut c)?;
        s.downforce_rear_coef = read_f32_le(buf, &mut c)?;
        s.downforce_rear_area = read_f32_le(buf, &mut c)?;
        s.steer_max_slow = read_f32_le(buf, &mut c)?;
        s.steer_max_fast = read_f32_le(buf, &mut c)?;
        s.steer_diff_max = read_f32_le(buf, &mut c)?;
        s.steer_speed_slow = read_f32_le(buf, &mut c)?;
        s.steer_back_speed_slow = read_f32_le(buf, &mut c)?;
        s.steer_speed_fast = read_f32_le(buf, &mut c)?;
        s.steer_back_speed_fast = read_f32_le(buf, &mut c)?;
        s.center_of_mass_frac_x = read_f32_le(buf, &mut c)?;
        s.center_of_mass_frac_y = read_f32_le(buf, &mut c)?;
        s.center_of_mass_frac_z = read_f32_le(buf, &mut c)?;
        s.gravity = read_f32_le(buf, &mut c)?;
        s.tank_size = read_f32_le(buf, &mut c)?;
        s.fuel_consumption = read_f32_le(buf, &mut c)?;
        for w in &mut s.wheels {
            w.spring_stiffness = read_f32_le(buf, &mut c)?;
            w.spring_length = read_f32_le(buf, &mut c)?;
            w.damping_extend = read_f32_le(buf, &mut c)?;
            w.damping_compress = read_f32_le(buf, &mut c)?;
            w.tyre_id = read_i32_le(buf, &mut c)?;
            w.grip_max = read_f32_le(buf, &mut c)?;
            w.slip_angle = read_f32_le(buf, &mut c)?;
            w.skid_factor = read_f32_le(buf, &mut c)?;
            w.spin_speed = read_f32_le(buf, &mut c)?;
            w.grip_long_min = read_f32_le(buf, &mut c)?;
            w.grip_long_max = read_f32_le(buf, &mut c)?;
            w.grip_lat_min = read_f32_le(buf, &mut c)?;
            w.grip_lat_max = read_f32_le(buf, &mut c)?;
            w.rolling_friction = read_f32_le(buf, &mut c)?;
            w.flat_grip_max = read_f32_le(buf, &mut c)?;
            w.flat_slip_angle = read_f32_le(buf, &mut c)?;
            w.flat_skid_factor = read_f32_le(buf, &mut c)?;
            w.flat_spin_speed = read_f32_le(buf, &mut c)?;
            w.flat_grip_long_min = read_f32_le(buf, &mut c)?;
            w.flat_grip_long_max = read_f32_le(buf, &mut c)?;
            w.flat_grip_lat_min = read_f32_le(buf, &mut c)?;
            w.flat_grip_lat_max = read_f32_le(buf, &mut c)?;
            w.flat_rolling_friction = read_f32_le(buf, &mut c)?;
            w.steer_pct = read_f32_le(buf, &mut c)?;
            w.axle_drive = read_u8(buf, &mut c)?;
            w.axle_steered = read_u8(buf, &mut c)?;
            w.axle_handbrake = read_u8(buf, &mut c)?;
            w.brake_pct_left = read_f32_le(buf, &mut c)?;
            w.brake_pct_right = read_f32_le(buf, &mut c)?;
            w.skid_angle = read_f32_le(buf, &mut c)?;
            w.skid_snd_angle_min = read_f32_le(buf, &mut c)?;
            w.skid_snd_angle_max = read_f32_le(buf, &mut c)?;
        }
        s.inertia_y = read_f32_le(buf, &mut c)?;
        s.inertia_z = read_f32_le(buf, &mut c)?;
        s.inertia_x = read_f32_le(buf, &mut c)?;
        s.brake_force = read_f32_le(buf, &mut c)?;
        s.brake_ramp_time = read_f32_le(buf, &mut c)?;
        s.handbrake_force = read_f32_le(buf, &mut c)?;
        s.handbrake_ramp_time = read_f32_le(buf, &mut c)?;
        s.own_body_material = read_u8(buf, &mut c)? != 0;
        s.body_friction = read_f32_le(buf, &mut c)?;
        s.body_bounce = read_f32_le(buf, &mut c)?;
        s.traction_control_gear = read_i32_le(buf, &mut c)?;
        s.antilock = read_u8(buf, &mut c)? != 0;
        s.stability_control = read_u8(buf, &mut c)? != 0;
        s.fixed_steering = read_u8(buf, &mut c)? != 0;
        s.strip_speed = read_f32_le(buf, &mut c)?;
        s.has_roof = read_u8(buf, &mut c)? != 0;
        s.exhaust_particle = read_i32_le(buf, &mut c)?;
        s.max_speed = read_f32_le(buf, &mut c)?;
        s.exhaust_speed_min = read_f32_le(buf, &mut c)?;
        s.exhaust_speed_max = read_f32_le(buf, &mut c)?;
        s.unknown_607 = read_f32_le(buf, &mut c)?;
        s.unknown_60b = read_f32_le(buf, &mut c)?;
        s.unknown_60f = read_f32_le(buf, &mut c)?;
        s.unknown_613 = read_f32_le(buf, &mut c)?;
        s.own_bumps = read_u8(buf, &mut c)? != 0;
        s.bump_flat_max = read_f32_le(buf, &mut c)?;
        s.bump_flat_min = read_f32_le(buf, &mut c)?;
        s.bump_len_max = read_f32_le(buf, &mut c)?;
        s.bump_len_min = read_f32_le(buf, &mut c)?;
        s.bump_height_max = read_f32_le(buf, &mut c)?;
        s.motor_full_speed = read_f32_le(buf, &mut c)?;
        s.motor_min_speed = read_f32_le(buf, &mut c)?;
        s.motor_max_energy = read_f32_le(buf, &mut c)?;
        s.motor_absorb_pct = read_f32_le(buf, &mut c)?;
        s.motor_min_power_factor = read_f32_le(buf, &mut c)?;
        s.smoke_energy = read_f32_le(buf, &mut c)?;
        s.heavy_smoke_energy = read_f32_le(buf, &mut c)?;
        s.smoke_max_speed = read_f32_le(buf, &mut c)?;
        s.smoke_particle = read_i32_le(buf, &mut c)?;
        s.heavy_smoke_particle = read_i32_le(buf, &mut c)?;
        s.gearbox_full_speed = read_f32_le(buf, &mut c)?;
        s.gearbox_min_speed = read_f32_le(buf, &mut c)?;
        s.gearbox_max_energy = read_f32_le(buf, &mut c)?;
        s.gearbox_absorb_pct = read_f32_le(buf, &mut c)?;
        s.wheel_full_speed = read_f32_le(buf, &mut c)?;
        s.wheel_min_speed = read_f32_le(buf, &mut c)?;
        s.wheel_max_energy = read_f32_le(buf, &mut c)?;
        s.wheel_absorb_pct = read_f32_le(buf, &mut c)?;
        s.wheel_bend_angle_max = read_f32_le(buf, &mut c)?;
        s.wheel_bend_energy = read_f32_le(buf, &mut c)?;
        s.car_full_speed = read_f32_le(buf, &mut c)?;
        s.car_min_speed = read_f32_le(buf, &mut c)?;
        s.car_max_energy = read_f32_le(buf, &mut c)?;
        s.car_absorb_pct = read_f32_le(buf, &mut c)?;
        s.body_full_speed = read_f32_le(buf, &mut c)?;
        s.body_min_speed = read_f32_le(buf, &mut c)?;
        s.body_absorb_pct = read_f32_le(buf, &mut c)?;
        s.body_max_deform_x = read_f32_le(buf, &mut c)?;
        s.body_max_deform_y = read_f32_le(buf, &mut c)?;
        s.body_max_deform_z = read_f32_le(buf, &mut c)?;
        s.bumper_full_speed = read_f32_le(buf, &mut c)?;
        s.bumper_min_speed = read_f32_le(buf, &mut c)?;
        s.bumper_max_energy = read_f32_le(buf, &mut c)?;
        s.bumper_absorb_pct = read_f32_le(buf, &mut c)?;
        s.bumper_max_deform_x = read_f32_le(buf, &mut c)?;
        s.bumper_max_deform_y = read_f32_le(buf, &mut c)?;
        s.bumper_max_deform_z = read_f32_le(buf, &mut c)?;
        s.glass_full_speed = read_f32_le(buf, &mut c)?;
        s.glass_min_speed = read_f32_le(buf, &mut c)?;
        s.glass_max_energy = read_f32_le(buf, &mut c)?;
        s.glass_absorb_pct = read_f32_le(buf, &mut c)?;
        s.glass_max_deform_x = read_f32_le(buf, &mut c)?;
        s.glass_max_deform_y = read_f32_le(buf, &mut c)?;
        s.glass_max_deform_z = read_f32_le(buf, &mut c)?;
        s.glass_break_energy = read_f32_le(buf, &mut c)?;
        s.glass_texture = read_fixed16(buf, &mut c)?;
        s.glass_alpha_texture = read_fixed16(buf, &mut c)?;
        s.light_full_speed = read_f32_le(buf, &mut c)?;
        s.light_min_speed = read_f32_le(buf, &mut c)?;
        s.light_max_energy = read_f32_le(buf, &mut c)?;
        s.light_break_energy = read_f32_le(buf, &mut c)?;
        s.light_absorb_pct = read_f32_le(buf, &mut c)?;
        s.light_max_deform_x = read_f32_le(buf, &mut c)?;
        s.light_max_deform_y = read_f32_le(buf, &mut c)?;
        s.light_max_deform_z = read_f32_le(buf, &mut c)?;
        s.spz_full_speed = read_f32_le(buf, &mut c)?;
        s.spz_min_speed = read_f32_le(buf, &mut c)?;
        s.spz_max_energy = read_f32_le(buf, &mut c)?;
        s.spz_absorb_pct = read_f32_le(buf, &mut c)?;
        s.spz_max_deform_x = read_f32_le(buf, &mut c)?;
        s.spz_max_deform_y = read_f32_le(buf, &mut c)?;
        s.spz_max_deform_z = read_f32_le(buf, &mut c)?;
        s.mirror_full_speed = read_f32_le(buf, &mut c)?;
        s.mirror_min_speed = read_f32_le(buf, &mut c)?;
        s.mirror_max_energy = read_f32_le(buf, &mut c)?;
        s.mirror_absorb_pct = read_f32_le(buf, &mut c)?;
        s.mirror_max_deform_x = read_f32_le(buf, &mut c)?;
        s.mirror_max_deform_y = read_f32_le(buf, &mut c)?;
        s.mirror_max_deform_z = read_f32_le(buf, &mut c)?;
        s.wing_full_speed = read_f32_le(buf, &mut c)?;
        s.wing_min_speed = read_f32_le(buf, &mut c)?;
        s.wing_max_energy = read_f32_le(buf, &mut c)?;
        s.wing_absorb_pct = read_f32_le(buf, &mut c)?;
        s.wing_max_deform_x = read_f32_le(buf, &mut c)?;
        s.wing_max_deform_y = read_f32_le(buf, &mut c)?;
        s.wing_max_deform_z = read_f32_le(buf, &mut c)?;
        s.door_full_speed = read_f32_le(buf, &mut c)?;
        s.door_min_speed = read_f32_le(buf, &mut c)?;
        s.door_max_energy = read_f32_le(buf, &mut c)?;
        s.door_absorb_pct = read_f32_le(buf, &mut c)?;
        s.door_max_deform_x = read_f32_le(buf, &mut c)?;
        s.door_max_deform_y = read_f32_le(buf, &mut c)?;
        s.door_max_deform_z = read_f32_le(buf, &mut c)?;
        s.roof_full_speed = read_f32_le(buf, &mut c)?;
        s.roof_min_speed = read_f32_le(buf, &mut c)?;
        s.roof_max_energy = read_f32_le(buf, &mut c)?;
        s.roof_absorb_pct = read_f32_le(buf, &mut c)?;
        s.roof_max_deform_x = read_f32_le(buf, &mut c)?;
        s.roof_max_deform_y = read_f32_le(buf, &mut c)?;
        s.roof_max_deform_z = read_f32_le(buf, &mut c)?;
        s.skid_spin_speed = read_f32_le(buf, &mut c)?;
        s.skid_spin_range = read_f32_le(buf, &mut c)?;
        s.skid_volume_rate = read_f32_le(buf, &mut c)?;
        s.load_moment_min_pct = read_f32_le(buf, &mut c)?;
        s.load_moment_max_pct = read_f32_le(buf, &mut c)?;
        s.load_rise_rate = read_f32_le(buf, &mut c)?;
        s.load_fall_rate = read_f32_le(buf, &mut c)?;
        s.ai_car = read_u8(buf, &mut c)? != 0;
        for n in &mut s.engine_switch_names_a {
            *n = read_fixed16(buf, &mut c)?;
        }
        s.snd_a = read_snd(buf, &mut c)?;
        for n in &mut s.door_names_a {
            *n = read_fixed16(buf, &mut c)?;
        }
        for n in &mut s.engine_switch_names_b {
            *n = read_fixed16(buf, &mut c)?;
        }
        s.engine_ai_name_b = read_fixed16(buf, &mut c)?;
        s.engine_ai_pitch_min_b = read_f32_le(buf, &mut c)?;
        s.engine_ai_pitch_max_b = read_f32_le(buf, &mut c)?;
        s.engine_ai_rotations_full_pct_b = read_f32_le(buf, &mut c)?;
        s.engine_ai_volume_b = read_f32_le(buf, &mut c)?;
        s.snd_b = read_snd(buf, &mut c)?;
        for n in &mut s.door_names_b {
            *n = read_fixed16(buf, &mut c)?;
        }
        debug_assert_eq!(c, CAR_SAVE_SIZE);
        Some(s)
    }
}

// ============================================================================
// C_car supporting structs (wheels, seats, zones, visuals, shadows, FF, dropouts)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TyreEntry {
    pub id: i32,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WheelState {
    pub frame_id: u32,
    pub frame_on: bool,
    pub frame_updated: bool,
    pub frame_matrix: Mat4,
    pub world_pos: Vec3,
    pub radius: f32,
    pub width: f32,
    pub flags: u32,
    pub material: i32,
    pub spring_force: f32,
    pub grip_lat_max: f32,
    pub grip_long_max: f32,
    pub rolling_friction: f32,
    pub slip_sin: f32,
}

impl Default for WheelState {
    fn default() -> Self {
        Self {
            frame_id: 0,
            frame_on: true,
            frame_updated: false,
            frame_matrix: Mat4::identity(),
            world_pos: Vec3::ZERO,
            radius: 0.35,
            width: 0.2,
            flags: WHEELF_COLLISION,
            material: MAT_ASPHALT,
            spring_force: 2500.0,
            grip_lat_max: 1.0,
            grip_long_max: 1.0,
            rolling_friction: 0.02,
            slip_sin: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeformZoneState {
    pub frame_id: u32,
    pub frame_on: bool,
    pub frame_updated: bool,
    pub local_pos: Vec3,
    pub zone_type: u16,
    pub flags: u16,
    pub energy: f32,
    pub max_energy: f32,
}

impl Default for DeformZoneState {
    fn default() -> Self {
        Self {
            frame_id: 0,
            frame_on: true,
            frame_updated: false,
            local_pos: Vec3::ZERO,
            zone_type: DEFZONE_BUMPER,
            flags: 0,
            energy: 100.0,
            max_energy: 100.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VisualFrame {
    pub id: u32,
    pub visual_type: u32,
    pub shadow_mode: u32,
    pub transparency: f32,
}

impl Default for VisualFrame {
    fn default() -> Self {
        Self {
            id: 0,
            visual_type: I3D_VISUAL_OBJECT,
            shadow_mode: 1,
            transparency: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SeatState {
    pub occupied: bool,
    pub mass: f32,
    pub owner: Option<u32>,
    pub owner_type: i32,
    pub owner_energy: f32,
    pub damage: f32,
    pub using_action: i32,
    pub using_object_active: bool,
    pub using_object_2_active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropOutWheelPart {
    pub weight: f32,
    pub radius: f32,
    pub width: f32,
    pub velocity: Vec3,
    pub rolling_friction: f32,
    pub friction: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropOutBoxPart {
    pub weight: f32,
    pub velocity: Vec3,
    pub friction: f32,
    pub kind: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DropOutPayload {
    Wheel(DropOutWheelPart),
    Box(DropOutBoxPart),
}

#[derive(Debug, Clone, PartialEq)]
pub struct DropOutActor {
    pub id: u32,
    pub frame_id: u32,
    pub kind: i32,
    pub payload: DropOutPayload,
    pub hit_sound: Option<i32>,
    pub material: Option<i32>,
    pub added_to_cutscene: bool,
    pub cutscene_recording: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarDroppedPart {
    pub actor_id: u32,
    pub part: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CarDropouts {
    pub items: Vec<CarDroppedPart>,
    pub recording: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct DropOutEnv {
    pub next_actor_id: u32,
    pub temporary_actors: Vec<DropOutActor>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShadowFrame {
    pub id: u32,
    pub on: bool,
    pub pos: Vec3,
    pub dir: Vec3,
    pub up: Vec3,
    pub update_count: u32,
    pub sector_updates: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShadowRegistration {
    pub frame_id: u32,
    pub shadow_type: u32,
    pub shadow_flags: u32,
    pub shadow_frame_id: u32,
    pub texture_name: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShadowManager {
    pub registered: Vec<ShadowRegistration>,
    pub removed: Vec<(u32, u32)>,
}

impl ShadowManager {
    pub fn add_frame_for_shadow(
        &mut self,
        frame_id: u32,
        shadow_type: u32,
        shadow_flags: u32,
        shadow_frame_id: u32,
        texture_name: String,
    ) {
        self.registered.push(ShadowRegistration {
            frame_id,
            shadow_type,
            shadow_flags,
            shadow_frame_id,
            texture_name,
        });
    }

    pub fn del_frame_for_shadow(&mut self, frame_id: u32, shadow_type: u32) {
        self.registered
            .retain(|r| !(r.frame_id == frame_id && r.shadow_type == shadow_type));
        self.removed.push((frame_id, shadow_type));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FfCondition {
    pub offset: f32,
    pub pos_coeff: f32,
    pub neg_coeff: f32,
    pub pos_sat: f32,
    pub neg_sat: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FfEffect {
    pub playing: bool,
    pub is_wheel: bool,
    pub gain: f32,
    pub direction: f32,
    pub period: u32,
    pub cond: [FfCondition; 2],
}

impl Default for FfEffect {
    fn default() -> Self {
        Self {
            playing: false,
            is_wheel: false,
            gain: 0.0,
            direction: 0.0,
            period: 140_000,
            cond: [FfCondition::default(); 2],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ForceFeedbackState {
    pub enabled: bool,
    pub volume: f32,
    pub tire_grip: f32,
    pub collisions: f32,
    pub suspension: f32,
    pub revs: f32,
    pub ff_velocity: Vec3,
    pub ff_impact_force: f32,
    pub ff_tire_gain: f32,
    pub ff_steering_strength: f32,
    pub ff_steer_offset: f32,
    pub ff_tires_time: u32,
    pub ff_steering_time: u32,
    pub ff_road_time: u32,
    pub ff_engine_time: u32,
    pub tires: FfEffect,
    pub steering: FfEffect,
    pub impact: FfEffect,
    pub road: FfEffect,
    pub engine: FfEffect,
}

impl Default for ForceFeedbackState {
    fn default() -> Self {
        Self {
            enabled: false,
            volume: 1.0,
            tire_grip: 1.0,
            collisions: 1.0,
            suspension: 1.0,
            revs: 1.0,
            ff_velocity: Vec3::ZERO,
            ff_impact_force: 0.0,
            ff_tire_gain: 0.0,
            ff_steering_strength: 0.0,
            ff_steer_offset: 0.0,
            ff_tires_time: 5000,
            ff_steering_time: 5000,
            ff_road_time: 5000,
            ff_engine_time: 5000,
            tires: FfEffect::default(),
            steering: FfEffect::default(),
            impact: FfEffect::default(),
            road: FfEffect {
                period: 100_000,
                ..FfEffect::default()
            },
            engine: FfEffect {
                period: 140_000,
                ..FfEffect::default()
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrafficCarPeer {
    pub police_car: bool,
    pub mafia_driven: bool,
    pub pos: Vec3,
    pub dir: Vec3,
    pub give_way: bool,
    pub give_way_right: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeatHitEvent {
    pub seat_index: usize,
    pub owner_id: u32,
    pub hit_type: i32,
    pub damage: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CarUpdateEnv {
    pub camera_pos: Vec3,
    pub game_effects: bool,
    pub particles_enabled: bool,
    pub night_mission: bool,
    pub record_playing: bool,
    pub vehicle_update_result: i32,
    pub new_sector_name: Option<String>,
    pub shadow_ground_hit: Option<(Vec3, Vec3)>,
    pub rng_seed: u32,
    pub act_state_changed: bool,
    pub shadow_manager: ShadowManager,
    pub ff: ForceFeedbackState,
    pub seat_hits: Vec<SeatHitEvent>,
    pub traffic_cars: Vec<TrafficCarPeer>,
    pub explosion_triggered: bool,
}

impl Default for CarUpdateEnv {
    fn default() -> Self {
        Self {
            camera_pos: Vec3::ZERO,
            game_effects: true,
            particles_enabled: true,
            night_mission: false,
            record_playing: false,
            vehicle_update_result: 1,
            new_sector_name: None,
            shadow_ground_hit: None,
            rng_seed: 12345,
            act_state_changed: false,
            shadow_manager: ShadowManager::default(),
            ff: ForceFeedbackState::default(),
            seat_hits: Vec::new(),
            traffic_cars: Vec::new(),
            explosion_triggered: false,
        }
    }
}

impl CarUpdateEnv {
    fn next_rand(&mut self) -> u32 {
        self.rng_seed = self.rng_seed.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.rng_seed >> 16) & 0x7fff
    }
}

// ============================================================================
// C_car struct & ALL 19 assigned methods
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct Car {
    pub actor: Actor,
    pub init: CarInit,
    pub v_tyre: Vec<TyreEntry>,
    pub model_matrix: Mat4,
    pub inv_model_rot_matrix: Mat4,
    pub model_pos: Vec3,
    pub model_dir: Vec3,
    pub model_up: Vec3,
    pub model_right: Vec3,
    pub world_pos: Vec3,
    pub pivot_pos: Vec3,
    pub pivot_pos_2: Vec3,
    pub vehicle_size_2: Vec3,
    pub empty_center_of_mass: Vec3,
    pub ai_point_front: Vec3,
    pub ai_point_back: Vec3,
    pub ai_point_front_world: Vec3,
    pub ai_point_back_world: Vec3,
    pub tank_pos: Vec3,
    pub prev_pos: Vec3,
    pub velocity: Vec3,
    pub velocity_dir: Vec3,
    pub angular_velocity: Vec3,
    pub speed: f32,
    pub step_distance: f32,
    pub mass: f32,
    pub gravity: f32,
    pub rotations: f32,
    pub max_rotations: f32,
    pub steer: f32,
    pub steer_max: f32,
    pub steer_max_slow: f32,
    pub gear: i32,
    pub brake: f32,
    pub power: f32,
    pub engine_on: bool,
    pub has_driver: bool,
    pub analog_steer: bool,
    pub siren: bool,
    pub horn: bool,
    pub horn_snd_b: bool,
    pub sounds_enabled: bool,
    pub sounds_on: bool,
    pub main_lights: bool,
    pub projectors: u32,
    pub detail_flags: u32,
    pub wheel_coll_flags2: u32,
    pub body_coll_flags2: u32,
    pub cut_time: f32,
    pub max_cut_time: f32,
    pub model_rendered: bool,
    pub model_sector_name: String,
    pub motor_energy: f32,
    pub gearbox_energy: f32,
    pub tank_fuel: f32,
    pub tank_hits_left: i32,
    pub tank_hit_count: i32,
    pub car_energy_params: Vec3,
    pub car_absorb_pct: f32,
    pub car_energy: f32,
    pub car_energy_taken: bool,
    pub maslovka_handled: bool,
    pub seats_damage: f32,
    pub parking_time: i32,
    pub in_tunnel: bool,
    pub driver_power_coeff: f32,
    pub slope_power_coeff: f32,
    pub power_boost: f32,
    pub first_gear_accel: f32,
    pub quiet_timer: u32,
    pub explosion_time: i32,
    pub explosion_delay: i32,
    pub explosion_pending: bool,
    pub enter_protected: bool,
    pub enter_protect: u32,
    pub seat_objects: u32,
    pub axis: i32,
    pub unbreakable: u32,
    pub no_projector_lights: bool,
    pub hidden_by_camera: bool,
    pub driven_by_player: bool,
    pub traffic_car: bool,
    pub driver_killed: bool,
    pub main_lights_manual: bool,
    pub reset_at_rest: bool,
    pub replaced_by_wreck: bool,
    pub give_way: bool,
    pub give_way_right: bool,
    pub collided: bool,
    pub collision_timer: u32,
    pub cache_flags: i32,
    pub on_road: bool,
    pub shadow_on: bool,
    pub shadow_frame: Option<ShadowFrame>,
    pub model_name: String,
    pub record_state: u32,
    pub record_broken_wheels: u32,
    pub wheels_collision_dt: f32,
    pub wheels_collision_gravity: Vec3,
    pub wheels: Vec<WheelState>,
    pub deform_zones: Vec<DeformZoneState>,
    pub visual_frames: Vec<VisualFrame>,
    pub v_seats: Vec<SeatState>,
    pub dropouts: CarDropouts,
}

impl Default for Car {
    fn default() -> Self {
        let actor = Actor {
            actor_type: ACTOR_CAR,
            frame: Some(ActorFrame {
                id: 1,
                name: String::from("car"),
                frame_type: FRAME_MODEL,
                parent_type: Some(FRAME_SECTOR),
                on: true,
                ..ActorFrame::default()
            }),
            ..Actor::default()
        };
        Self {
            actor,
            init: CarInit::default(),
            v_tyre: Vec::new(),
            model_matrix: Mat4::identity(),
            inv_model_rot_matrix: Mat4::identity(),
            model_pos: Vec3::ZERO,
            model_dir: Vec3::new(0.0, 0.0, 1.0),
            model_up: Vec3::new(0.0, 1.0, 0.0),
            model_right: Vec3::new(1.0, 0.0, 0.0),
            world_pos: Vec3::ZERO,
            pivot_pos: Vec3::ZERO,
            pivot_pos_2: Vec3::new(1.0, 0.5, 2.0),
            vehicle_size_2: Vec3::new(2.0, 1.5, 4.0),
            empty_center_of_mass: Vec3::ZERO,
            ai_point_front: Vec3::new(0.0, 0.0, 2.0),
            ai_point_back: Vec3::new(0.0, 0.0, -2.0),
            ai_point_front_world: Vec3::new(0.0, 0.0, 2.0),
            ai_point_back_world: Vec3::new(0.0, 0.0, -2.0),
            tank_pos: Vec3::new(0.0, 0.4, -1.8),
            prev_pos: Vec3::ZERO,
            velocity: Vec3::ZERO,
            velocity_dir: Vec3::new(0.0, 0.0, 1.0),
            angular_velocity: Vec3::ZERO,
            speed: 0.0,
            step_distance: 0.0,
            mass: 1200.0,
            gravity: 9.81,
            rotations: 800.0,
            max_rotations: 5000.0,
            steer: 0.0,
            steer_max: 0.6,
            steer_max_slow: 0.6,
            gear: 0,
            brake: 0.0,
            power: 0.0,
            engine_on: false,
            has_driver: false,
            analog_steer: false,
            siren: false,
            horn: false,
            horn_snd_b: false,
            sounds_enabled: false,
            sounds_on: true,
            main_lights: false,
            projectors: 0,
            detail_flags: VEHDETAIL_ALL,
            wheel_coll_flags2: 0,
            body_coll_flags2: 0,
            cut_time: 0.028,
            max_cut_time: 1000.0,
            model_rendered: false,
            model_sector_name: String::from("primary"),
            motor_energy: 100.0,
            gearbox_energy: 100.0,
            tank_fuel: 100.0,
            tank_hits_left: 5,
            tank_hit_count: 5,
            car_energy_params: Vec3::new(27.7, 3.0, 100.0),
            car_absorb_pct: 10.0,
            car_energy: 100.0,
            car_energy_taken: false,
            maslovka_handled: false,
            seats_damage: 0.0,
            parking_time: 0,
            in_tunnel: false,
            driver_power_coeff: 1.0,
            slope_power_coeff: 1.0,
            power_boost: 1.0,
            first_gear_accel: 4.0,
            quiet_timer: 0,
            explosion_time: 0,
            explosion_delay: 0,
            explosion_pending: false,
            enter_protected: false,
            enter_protect: u32::MAX,
            seat_objects: 0,
            axis: 0,
            unbreakable: 0,
            no_projector_lights: false,
            hidden_by_camera: false,
            driven_by_player: false,
            traffic_car: false,
            driver_killed: false,
            main_lights_manual: false,
            reset_at_rest: false,
            replaced_by_wreck: false,
            give_way: false,
            give_way_right: false,
            collided: false,
            collision_timer: 1000,
            cache_flags: 0,
            on_road: false,
            shadow_on: false,
            shadow_frame: None,
            model_name: String::from("BOLTACE"),
            record_state: 0,
            record_broken_wheels: 0,
            wheels_collision_dt: 0.0,
            wheels_collision_gravity: Vec3::new(0.0, -1.0, 0.0),
            wheels: Vec::new(),
            deform_zones: Vec::new(),
            visual_frames: Vec::new(),
            v_seats: Vec::new(),
            dropouts: CarDropouts::default(),
        }
    }
}

impl Car {
    pub fn get_init(&self) -> CarInit {
        self.init.clone()
    }

    pub fn init_car(&mut self, init: &CarInit, _flags: u32) {
        self.init = init.clone();
        if init.mass.is_finite() && init.mass > 0.0 {
            self.mass = init.mass;
        }
        if init.gravity.is_finite() && init.gravity > 0.0 {
            self.gravity = init.gravity;
        }
        if init.max_rotations.is_finite() && init.max_rotations > 0.0 {
            self.max_rotations = init.max_rotations;
        }
        if init.steer_max_slow.is_finite() && init.steer_max_slow > 0.0 {
            self.steer_max_slow = init.steer_max_slow;
            self.steer_max = init.steer_max_slow;
        }
        self.motor_energy = init.motor_max_energy;
        self.gearbox_energy = init.gearbox_max_energy;
    }

    pub fn update_important_variables(&mut self) {
        self.speed = self.velocity.magnitude();
        self.velocity_dir = self.velocity;
        if self.speed > MRG_ZERO {
            self.velocity_dir.normalize();
        }
    }

    pub fn get_ai_pos(&mut self, front: bool) -> Vec3 {
        if front {
            self.ai_point_front_world = self.ai_point_front.mul_matrix(&self.model_matrix);
            self.ai_point_front_world
        } else {
            self.ai_point_back_world = self.ai_point_back.mul_matrix(&self.model_matrix);
            self.ai_point_back_world
        }
    }

    pub fn is_car_usable(&self, flags: u32) -> bool {
        if (flags & CARUSABLE_ORDER) != 0 {
            if self.motor_energy <= 0.0
                || self.gearbox_energy <= 0.0
                || self.tank_fuel <= 0.0
                || self.actor.dead
                || self.driver_killed
            {
                return false;
            }
            for w in self.wheels.iter().rev() {
                if (w.flags & WHEELF_DROPPED_OUT) != 0 {
                    return false;
                }
            }
        }
        if (flags & CARUSABLE_WHEELS) != 0 && self.speed < 1.0 {
            let count = self
                .wheels
                .iter()
                .filter(|w| (w.flags & WHEELF_COLLISION) != 0)
                .count();
            if count < 3 {
                return false;
            }
        }
        if (flags & CARUSABLE_SIDES) != 0 {
            let mut odd = false;
            let mut even = false;
            for (i, w) in self.wheels.iter().enumerate() {
                if (w.flags & WHEELF_COLLISION) != 0 && (w.flags & WHEELF_DROPPED_OUT) == 0 {
                    if i % 2 != 0 {
                        odd = true;
                    } else {
                        even = true;
                    }
                }
            }
            if !odd || !even {
                return false;
            }
        }
        true
    }

    /// Packs a position relative to vehicle bounds into `bits` bits (`C_Vehicle::CodePos`).
    pub fn code_pos(&self, bits: u32, pos: Vec3) -> u32 {
        let bits = bits.clamp(3, 30);
        let p = pos.add(self.pivot_pos_2);
        let n = bits / 3;
        let nz = n + (bits % 3);
        let mask_n = ((1u32 << n) - 1) as f32;
        let mask_nz = ((1u32 << nz) - 1) as f32;
        let sx = if self.vehicle_size_2.x.abs() > MRG_ZERO {
            self.vehicle_size_2.x
        } else {
            1.0
        };
        let sy = if self.vehicle_size_2.y.abs() > MRG_ZERO {
            self.vehicle_size_2.y
        } else {
            1.0
        };
        let sz = if self.vehicle_size_2.z.abs() > MRG_ZERO {
            self.vehicle_size_2.z
        } else {
            1.0
        };
        let x = sanitize_f32(p.x / sx * mask_n).clamp(0.0, mask_n) as u32;
        let y = sanitize_f32(p.y / sy * mask_n).clamp(0.0, mask_n) as u32;
        let z = sanitize_f32(p.z / sz * mask_nz).clamp(0.0, mask_nz) as u32;
        (((x << n) | y) << nz) | z
    }

    pub fn code_zone_pos(&self, bits: u32, index: usize) -> u32 {
        let Some(zone) = self.deform_zones.get(index) else {
            return 0;
        };
        self.code_pos(bits, zone.local_pos)
    }

    pub fn read_save_struct(&mut self, save: &StCars, tyre_indices: bool) -> CarInit {
        let mut init = CarInit {
            mass: save.mass,
            engine_power: save.engine_power,
            power_pct: save.power_pct,
            power_rotations: save.power_rotations,
            max_rotations: save.max_rotations,
            min_rotations: save.min_rotations,
            moment_peak: save.moment_peak,
            moment_at_idle: save.moment_at_idle,
            moment_at_max: save.moment_at_max,
            peak_start_rotations: save.peak_start_rotations,
            peak_end_rotations: save.peak_end_rotations,
            engine_braking: save.engine_braking,
            engine_inertia: save.engine_inertia,
            clutch_moment: save.clutch_moment,
            clutch_disengage_time: save.clutch_disengage_time,
            clutch_engage_time: save.clutch_engage_time,
            clutch_slip_rotations: save.clutch_slip_rotations,
            clutch_bite_rotations: save.clutch_bite_rotations,
            clutch_full_rotations: save.clutch_full_rotations,
            num_gears: save.num_gears,
            drag_coef: save.drag_coef,
            drag_area: save.drag_area,
            downforce_front_coef: save.downforce_front_coef,
            downforce_front_area: save.downforce_front_area,
            downforce_rear_coef: save.downforce_rear_coef,
            downforce_rear_area: save.downforce_rear_area,
            steer_max_slow: save.steer_max_slow,
            steer_max_fast: save.steer_max_fast,
            steer_diff_max: save.steer_diff_max,
            steer_speed_slow: save.steer_speed_slow,
            steer_speed_fast: save.steer_speed_fast,
            steer_back_speed_slow: save.steer_back_speed_slow,
            steer_back_speed_fast: save.steer_back_speed_fast,
            center_of_mass_frac_x: save.center_of_mass_frac_x,
            center_of_mass_frac_y: save.center_of_mass_frac_y,
            center_of_mass_frac_z: save.center_of_mass_frac_z,
            gravity: save.gravity,
            fuel_consumption: save.fuel_consumption,
            tank_size: save.tank_size,
            inertia_y: save.inertia_y,
            inertia_z: save.inertia_z,
            inertia_x: save.inertia_x,
            brake_force: save.brake_force,
            brake_ramp_time: save.brake_ramp_time,
            handbrake_force: save.handbrake_force,
            handbrake_ramp_time: save.handbrake_ramp_time,
            own_body_material: save.own_body_material,
            body_friction: save.body_friction,
            body_bounce: save.body_bounce,
            traction_control_gear: save.traction_control_gear,
            antilock: save.antilock,
            stability_control: save.stability_control,
            fixed_steering: save.fixed_steering,
            strip_speed: save.strip_speed,
            has_roof: save.has_roof,
            exhaust_particle: save.exhaust_particle,
            max_speed: save.max_speed,
            exhaust_speed_min: save.exhaust_speed_min,
            exhaust_speed_max: save.exhaust_speed_max,
            unknown_610: save.unknown_607,
            unknown_614: save.unknown_60b,
            unknown_618: save.unknown_60f,
            unknown_61c: save.unknown_613,
            own_bumps: save.own_bumps,
            bump_flat_max: save.bump_flat_max,
            bump_flat_min: save.bump_flat_min,
            bump_len_max: save.bump_len_max,
            bump_len_min: save.bump_len_min,
            bump_height_max: save.bump_height_max,
            motor_full_speed: save.motor_full_speed,
            motor_min_speed: save.motor_min_speed,
            motor_max_energy: save.motor_max_energy,
            motor_absorb_pct: save.motor_absorb_pct,
            motor_min_power_factor: save.motor_min_power_factor,
            smoke_energy: save.smoke_energy,
            heavy_smoke_energy: save.heavy_smoke_energy,
            smoke_max_speed: save.smoke_max_speed,
            smoke_particle: save.smoke_particle,
            heavy_smoke_particle: save.heavy_smoke_particle,
            gearbox_full_speed: save.gearbox_full_speed,
            gearbox_min_speed: save.gearbox_min_speed,
            gearbox_max_energy: save.gearbox_max_energy,
            gearbox_absorb_pct: save.gearbox_absorb_pct,
            wheel_full_speed: save.wheel_full_speed,
            wheel_min_speed: save.wheel_min_speed,
            wheel_max_energy: save.wheel_max_energy,
            wheel_absorb_pct: save.wheel_absorb_pct,
            wheel_bend_angle_max: save.wheel_bend_angle_max,
            wheel_bend_energy: save.wheel_bend_energy,
            body_full_speed: save.body_full_speed,
            body_min_speed: save.body_min_speed,
            body_absorb_pct: save.body_absorb_pct,
            body_max_deform_x: save.body_max_deform_x,
            body_max_deform_y: save.body_max_deform_y,
            body_max_deform_z: save.body_max_deform_z,
            bumper_full_speed: save.bumper_full_speed,
            bumper_min_speed: save.bumper_min_speed,
            bumper_max_energy: save.bumper_max_energy,
            bumper_absorb_pct: save.bumper_absorb_pct,
            bumper_max_deform_x: save.bumper_max_deform_x,
            bumper_max_deform_y: save.bumper_max_deform_y,
            bumper_max_deform_z: save.bumper_max_deform_z,
            glass_full_speed: save.glass_full_speed,
            glass_min_speed: save.glass_min_speed,
            glass_max_energy: save.glass_max_energy,
            glass_absorb_pct: save.glass_absorb_pct,
            glass_max_deform_x: save.glass_max_deform_x,
            glass_max_deform_y: save.glass_max_deform_y,
            glass_max_deform_z: save.glass_max_deform_z,
            glass_break_energy: save.glass_break_energy,
            light_full_speed: save.light_full_speed,
            light_min_speed: save.light_min_speed,
            light_max_energy: save.light_max_energy,
            light_break_energy: save.light_break_energy,
            light_absorb_pct: save.light_absorb_pct,
            light_max_deform_x: save.light_max_deform_x,
            light_max_deform_y: save.light_max_deform_y,
            light_max_deform_z: save.light_max_deform_z,
            spz_full_speed: save.spz_full_speed,
            spz_min_speed: save.spz_min_speed,
            spz_max_energy: save.spz_max_energy,
            spz_absorb_pct: save.spz_absorb_pct,
            spz_max_deform_x: save.spz_max_deform_x,
            spz_max_deform_y: save.spz_max_deform_y,
            spz_max_deform_z: save.spz_max_deform_z,
            mirror_full_speed: save.mirror_full_speed,
            mirror_min_speed: save.mirror_min_speed,
            mirror_max_energy: save.mirror_max_energy,
            mirror_absorb_pct: save.mirror_absorb_pct,
            mirror_max_deform_x: save.mirror_max_deform_x,
            mirror_max_deform_y: save.mirror_max_deform_y,
            mirror_max_deform_z: save.mirror_max_deform_z,
            wing_full_speed: save.wing_full_speed,
            wing_min_speed: save.wing_min_speed,
            wing_max_energy: save.wing_max_energy,
            wing_absorb_pct: save.wing_absorb_pct,
            wing_max_deform_x: save.wing_max_deform_x,
            wing_max_deform_y: save.wing_max_deform_y,
            wing_max_deform_z: save.wing_max_deform_z,
            door_full_speed: save.door_full_speed,
            door_min_speed: save.door_min_speed,
            door_max_energy: save.door_max_energy,
            door_absorb_pct: save.door_absorb_pct,
            door_max_deform_x: save.door_max_deform_x,
            door_max_deform_y: save.door_max_deform_y,
            door_max_deform_z: save.door_max_deform_z,
            roof_full_speed: save.roof_full_speed,
            roof_min_speed: save.roof_min_speed,
            roof_max_energy: save.roof_max_energy,
            roof_absorb_pct: save.roof_absorb_pct,
            roof_max_deform_x: save.roof_max_deform_x,
            roof_max_deform_y: save.roof_max_deform_y,
            roof_max_deform_z: save.roof_max_deform_z,
            skid_spin_speed: save.skid_spin_speed,
            skid_spin_range: save.skid_spin_range,
            skid_volume_rate: save.skid_volume_rate,
            load_moment_min_pct: save.load_moment_min_pct,
            load_moment_max_pct: save.load_moment_max_pct,
            load_rise_rate: save.load_rise_rate,
            load_fall_rate: save.load_fall_rate,
            idle_rotations_max_pct_a: save.snd_a.idle_rotations_max_pct,
            idle_volume_a: save.snd_a.idle_volume,
            environment_pitch_min_a: save.snd_a.environment_pitch_min,
            environment_pitch_max_a: save.snd_a.environment_pitch_max,
            environment_speed_min_pct_a: save.snd_a.environment_speed_min_pct,
            environment_speed_full_pct_a: save.snd_a.environment_speed_full_pct,
            environment_volume_a: save.snd_a.environment_volume,
            engine_ai_pitch_min_b: save.engine_ai_pitch_min_b,
            engine_ai_pitch_max_b: save.engine_ai_pitch_max_b,
            engine_ai_rotations_full_pct_b: save.engine_ai_rotations_full_pct_b,
            engine_ai_volume_b: save.engine_ai_volume_b,
            idle_rotations_max_pct_b: save.snd_b.idle_rotations_max_pct,
            idle_volume_b: save.snd_b.idle_volume,
            environment_pitch_min_b: save.snd_b.environment_pitch_min,
            environment_pitch_max_b: save.snd_b.environment_pitch_max,
            environment_speed_min_pct_b: save.snd_b.environment_speed_min_pct,
            environment_speed_full_pct_b: save.snd_b.environment_speed_full_pct,
            environment_volume_b: save.snd_b.environment_volume,
            ..CarInit::default()
        };

        for i in (0..11).rev() {
            init.gear_ratios[i] = save.gears[i].gear_ratio;
            init.upshift_rotations_pct[i] = save.gears[i].upshift_rotations_pct;
            init.downshift_rotations_pct[i] = save.gears[i].downshift_rotations_pct;
        }
        for i in (0..10).rev() {
            let w = &save.wheels[i];
            init.spring_stiffness[i] = w.spring_stiffness;
            init.spring_length[i] = w.spring_length;
            init.damping_extend[i] = w.damping_extend;
            init.damping_compress[i] = w.damping_compress;
            if tyre_indices {
                if w.tyre_id >= 0 && (w.tyre_id as usize) < self.v_tyre.len() {
                    init.tyre_id[i] = self.v_tyre[w.tyre_id as usize].id;
                } else {
                    init.tyre_id[i] = 0;
                }
            } else {
                init.tyre_id[i] = w.tyre_id;
            }
            init.grip_max[i] = w.grip_max;
            init.slip_angle[i] = w.slip_angle;
            init.skid_factor[i] = w.skid_factor;
            init.spin_speed[i] = w.spin_speed;
            init.grip_long_min[i] = w.grip_long_min;
            init.grip_long_max[i] = w.grip_long_max;
            init.grip_lat_min[i] = w.grip_lat_min;
            init.grip_lat_max[i] = w.grip_lat_max;
            init.rolling_friction[i] = w.rolling_friction;
            init.flat_grip_max[i] = w.flat_grip_max;
            init.flat_slip_angle[i] = w.flat_slip_angle;
            init.flat_skid_factor[i] = w.flat_skid_factor;
            init.flat_spin_speed[i] = w.flat_spin_speed;
            init.flat_grip_long_min[i] = w.flat_grip_long_min;
            init.flat_grip_long_max[i] = w.flat_grip_long_max;
            init.flat_grip_lat_min[i] = w.flat_grip_lat_min;
            init.flat_grip_lat_max[i] = w.flat_grip_lat_max;
            init.flat_rolling_friction[i] = w.flat_rolling_friction;
            init.steer_pct[i] = w.steer_pct;
            init.axle_drive[i] = w.axle_drive;
            init.axle_steered[i] = w.axle_steered;
            init.axle_handbrake[i] = w.axle_handbrake;
            init.brake_pct_left[i] = w.brake_pct_left;
            init.brake_pct_right[i] = w.brake_pct_right;
            init.skid_angle[i] = w.skid_angle;
            init.skid_snd_angle_min[i] = w.skid_snd_angle_min;
            init.skid_snd_angle_max[i] = w.skid_snd_angle_max;
        }
        init.glass_texture.copy_cstr_from(&save.glass_texture);
        init.glass_alpha_texture
            .copy_cstr_from(&save.glass_alpha_texture);
        for i in 0..3 {
            init.engine_switch_names_a[i].copy_cstr_from(&save.engine_switch_names_a[i]);
            init.engine_switch_names_b[i].copy_cstr_from(&save.engine_switch_names_b[i]);
        }
        init.idle_name_a.copy_cstr_from(&save.snd_a.idle_name);
        init.environment_name_a
            .copy_cstr_from(&save.snd_a.environment_name);
        init.engine_ai_name_b.copy_cstr_from(&save.engine_ai_name_b);
        init.idle_name_b.copy_cstr_from(&save.snd_b.idle_name);
        init.environment_name_b
            .copy_cstr_from(&save.snd_b.environment_name);
        for i in 0..10 {
            init.sound_names_a[i].copy_cstr_from(&save.snd_a.sound_names[i]);
            init.sound_names_b[i].copy_cstr_from(&save.snd_b.sound_names[i]);
        }
        for i in (0..5).rev() {
            init.curve_names_a[0][i].copy_cstr_from(&save.snd_a.set0[i].slot.name);
            init.curves_a[0].curves.pitch_min[i] = save.snd_a.set0[i].slot.pitch_min;
            init.curves_a[0].curves.pitch_max[i] = save.snd_a.set0[i].slot.pitch_max;
            init.curves_a[0].curves.rev_a_min[i] = save.snd_a.set0[i].slot.rev_a_min;
            init.curves_a[0].curves.rev_a_max[i] = save.snd_a.set0[i].slot.rev_a_max;
            init.curves_a[0].curves.rev_b_min[i] = save.snd_a.set0[i].slot.rev_b_min;
            init.curves_a[0].curves.rev_b_max[i] = save.snd_a.set0[i].slot.rev_b_max;
            init.curves_a[0].curves.vol_min[i] = save.snd_a.set0[i].slot.vol_min;
            init.curves_a[0].curves.vol_max[i] = save.snd_a.set0[i].slot.vol_max;
            init.curves_a[0].flag[i] = save.snd_a.set0[i].flag;

            init.curve_names_a[1][i].copy_cstr_from(&save.snd_a.set1[i].slot.name);
            init.curves_a[1].curves.pitch_min[i] = save.snd_a.set1[i].slot.pitch_min;
            init.curves_a[1].curves.pitch_max[i] = save.snd_a.set1[i].slot.pitch_max;
            init.curves_a[1].curves.rev_a_min[i] = save.snd_a.set1[i].slot.rev_a_min;
            init.curves_a[1].curves.rev_a_max[i] = save.snd_a.set1[i].slot.rev_a_max;
            init.curves_a[1].curves.rev_b_min[i] = save.snd_a.set1[i].slot.rev_b_min;
            init.curves_a[1].curves.rev_b_max[i] = save.snd_a.set1[i].slot.rev_b_max;
            init.curves_a[1].curves.vol_min[i] = save.snd_a.set1[i].slot.vol_min;
            init.curves_a[1].curves.vol_max[i] = save.snd_a.set1[i].slot.vol_max;
            init.curves_a[1].flag[i] = save.snd_a.set1[i].flag;

            init.curve_names_a[2][i].copy_cstr_from(&save.snd_a.set2[i].name);
            init.curves_a2.pitch_min[i] = save.snd_a.set2[i].pitch_min;
            init.curves_a2.pitch_max[i] = save.snd_a.set2[i].pitch_max;
            init.curves_a2.rev_a_min[i] = save.snd_a.set2[i].rev_a_min;
            init.curves_a2.rev_a_max[i] = save.snd_a.set2[i].rev_a_max;
            init.curves_a2.rev_b_min[i] = save.snd_a.set2[i].rev_b_min;
            init.curves_a2.rev_b_max[i] = save.snd_a.set2[i].rev_b_max;
            init.curves_a2.vol_min[i] = save.snd_a.set2[i].vol_min;
            init.curves_a2.vol_max[i] = save.snd_a.set2[i].vol_max;

            init.curve_names_b[0][i].copy_cstr_from(&save.snd_b.set0[i].slot.name);
            init.curves_b[0].curves.pitch_min[i] = save.snd_b.set0[i].slot.pitch_min;
            init.curves_b[0].curves.pitch_max[i] = save.snd_b.set0[i].slot.pitch_max;
            init.curves_b[0].curves.rev_a_min[i] = save.snd_b.set0[i].slot.rev_a_min;
            init.curves_b[0].curves.rev_a_max[i] = save.snd_b.set0[i].slot.rev_a_max;
            init.curves_b[0].curves.rev_b_min[i] = save.snd_b.set0[i].slot.rev_b_min;
            init.curves_b[0].curves.rev_b_max[i] = save.snd_b.set0[i].slot.rev_b_max;
            init.curves_b[0].curves.vol_min[i] = save.snd_b.set0[i].slot.vol_min;
            init.curves_b[0].curves.vol_max[i] = save.snd_b.set0[i].slot.vol_max;
            init.curves_b[0].flag[i] = save.snd_b.set0[i].flag;

            init.curve_names_b[1][i].copy_cstr_from(&save.snd_b.set1[i].slot.name);
            init.curves_b[1].curves.pitch_min[i] = save.snd_b.set1[i].slot.pitch_min;
            init.curves_b[1].curves.pitch_max[i] = save.snd_b.set1[i].slot.pitch_max;
            init.curves_b[1].curves.rev_a_min[i] = save.snd_b.set1[i].slot.rev_a_min;
            init.curves_b[1].curves.rev_a_max[i] = save.snd_b.set1[i].slot.rev_a_max;
            init.curves_b[1].curves.rev_b_min[i] = save.snd_b.set1[i].slot.rev_b_min;
            init.curves_b[1].curves.rev_b_max[i] = save.snd_b.set1[i].slot.rev_b_max;
            init.curves_b[1].curves.vol_min[i] = save.snd_b.set1[i].slot.vol_min;
            init.curves_b[1].curves.vol_max[i] = save.snd_b.set1[i].slot.vol_max;
            init.curves_b[1].flag[i] = save.snd_b.set1[i].flag;

            init.curve_names_b[2][i].copy_cstr_from(&save.snd_b.set2[i].name);
            init.curves_b2.pitch_min[i] = save.snd_b.set2[i].pitch_min;
            init.curves_b2.pitch_max[i] = save.snd_b.set2[i].pitch_max;
            init.curves_b2.rev_a_min[i] = save.snd_b.set2[i].rev_a_min;
            init.curves_b2.rev_a_max[i] = save.snd_b.set2[i].rev_a_max;
            init.curves_b2.rev_b_min[i] = save.snd_b.set2[i].rev_b_min;
            init.curves_b2.rev_b_max[i] = save.snd_b.set2[i].rev_b_max;
            init.curves_b2.vol_min[i] = save.snd_b.set2[i].vol_min;
            init.curves_b2.vol_max[i] = save.snd_b.set2[i].vol_max;
        }
        for i in (0..4).rev() {
            init.crash_1_names_a[i].copy_cstr_from(&save.snd_a.recs[i].crash_1_names);
            init.crash_2_names_a[i].copy_cstr_from(&save.snd_a.recs[i].crash_2_names);
            init.crash_speeds_a[i] = save.snd_a.recs[i].crash_speeds;
            init.crash_airborne_a[i] = save.snd_a.recs[i].crash_airborne;

            init.crash_1_names_b[i].copy_cstr_from(&save.snd_b.recs[i].crash_1_names);
            init.crash_2_names_b[i].copy_cstr_from(&save.snd_b.recs[i].crash_2_names);
            init.crash_speeds_b[i] = save.snd_b.recs[i].crash_speeds;
            init.crash_airborne_b[i] = save.snd_b.recs[i].crash_airborne;
        }
        for i in 0..2 {
            init.door_names_a[i].copy_cstr_from(&save.door_names_a[i]);
            init.door_names_b[i].copy_cstr_from(&save.door_names_b[i]);
        }
        self.car_energy_params.z = save.car_max_energy;
        self.car_energy_params.x = save.car_full_speed * self.mass / 3.6;
        self.car_energy_params.y = save.car_min_speed * self.mass / 3.6;
        self.car_absorb_pct = save.car_absorb_pct;
        init
    }

    // ---- 19 Assigned C_car Methods ----

    /// Port of `C_car::SetDriver` (GAME `0x0041df20`, `game/vehicles/C_car.cpp:748`).
    pub fn set_driver(&mut self, driver: bool) {
        self.has_driver = driver;
    }

    /// Port of `C_car::DuplicateFrom` (GAME `0x0041df30`, `game/vehicles/C_car.cpp:755`).
    pub fn duplicate_from(&mut self, src: &Car) {
        if src.actor.actor_type == ACTOR_CAR {
            self.actor.duplicate_from(&src.actor);
            let init = src.get_init();
            self.init_car(&init, 0);
        }
    }

    /// Port of `C_car::SaveData` (GAME `0x0041df80`, `game/vehicles/C_car.cpp:769`).
    pub fn save_data(&self, chunk: &mut Vec<u8>) -> bool {
        let save = self.write_save_struct(&self.init, false);
        let raw = save.to_bytes();
        let Ok(compressed) = ram_compress(&raw) else {
            return false;
        };
        let version: i32 = 1;
        let size = compressed.len() as u32;
        chunk.extend_from_slice(&version.to_le_bytes());
        chunk.extend_from_slice(&size.to_le_bytes());
        chunk.extend_from_slice(&compressed);
        true
    }

    /// Port of `C_car::LoadData` (GAME `0x0041e070`, `game/vehicles/C_car.cpp:790`).
    pub fn load_data(&mut self, chunk: &[u8], cursor: &mut usize) -> bool {
        let mut pos = *cursor;
        let Some(version) = read_i32_le(chunk, &mut pos) else {
            return false;
        };
        if version != 1 {
            return false;
        }
        let Some(size) = read_u32_le(chunk, &mut pos) else {
            return false;
        };
        let size_usize = size as usize;
        if size_usize > MAX_CAR_COMPRESSED_SIZE {
            return false;
        }
        let Some(end) = pos.checked_add(size_usize) else {
            return false;
        };
        let Some(compressed) = chunk.get(pos..end) else {
            return false;
        };
        let Ok(decompressed) = ram_decompress(compressed, MAX_CAR_DECOMPRESSED_SIZE) else {
            return false;
        };
        let Some(save) = StCars::from_bytes(&decompressed) else {
            return false;
        };
        // Stage and apply atomically
        let car_init = self.read_save_struct(&save, false);
        self.init_car(&car_init, 0);
        *cursor = end;
        true
    }

    /// Port of `C_car::SetTrafficCar` (GAME `0x0041e9b0`, `game/vehicles/C_car.cpp:908`).
    pub fn set_traffic_car(&mut self, on: bool) {
        self.traffic_car = on;
    }

    /// Port of `C_car::Update` (GAME `0x0041fac0`, `game/vehicles/C_car.cpp:1330`).
    pub fn update(&mut self, mut time: u32, env: &mut CarUpdateEnv) {
        // Section 1: standstill check, LOD detail flags, collision flags, audio & shadow
        if self.reset_at_rest
            && !self.v_seats.is_empty()
            && sanitize_f32(self.v_seats[0].mass) <= 0.0
        {
            self.speed = 0.0;
            self.velocity = Vec3::ZERO;
            self.angular_velocity = Vec3::ZERO;
        }
        if time > CAR_MAX_STEP {
            time = CAR_MAX_STEP;
        }
        self.detail_flags &= !(VEHDETAIL_AXLES
            | VEHDETAIL_STEERING_WHEEL
            | VEHDETAIL_ROTATION_WHEELS
            | VEHDETAIL_DOWNFORCE
            | VEHDETAIL_SLAIF
            | VEHDETAIL_LIGHTS
            | VEHDETAIL_PROJECTORS
            | VEHDETAIL_PARTICLES
            | VEHDETAIL_WHEEL_RAYS
            | VEHDETAIL_PROJECTOR_LIGHTS
            | VEHDETAIL_DAMAGE
            | VEHDETAIL_DEFORM);

        let dist = self.actor.pos.sub(env.camera_pos).square();
        self.detail_flags |= VEHDETAIL_DOWNFORCE | VEHDETAIL_DAMAGE | VEHDETAIL_DEFORM;
        if dist < 600.0 {
            self.detail_flags |= VEHDETAIL_ROTATION_WHEELS;
        }
        if dist < 2500.0 {
            self.detail_flags |= VEHDETAIL_AXLES;
        }
        if dist < 100.0 {
            self.detail_flags |= VEHDETAIL_STEERING_WHEEL;
        }
        if dist < 6400.0 {
            self.detail_flags |= VEHDETAIL_SLAIF;
        }
        if dist < 10000.0 {
            self.detail_flags |= VEHDETAIL_PARTICLES | VEHDETAIL_PROJECTORS;
            if !self.v_seats.is_empty() && self.driven_by_player && !self.no_projector_lights {
                self.detail_flags |= VEHDETAIL_PROJECTOR_LIGHTS;
            }
        }
        if dist < 22500.0 {
            self.detail_flags |= VEHDETAIL_LIGHTS;
        }
        if self.actor.rendered && dist < 400.0 {
            self.detail_flags |= VEHDETAIL_WHEEL_RAYS;
        }
        if self.collision_timer < 1000 || self.give_way {
            self.detail_flags |= VEHDETAIL_BODY_COLLS_EACH_STEP;
        }
        self.collision_timer = self.collision_timer.saturating_add(time);
        if !self.v_seats.is_empty() && self.driven_by_player {
            self.detail_flags |= VEHDETAIL_PLAYER;
        }
        self.detail_flags |= self.axis as u32;
        self.detail_flags &= !self.unbreakable;

        if !self.v_seats.is_empty() && self.v_seats[0].owner.is_some() && self.driven_by_player {
            self.wheel_coll_flags2 = 0;
            self.body_coll_flags2 = 0;
            self.cut_time = 0.028;
        } else {
            self.wheel_coll_flags2 = COLF2_PLAYER_ONLY;
            self.body_coll_flags2 = COLF2_PLAYER_ONLY;
            self.cut_time = 0.042;
        }
        if self.cut_time > self.max_cut_time {
            self.cut_time = self.max_cut_time;
        }

        let range = if self.siren { 12100.0 } else { 3600.0 };
        let frame_on = self.actor.frame.as_ref().is_some_and(|f| f.on);
        self.sounds_enabled = dist < range && self.sounds_on && (frame_on || self.hidden_by_camera);

        if !env.game_effects {
            self.detail_flags &= !VEHDETAIL_SLAIF;
        }
        if !env.particles_enabled {
            self.detail_flags &= !VEHDETAIL_PARTICLES;
        }
        let in_cutscene = (self.actor.act_flags & (ACTF_CUTSCENE_PLAYED | ACTF_CUTSCENE_PLAY)) != 0;
        if in_cutscene {
            // Exact original assignment (`C_car.cpp:1404`)
            self.detail_flags = !VEHDETAIL_PROJECTOR_LIGHTS;
        }
        self.shadow_car_on(frame_on && !self.actor.dead, &mut env.shadow_manager);
        self.model_rendered = self.actor.rendered;

        // Section 2: seats' using objects
        if !self.v_seats.is_empty() {
            if sanitize_f32(self.speed) <= 0.3
                && !self.enter_protected
                && self.is_car_usable(CARUSABLE_WHEELS)
            {
                let seat_count = self.v_seats.len();
                for i in (0..seat_count).rev() {
                    if !self.v_seats[i].occupied || i >= 32 {
                        continue;
                    }
                    let mask = 1u32 << i;
                    if (self.seat_objects & mask) == 0 && (self.enter_protect & mask) != 0 {
                        if sanitize_f32(self.v_seats[i].mass) <= 0.0 {
                            self.v_seats[i].using_action = if i < 2 {
                                USING_ACTION_GET_IN_FRONT
                            } else {
                                USING_ACTION_GET_IN_BACK
                            };
                        } else {
                            self.v_seats[i].using_action = USING_ACTION_HIJACK_CAR;
                        }
                        self.v_seats[i].using_object_active = true;
                        self.seat_objects |= mask;
                        if i < 2 && seat_count > 1 && self.v_seats[1].occupied {
                            let both_empty = sanitize_f32(self.v_seats[0].mass) <= 0.0
                                && sanitize_f32(self.v_seats[1].mass) <= 0.0;
                            self.v_seats[1].using_object_2_active = both_empty;
                        }
                    } else if (self.seat_objects & mask) != 0 && (self.enter_protect & mask) == 0 {
                        self.v_seats[i].using_object_active = false;
                        self.seat_objects &= !mask;
                        if i == 1 {
                            self.v_seats[1].using_object_2_active = false;
                        }
                    }
                }
            } else {
                for i in (0..self.v_seats.len()).rev() {
                    if i >= 32 {
                        continue;
                    }
                    let mask = 1u32 << i;
                    if (self.seat_objects & mask) != 0 {
                        self.v_seats[i].using_object_active = false;
                        if i == 1 {
                            self.v_seats[1].using_object_2_active = false;
                        }
                        self.seat_objects &= !mask;
                    }
                }
            }
        }
        self.give_way = false;

        // Section 3: PC force feedback
        if env.ff.enabled
            && !self.v_seats.is_empty()
            && self.v_seats[0].owner.is_some()
            && self.driven_by_player
        {
            self.update_force_feedback(time, &mut env.ff);
        }

        // Section 4: record replay, explosion timer, slope power, lights, tunnel, fuel, seat damage
        if !self.actor.net_direct && in_cutscene {
            self.update_from_record(time);
        }
        self.cache_flags = 0;
        if self.actor.net_direct {
            self.update_important_variables();
        }
        if !self.explosion_pending && self.motor_energy < 0.0001 && !self.actor.dead {
            self.explosion_pending = true;
            self.explosion_delay = (env.next_rand() % 6000) as i32 + 10000;
        }
        if !self.actor.dead && self.explosion_pending && !env.record_playing {
            self.explosion_time = self.explosion_time.saturating_add(time as i32);
            if self.explosion_time > self.explosion_delay {
                env.explosion_triggered = true;
                self.motor_energy = 0.0;
                self.actor.dead = true;
                self.engine_on = false;
                self.explosion_pending = false;
            }
        }

        self.slope_power_coeff = 0.0;
        if self.model_dir.y > 0.17
            && self.first_gear_accel > MRG_ZERO
            && self.first_gear_accel < 3.4
        {
            let y = self.model_dir.y.min(0.29);
            self.slope_power_coeff =
                ((y - 0.17) / 0.12) * (3.4 / self.first_gear_accel - 1.0) + 1.0;
        }
        if self.driver_power_coeff > self.slope_power_coeff {
            self.slope_power_coeff = self.driver_power_coeff;
        }
        self.power_boost = self.slope_power_coeff;

        let prev_sector = self.model_sector_name.clone();
        if !in_cutscene && !self.main_lights_manual && !self.in_tunnel {
            if self.engine_on && (frame_on || self.hidden_by_camera) {
                self.main_lights = env.night_mission;
            } else {
                self.main_lights = false;
            }
        }
        if !self.engine_on {
            self.brake = 0.0;
            self.power = 0.0;
        }

        if let Some(new_sector) = env.new_sector_name.as_ref() {
            self.model_sector_name = new_sector.clone();
        }
        let result = env.vehicle_update_result;
        if !in_cutscene {
            if prev_sector != self.model_sector_name {
                if self.model_sector_name == "sector tunelmnh" {
                    if self.engine_on {
                        self.in_tunnel = true;
                    }
                } else {
                    if !env.night_mission {
                        self.projectors = 0;
                    }
                    self.in_tunnel = false;
                    self.main_lights_manual = false;
                }
            }
            if self.in_tunnel && !self.main_lights_manual && (frame_on || self.hidden_by_camera) {
                self.main_lights = true;
                self.projectors = VLIGHT_PROJECTORS;
            }
        }

        if self.tank_hits_left < self.tank_hit_count && self.tank_fuel > 2.0 {
            let leaks = (self.tank_hit_count - self.tank_hits_left) as f32;
            self.tank_fuel -= leaks * (time as f32) * 0.0005;
        }

        self.car_energy_taken = false;
        self.maslovka_handled = false;
        self.seats_damage = 0.0;
        for i in (0..self.v_seats.len()).rev() {
            if self.v_seats[i].damage > 0.0 {
                if let Some(owner_id) = self.v_seats[i].owner {
                    env.seat_hits.push(SeatHitEvent {
                        seat_index: i,
                        owner_id,
                        hit_type: HIT_IN_CAR,
                        damage: self.v_seats[i].damage,
                    });
                    self.seats_damage += self.v_seats[i].damage;
                }
                self.v_seats[i].damage = 0.0;
            }
        }

        if !in_cutscene && !self.explosion_pending {
            if result == 2 {
                self.actor
                    .set_act_state(ACTSTATE_INACTIVE, &mut env.act_state_changed);
            } else if result == 0 && !self.traffic_car {
                self.actor
                    .set_act_state(ACTSTATE_NONE, &mut env.act_state_changed);
            }
        }

        // Section 5: shadow frame under car
        if let Some(sf) = self.shadow_frame.as_mut() {
            if !sf.on && !self.reset_at_rest {
                sf.pos = Vec3::new(0.0, -1000.0, 0.0);
                sf.update_count = sf.update_count.saturating_add(1);
            } else if let Some((hit_pos, normal)) = env.shadow_ground_hit {
                let mut u = normal.cross(self.model_dir.cross(normal));
                u.normalize();
                let offset_u = u.scale(self.pivot_pos.z + self.empty_center_of_mass.z);
                sf.pos = hit_pos.sub(offset_u).add(normal.scale(0.05));
                sf.dir = u;
                sf.up = normal;
                sf.sector_updates = sf.sector_updates.saturating_add(1);
                sf.update_count = sf.update_count.saturating_add(2);
            } else {
                sf.pos = Vec3::new(0.0, -1000.0, 0.0);
                sf.update_count = sf.update_count.saturating_add(1);
            }
        }

        if !self.actor.net_direct {
            self.actor.dir = self.model_dir;
            self.actor.pos = self.model_pos;
        }

        // Section 6: lethal wheel surface materials & reset_at_rest cleanup
        if !self.v_seats.is_empty()
            && self.v_seats[0].owner.is_some()
            && !self.actor.net_direct
            && !self.wheels.is_empty()
        {
            let lethal = self
                .wheels
                .iter()
                .rev()
                .any(|w| w.material == MAT_DEATH || w.material == MAT_WATER_DEATH);
            if lethal {
                for (j, seat) in self.v_seats.iter().enumerate().rev() {
                    if let Some(owner_id) = seat.owner {
                        if seat.owner_type == ACTOR_PLAYER || seat.owner_type == ACTOR_ENTITY {
                            env.seat_hits.push(SeatHitEvent {
                                seat_index: j,
                                owner_id,
                                hit_type: HIT_IN_CAR,
                                damage: seat.owner_energy + 1.0,
                            });
                        }
                    }
                }
            }
        }
        if self.reset_at_rest {
            if !self.v_seats.is_empty() && sanitize_f32(self.v_seats[0].mass) <= 0.0 {
                if !in_cutscene {
                    self.actor
                        .set_act_state(ACTSTATE_INACTIVE, &mut env.act_state_changed);
                }
                self.speed = 0.0;
            }
            self.reset_at_rest = false;
        }

        // Section 7: traffic cars give-way broadcast
        if !self.traffic_car {
            self.quiet_timer = self.quiet_timer.saturating_add(time);
            if self.horn || self.siren {
                self.quiet_timer = 0;
            }
            if self.quiet_timer < 3000
                && (!self.driven_by_player || self.speed > 18.0)
                && self.horn_snd_b
            {
                let range = (self.speed / 28.0).min(1.0) * 2500.0;
                for peer in env.traffic_cars.iter_mut().rev() {
                    if !peer.police_car && !peer.mafia_driven {
                        let d = peer.pos.sub(self.model_pos);
                        if d.square() < range && d.angle_to(self.velocity) < 0.5 {
                            let mut behind = d.dot(self.model_right) >= 0.0;
                            if peer.dir.dot(self.actor.dir) < 0.0 {
                                behind = !behind;
                            }
                            peer.give_way = true;
                            peer.give_way_right = behind;
                        }
                    }
                }
            }
        }

        self.prev_pos = self.actor.pos;
        if self.replaced_by_wreck {
            self.actor
                .set_act_state(ACTSTATE_NONE, &mut env.act_state_changed);
        }
        self.collided = false;
    }

    fn update_force_feedback(&self, time: u32, ff: &mut ForceFeedbackState) {
        if !self.analog_steer {
            ff.tires.playing = false;
            ff.steering.playing = false;
            ff.impact.playing = false;
            ff.road.playing = false;
            ff.engine.playing = false;
            return;
        }
        ff.ff_road_time = ff.ff_road_time.saturating_add(time);
        ff.ff_engine_time = ff.ff_engine_time.saturating_add(time);
        ff.ff_steering_time = ff.ff_steering_time.saturating_add(time);
        ff.ff_tires_time = ff.ff_tires_time.saturating_add(time);

        // Impact
        let accel = self.velocity.sub(ff.ff_velocity);
        ff.ff_velocity = self.velocity;
        let strength = (accel.magnitude() * 0.2).min(1.0);
        if strength > 0.4 {
            if !ff.impact.playing {
                ff.ff_impact_force = 0.0;
            }
            let scaled = ff.collisions * ff.volume * strength;
            if scaled - ff.ff_impact_force > 0.1 {
                ff.impact.gain = scaled;
                if !ff.impact.is_wheel {
                    let local = accel.rotate_by_matrix(&self.inv_model_rot_matrix);
                    let mut angle =
                        angle_to_2(Vec2::new(local.x, local.z), Vec2::new(0.0, 1.0)) + PI;
                    if angle > TAU {
                        angle -= TAU;
                    }
                    if (ff.impact.direction - angle).abs() > 0.5 {
                        ff.impact.direction = angle;
                    }
                } else if (ff.impact.direction - PI * 0.5).abs() > 0.1 {
                    ff.impact.direction = PI * 0.5;
                }
                ff.ff_impact_force = scaled;
                ff.impact.playing = true;
            }
        }

        // Wheel load & surface roughness
        let mut surface = 0.0f32;
        let mut load = 0.0f32;
        for w in self.wheels.iter().rev() {
            load += w.grip_lat_max * w.spring_force;
            match w.material {
                MAT_PAVING | MAT_GRAVEL => surface += 0.3,
                MAT_GRASS => surface += 0.7,
                MAT_SAND => surface += 0.4,
                MAT_RAILS => surface += 0.2,
                MAT_SOIL | MAT_WOOD_0 | MAT_WOOD_30 | MAT_WOOD_70 => surface += 1.0,
                MAT_DIRTY_ALLEY => surface += 0.15,
                _ => {}
            }
        }
        let roughness = if self.wheels.is_empty() {
            0.0
        } else {
            surface / (self.wheels.len() as f32)
        };
        if load < 0.0 {
            load = 0.0;
        }
        let weight_denom = self.mass * self.gravity * 1.1;
        load = if weight_denom.abs() > MRG_ZERO {
            (load / weight_denom).min(1.0)
        } else {
            0.0
        };

        // Tires
        if ff.ff_tires_time > 230 {
            ff.ff_tires_time = 0;
            let grip = ((1.0 - self.speed / 6.0).max(0.034)) * (ff.tire_grip * ff.volume * load);
            if (ff.ff_tire_gain - grip).abs() > 0.05 || (grip == 0.0 && ff.ff_tire_gain > 0.0) {
                ff.ff_tire_gain = grip;
                ff.tires.cond[0] = FfCondition {
                    offset: 0.0,
                    pos_coeff: grip,
                    neg_coeff: grip,
                    pos_sat: 1.0,
                    neg_sat: 1.0,
                };
                ff.tires.cond[1] = FfCondition {
                    offset: 0.0,
                    pos_coeff: 0.0,
                    neg_coeff: 0.0,
                    pos_sat: 1.0,
                    neg_sat: 1.0,
                };
            }
            ff.tires.playing = true;
        }

        // Steering
        let mut steer_angle = self.model_dir.angle_to(self.velocity);
        if self.actor.dir.dot(self.velocity) < 0.0 {
            steer_angle = PI - steer_angle;
        }
        if ff.ff_steering_time > 80 {
            ff.ff_steering_time = 0;
            let f = (self.speed * 0.5).min(1.0);
            let force = (ff.tire_grip * ff.volume * load) * f;
            let mut offset = if self.steer_max.abs() > MRG_ZERO {
                (steer_angle / self.steer_max).min(1.0)
            } else {
                0.0
            };
            if self.model_right.dot(self.velocity) < 0.0 {
                offset = -offset;
            }
            if (ff.ff_steering_strength - force).abs() > 0.05
                || (force == 0.0 && ff.ff_steering_strength > 0.0)
                || (ff.ff_steer_offset - offset).abs() > 0.05
            {
                if force > 0.1 || ff.ff_steering_strength > 0.1 {
                    ff.steering.cond[0] = FfCondition {
                        offset,
                        pos_coeff: force,
                        neg_coeff: force,
                        pos_sat: 1.0,
                        neg_sat: 1.0,
                    };
                    ff.steering.cond[1] = FfCondition {
                        offset: 0.0,
                        pos_coeff: force,
                        neg_coeff: force,
                        pos_sat: 1.0,
                        neg_sat: 1.0,
                    };
                }
                ff.ff_steering_strength = force;
                ff.ff_steer_offset = offset;
            }
            ff.steering.playing = true;
        }

        // Engine
        if self.engine_on {
            if ff.ff_engine_time > 120 {
                ff.ff_engine_time = 0;
                let gain = ff.revs * ff.volume * 0.4;
                if (ff.engine.gain - gain).abs() > 0.04 || (gain == 0.0 && ff.engine.gain > 0.0) {
                    ff.engine.gain = gain;
                }
                let rev_ratio = if self.max_rotations.abs() > MRG_ZERO {
                    (self.rotations / self.max_rotations).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let period = (140_000.0 - rev_ratio * 120_000.0).max(0.0);
                if ((ff.engine.period as f32) - period).abs() > 10_000.0 {
                    ff.engine.period = period as u32;
                }
                ff.engine.playing = true;
            }
        } else {
            ff.engine.playing = false;
        }

        // Road
        if ff.ff_road_time > 300 {
            ff.ff_road_time = 0;
            let bump = ((self.speed - 3.0) / 21.0).clamp(0.0, 1.0);
            let period = (200_000.0 - bump * 140_000.0).max(0.0);
            if ((ff.road.period as f32) - period).abs() > 20_000.0 {
                ff.road.period = period as u32;
            }
            let gain = (ff.suspension * ff.volume * load) * roughness * bump;
            if (ff.road.gain - gain).abs() > 0.05 || (gain == 0.0 && ff.road.gain > 0.0) {
                ff.road.gain = gain;
            }
            ff.road.playing = true;
        }
    }

    /// Port of `C_car::UpdateFromRecord` (GAME `0x00421b00`, `game/vehicles/C_car.cpp:1835`).
    pub fn update_from_record(&mut self, time: u32) {
        let dt = (time as f32) * 0.001;
        if (self.actor.act_flags & (ACTF_CUTSCENE_PLAYED | ACTF_CUTSCENE_PLAY)) == 0 && dt > 0.0 {
            self.velocity = self.actor.pos.sub(self.prev_pos).scale(1.0 / dt);
        }
        self.step_distance = self.velocity.magnitude() * dt;
        self.update_important_variables();

        self.rotations = ((self.record_state & 0xffff) as f32) / 65535.0 * self.max_rotations;
        self.engine_on = self.rotations >= 1.0;

        self.record_state >>= CAR_REC_STEER_SHIFT;
        let steer_byte = (self.record_state & 0xff) as i8;
        self.steer = (steer_byte as f32) / 127.0 * self.steer_max_slow;

        self.record_state >>= CAR_REC_GEAR_SHIFT - CAR_REC_STEER_SHIFT;
        self.gear = ((self.record_state & 0xff) as i32) - 1;

        let bits = (self.record_broken_wheels & 0xff) as u8;
        let count = self.wheels.len().min(CAR_REC_MAX_WHEELS);
        for i in (0..count).rev() {
            if (bits & (1u8 << i)) != 0 {
                self.wheels[i].flags |= WHEELF_RECORDED_SKID | WHEELF_SKIDDING;
            } else {
                self.wheels[i].flags &= !(WHEELF_RECORDED_SKID | WHEELF_SKIDDING);
            }
            self.wheels[i].slip_sin = 0.0;
        }
        self.wheels_collision_dt = dt;
        self.wheels_collision_gravity = self.model_up.neg();
    }

    /// Port of `C_car::ChcesMeSejmout` (GAME `0x004230e0`, `game/vehicles/C_car.cpp:2184`).
    /// Returns `true` when this car would hit `pos` (original returns `this` vs `NULL`).
    pub fn chces_me_sejmout(&mut self, pos: Vec3, range: f32) -> bool {
        let range = sanitize_f32(range);
        if range <= 0.0 {
            if (self.cache_flags & CARCACHE_ON_ROAD) == 0 {
                self.on_road = true;
                self.cache_flags |= CARCACHE_ON_ROAD;
                for wheel in self.wheels.iter().rev() {
                    if (wheel.flags & WHEELF_COLLISION) != 0
                        && (wheel.flags & WHEELF_DROPPED_OUT) == 0
                        && wheel.material != MAT_ASPHALT
                        && wheel.material != MAT_RAILS
                    {
                        self.on_road = false;
                        break;
                    }
                }
            }
            if self.on_road {
                return false;
            }
        }
        let mut d1 = pos.sub(self.get_ai_pos(true));
        let d2 = pos.sub(self.get_ai_pos(false));
        if d1.square() > d2.square() {
            d1 = d2;
        }
        if d1.y.abs() > 4.0 {
            return false;
        }
        let limit = if range > 0.0 { range } else { self.speed * 1.8 };
        let dist = d1.magnitude();
        if !dist.is_finite() || dist > limit {
            return false;
        }
        let angle = if self.speed > 1.0 {
            d1.angle_to(self.velocity)
        } else {
            d1.angle_to(self.model_dir)
        };
        if angle > 1.6 {
            return false;
        }
        (angle.sin() * dist) < 2.0
    }

    /// Port of `C_car::SetShadowsToMe` (GAME `0x00423340`, `game/vehicles/C_car.cpp:2240`).
    pub fn set_shadows_to_me(&mut self, _on: bool) {
        for frame in self.visual_frames.iter_mut().rev() {
            frame.shadow_mode = SHADOW_MODE_0;
        }
    }

    /// Port of `C_car::SetTransparency` (GAME `0x004233e0`, `game/vehicles/C_car.cpp:2252`).
    pub fn set_transparency(&mut self, alpha: f32) {
        let alpha = sanitize_f32(alpha);
        for vf in self.visual_frames.iter_mut().rev() {
            let hidden_zone = self
                .deform_zones
                .iter()
                .rev()
                .any(|z| z.frame_id == vf.id && (z.flags & DEFZONEF_HIDDEN) != 0);
            if hidden_zone {
                continue;
            }
            let dropped_wheel = self
                .wheels
                .iter()
                .rev()
                .any(|w| w.frame_id == vf.id && (w.flags & WHEELF_DROPPED_OUT) != 0);
            if dropped_wheel {
                continue;
            }
            if vf.visual_type == I3D_VISUAL_OBJECT || vf.visual_type == I3D_VISUAL_SINGLEMESH {
                vf.transparency = alpha;
            }
        }
    }

    /// Port of `C_car::DetectWheel` (GAME `0x00424730`, `game/vehicles/C_car.cpp:2525`).
    pub fn detect_wheel(&self, wheel: usize, pos: Vec3, local: bool) -> i32 {
        let Some(w) = self.wheels.get(wheel) else {
            return 0;
        };
        let dist = if local {
            let inv = w.frame_matrix.inverse().unwrap_or_else(Mat4::identity);
            let mut v = pos.mul_matrix(&inv);
            v.x = 0.0;
            v.magnitude()
        } else {
            w.world_pos.sub(pos).magnitude()
        };
        if dist > w.radius * 0.7 {
            return 1;
        }
        if dist < w.radius * 0.4 {
            return 2;
        }
        0
    }

    /// Port of `C_car::Prepare_DropOut_Wheel` (GAME `0x00426dd0`, `game/vehicles/C_car.cpp:3138`).
    pub fn prepare_drop_out_wheel(
        &mut self,
        wheel: usize,
        v: Vec3,
        impulse: Option<Vec3>,
        env: &mut DropOutEnv,
    ) -> bool {
        let Some(w) = self.wheels.get(wheel) else {
            return false;
        };
        let weight = 10.0f32;
        let velocity = match impulse {
            Some(p) => v.add(p.scale(1.0 / weight)),
            None => v,
        };
        let part = DropOutWheelPart {
            weight,
            radius: w.radius,
            width: w.width,
            velocity,
            rolling_friction: w.rolling_friction,
            friction: w.grip_long_max,
        };
        let frame_id = w.frame_id;
        if Self::drop_out(
            self,
            frame_id,
            DropOutPayload::Wheel(part),
            DROPOUT_WHEEL,
            wheel,
            env,
        ) {
            if let Some(w_mut) = self.wheels.get_mut(wheel) {
                w_mut.flags |= WHEELF_DROPPED_OUT;
                w_mut.frame_on = false;
                w_mut.frame_updated = true;
            }
            return true;
        }
        false
    }

    /// Port of `C_car::Prepare_DropOut` (GAME `0x00426ec0`, `game/vehicles/C_car.cpp:3163`).
    pub fn prepare_drop_out(
        &mut self,
        zone_index: usize,
        v: Vec3,
        impulse: Option<Vec3>,
        env: &mut DropOutEnv,
    ) -> bool {
        let Some(zone) = self.deform_zones.get(zone_index) else {
            return false;
        };
        let (weight, kind) = match zone.zone_type {
            DEFZONE_BUMPER => (10.0, DROPOUT_BUMPER),
            DEFZONE_LIGHT => (4.0, DROPOUT_LIGHT),
            DEFZONE_SPZ => (2.0, DROPOUT_SPZ),
            DEFZONE_MIRROR => (2.0, DROPOUT_MIRROR),
            DEFZONE_WING => (7.0, DROPOUT_WING),
            DEFZONE_DOOR => (20.0, DROPOUT_DOOR),
            _ => return true,
        };
        let velocity = match impulse {
            Some(p) => v.add(p.scale(1.0 / weight)),
            None => v,
        };
        let box_part = DropOutBoxPart {
            weight,
            velocity,
            friction: 0.5,
            kind,
        };
        let frame_id = zone.frame_id;
        if Self::drop_out(
            self,
            frame_id,
            DropOutPayload::Box(box_part),
            kind,
            zone_index,
            env,
        ) {
            if let Some(z_mut) = self.deform_zones.get_mut(zone_index) {
                z_mut.flags |= DEFZONEF_HIDDEN;
                z_mut.frame_on = false;
                z_mut.frame_updated = true;
            }
            return true;
        }
        false
    }

    /// Port of `C_car::Drop_Out` (GAME `0x00427010`, `game/vehicles/C_car.cpp:3217`).
    pub fn drop_out(
        car: &mut Car,
        frame_id: u32,
        payload: DropOutPayload,
        kind: i32,
        index: usize,
        env: &mut DropOutEnv,
    ) -> bool {
        env.next_actor_id = env.next_actor_id.saturating_add(1);
        let drop_id = env.next_actor_id;

        let (hit_sound, material) = match (kind, payload) {
            (DROPOUT_WHEEL, _) => (None, None),
            (_, DropOutPayload::Box(b)) => {
                let snd = if b.weight < DROPOUT_LIGHT_WEIGHT {
                    DROPOUT_SOUND_LIGHT
                } else {
                    DROPOUT_SOUND_HEAVY
                };
                (Some(snd), Some(MAT_SHEET_METAL))
            }
            _ => (Some(DROPOUT_SOUND_HEAVY), Some(MAT_SHEET_METAL)),
        };

        let mut drop = DropOutActor {
            id: drop_id,
            frame_id,
            kind,
            payload,
            hit_sound,
            material,
            added_to_cutscene: false,
            cutscene_recording: false,
        };

        if car.dropouts.recording {
            drop.added_to_cutscene = true;
            drop.cutscene_recording = true;
            let number = if kind != DROPOUT_WHEEL {
                car.code_zone_pos(0x18, index)
            } else {
                index as u32
            };
            let part = ((kind as u32) & 0xff) | (number << CAR_PART_INDEX_SHIFT);
            car.dropouts.items.push(CarDroppedPart {
                actor_id: drop_id,
                part,
            });
        }

        env.temporary_actors.push(drop);
        true
    }

    /// Port of `C_car::WriteSaveStruct` (GAME `0x004272f0`, `game/vehicles/C_car.cpp:3255`).
    pub fn write_save_struct(&self, init: &CarInit, tyre_indices: bool) -> StCars {
        let mut save = StCars {
            ai_car: (self.detail_flags & VEHDETAIL_PLAYER) == 0,
            mass: init.mass,
            engine_power: init.engine_power,
            power_pct: init.power_pct,
            power_rotations: init.power_rotations,
            max_rotations: init.max_rotations,
            min_rotations: init.min_rotations,
            moment_peak: init.moment_peak,
            moment_at_idle: init.moment_at_idle,
            moment_at_max: init.moment_at_max,
            peak_start_rotations: init.peak_start_rotations,
            peak_end_rotations: init.peak_end_rotations,
            engine_braking: init.engine_braking,
            engine_inertia: init.engine_inertia,
            clutch_moment: init.clutch_moment,
            clutch_disengage_time: init.clutch_disengage_time,
            clutch_engage_time: init.clutch_engage_time,
            clutch_slip_rotations: init.clutch_slip_rotations,
            clutch_bite_rotations: init.clutch_bite_rotations,
            clutch_full_rotations: init.clutch_full_rotations,
            num_gears: init.num_gears,
            drag_coef: init.drag_coef,
            drag_area: init.drag_area,
            downforce_front_coef: init.downforce_front_coef,
            downforce_front_area: init.downforce_front_area,
            downforce_rear_coef: init.downforce_rear_coef,
            downforce_rear_area: init.downforce_rear_area,
            steer_max_slow: init.steer_max_slow,
            steer_max_fast: init.steer_max_fast,
            steer_diff_max: init.steer_diff_max,
            steer_speed_slow: init.steer_speed_slow,
            steer_back_speed_slow: init.steer_back_speed_slow,
            steer_speed_fast: init.steer_speed_fast,
            steer_back_speed_fast: init.steer_back_speed_fast,
            center_of_mass_frac_x: init.center_of_mass_frac_x,
            center_of_mass_frac_y: init.center_of_mass_frac_y,
            center_of_mass_frac_z: init.center_of_mass_frac_z,
            gravity: init.gravity,
            fuel_consumption: init.fuel_consumption,
            tank_size: init.tank_size,
            inertia_y: init.inertia_y,
            inertia_z: init.inertia_z,
            inertia_x: init.inertia_x,
            brake_force: init.brake_force,
            brake_ramp_time: init.brake_ramp_time,
            handbrake_force: init.handbrake_force,
            handbrake_ramp_time: init.handbrake_ramp_time,
            own_body_material: init.own_body_material,
            body_friction: init.body_friction,
            body_bounce: init.body_bounce,
            traction_control_gear: init.traction_control_gear,
            antilock: init.antilock,
            stability_control: init.stability_control,
            fixed_steering: init.fixed_steering,
            strip_speed: init.strip_speed,
            has_roof: init.has_roof,
            exhaust_particle: init.exhaust_particle,
            max_speed: init.max_speed,
            exhaust_speed_min: init.exhaust_speed_min,
            exhaust_speed_max: init.exhaust_speed_max,
            unknown_607: init.unknown_610,
            unknown_60b: init.unknown_614,
            unknown_60f: init.unknown_618,
            unknown_613: init.unknown_61c,
            own_bumps: init.own_bumps,
            bump_flat_max: init.bump_flat_max,
            bump_flat_min: init.bump_flat_min,
            bump_len_max: init.bump_len_max,
            bump_len_min: init.bump_len_min,
            bump_height_max: init.bump_height_max,
            motor_full_speed: init.motor_full_speed,
            motor_min_speed: init.motor_min_speed,
            motor_max_energy: init.motor_max_energy,
            motor_absorb_pct: init.motor_absorb_pct,
            motor_min_power_factor: init.motor_min_power_factor,
            smoke_energy: init.smoke_energy,
            heavy_smoke_energy: init.heavy_smoke_energy,
            smoke_max_speed: init.smoke_max_speed,
            smoke_particle: init.smoke_particle,
            heavy_smoke_particle: init.heavy_smoke_particle,
            gearbox_full_speed: init.gearbox_full_speed,
            gearbox_min_speed: init.gearbox_min_speed,
            gearbox_max_energy: init.gearbox_max_energy,
            gearbox_absorb_pct: init.gearbox_absorb_pct,
            wheel_full_speed: init.wheel_full_speed,
            wheel_min_speed: init.wheel_min_speed,
            wheel_max_energy: init.wheel_max_energy,
            wheel_absorb_pct: init.wheel_absorb_pct,
            wheel_bend_angle_max: init.wheel_bend_angle_max,
            wheel_bend_energy: init.wheel_bend_energy,
            body_full_speed: init.body_full_speed,
            body_min_speed: init.body_min_speed,
            body_absorb_pct: init.body_absorb_pct,
            body_max_deform_x: init.body_max_deform_x,
            body_max_deform_y: init.body_max_deform_y,
            body_max_deform_z: init.body_max_deform_z,
            bumper_full_speed: init.bumper_full_speed,
            bumper_min_speed: init.bumper_min_speed,
            bumper_max_energy: init.bumper_max_energy,
            bumper_absorb_pct: init.bumper_absorb_pct,
            bumper_max_deform_x: init.bumper_max_deform_x,
            bumper_max_deform_y: init.bumper_max_deform_y,
            bumper_max_deform_z: init.bumper_max_deform_z,
            glass_full_speed: init.glass_full_speed,
            glass_min_speed: init.glass_min_speed,
            glass_max_energy: init.glass_max_energy,
            glass_absorb_pct: init.glass_absorb_pct,
            glass_max_deform_x: init.glass_max_deform_x,
            glass_max_deform_y: init.glass_max_deform_y,
            glass_max_deform_z: init.glass_max_deform_z,
            glass_break_energy: init.glass_break_energy,
            light_full_speed: init.light_full_speed,
            light_min_speed: init.light_min_speed,
            light_max_energy: init.light_max_energy,
            light_break_energy: init.light_break_energy,
            light_absorb_pct: init.light_absorb_pct,
            light_max_deform_x: init.light_max_deform_x,
            light_max_deform_y: init.light_max_deform_y,
            light_max_deform_z: init.light_max_deform_z,
            spz_full_speed: init.spz_full_speed,
            spz_min_speed: init.spz_min_speed,
            spz_max_energy: init.spz_max_energy,
            spz_absorb_pct: init.spz_absorb_pct,
            spz_max_deform_x: init.spz_max_deform_x,
            spz_max_deform_y: init.spz_max_deform_y,
            spz_max_deform_z: init.spz_max_deform_z,
            mirror_full_speed: init.mirror_full_speed,
            mirror_min_speed: init.mirror_min_speed,
            mirror_max_energy: init.mirror_max_energy,
            mirror_absorb_pct: init.mirror_absorb_pct,
            mirror_max_deform_x: init.mirror_max_deform_x,
            mirror_max_deform_y: init.mirror_max_deform_y,
            mirror_max_deform_z: init.mirror_max_deform_z,
            wing_full_speed: init.wing_full_speed,
            wing_min_speed: init.wing_min_speed,
            wing_max_energy: init.wing_max_energy,
            wing_absorb_pct: init.wing_absorb_pct,
            wing_max_deform_x: init.wing_max_deform_x,
            wing_max_deform_y: init.wing_max_deform_y,
            wing_max_deform_z: init.wing_max_deform_z,
            door_full_speed: init.door_full_speed,
            door_min_speed: init.door_min_speed,
            door_max_energy: init.door_max_energy,
            door_absorb_pct: init.door_absorb_pct,
            door_max_deform_x: init.door_max_deform_x,
            door_max_deform_y: init.door_max_deform_y,
            door_max_deform_z: init.door_max_deform_z,
            roof_full_speed: init.roof_full_speed,
            roof_min_speed: init.roof_min_speed,
            roof_max_energy: init.roof_max_energy,
            roof_absorb_pct: init.roof_absorb_pct,
            roof_max_deform_x: init.roof_max_deform_x,
            roof_max_deform_y: init.roof_max_deform_y,
            roof_max_deform_z: init.roof_max_deform_z,
            skid_spin_speed: init.skid_spin_speed,
            skid_spin_range: init.skid_spin_range,
            skid_volume_rate: init.skid_volume_rate,
            load_moment_min_pct: init.load_moment_min_pct,
            load_moment_max_pct: init.load_moment_max_pct,
            load_rise_rate: init.load_rise_rate,
            load_fall_rate: init.load_fall_rate,
            engine_ai_pitch_min_b: init.engine_ai_pitch_min_b,
            engine_ai_pitch_max_b: init.engine_ai_pitch_max_b,
            engine_ai_rotations_full_pct_b: init.engine_ai_rotations_full_pct_b,
            engine_ai_volume_b: init.engine_ai_volume_b,
            car_max_energy: self.car_energy_params.z,
            car_full_speed: if self.mass.abs() > MRG_ZERO {
                3.6 / self.mass * self.car_energy_params.x
            } else {
                0.0
            },
            car_min_speed: if self.mass.abs() > MRG_ZERO {
                3.6 / self.mass * self.car_energy_params.y
            } else {
                0.0
            },
            car_absorb_pct: self.car_absorb_pct,
            ..StCars::default()
        };

        for i in (0..11).rev() {
            save.gears[i].gear_ratio = init.gear_ratios[i];
            save.gears[i].upshift_rotations_pct = init.upshift_rotations_pct[i];
            save.gears[i].downshift_rotations_pct = init.downshift_rotations_pct[i];
        }
        for i in (0..10).rev() {
            let w = &mut save.wheels[i];
            w.spring_stiffness = init.spring_stiffness[i];
            w.spring_length = init.spring_length[i];
            w.damping_extend = init.damping_extend[i];
            w.damping_compress = init.damping_compress[i];
            if tyre_indices {
                let idx = self
                    .v_tyre
                    .iter()
                    .rposition(|t| t.id == init.tyre_id[i])
                    .unwrap_or(0);
                w.tyre_id = idx as i32;
            } else {
                w.tyre_id = init.tyre_id[i];
            }
            w.grip_max = init.grip_max[i];
            w.slip_angle = init.slip_angle[i];
            w.skid_factor = init.skid_factor[i];
            w.spin_speed = init.spin_speed[i];
            w.grip_long_min = init.grip_long_min[i];
            w.grip_long_max = init.grip_long_max[i];
            w.grip_lat_min = init.grip_lat_min[i];
            w.grip_lat_max = init.grip_lat_max[i];
            w.rolling_friction = init.rolling_friction[i];
            w.flat_grip_max = init.flat_grip_max[i];
            w.flat_slip_angle = init.flat_slip_angle[i];
            w.flat_skid_factor = init.flat_skid_factor[i];
            w.flat_spin_speed = init.flat_spin_speed[i];
            w.flat_grip_long_min = init.flat_grip_long_min[i];
            w.flat_grip_long_max = init.flat_grip_long_max[i];
            w.flat_grip_lat_min = init.flat_grip_lat_min[i];
            w.flat_grip_lat_max = init.flat_grip_lat_max[i];
            w.flat_rolling_friction = init.flat_rolling_friction[i];
            w.steer_pct = init.steer_pct[i];
            w.axle_drive = init.axle_drive[i];
            w.axle_steered = init.axle_steered[i];
            w.axle_handbrake = init.axle_handbrake[i];
            w.brake_pct_left = init.brake_pct_left[i];
            w.brake_pct_right = init.brake_pct_right[i];
            w.skid_angle = init.skid_angle[i];
            w.skid_snd_angle_min = init.skid_snd_angle_min[i];
            w.skid_snd_angle_max = init.skid_snd_angle_max[i];
        }

        save.glass_texture.copy_cstr_from(&init.glass_texture);
        save.glass_alpha_texture
            .copy_cstr_from(&init.glass_alpha_texture);
        for i in 0..3 {
            save.engine_switch_names_a[i].copy_cstr_from(&init.engine_switch_names_a[i]);
            save.engine_switch_names_b[i].copy_cstr_from(&init.engine_switch_names_b[i]);
        }
        save.snd_a.idle_name.copy_cstr_from(&init.idle_name_a);
        save.snd_a
            .environment_name
            .copy_cstr_from(&init.environment_name_a);
        save.engine_ai_name_b.copy_cstr_from(&init.engine_ai_name_b);
        save.snd_b.idle_name.copy_cstr_from(&init.idle_name_b);
        save.snd_b
            .environment_name
            .copy_cstr_from(&init.environment_name_b);
        for i in 0..10 {
            save.snd_a.sound_names[i].copy_cstr_from(&init.sound_names_a[i]);
            save.snd_b.sound_names[i].copy_cstr_from(&init.sound_names_b[i]);
        }
        for i in (0..5).rev() {
            save.snd_a.set0[i]
                .slot
                .name
                .copy_cstr_from(&init.curve_names_a[0][i]);
            save.snd_a.set0[i].slot.pitch_min = init.curves_a[0].curves.pitch_min[i];
            save.snd_a.set0[i].slot.pitch_max = init.curves_a[0].curves.pitch_max[i];
            save.snd_a.set0[i].slot.rev_a_min = init.curves_a[0].curves.rev_a_min[i];
            save.snd_a.set0[i].slot.rev_a_max = init.curves_a[0].curves.rev_a_max[i];
            save.snd_a.set0[i].slot.rev_b_min = init.curves_a[0].curves.rev_b_min[i];
            save.snd_a.set0[i].slot.rev_b_max = init.curves_a[0].curves.rev_b_max[i];
            save.snd_a.set0[i].slot.vol_min = init.curves_a[0].curves.vol_min[i];
            save.snd_a.set0[i].slot.vol_max = init.curves_a[0].curves.vol_max[i];
            save.snd_a.set0[i].flag = init.curves_a[0].flag[i];

            save.snd_a.set1[i]
                .slot
                .name
                .copy_cstr_from(&init.curve_names_a[1][i]);
            save.snd_a.set1[i].slot.pitch_min = init.curves_a[1].curves.pitch_min[i];
            save.snd_a.set1[i].slot.pitch_max = init.curves_a[1].curves.pitch_max[i];
            save.snd_a.set1[i].slot.rev_a_min = init.curves_a[1].curves.rev_a_min[i];
            save.snd_a.set1[i].slot.rev_a_max = init.curves_a[1].curves.rev_a_max[i];
            save.snd_a.set1[i].slot.rev_b_min = init.curves_a[1].curves.rev_b_min[i];
            save.snd_a.set1[i].slot.rev_b_max = init.curves_a[1].curves.rev_b_max[i];
            save.snd_a.set1[i].slot.vol_min = init.curves_a[1].curves.vol_min[i];
            save.snd_a.set1[i].slot.vol_max = init.curves_a[1].curves.vol_max[i];
            save.snd_a.set1[i].flag = init.curves_a[1].flag[i];

            save.snd_a.set2[i]
                .name
                .copy_cstr_from(&init.curve_names_a[2][i]);
            save.snd_a.set2[i].pitch_min = init.curves_a2.pitch_min[i];
            save.snd_a.set2[i].pitch_max = init.curves_a2.pitch_max[i];
            save.snd_a.set2[i].rev_a_min = init.curves_a2.rev_a_min[i];
            save.snd_a.set2[i].rev_a_max = init.curves_a2.rev_a_max[i];
            save.snd_a.set2[i].rev_b_min = init.curves_a2.rev_b_min[i];
            save.snd_a.set2[i].rev_b_max = init.curves_a2.rev_b_max[i];
            save.snd_a.set2[i].vol_min = init.curves_a2.vol_min[i];
            save.snd_a.set2[i].vol_max = init.curves_a2.vol_max[i];

            save.snd_b.set0[i]
                .slot
                .name
                .copy_cstr_from(&init.curve_names_b[0][i]);
            save.snd_b.set0[i].slot.pitch_min = init.curves_b[0].curves.pitch_min[i];
            save.snd_b.set0[i].slot.pitch_max = init.curves_b[0].curves.pitch_max[i];
            save.snd_b.set0[i].slot.rev_a_min = init.curves_b[0].curves.rev_a_min[i];
            save.snd_b.set0[i].slot.rev_a_max = init.curves_b[0].curves.rev_a_max[i];
            save.snd_b.set0[i].slot.rev_b_min = init.curves_b[0].curves.rev_b_min[i];
            save.snd_b.set0[i].slot.rev_b_max = init.curves_b[0].curves.rev_b_max[i];
            save.snd_b.set0[i].slot.vol_min = init.curves_b[0].curves.vol_min[i];
            save.snd_b.set0[i].slot.vol_max = init.curves_b[0].curves.vol_max[i];
            save.snd_b.set0[i].flag = init.curves_b[0].flag[i];

            save.snd_b.set1[i]
                .slot
                .name
                .copy_cstr_from(&init.curve_names_b[1][i]);
            save.snd_b.set1[i].slot.pitch_min = init.curves_b[1].curves.pitch_min[i];
            save.snd_b.set1[i].slot.pitch_max = init.curves_b[1].curves.pitch_max[i];
            save.snd_b.set1[i].slot.rev_a_min = init.curves_b[1].curves.rev_a_min[i];
            save.snd_b.set1[i].slot.rev_a_max = init.curves_b[1].curves.rev_a_max[i];
            save.snd_b.set1[i].slot.rev_b_min = init.curves_b[1].curves.rev_b_min[i];
            save.snd_b.set1[i].slot.rev_b_max = init.curves_b[1].curves.rev_b_max[i];
            save.snd_b.set1[i].slot.vol_min = init.curves_b[1].curves.vol_min[i];
            save.snd_b.set1[i].slot.vol_max = init.curves_b[1].curves.vol_max[i];
            save.snd_b.set1[i].flag = init.curves_b[1].flag[i];

            save.snd_b.set2[i]
                .name
                .copy_cstr_from(&init.curve_names_b[2][i]);
            save.snd_b.set2[i].pitch_min = init.curves_b2.pitch_min[i];
            save.snd_b.set2[i].pitch_max = init.curves_b2.pitch_max[i];
            save.snd_b.set2[i].rev_a_min = init.curves_b2.rev_a_min[i];
            save.snd_b.set2[i].rev_a_max = init.curves_b2.rev_a_max[i];
            save.snd_b.set2[i].rev_b_min = init.curves_b2.rev_b_min[i];
            save.snd_b.set2[i].rev_b_max = init.curves_b2.rev_b_max[i];
            save.snd_b.set2[i].vol_min = init.curves_b2.vol_min[i];
            save.snd_b.set2[i].vol_max = init.curves_b2.vol_max[i];
        }
        save.snd_a.idle_rotations_max_pct = init.idle_rotations_max_pct_a;
        save.snd_a.idle_volume = init.idle_volume_a;
        save.snd_a.environment_pitch_min = init.environment_pitch_min_a;
        save.snd_a.environment_pitch_max = init.environment_pitch_max_a;
        save.snd_a.environment_speed_min_pct = init.environment_speed_min_pct_a;
        save.snd_a.environment_speed_full_pct = init.environment_speed_full_pct_a;
        save.snd_a.environment_volume = init.environment_volume_a;
        save.snd_b.idle_rotations_max_pct = init.idle_rotations_max_pct_b;
        save.snd_b.idle_volume = init.idle_volume_b;
        save.snd_b.environment_pitch_min = init.environment_pitch_min_b;
        save.snd_b.environment_pitch_max = init.environment_pitch_max_b;
        save.snd_b.environment_speed_min_pct = init.environment_speed_min_pct_b;
        save.snd_b.environment_speed_full_pct = init.environment_speed_full_pct_b;
        save.snd_b.environment_volume = init.environment_volume_b;
        for i in (0..4).rev() {
            save.snd_a.recs[i]
                .crash_1_names
                .copy_cstr_from(&init.crash_1_names_a[i]);
            save.snd_a.recs[i]
                .crash_2_names
                .copy_cstr_from(&init.crash_2_names_a[i]);
            save.snd_a.recs[i].crash_speeds = init.crash_speeds_a[i];
            save.snd_a.recs[i].crash_airborne = init.crash_airborne_a[i];

            save.snd_b.recs[i]
                .crash_1_names
                .copy_cstr_from(&init.crash_1_names_b[i]);
            save.snd_b.recs[i]
                .crash_2_names
                .copy_cstr_from(&init.crash_2_names_b[i]);
            save.snd_b.recs[i].crash_speeds = init.crash_speeds_b[i];
            save.snd_b.recs[i].crash_airborne = init.crash_airborne_b[i];
        }
        for i in 0..2 {
            save.door_names_a[i].copy_cstr_from(&init.door_names_a[i]);
            save.door_names_b[i].copy_cstr_from(&init.door_names_b[i]);
        }
        save
    }

    /// Port of `C_car::ShadowCarOn` (GAME `0x00429bb0`, `game/vehicles/C_car.cpp:4249`).
    pub fn shadow_car_on(&mut self, on: bool, shadow_mgr: &mut ShadowManager) {
        let frame_id = self.actor.frame.as_ref().map_or(0, |f| f.id);
        if on {
            if !self.shadow_on {
                if let Some(sf) = self.shadow_frame.as_mut() {
                    if !self.actor.dead {
                        sf.on = true;
                    }
                    let tex = format!("{}_sh.bmp", self.model_name.to_lowercase());
                    shadow_mgr.add_frame_for_shadow(frame_id, 1, 4, sf.id, tex);
                }
                self.shadow_on = true;
            }
        } else if self.shadow_on {
            shadow_mgr.del_frame_for_shadow(frame_id, 1);
            if let Some(sf) = self.shadow_frame.as_mut() {
                sf.on = false;
            }
            self.shadow_on = false;
        }
    }

    /// Port of `C_car::SetTimeParking` (GAME `0x00429e30`, `game/vehicles/C_car.cpp:4298`).
    pub fn set_time_parking(&mut self, game_time: i32) {
        self.parking_time = game_time;
    }

    /// Port of `C_car::RefreshActivePlayer` (GAME `0x0042bb30`, `game/vehicles/C_car.cpp:4570`).
    pub fn refresh_active_player(&mut self, player_actor_id: Option<u32>) {
        self.driven_by_player = !self.v_seats.is_empty()
            && player_actor_id.is_some()
            && self.v_seats[0].owner == player_actor_id;
    }

    /// Port of `C_car::GetTankPos` (GAME `0x0051ad30`, `game/vehicles/C_car.h:627`).
    pub fn get_tank_pos(&self) -> Vec3 {
        self.tank_pos.mul_matrix(&self.model_matrix)
    }
}

// ============================================================================
// Unit tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn stcars_exact_binary_size_and_roundtrip() {
        let mut car = Car {
            detail_flags: VEHDETAIL_ALL, // includes VEHDETAIL_PLAYER -> ai_car = false
            mass: 1500.0,
            car_energy_params: Vec3::new(30.0, 5.0, 120.0),
            car_absorb_pct: 15.0,
            v_tyre: vec![
                TyreEntry {
                    id: 10,
                    name: String::from("user"),
                },
                TyreEntry {
                    id: 42,
                    name: String::from("sport"),
                },
            ],
            ..Car::default()
        };

        let mut init = CarInit {
            mass: 1500.0,
            engine_power: 95.0,
            ..CarInit::default()
        };
        init.gear_ratios[1] = 3.2;
        init.tyre_id[0] = 42;
        init.tyre_id[1] = 999; // missing -> falls back to index 0 when tyre_indices=true
        init.glass_texture = FixedStr16::from_str_lossy("glass01.bmp");
        init.curve_names_a[0][2] = FixedStr16::from_str_lossy("eng_a0_2.wav");
        init.curves_b2.vol_max[4] = 0.85;
        init.door_names_b[1] = FixedStr16::from_str_lossy("door_close.wav");

        let save_idx = car.write_save_struct(&init, true);
        assert!(!save_idx.ai_car);
        assert_eq!(save_idx.wheels[0].tyre_id, 1);
        assert_eq!(save_idx.wheels[1].tyre_id, 0);
        assert!(approx(save_idx.car_max_energy, 120.0, 1e-5));
        assert!(approx(save_idx.car_full_speed, 3.6 / 1500.0 * 30.0, 1e-6));

        let bytes = save_idx.to_bytes();
        assert_eq!(bytes.len(), CAR_SAVE_SIZE);
        let decoded = StCars::from_bytes(&bytes).expect("valid STCars decode");
        assert_eq!(decoded, save_idx);

        // Now test full SaveData -> LoadData compressed round-trip
        car.init = init;
        let mut chunk = Vec::new();
        assert!(car.save_data(&mut chunk));

        let mut car2 = Car {
            mass: 1500.0,
            ..Car::default()
        };
        let mut cursor = 0;
        assert!(car2.load_data(&chunk, &mut cursor));
        assert_eq!(cursor, chunk.len());
        assert_eq!(car2.init.engine_power, 95.0);
        assert_eq!(car2.init.glass_texture.as_str(), "glass01.bmp");
        assert_eq!(car2.init.curve_names_a[0][2].as_str(), "eng_a0_2.wav");
        assert_eq!(car2.init.door_names_b[1].as_str(), "door_close.wav");
        assert!(approx(car2.car_energy_params.x, 30.0, 1e-4));
        assert!(approx(car2.car_energy_params.z, 120.0, 1e-4));
    }

    #[test]
    fn load_data_rejects_bad_version_and_corrupt_payload() {
        let mut car = Car::default();
        let mut bad_ver = Vec::new();
        bad_ver.extend_from_slice(&2i32.to_le_bytes());
        bad_ver.extend_from_slice(&0u32.to_le_bytes());
        let mut cursor = 0;
        assert!(!car.load_data(&bad_ver, &mut cursor));
        assert_eq!(cursor, 0);

        let mut bad_magic = Vec::new();
        bad_magic.extend_from_slice(&1i32.to_le_bytes());
        bad_magic.extend_from_slice(&16u32.to_le_bytes());
        bad_magic.extend_from_slice(&[0u8; 16]);
        assert!(!car.load_data(&bad_magic, &mut cursor));
        assert_eq!(cursor, 0);
    }

    #[test]
    fn car_driver_traffic_parking_player_tank_and_duplicate() {
        let mut src = Car::default();
        src.init.engine_power = 123.0;
        src.init.mass = 1800.0;
        src.set_driver(true);
        assert!(src.has_driver);
        src.set_traffic_car(true);
        assert!(src.traffic_car);
        src.set_time_parking(45_678);
        assert_eq!(src.parking_time, 45_678);

        let mut dst = Car::default();
        dst.duplicate_from(&src);
        assert_eq!(dst.init.engine_power, 123.0);
        assert_eq!(dst.mass, 1800.0);
        assert_eq!(dst.actor.duplicate_from_calls, 1);

        dst.v_seats.push(SeatState {
            occupied: true,
            owner: Some(77),
            ..SeatState::default()
        });
        dst.refresh_active_player(Some(77));
        assert!(dst.driven_by_player);
        dst.refresh_active_player(Some(99));
        assert!(!dst.driven_by_player);
        dst.refresh_active_player(None);
        assert!(!dst.driven_by_player);

        dst.tank_pos = Vec3::new(0.5, 0.25, -2.0);
        dst.model_matrix = Mat4::from_translation(Vec3::new(10.0, 2.0, 30.0));
        assert_eq!(dst.get_tank_pos(), Vec3::new(10.5, 2.25, 28.0));
    }

    #[test]
    fn car_update_from_record_unpacks_state_and_wheels() {
        let mut car = Car {
            max_rotations: 6000.0,
            steer_max_slow: 0.5,
            prev_pos: Vec3::new(0.0, 0.0, 0.0),
            model_up: Vec3::new(0.0, 1.0, 0.0),
            wheels: vec![WheelState::default(); 4],
            ..Car::default()
        };
        car.actor.pos = Vec3::new(0.0, 0.0, 2.0);

        // gear = 2 -> encoded (2 + 1) = 3; steer = -64 (signed i8 = 0xc0); revs = 32768
        let gear_bits = 3u32 << CAR_REC_GEAR_SHIFT;
        let steer_bits = (0xc0u32) << CAR_REC_STEER_SHIFT;
        let rev_bits = 32768u32;
        car.record_state = gear_bits | steer_bits | rev_bits;
        car.record_broken_wheels = 0b0101;

        car.update_from_record(100); // dt = 0.1s -> vel z = 20.0
        assert!(approx(car.velocity.z, 20.0, 1e-4));
        assert!(approx(car.step_distance, 2.0, 1e-4));
        assert!(car.engine_on);
        assert!(approx(car.rotations, 32768.0 / 65535.0 * 6000.0, 1e-2));
        assert!(approx(car.steer, -64.0 / 127.0 * 0.5, 1e-4));
        assert_eq!(car.gear, 2);
        assert_ne!(
            car.wheels[0].flags & (WHEELF_RECORDED_SKID | WHEELF_SKIDDING),
            0
        );
        assert_eq!(
            car.wheels[1].flags & (WHEELF_RECORDED_SKID | WHEELF_SKIDDING),
            0
        );
        assert_ne!(
            car.wheels[2].flags & (WHEELF_RECORDED_SKID | WHEELF_SKIDDING),
            0
        );
        assert_eq!(car.wheels_collision_gravity, Vec3::new(0.0, -1.0, 0.0));
    }

    #[test]
    fn car_chces_me_sejmout_road_cache_and_geometry() {
        let mut car = Car {
            speed: 10.0,
            velocity: Vec3::new(0.0, 0.0, 10.0),
            model_dir: Vec3::new(0.0, 0.0, 1.0),
            wheels: vec![
                WheelState {
                    flags: WHEELF_COLLISION,
                    material: MAT_ASPHALT,
                    ..WheelState::default()
                },
                WheelState {
                    flags: WHEELF_COLLISION,
                    material: MAT_RAILS,
                    ..WheelState::default()
                },
            ],
            ..Car::default()
        };

        // range <= 0 with all wheels on road -> false (and caches on_road)
        assert!(!car.chces_me_sejmout(Vec3::new(0.0, 0.0, 8.0), 0.0));
        assert!(car.on_road);
        assert_ne!(car.cache_flags & CARCACHE_ON_ROAD, 0);

        // Positive explicit range bypasses road check -> point ahead at z=8 (6m from front AI point) hits
        assert!(car.chces_me_sejmout(Vec3::new(0.0, 0.0, 8.0), 10.0));
        // Point far laterally (sin(angle) * dist >= 2.0) misses
        assert!(!car.chces_me_sejmout(Vec3::new(4.0, 0.0, 8.0), 10.0));
        // Point too high vertically misses
        assert!(!car.chces_me_sejmout(Vec3::new(0.0, 5.0, 8.0), 10.0));

        // Put a wheel on grass and clear cache -> range <= 0 now detects off-road hazard
        car.cache_flags = 0;
        car.wheels[1].material = MAT_GRASS;
        assert!(car.chces_me_sejmout(Vec3::new(0.0, 0.0, 8.0), 0.0));
        assert!(!car.on_road);
    }

    #[test]
    fn car_shadows_transparency_and_detect_wheel() {
        let mut car = Car {
            visual_frames: vec![
                VisualFrame {
                    id: 10,
                    visual_type: I3D_VISUAL_OBJECT,
                    shadow_mode: 2,
                    transparency: 1.0,
                },
                VisualFrame {
                    id: 11,
                    visual_type: I3D_VISUAL_SINGLEMESH,
                    shadow_mode: 3,
                    transparency: 1.0,
                },
                VisualFrame {
                    id: 12,
                    visual_type: I3D_VISUAL_OBJECT,
                    shadow_mode: 4,
                    transparency: 1.0,
                },
            ],
            ..Car::default()
        };
        car.deform_zones.push(DeformZoneState {
            frame_id: 11,
            flags: DEFZONEF_HIDDEN,
            ..DeformZoneState::default()
        });
        car.wheels.push(WheelState {
            frame_id: 12,
            flags: WHEELF_DROPPED_OUT,
            world_pos: Vec3::new(1.0, 0.0, 2.0),
            frame_matrix: Mat4::from_translation(Vec3::new(1.0, 0.0, 2.0)),
            radius: 1.0,
            ..WheelState::default()
        });

        car.set_shadows_to_me(true);
        assert!(car
            .visual_frames
            .iter()
            .all(|v| v.shadow_mode == SHADOW_MODE_0));

        car.set_transparency(0.5);
        assert_eq!(car.visual_frames[0].transparency, 0.5);
        assert_eq!(car.visual_frames[1].transparency, 1.0); // skipped (hidden deform zone)
        assert_eq!(car.visual_frames[2].transparency, 1.0); // skipped (dropped wheel)

        // DetectWheel world mode
        assert_eq!(car.detect_wheel(0, Vec3::new(1.0, 0.8, 2.0), false), 1); // > 0.7
        assert_eq!(car.detect_wheel(0, Vec3::new(1.0, 0.2, 2.0), false), 2); // < 0.4
        assert_eq!(car.detect_wheel(0, Vec3::new(1.0, 0.55, 2.0), false), 0); // mid

        // DetectWheel local mode ignores local x offset
        assert_eq!(car.detect_wheel(0, Vec3::new(5.0, 0.2, 2.0), true), 2);
        assert_eq!(car.detect_wheel(0, Vec3::new(5.0, 0.8, 2.0), true), 1);
    }

    #[test]
    fn car_dropouts_and_shadow_car_on() {
        let mut car = Car::default();
        car.dropouts.recording = true;
        car.wheels.push(WheelState {
            frame_id: 100,
            radius: 0.4,
            width: 0.2,
            rolling_friction: 0.03,
            grip_long_max: 1.2,
            ..WheelState::default()
        });
        car.deform_zones.push(DeformZoneState {
            frame_id: 200,
            zone_type: DEFZONE_LIGHT,
            local_pos: Vec3::new(0.5, 0.2, 1.5),
            ..DeformZoneState::default()
        });
        car.deform_zones.push(DeformZoneState {
            frame_id: 201,
            zone_type: DEFZONE_GLASS,
            ..DeformZoneState::default()
        });

        let mut env = DropOutEnv::default();
        assert!(car.prepare_drop_out_wheel(
            0,
            Vec3::new(1.0, 0.0, 0.0),
            Some(Vec3::new(0.0, 20.0, 0.0)),
            &mut env
        ));
        assert_ne!(car.wheels[0].flags & WHEELF_DROPPED_OUT, 0);
        assert!(!car.wheels[0].frame_on);
        assert_eq!(env.temporary_actors.len(), 1);
        assert_eq!(car.dropouts.items.len(), 1);
        assert_eq!(car.dropouts.items[0].part, DROPOUT_WHEEL as u32);

        // Light zone has weight 4.0 (< 5.0 -> DROPOUT_SOUND_LIGHT)
        assert!(car.prepare_drop_out(0, Vec3::ZERO, Some(Vec3::new(8.0, 0.0, 0.0)), &mut env));
        assert_ne!(car.deform_zones[0].flags & DEFZONEF_HIDDEN, 0);
        assert_eq!(env.temporary_actors.len(), 2);
        assert_eq!(env.temporary_actors[1].hit_sound, Some(DROPOUT_SOUND_LIGHT));
        assert_eq!(env.temporary_actors[1].material, Some(MAT_SHEET_METAL));
        assert_eq!(car.dropouts.items.len(), 2);

        // Glass zone stays attached (returns true without creating a DropOut)
        assert!(car.prepare_drop_out(1, Vec3::ZERO, None, &mut env));
        assert_eq!(env.temporary_actors.len(), 2);

        // ShadowCarOn
        car.shadow_frame = Some(ShadowFrame {
            id: 55,
            ..ShadowFrame::default()
        });
        let mut sm = ShadowManager::default();
        car.shadow_car_on(true, &mut sm);
        assert!(car.shadow_on);
        assert!(car.shadow_frame.as_ref().unwrap().on);
        assert_eq!(sm.registered.len(), 1);
        car.shadow_car_on(false, &mut sm);
        assert!(!car.shadow_on);
        assert!(!car.shadow_frame.as_ref().unwrap().on);
        assert!(sm.registered.is_empty());
    }

    #[test]
    fn car_update_lod_tunnel_slope_and_traffic_give_way() {
        let mut car = Car {
            driven_by_player: true,
            engine_on: true,
            horn: true,
            horn_snd_b: true,
            speed: 25.0,
            velocity: Vec3::new(0.0, 0.0, 25.0),
            model_dir: Vec3::new(0.0, 0.25, 0.968),
            first_gear_accel: 2.0,
            driver_power_coeff: 1.0,
            tank_hits_left: 3,
            tank_hit_count: 5,
            tank_fuel: 50.0,
            wheels: vec![WheelState::default(); 4],
            shadow_frame: Some(ShadowFrame {
                id: 9,
                on: true,
                ..ShadowFrame::default()
            }),
            ..Car::default()
        };
        car.v_seats.push(SeatState {
            occupied: true,
            mass: 75.0,
            owner: Some(1),
            owner_type: ACTOR_PLAYER,
            owner_energy: 100.0,
            damage: 12.0,
            ..SeatState::default()
        });

        let mut env = CarUpdateEnv {
            camera_pos: Vec3::new(0.0, 0.0, 5.0), // dist^2 = 25 < 100 -> all close LODs
            new_sector_name: Some(String::from("sector tunelmnh")),
            shadow_ground_hit: Some((Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0))),
            traffic_cars: vec![TrafficCarPeer {
                police_car: false,
                mafia_driven: false,
                pos: Vec3::new(1.0, 0.0, 15.0),
                dir: Vec3::new(0.0, 0.0, 1.0),
                give_way: false,
                give_way_right: false,
            }],
            ..CarUpdateEnv::default()
        };

        car.update(100, &mut env); // clamped to CAR_MAX_STEP = 83
        assert_ne!(car.detail_flags & VEHDETAIL_STEERING_WHEEL, 0);
        assert_ne!(car.detail_flags & VEHDETAIL_PROJECTOR_LIGHTS, 0);
        assert!(car.in_tunnel);
        assert!(car.main_lights);
        assert_eq!(car.projectors, VLIGHT_PROJECTORS);
        assert!(car.slope_power_coeff > 1.0);
        assert!(car.tank_fuel < 50.0);
        assert_eq!(env.seat_hits.len(), 1);
        assert_eq!(env.seat_hits[0].damage, 12.0);
        assert!(env.traffic_cars[0].give_way);
        assert!(env.traffic_cars[0].give_way_right);
        assert!(approx(car.shadow_frame.as_ref().unwrap().pos.y, 0.05, 1e-4));
    }

    #[test]
    fn actor_play_step_hermite_and_camera() {
        let mut actor = Actor {
            frame: Some(ActorFrame {
                id: 1,
                name: String::from("cam_actor"),
                frame_type: FRAME_MODEL,
                parent_type: Some(FRAME_SECTOR),
                ..ActorFrame::default()
            }),
            records: Some(CutsceneRecords {
                cur_actor_record: ActorRecord {
                    time: 0,
                    pos: Vec3::new(0.0, 0.0, 0.0),
                    rot: Quat::identity(),
                    tangent_out: Vec3::new(0.0, 0.0, 0.0),
                    anim: ACTOR_REC_CAMERA,
                    ..ActorRecord::default()
                },
                next_actor_record: ActorRecord {
                    time: 1000,
                    pos: Vec3::new(10.0, 0.0, 0.0),
                    rot: Quat::identity(),
                    tangent_in: Vec3::new(0.0, 0.0, 0.0),
                    ..ActorRecord::default()
                },
                has_distinct_next: true,
                ..CutsceneRecords::default()
            }),
            ..Actor::default()
        };

        let mut ctx = ActorPlayContext {
            cutscene_scaled_time: 500,
            ..ActorPlayContext::default()
        };
        actor.play_step(16, &mut ctx);
        let f = actor.frame.as_ref().unwrap();
        // At s = 0.5, Hermite with zero tangents gives 0.5 * p0 + 0.5 * p1 = 5.0
        assert!(approx(f.pos.x, 5.0, 1e-4));
        assert_eq!(f.ticked_time, 16);
        assert_eq!(ctx.set_frame_sector_calls, 1);
        assert_eq!(ctx.active_camera.update_count, 1);
        assert!(approx(ctx.active_camera.pos.x, 5.0, 1e-4));
    }

    #[test]
    fn actor_save_load_and_actor_ref_roundtrip() {
        let mut actor = Actor {
            id: 5,
            actor_type: ACTOR_CAR,
            number: 42,
            act_state: ACTSTATE_ACTIVE,
            alive: true,
            dead: false,
            rendered: true,
            act_flags: ACTF_CUTSCENE_PLAY,
            frame: Some(ActorFrame {
                id: 1,
                name: String::from("player_car"),
                on: true,
                child_frames: vec![ChildModelFrame {
                    frame_type: FRAME_MODEL,
                    file_name: String::from("models\\crate.i3d"),
                    name: String::from("cargo01"),
                    parent_name: Some(String::from("trunk")),
                    scale: Vec3::new(1.0, 1.0, 1.0),
                    pos: Vec3::new(0.0, 0.5, -1.5),
                    rot: Quat::identity(),
                    updated: false,
                }],
                ..ActorFrame::default()
            }),
            ..Actor::default()
        };

        assert!(actor.get_rendered());
        assert_eq!(actor.get_act_flags(), ACTF_CUTSCENE_PLAY);
        actor.set_from_mission();
        assert!(actor.from_mission);
        actor.death();
        assert_eq!(actor.death_calls, 1);

        let expected_size = actor.save_game_get_size();
        let mut buf = Vec::new();
        assert!(actor.save_game_save(&mut buf));
        assert_eq!(buf.len(), expected_size);

        let mut loaded = Actor {
            actor_type: ACTOR_CAR,
            frame: Some(ActorFrame::default()),
            ..Actor::default()
        };
        let mut scene = SaveLoadScene {
            known_scene_frames: vec![String::from("trunk")],
            ..SaveLoadScene::default()
        };
        let mut cursor = 0;
        assert!(loaded.save_game_load(&buf, &mut cursor, &mut scene));
        assert_eq!(cursor, buf.len());
        assert_eq!(loaded.number, 42);
        assert_eq!(loaded.frame.as_ref().unwrap().child_frames.len(), 1);
        assert_eq!(
            loaded.frame.as_ref().unwrap().child_frames[0].file_name,
            "crate.i3d"
        );
        assert_eq!(scene.opened_models, vec!["crate.i3d"]);

        // Actor_SaveGameSave / Actor_SaveGameLoad
        let mut ref_buf = Vec::new();
        assert!(Actor::actor_save_game_save(&mut ref_buf, Some(&actor)));
        assert!(Actor::actor_save_game_save(&mut ref_buf, None));
        let globals = vec![actor.clone()];
        let mut ref_cur = 0;
        let found = Actor::actor_save_game_load(&ref_buf, &mut ref_cur, &globals);
        assert_eq!(found.map(|a| a.number), Some(42));
        let missing = Actor::actor_save_game_load(&ref_buf, &mut ref_cur, &globals);
        assert!(missing.is_none());
        assert_eq!(ref_cur, ref_buf.len());
    }

    #[test]
    fn actor_possible_coll_all_and_record_blocks() {
        let mut actor = Actor {
            id: 1,
            ..Actor::default()
        };
        let world = PossibleCollWorld {
            active_actors: vec![
                CollActorCandidate {
                    id: 1, // self -> skipped
                    actor_type: ACTOR_HUMAN,
                    sphere_center: Vec3::new(0.0, 0.0, 1.0),
                    sphere_radius: 1.0,
                    forced_hit: Some((0.05, Some(1))),
                },
                CollActorCandidate {
                    id: 2,
                    actor_type: ACTOR_HUMAN,
                    sphere_center: Vec3::new(0.0, 0.0, 5.0),
                    sphere_radius: 1.0,
                    forced_hit: None,
                },
            ],
            inactive_actors: vec![CollActorCandidate {
                id: 3,
                actor_type: ACTOR_CAR,
                sphere_center: Vec3::new(0.0, 0.0, 3.0),
                sphere_radius: 1.0,
                forced_hit: None,
            }],
            don_ocas: Some(CollActorCandidate {
                id: 99,
                actor_type: ACTOR_ACTOR,
                sphere_center: Vec3::new(0.0, 0.0, 100.0),
                sphere_radius: 1.0,
                forced_hit: None,
            }),
            shvestky_active: true,
            road_blocks: vec![RoadBlockNode {
                active: true,
                node_pos: Vec3::new(0.0, 0.0, 50.0),
            }],
            posscoll_frames: vec![PossCollFrame {
                world_pos: Vec3::new(0.0, 0.0, 2.0),
                radius: 0.5,
            }],
        };

        let res = actor.is_possible_coll_all(Vec3::ZERO, Vec3::new(0.0, 0.0, 10.0), 0.5, &world);
        assert!(res.hit);
        // posscoll_frame at z=2 with r=0.5+0.5=1.0 hits at z=1.0 -> t=0.1 (nearest)
        assert!(approx(res.best_t, 0.1, 1e-4));
        assert!(approx(res.out.z, 1.0, 1e-4));
        assert_eq!(res.coll_actor_id, Some(99)); // don_ocas

        // Record block allocation & rollover across RECORDS_BLOCK_LIMIT (0xff0)
        let mut recs = CutsceneRecords::default();
        let first = actor.add_record(&mut recs, 1).expect("first record");
        assert_eq!(
            first,
            RecordCursor {
                block: 0,
                offset: 8
            }
        );
        // Fill until rollover into block 1
        let mut rolled = false;
        for _ in 0..60 {
            let cur = actor.add_record(&mut recs, 1).expect("next record");
            // stamp type=1 as caller does
            recs.blocks[cur.block].data[cur.offset + 4..cur.offset + 8]
                .copy_from_slice(&1i32.to_le_bytes());
            if cur.block == 1 {
                rolled = true;
                assert_eq!(cur.offset, RECORDS_BLOCK_HEADER);
                break;
            }
        }
        assert!(rolled);
        assert_eq!(recs.blocks.len(), 2);
        assert_eq!(recs.blocks[0].next_block, Some(1));
    }
}
