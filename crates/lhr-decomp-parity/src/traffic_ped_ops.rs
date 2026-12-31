#![forbid(unsafe_code)]
//! Port of `C_traffic_element` (17 methods), `C_traffic_generator` (12 methods),
//! and `C_traffic_car` (15 methods) from `Game.exe` (`mafia-re`).
//!
//! Reference sources:
//! - `game/ai/C_person_traffic.cpp`, `game/ai/C_person_traffic.h`
//! - `game/vehicles/C_trf_c.cpp`, `game/vehicles/C_trf_c.h`

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
use std::ops::{Add, AddAssign, Mul, MulAssign, Neg, Sub, SubAssign};

// ============================================================================
// Constants (exact Game.exe / mafia-re values)
// ============================================================================

pub const MRG_ZERO: f32 = 1e-8;
pub const MAX_GRAPH_STEPS: usize = 4096;

// Actor types (`C_actor.h`)
pub const ACTOR_ACTOR: i32 = 1;
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_HUMAN: i32 = 3;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_RAILWAY: i32 = 8;
pub const ACTOR_TRAFFIC_CAR: i32 = 0xc;
pub const ACTOR_TRAFFIC_GENERATOR: i32 = 0x12;
pub const ACTOR_DON_OCAS: i32 = 0x13;
pub const ACTOR_ENTITY: i32 = 0x1b;
pub const ACTOR_PUBLIC_PHYSICS: i32 = 0x20;

// Actor states (`C_actor.h`)
pub const ACTSTATE_ACTIVE: i32 = 0;
pub const ACTSTATE_INACTIVE: i32 = 1;
pub const ACTSTATE_NONE: i32 = 2;

// Pedestrian kinds (`C_person_traffic.h`)
pub const TRAFFIC_KIND_POLICE_B: u8 = 1;
pub const TRAFFIC_KIND_POLICE_D: u8 = 3;
pub const TRAFFIC_KIND_MAFIOSO: u8 = 4;

// Shadow models (`C_person_traffic.cpp`, `game.h`)
pub const SHADOW_TYPE_HUMAN: u32 = 0;
pub const SHADOW_TYPE_CAR: u32 = 1;
pub const SHADOW_MODEL_MAN: u32 = 2;
pub const SHADOW_MODEL_WOMAN: u32 = 3;

// Hit types (`C_actor.h`)
pub const HIT_SHOT: i32 = 0;
pub const HIT_STROKE: i32 = 1;
pub const HIT_EXPLOSION: i32 = 2;
pub const HIT_FIRE: i32 = 3;
pub const HIT_IN_CAR: i32 = 5;

// Hit body parts (`C_human.h`)
pub const HIT_PART_HAND_R: u32 = 1;
pub const HIT_PART_HAND_L: u32 = 2;
pub const HIT_PART_LEG_R: u32 = 3;
pub const HIT_PART_LEG_L: u32 = 4;
pub const HIT_PART_BODY: u32 = 5;
pub const HIT_PART_HEAD: u32 = 6;

// Human types (`C_human.h`)
pub const HUMAN_TYPE_POLICE: u32 = 4;
pub const HUMAN_TYPE_MAFIA: u32 = 0x10;
pub const HUMAN_TYPE_CIVILIAN: u32 = 0x80;

// Human voices (`C_human.h`)
pub const HUMAN_VOICE_POLICE: u8 = 10;
pub const HUMAN_VOICE_TRAFFIC_MALE: u8 = 0x1a;
pub const HUMAN_VOICE_TRAFFIC_FEMALE: u8 = 0x1d;

// Scream voice base IDs (`C_human.h`)
pub const VOICE_PANIC_42: i32 = 0x42;
pub const VOICE_HIT: i32 = 0x55;
pub const VOICE_BLOCKED_A8: i32 = 0xa8;
pub const VOICE_HELLO_AA: i32 = 0xaa;
pub const VOICE_CALL_POLICE: i32 = 0xb0;
pub const VOICE_PANIC_B3: i32 = 0xb3;
pub const VOICE_GREET_BA: i32 = 0xba;
pub const VOICE_BLOCKED_C1: i32 = 0xc1;
pub const VOICE_JUMP_ASIDE: i32 = 200;

// Game items (`g_material.h`)
pub const GAMEITEM_SPECIAL_ACTION: u16 = 1;
pub const GAMEITEM_SW_MAGNUM: u16 = 7;
pub const GAMEITEM_SW_MP: u16 = 8;
pub const GAMEITEM_COLT_1911: u16 = 9;
pub const GAMEITEM_THOMPSON: u16 = 10;
pub const GAMEITEM_SAWED_OFF: u16 = 12;

// Using actions (`tools.h`)
pub const USING_ACTION_TALK: i32 = 2014;

// Materials (`g_material.h`)
pub const MAT_SIDEWALK: i32 = 3;
pub const MAT_WATER_DEATH: i32 = 31;

// Quality options (`Mission.h`)
pub const OPTION_MEDIUM: i32 = 1;

// Collision flags (`g_colls.h`)
pub const DYNCOLL_OBB: u32 = 1;
pub const DYNCOLLF_HUMAN: u32 = 0x20;

// Web path flags (`pathweb.h`)
pub const WEBF_PEDESTRIAN: u16 = 0x1;
pub const WEBF_WALK_AREA: u16 = 0x2;
pub const WEBF_CROSSING: u16 = 0x200;

// Animation tick flags and IDs (`C_animations.h`, `C_actor.h`)
pub const ANIMTICK_END: u32 = 1;
pub const WAVE_ANIM_ID: u16 = 0xdca9;

pub const ANIM_BREATH01A: i32 = 0x1;
pub const ANIM_RUN1: i32 = 0x5;
pub const ANIM_WALK1: i32 = 0x6;
pub const ANIM_LEFT1: i32 = 0x8;
pub const ANIM_RIGHT1: i32 = 0x9;
pub const ANIM_STRAFL1: i32 = 0xb;
pub const ANIM_PLACHTENI: i32 = 0x66;
pub const ANIM_SMRT_PAD_DOZADU: i32 = 0x6a;
pub const ANIM_SMRT_PAD_VLEVO: i32 = 0x6b;
pub const ANIM_SMRT_PAD_VPRAVO: i32 = 0x6c;
pub const ANIM_SMRT_PAD_END_A: i32 = 0x6d;
pub const ANIM_SMRT_PAD_END_B: i32 = 0x6e;
pub const ANIM_SMRT_PAD_END_VSTAVANI: i32 = 0x6f;
pub const ANIM_SMRT_PAD_DOPREDU_A: i32 = 0x70;
pub const ANIM_SMRT_PAD_DOPREDU_B: i32 = 0x71;
pub const ANIM_SMRT_PAD_DOPREDU_C: i32 = 0x72;
pub const ANIM_SMRT_STOJ_ZADA_A: i32 = 0x83;
pub const ANIM_SMRT_STOJ_BRICHO_A: i32 = 0x86;
pub const ANIM_SMRT_STOJ_HLAVA_ZEZADU: i32 = 0x89;
pub const ANIM_SMRT_STOJ_HLAVA_ZEPREDU: i32 = 0x8a;
pub const ANIM_SMRT_DREP_ZADA_A: i32 = 0x8c;
pub const ANIM_SMRT_DREP_BRICHO_A: i32 = 0x8e;
pub const ANIM_SMRT_DREP_HLAVA_ZEZADU: i32 = 0x90;
pub const ANIM_SMRT_DREP_HLAVA_ZEPREDU: i32 = 0x91;
pub const ANIM_ZASAH_SM_RAMENO_FR: i32 = 0xc4;
pub const ANIM_ZASAH_SM_RAMENO_BR: i32 = 0xc5;
pub const ANIM_ZASAH_SM_RAMENO_FL: i32 = 0xc6;
pub const ANIM_ZASAH_SM_RAMENO_BL: i32 = 0xc7;
pub const ANIM_ZASAH_SM_NOHA_R: i32 = 0xc8;
pub const ANIM_ZASAH_SM_NOHA_L: i32 = 0xc9;
pub const ANIM_ZASAH_SM_BRICHO: i32 = 0xca;
pub const ANIM_ZASAH_SM_ZADA: i32 = 0xcb;
pub const ANIM_ZASAH_SM_HLAVA_F: i32 = 0xcc;
pub const ANIM_ZASAH_SM_HLAVA_B: i32 = 0xcd;
pub const ANIM_BOJ_ZASAH_HL_D: i32 = 0xec;
pub const ANIM_BOJ_ZASAH_HL_L: i32 = 0xed;
pub const ANIM_BOJ_ZASAH_HL_R: i32 = 0xee;
pub const ANIM_BOJ_ZASAH_BR_L: i32 = 0xef;
pub const ANIM_BOJ_ZASAH_BR_R: i32 = 0xf0;
pub const ANIM_AUTO_RIDIC_STATIV: i32 = 0xf6;
pub const ANIM_AUTO_SPOL_STATIV: i32 = 0xf8;
pub const ANIM_AUTO_SM_NAS_FL: i32 = 0x10f;
pub const ANIM_USKOK_RIGHT_FRONT: i32 = 0x142;
pub const ANIM_USKOK_LEFT_BACK: i32 = 0x144;
pub const ANIM_USKOK_FRONT_LEFT: i32 = 0x146;
pub const ANIM_USKOK_BACK_RIGHT: i32 = 0x148;
pub const ANIM_TRAFFIC_PANIKA_DREP_DOLU: i32 = 0x14a;
pub const ANIM_TRAFFIC_PANIKA_DREP_STATIV: i32 = 0x14b;
pub const ANIM_TRAFFIC_PANIKA_DREP_NAHORU: i32 = 0x14c;
pub const ANIM_TRAFFIC_PANIKA_NA4_DOLU: i32 = 0x14d;
pub const ANIM_TRAFFIC_PANIKA_NA4_STATIV: i32 = 0x14e;
pub const ANIM_TRAFFIC_PANIKA_NA4_NAHORU: i32 = 0x14f;
pub const ANIM_TRAFFIC_PANIKA_LEH_DOLU: i32 = 0x150;
pub const ANIM_TRAFFIC_PANIKA_LEH_STATIV: i32 = 0x151;
pub const ANIM_TRAFFIC_PANIKA_LEH_NAHORU: i32 = 0x152;

// Road network & traffic car constants (`road_web.h`, `C_driver.h`, `C_trf_c.h`)
pub const NEARNODE_INDEX: u16 = 0x7fff;
pub const NEARNODE_FLAG: u16 = 0x8000;
pub const NEARNODE_NONE: u16 = 0xffff;

pub const LANE_NONE: u8 = 0;
pub const LANE_INNER: u8 = 1;
pub const LANE_TRAFFIC: u8 = 2;
pub const LANE_SIDE: u8 = 3;

pub const DRIVER_ORDER_PARK: u32 = 0x2;
pub const DRIVER_FLAGS_PARKED: u32 = 0x2;
pub const DRIVER_STATE_TURN_LEFT: u32 = 0x0100_0000;
pub const DRIVER_STATE_TURN_RIGHT: u32 = 0x0200_0000;

pub const TRAFFIC_RADAR_POLICE: u32 = 0xff00_9fff;
pub const TRAFFIC_RADAR_MAFIA: u32 = 0xffff_9f00;
pub const TRAFFIC_RADAR_CIVIL: u32 = 0xffb0_e0b0;
pub const SLEDF_ROBERTEK: u32 = 0x4;
pub const ENTITY_EVENT_UNDER_ATTACK: u32 = 1;

#[inline]
pub fn is_police_kind(kind: u8) -> bool {
    kind == TRAFFIC_KIND_POLICE_B || kind == TRAFFIC_KIND_POLICE_D
}

#[inline]
fn finite_or(v: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

// ============================================================================
// Math & Deterministic PRNG
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrafficRng {
    state: u32,
}

impl TrafficRng {
    pub fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    /// MSVC `rand()`-compatible 15-bit LCG (`0..=32767`).
    pub fn rand_u32(&mut self) -> u32 {
        self.state = self.state.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.state >> 16) & 0x7fff
    }

    /// Matches `rnd(int n)` (`C_actor.cpp` 0x408450).
    pub fn rnd_int(&mut self, n: i32) -> i32 {
        if n < 1 {
            return 0;
        }
        (self.rand_u32() % (n as u32)) as i32
    }

    /// Matches `rnd()` (`C_actor.cpp` 0x408470): `rand() / 32767.0f`.
    pub fn rnd_f32(&mut self) -> f32 {
        self.rand_u32() as f32 / 32767.0
    }
}

impl Default for TrafficRng {
    fn default() -> Self {
        Self::new(1)
    }
}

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

    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y
    }

    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y
    }

    pub fn magnitude(self) -> f32 {
        let sq = self.square();
        if !sq.is_finite() || sq <= 0.0 {
            0.0
        } else {
            sq.sqrt()
        }
    }

    pub fn normalize(&mut self) {
        let len = self.magnitude();
        if len > MRG_ZERO && len.is_finite() {
            self.x /= len;
            self.y /= len;
        }
    }

    /// Matches `S_vector2::DistanceToLine` (`I3d_math.h` 0x402570).
    pub fn distance_to_line(self, p: Self, dir: Self) -> f32 {
        let mut n = Self::new(-dir.y, dir.x);
        n.normalize();
        self.dot(n) - p.dot(n)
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

impl Mul<f32> for Vec2 {
    type Output = Self;
    fn mul(self, rhs: f32) -> Self {
        Self::new(self.x * rhs, self.y * rhs)
    }
}

/// Matches `AngleTo2` (`C_actor.cpp` 0x408490): signed angle in `[-PI, PI]`.
pub fn angle_to2(a: Vec2, b: Vec2) -> f32 {
    let aa = a.y.atan2(a.x);
    let ab = b.y.atan2(b.x);
    let mut angle = ab - aa;
    if !angle.is_finite() {
        return 0.0;
    }
    if angle < -PI {
        angle += TAU;
    }
    if angle > PI {
        angle -= TAU;
    }
    angle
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

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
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

    /// Matches `S_vector::Normalize` (`I3d_math.h`).
    pub fn normalize(&mut self) {
        if !self.x.is_finite() || !self.y.is_finite() || !self.z.is_finite() {
            *self = Self::UNIT_Z;
            return;
        }
        let sq = self.square();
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

    pub fn cross(self, rhs: Self) -> Self {
        Self::new(
            self.y * rhs.z - self.z * rhs.y,
            self.z * rhs.x - self.x * rhs.z,
            self.x * rhs.y - self.y * rhs.x,
        )
    }

    pub fn angle_to(self, rhs: Self) -> f32 {
        let m1 = self.magnitude();
        let m2 = rhs.magnitude();
        let denom = m1 * m2;
        if !denom.is_finite() || denom <= MRG_ZERO {
            return 0.0;
        }
        let c = (self.dot(rhs) / denom).clamp(-1.0, 1.0);
        c.acos()
    }

    /// Matches `S_vector::DistanceToLine` (`I3d_math.h`).
    pub fn distance_to_line(self, p: Self, dir: Self) -> f32 {
        let len_2 = dir.square();
        if !len_2.is_finite() || len_2 < MRG_ZERO {
            return -1e16;
        }
        let u = dir.dot(self - p) / len_2;
        (p + dir * u - self).magnitude()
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

/// Matches `RotateDir` (`C_actor.cpp` 0x4084d0).
pub fn rotate_dir(v: &mut Vec3, angle: f32) {
    let a = finite_or(angle, 0.0);
    let (s, c) = a.sin_cos();
    let nx = v.x * c - v.z * s;
    let nz = v.x * s + v.z * c;
    v.x = nx;
    v.y = 0.0;
    v.z = nz;
    v.normalize();
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub s: f32,
    pub v: Vec3,
}

impl Quat {
    pub const IDENTITY: Self = Self {
        s: 1.0,
        v: Vec3::ZERO,
    };

    pub fn make(axis: Vec3, angle: f32) -> Self {
        let a = finite_or(angle, 0.0) * 0.5;
        let (sin_h, cos_h) = a.sin_cos();
        let n = axis.normalized();
        Self {
            s: cos_h,
            v: n * sin_h,
        }
    }

    pub fn from_dir(dir: Vec3) -> Self {
        let mut d = dir;
        d.normalize();
        let yaw = d.x.atan2(d.z);
        Self::make(Vec3::UNIT_Y, yaw)
    }

    pub fn rotation_matrix(self) -> Mat4 {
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

impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4 {
    pub m: [[f32; 4]; 4],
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

    pub fn from_pos_dir_scale(pos: Vec3, dir: Vec3, scale: Vec3) -> Self {
        let mut fwd = dir;
        fwd.normalize();
        let mut right = Vec3::UNIT_Y.cross(fwd);
        if right.square() < MRG_ZERO {
            right = Vec3::new(1.0, 0.0, 0.0);
        } else {
            right.normalize();
        }
        let up = fwd.cross(right).normalized();
        let sx = finite_or(scale.x, 1.0);
        let sy = finite_or(scale.y, 1.0);
        let sz = finite_or(scale.z, 1.0);
        Self {
            m: [
                [right.x * sx, right.y * sx, right.z * sx, 0.0],
                [up.x * sy, up.y * sy, up.z * sy, 0.0],
                [fwd.x * sz, fwd.y * sz, fwd.z * sz, 0.0],
                [pos.x, pos.y, pos.z, 1.0],
            ],
        }
    }

    pub fn row_vec3(&self, row: usize) -> Vec3 {
        if row < 4 {
            Vec3::new(self.m[row][0], self.m[row][1], self.m[row][2])
        } else {
            Vec3::ZERO
        }
    }

    /// Affine 4x4 matrix inversion (row-vector convention), returning identity if singular.
    pub fn inverse(&self) -> Self {
        let a00 = self.m[0][0];
        let a01 = self.m[0][1];
        let a02 = self.m[0][2];
        let a10 = self.m[1][0];
        let a11 = self.m[1][1];
        let a12 = self.m[1][2];
        let a20 = self.m[2][0];
        let a21 = self.m[2][1];
        let a22 = self.m[2][2];

        let c00 = a11 * a22 - a12 * a21;
        let c01 = -(a10 * a22 - a12 * a20);
        let c02 = a10 * a21 - a11 * a20;
        let det = a00 * c00 + a01 * c01 + a02 * c02;
        if !det.is_finite() || det.abs() <= MRG_ZERO {
            return Self::IDENTITY;
        }
        let inv_det = 1.0 / det;
        let r00 = c00 * inv_det;
        let r10 = c01 * inv_det;
        let r20 = c02 * inv_det;
        let r01 = -(a01 * a22 - a02 * a21) * inv_det;
        let r11 = (a00 * a22 - a02 * a20) * inv_det;
        let r21 = -(a00 * a21 - a01 * a20) * inv_det;
        let r02 = (a01 * a12 - a02 * a11) * inv_det;
        let r12 = -(a00 * a12 - a02 * a10) * inv_det;
        let r22 = (a00 * a11 - a01 * a10) * inv_det;

        let tx = self.m[3][0];
        let ty = self.m[3][1];
        let tz = self.m[3][2];
        let itx = -(tx * r00 + ty * r10 + tz * r20);
        let ity = -(tx * r01 + ty * r11 + tz * r21);
        let itz = -(tx * r02 + ty * r12 + tz * r22);

        Self {
            m: [
                [r00, r01, r02, 0.0],
                [r10, r11, r12, 0.0],
                [r20, r21, r22, 0.0],
                [itx, ity, itz, 1.0],
            ],
        }
    }
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

// ============================================================================
// Shared World, Frame, Animation, WebPath, and Collision Abstractions
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct ModelFrame {
    pub id: u32,
    pub name: String,
    pub file_name: String,
    pub parent_id: Option<u32>,
    pub pos: Vec3,
    pub dir: Vec3,
    pub rot: Quat,
    pub scale: Vec3,
    pub matrix: Mat4,
    pub on: bool,
    pub render_number: u32,
    pub sector_id: u32,
    pub actor_owner: Option<u32>,
    pub has_base_visual: bool,
    pub base_alpha: f32,
    pub neck_frame_id: Option<u32>,
    pub neck_pos: Vec3,
    pub neck_scale: Vec3,
    pub neck_pose_dir: Vec3,
    pub has_neck_pose: bool,
    pub back1_property: Option<String>,
    pub has_r_hand: bool,
    pub anim_stopped: bool,
    pub tick_count: u32,
    pub user_data: u32,
}

impl ModelFrame {
    pub fn new(id: u32, name: &str, file_name: &str) -> Self {
        Self {
            id,
            name: name.to_string(),
            file_name: file_name.to_string(),
            parent_id: None,
            pos: Vec3::ZERO,
            dir: Vec3::UNIT_Z,
            rot: Quat::IDENTITY,
            scale: Vec3::new(1.0, 1.0, 1.0),
            matrix: Mat4::IDENTITY,
            on: false,
            render_number: 0,
            sector_id: 0,
            actor_owner: None,
            has_base_visual: true,
            base_alpha: 1.0,
            neck_frame_id: Some(id.saturating_add(100_000)),
            neck_pos: Vec3::new(0.0, 1.5, 0.0),
            neck_scale: Vec3::new(1.0, 1.0, 1.0),
            neck_pose_dir: Vec3::UNIT_Z,
            has_neck_pose: false,
            back1_property: None,
            has_r_hand: true,
            anim_stopped: false,
            tick_count: 0,
            user_data: 0,
        }
    }

    pub fn update(&mut self) {
        self.rot = Quat::from_dir(self.dir);
        self.matrix = Mat4::from_pos_dir_scale(self.pos, self.dir, self.scale);
    }

    pub fn world_pos(&self) -> Vec3 {
        self.pos
    }

    pub fn world_dir(&self) -> Vec3 {
        self.dir.normalized()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimInfoEntry {
    pub id: i32,
    pub name: String,
    pub length_ms: u32,
    pub track_id: i32,
    pub track_end: Vec3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimMachine {
    pub active: bool,
    pub model_id: Option<u32>,
    pub element_idx: Option<usize>,
    pub current_anim_name: String,
    pub once: bool,
    pub anim_time_ms: u32,
    pub anim_length_ms: u32,
    pub track: i32,
    pub prev_track: i32,
    pub track_offset: Vec3,
    pub ext_on: bool,
    pub ext_id: u16,
    pub ext_anim_name: String,
    pub ext_fade_speed: f32,
}

impl AnimMachine {
    pub fn new() -> Self {
        Self {
            active: false,
            model_id: None,
            element_idx: None,
            current_anim_name: String::new(),
            once: false,
            anim_time_ms: 0,
            anim_length_ms: 1000,
            track: -1,
            prev_track: -1,
            track_offset: Vec3::ZERO,
            ext_on: false,
            ext_id: 0xffff,
            ext_anim_name: String::new(),
            ext_fade_speed: 0.0,
        }
    }

    pub fn init_for_element(&mut self, element_idx: usize, model_id: Option<u32>) {
        self.active = true;
        self.model_id = model_id;
        self.element_idx = Some(element_idx);
        self.track = -1;
        self.prev_track = -1;
        self.ext_on = false;
        self.ext_id = 0xffff;
        self.track_offset = Vec3::ZERO;
    }

    pub fn init_for_model(&mut self, model_id: u32) {
        self.active = true;
        self.model_id = Some(model_id);
        self.element_idx = None;
        self.track = -1;
        self.prev_track = -1;
        self.ext_on = false;
        self.ext_id = 0xffff;
        self.track_offset = Vec3::ZERO;
    }

    pub fn set_anim(&mut self, name: &str, once: bool, length_ms: u32, track_id: i32) {
        self.active = true;
        self.current_anim_name = name.to_string();
        self.once = once;
        self.anim_time_ms = 0;
        self.anim_length_ms = length_ms;
        self.prev_track = self.track;
        self.track = track_id;
        self.track_offset = Vec3::ZERO;
    }

    pub fn set_extended_anim(&mut self, name: &str, ext_id: u16) {
        self.ext_on = true;
        self.ext_anim_name = name.to_string();
        self.ext_id = ext_id;
        self.ext_fade_speed = 0.0;
    }

    pub fn del_extended_anim(&mut self, speed: f32) {
        self.ext_on = false;
        self.ext_id = 0xffff;
        self.ext_fade_speed = speed;
    }

    pub fn stop_anims(&mut self) {
        self.active = false;
        self.track = -1;
        self.prev_track = -1;
        self.ext_on = false;
        self.ext_id = 0xffff;
    }

    pub fn tick(&mut self, time_ms: u32) -> u32 {
        if !self.active {
            return 0;
        }
        self.anim_time_ms = self.anim_time_ms.saturating_add(time_ms);
        if self.once && self.anim_time_ms >= self.anim_length_ms {
            self.track = -1;
            self.prev_track = -1;
            ANIMTICK_END
        } else {
            0
        }
    }
}

impl Default for AnimMachine {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DynCollObject {
    pub coll_type: u32,
    pub bsphere_pos: Vec3,
    pub bsphere_radius: f32,
    pub bbox_min: Vec3,
    pub bbox_max: Vec3,
    pub inv_matrix: Mat4,
    pub owner_actor_id: u32,
    pub flags: u32,
    pub frame_id: u32,
}

impl Default for DynCollObject {
    fn default() -> Self {
        Self {
            coll_type: 0,
            bsphere_pos: Vec3::ZERO,
            bsphere_radius: 0.0,
            bbox_min: Vec3::ZERO,
            bbox_max: Vec3::ZERO,
            inv_matrix: Mat4::IDENTITY,
            owner_actor_id: 0,
            flags: 0,
            frame_id: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct UsingObject {
    pub pos: Vec3,
    pub radius_sq: f32,
    pub flags: u32,
    pub frame_id: u32,
    pub actor_id: u32,
    pub item_id: u16,
    pub ammo_loaded: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WebConn {
    pub node: usize,
    pub flags: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WebNode {
    pub pos: Vec3,
    pub flags: u16,
    pub width_cm: u16,
    pub conns: Vec<WebConn>,
}

impl WebNode {
    pub fn width_m(&self) -> f32 {
        self.width_cm as f32 / 100.0
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct WebPath {
    pub nodes: Vec<WebNode>,
}

impl WebPath {
    pub fn get_near_node(&self, pos: Vec3, max_dist: f32, flags: u16) -> Option<usize> {
        let mut best: Option<usize> = None;
        let mut best_sq = if max_dist > 0.0 && max_dist.is_finite() {
            max_dist * max_dist
        } else {
            f32::MAX
        };
        for (idx, node) in self.nodes.iter().enumerate() {
            if (node.flags & flags) == 0 {
                continue;
            }
            let d2 = (node.pos - pos).square();
            if d2 < best_sq {
                best_sq = d2;
                best = Some(idx);
            }
        }
        best
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RailEntry {
    pub wagon: u32,
    pub entry: u32,
    pub pos: Vec3,
    pub dir: Vec3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaxiPoint {
    pub name: String,
    pub pos: Vec3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VoiceDef {
    pub sounds: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScreamEvent {
    pub voice_type: usize,
    pub voice_id: i32,
    pub sound_file: String,
    pub pos: Vec3,
    pub near_range: f32,
    pub far_range: f32,
    pub mid: f32,
    pub mid_vol: f32,
    pub volume: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GameItem {
    pub id: u16,
    pub ammo_loaded: i32,
    pub ammo_spare: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpawnedEntity {
    pub actor_id: u32,
    pub model_id: u32,
    pub name: String,
    pub human_type: u32,
    pub voice_type: u8,
    pub morale: f32,
    pub aggresivity: f32,
    pub sight: f32,
    pub speed: f32,
    pub shooting: f32,
    pub energy: f32,
    pub score_bonus: bool,
    pub item: Option<GameItem>,
    pub script_source: Option<String>,
    pub traffic_element_idx: Option<usize>,
    pub hit_forwarded: bool,
    pub physics_weight: Option<f32>,
    pub physics_friction: Option<f32>,
    pub group_id: Option<u32>,
    pub seat_index: Option<i32>,
    pub under_attack_by: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PoliceActionCall {
    pub target_human_id: u32,
    pub mode: u32,
    pub actors: Vec<u32>,
    pub known: bool,
    pub reach: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorldActor {
    pub id: u32,
    pub actor_type: i32,
    pub act_state: i32,
    pub frame_id: u32,
    pub parent_id: Option<u32>,
    pub pos: Vec3,
    pub dir: Vec3,
    pub velocity: Vec3,
    pub speed: f32,
    pub is_metro: bool,
    pub driver_owner_id: Option<u32>,
    pub seat0_mass: f32,
    pub neck_frame_id: Option<u32>,
    pub chces_me_sejmout_hit: bool,
    pub possible_coll_hit_car: Option<(u32, f32)>,
    pub hierarchy_coll_hit: bool,
}

impl WorldActor {
    pub fn new(id: u32, actor_type: i32, pos: Vec3, dir: Vec3) -> Self {
        Self {
            id,
            actor_type,
            act_state: ACTSTATE_ACTIVE,
            frame_id: id,
            parent_id: None,
            pos,
            dir,
            velocity: Vec3::ZERO,
            speed: 0.0,
            is_metro: false,
            driver_owner_id: None,
            seat0_mass: 0.0,
            neck_frame_id: Some(id.saturating_add(200_000)),
            chces_me_sejmout_hit: false,
            possible_coll_hit_car: None,
            hierarchy_coll_hit: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PedestrianWorld {
    pub camera_pos: Vec3,
    pub camera_dir: Vec3,
    pub player_speed: f32,
    pub player_actor_id: Option<u32>,
    pub player_car_id: Option<u32>,
    pub player_wanted_count: i32,
    pub shvestky_active: bool,
    pub police_can_greet: bool,
    pub don_ocas_actor_id: u32,
    pub render_number: u32,
    pub weather_rain_on: bool,
    pub score_on: bool,
    pub score: i32,
    pub particles_option: i32,
    pub game_sounds_option: i32,
    pub game_effects_option: i32,
    pub speech_volume: f32,
    pub sound_enabled: bool,
    pub ground_y: Option<f32>,
    pub ground_material: i32,
    pub los_blocked: bool,
    pub sphere_coll_hit: Option<Vec3>,
    pub rail_accept_board: bool,
    pub taxi_script_template: Option<String>,
    pub web_path: WebPath,
    pub roads: RoadNetwork,
    pub frames: Vec<ModelFrame>,
    pub actors: Vec<WorldActor>,
    pub taxi_points: Vec<TaxiPoint>,
    pub voices: Vec<VoiceDef>,
    pub anim_table: Vec<AnimInfoEntry>,
    pub dyn_coll_active: Vec<u32>,
    pub dyn_coll_updates: u32,
    pub using_objects: Vec<u32>,
    pub shadow_frames: Vec<(u32, u32)>,
    pub screams: Vec<ScreamEvent>,
    pub spawned_entities: Vec<SpawnedEntity>,
    pub do_rici_actors: Vec<u32>,
    pub police_action_calls: Vec<PoliceActionCall>,
    pub npc_kill_events: Vec<String>,
    pub blood_events: Vec<(Vec3, Vec3)>,
    pub splash_particles: Vec<Vec3>,
    pub splash_sounds: Vec<Vec3>,
    pub rail_boarded: Vec<(u32, u32, u32)>,
    pub stored_models: Vec<u32>,
    pub released_models: Vec<u32>,
    pub next_na_sracky_calls: Vec<Option<u32>>,
    pub taxi_passenger_id: Option<u32>,
    pub next_frame_id: u32,
    pub next_actor_id: u32,
    pub rng: TrafficRng,
}

impl PedestrianWorld {
    pub fn new() -> Self {
        Self {
            camera_pos: Vec3::ZERO,
            camera_dir: Vec3::UNIT_Z,
            player_speed: 0.0,
            player_actor_id: None,
            player_car_id: None,
            player_wanted_count: 0,
            shvestky_active: true,
            police_can_greet: true,
            don_ocas_actor_id: 9001,
            render_number: 1,
            weather_rain_on: false,
            score_on: false,
            score: 0,
            particles_option: OPTION_MEDIUM,
            game_sounds_option: OPTION_MEDIUM,
            game_effects_option: OPTION_MEDIUM,
            speech_volume: 1.0,
            sound_enabled: true,
            ground_y: Some(0.0),
            ground_material: MAT_SIDEWALK,
            los_blocked: false,
            sphere_coll_hit: None,
            rail_accept_board: true,
            taxi_script_template: Some(
                "taxi target=%s label=%s min=%d d2=%d d2b=%d a=%d b=%d c=%d min2=%d".to_string(),
            ),
            web_path: WebPath::default(),
            roads: RoadNetwork::default(),
            frames: Vec::new(),
            actors: Vec::new(),
            taxi_points: Vec::new(),
            voices: Vec::new(),
            anim_table: default_anim_table(),
            dyn_coll_active: Vec::new(),
            dyn_coll_updates: 0,
            using_objects: Vec::new(),
            shadow_frames: Vec::new(),
            screams: Vec::new(),
            spawned_entities: Vec::new(),
            do_rici_actors: Vec::new(),
            police_action_calls: Vec::new(),
            npc_kill_events: Vec::new(),
            blood_events: Vec::new(),
            splash_particles: Vec::new(),
            splash_sounds: Vec::new(),
            rail_boarded: Vec::new(),
            stored_models: Vec::new(),
            released_models: Vec::new(),
            next_na_sracky_calls: Vec::new(),
            taxi_passenger_id: None,
            next_frame_id: 1000,
            next_actor_id: 5000,
            rng: TrafficRng::new(1337),
        }
    }

    pub fn add_frame(&mut self, frame: ModelFrame) -> u32 {
        let id = frame.id;
        self.frames.push(frame);
        id
    }

    pub fn find_frame(&self, frame_id: u32) -> Option<&ModelFrame> {
        self.frames.iter().find(|f| f.id == frame_id)
    }

    pub fn find_frame_mut(&mut self, frame_id: u32) -> Option<&mut ModelFrame> {
        self.frames.iter_mut().find(|f| f.id == frame_id)
    }

    pub fn find_actor(&self, actor_id: u32) -> Option<&WorldActor> {
        self.actors.iter().find(|a| a.id == actor_id)
    }

    pub fn duplicate_frame(&mut self, src_id: u32) -> Option<u32> {
        let mut cloned = self.find_frame(src_id)?.clone();
        self.next_frame_id = self.next_frame_id.wrapping_add(1);
        let new_id = self.next_frame_id;
        cloned.id = new_id;
        self.frames.push(cloned);
        Some(new_id)
    }

    pub fn alloc_actor_id(&mut self) -> u32 {
        self.next_actor_id = self.next_actor_id.wrapping_add(1);
        self.next_actor_id
    }

    pub fn add_shadow(&mut self, frame_id: u32, shadow_model: u32) {
        self.del_shadow(frame_id);
        self.shadow_frames.push((frame_id, shadow_model));
    }

    pub fn del_shadow(&mut self, frame_id: u32) {
        self.shadow_frames.retain(|(fid, _)| *fid != frame_id);
    }

    pub fn dyn_insert(&mut self, frame_id: u32) {
        if !self.dyn_coll_active.contains(&frame_id) {
            self.dyn_coll_active.push(frame_id);
        }
    }

    pub fn dyn_erase(&mut self, frame_id: u32) {
        self.dyn_coll_active.retain(|id| *id != frame_id);
    }

    pub fn add_using_object(&mut self, frame_id: u32) {
        if !self.using_objects.contains(&frame_id) {
            self.using_objects.push(frame_id);
        }
    }

    pub fn del_using_object(&mut self, frame_id: u32) {
        self.using_objects.retain(|id| *id != frame_id);
    }

    pub fn test_ground(&self, from: Vec3, dy: f32) -> Option<(Vec3, i32)> {
        let gy = self.ground_y?;
        let bottom = from.y + dy;
        if gy <= from.y && gy >= bottom {
            Some((Vec3::new(from.x, gy, from.z), self.ground_material))
        } else {
            None
        }
    }

    pub fn anim_info(&self, anim_id: i32) -> Option<&AnimInfoEntry> {
        self.anim_table.iter().find(|a| a.id == anim_id)
    }
}

impl Default for PedestrianWorld {
    fn default() -> Self {
        Self::new()
    }
}

fn default_anim_table() -> Vec<AnimInfoEntry> {
    vec![
        AnimInfoEntry {
            id: ANIM_BREATH01A,
            name: "breath01a.i3d".to_string(),
            length_ms: 1000,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_RUN1,
            name: "run1.i3d".to_string(),
            length_ms: 800,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_LEFT1,
            name: "left1.i3d".to_string(),
            length_ms: 600,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_RIGHT1,
            name: "right1.i3d".to_string(),
            length_ms: 600,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_STRAFL1,
            name: "strafL1.i3d".to_string(),
            length_ms: 700,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_PLACHTENI,
            name: "!plachteni.i3d".to_string(),
            length_ms: 1000,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_SMRT_PAD_DOZADU,
            name: "smrt pad dozadu.I3D".to_string(),
            length_ms: 900,
            track_id: 1,
            track_end: Vec3::new(0.0, 0.0, -1.5),
        },
        AnimInfoEntry {
            id: ANIM_SMRT_PAD_VLEVO,
            name: "smrt pad vlevo.I3D".to_string(),
            length_ms: 900,
            track_id: 2,
            track_end: Vec3::new(-1.5, 0.0, 0.0),
        },
        AnimInfoEntry {
            id: ANIM_SMRT_PAD_VPRAVO,
            name: "smrt pad vpravo.I3D".to_string(),
            length_ms: 900,
            track_id: 3,
            track_end: Vec3::new(1.5, 0.0, 0.0),
        },
        AnimInfoEntry {
            id: ANIM_SMRT_PAD_END_A,
            name: "smrt pad end A.I3D".to_string(),
            length_ms: 800,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_SMRT_PAD_END_B,
            name: "smrt pad end B.I3D".to_string(),
            length_ms: 800,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_SMRT_PAD_END_VSTAVANI,
            name: "smrt pad end vstavani.I3D".to_string(),
            length_ms: 1100,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_SMRT_PAD_DOPREDU_A,
            name: "smrt pad dopredu A.i3d".to_string(),
            length_ms: 900,
            track_id: 4,
            track_end: Vec3::new(0.0, 0.0, 1.5),
        },
        AnimInfoEntry {
            id: ANIM_SMRT_PAD_DOPREDU_B,
            name: "smrt pad dopredu B.i3d".to_string(),
            length_ms: 900,
            track_id: 5,
            track_end: Vec3::new(0.0, 0.0, 1.5),
        },
        AnimInfoEntry {
            id: ANIM_SMRT_PAD_DOPREDU_C,
            name: "smrt pad dopredu C.i3d".to_string(),
            length_ms: 900,
            track_id: 6,
            track_end: Vec3::new(0.0, 0.0, 1.5),
        },
        AnimInfoEntry {
            id: ANIM_TRAFFIC_PANIKA_DREP_DOLU,
            name: "x panika drep dolu.i3d".to_string(),
            length_ms: 600,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_TRAFFIC_PANIKA_DREP_STATIV,
            name: "x panika drep stativ.i3d".to_string(),
            length_ms: 1000,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_TRAFFIC_PANIKA_DREP_NAHORU,
            name: "x panika drep nahoru.i3d".to_string(),
            length_ms: 600,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_TRAFFIC_PANIKA_NA4_DOLU,
            name: "x panika na4 dolu.i3d".to_string(),
            length_ms: 600,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_TRAFFIC_PANIKA_NA4_STATIV,
            name: "x panika na4 stativ.i3d".to_string(),
            length_ms: 1000,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_TRAFFIC_PANIKA_NA4_NAHORU,
            name: "x panika na4 nahoru.i3d".to_string(),
            length_ms: 600,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_TRAFFIC_PANIKA_LEH_DOLU,
            name: "x panika leh dolu.i3d".to_string(),
            length_ms: 600,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_TRAFFIC_PANIKA_LEH_STATIV,
            name: "x panika leh stativ.i3d".to_string(),
            length_ms: 1000,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_TRAFFIC_PANIKA_LEH_NAHORU,
            name: "x panika leh nahoru.i3d".to_string(),
            length_ms: 600,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_USKOK_RIGHT_FRONT,
            name: "Uskok Right Front.I3D".to_string(),
            length_ms: 700,
            track_id: 10,
            track_end: Vec3::new(1.0, 0.0, 0.5),
        },
        AnimInfoEntry {
            id: ANIM_USKOK_RIGHT_FRONT + 1,
            name: "Uskok Left Front.I3D".to_string(),
            length_ms: 700,
            track_id: 11,
            track_end: Vec3::new(-1.0, 0.0, 0.5),
        },
        AnimInfoEntry {
            id: ANIM_USKOK_LEFT_BACK,
            name: "Uskok Left Back.I3D".to_string(),
            length_ms: 700,
            track_id: 12,
            track_end: Vec3::new(-1.0, 0.0, -0.5),
        },
        AnimInfoEntry {
            id: ANIM_USKOK_LEFT_BACK + 1,
            name: "Uskok Right Back.I3D".to_string(),
            length_ms: 700,
            track_id: 13,
            track_end: Vec3::new(1.0, 0.0, -0.5),
        },
        AnimInfoEntry {
            id: ANIM_USKOK_FRONT_LEFT,
            name: "Uskok Front Left.I3D".to_string(),
            length_ms: 700,
            track_id: 14,
            track_end: Vec3::new(-0.5, 0.0, 1.0),
        },
        AnimInfoEntry {
            id: ANIM_USKOK_FRONT_LEFT + 1,
            name: "Uskok Back Left.I3D".to_string(),
            length_ms: 700,
            track_id: 15,
            track_end: Vec3::new(-0.5, 0.0, -1.0),
        },
        AnimInfoEntry {
            id: ANIM_USKOK_BACK_RIGHT,
            name: "Uskok Back Right.I3D".to_string(),
            length_ms: 700,
            track_id: 16,
            track_end: Vec3::new(0.5, 0.0, -1.0),
        },
        AnimInfoEntry {
            id: ANIM_USKOK_BACK_RIGHT + 1,
            name: "Uskok Front Right.I3D".to_string(),
            length_ms: 700,
            track_id: 17,
            track_end: Vec3::new(0.5, 0.0, 1.0),
        },
        AnimInfoEntry {
            id: ANIM_ZASAH_SM_BRICHO,
            name: "zasah Sm bricho.i3d".to_string(),
            length_ms: 500,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_ZASAH_SM_ZADA,
            name: "zasah Sm zada.i3d".to_string(),
            length_ms: 500,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_ZASAH_SM_HLAVA_F,
            name: "zasah Sm hlava F.i3d".to_string(),
            length_ms: 500,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_ZASAH_SM_HLAVA_B,
            name: "zasah Sm hlava B.i3d".to_string(),
            length_ms: 500,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_BOJ_ZASAH_HL_D,
            name: "boj zasah hl D.i3d".to_string(),
            length_ms: 450,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_BOJ_ZASAH_HL_L,
            name: "boj zasah hl L.i3d".to_string(),
            length_ms: 450,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_BOJ_ZASAH_HL_R,
            name: "boj zasah hl R.i3d".to_string(),
            length_ms: 450,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_BOJ_ZASAH_BR_L,
            name: "boj zasah br L.i3d".to_string(),
            length_ms: 450,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_BOJ_ZASAH_BR_R,
            name: "boj zasah br R.i3d".to_string(),
            length_ms: 450,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_SMRT_STOJ_ZADA_A,
            name: "smrt stoj zada A.I3D".to_string(),
            length_ms: 900,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_SMRT_STOJ_BRICHO_A,
            name: "smrt stoj bricho A.i3d".to_string(),
            length_ms: 900,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_SMRT_STOJ_HLAVA_ZEZADU,
            name: "smrt stoj hlava zezadu.i3d".to_string(),
            length_ms: 900,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_SMRT_STOJ_HLAVA_ZEPREDU,
            name: "smrt stoj hlava zepredu.I3D".to_string(),
            length_ms: 900,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_SMRT_DREP_ZADA_A,
            name: "smrt drep zada A.I3D".to_string(),
            length_ms: 900,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_SMRT_DREP_BRICHO_A,
            name: "smrt drep bricho A.I3D".to_string(),
            length_ms: 900,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_SMRT_DREP_HLAVA_ZEZADU,
            name: "smrt drep hlava zezadu.I3D".to_string(),
            length_ms: 900,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
        AnimInfoEntry {
            id: ANIM_SMRT_DREP_HLAVA_ZEPREDU,
            name: "smrt drep hlava zepredu.I3D".to_string(),
            length_ms: 900,
            track_id: -1,
            track_end: Vec3::ZERO,
        },
    ]
}

fn get_anim_id_for_death(part: u32, standing: bool, own_dir: Vec3, hit_dir: Vec3) -> i32 {
    let from_behind = hit_dir.angle_to(own_dir) < FRAC_PI_2;
    if standing {
        if part == HIT_PART_HEAD {
            if from_behind {
                ANIM_SMRT_STOJ_HLAVA_ZEZADU
            } else {
                ANIM_SMRT_STOJ_HLAVA_ZEPREDU
            }
        } else if from_behind {
            ANIM_SMRT_STOJ_ZADA_A
        } else {
            ANIM_SMRT_STOJ_BRICHO_A
        }
    } else if part == HIT_PART_HEAD {
        if from_behind {
            ANIM_SMRT_DREP_HLAVA_ZEZADU
        } else {
            ANIM_SMRT_DREP_HLAVA_ZEPREDU
        }
    } else if from_behind {
        ANIM_SMRT_DREP_ZADA_A
    } else {
        ANIM_SMRT_DREP_BRICHO_A
    }
}

// ============================================================================
// C_traffic_element (17 assigned functions)
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct TrafficElement {
    pub dead: bool,
    pub generator_id: Option<u32>,
    pub machine_idx: Option<usize>,
    pub active: bool,
    pub pos: Vec3,
    pub dir: Vec3,
    pub velocity: Vec3,
    pub anim_pos: Vec3,
    pub frame_id: Option<u32>,
    pub dog_head_id: Option<u32>,
    pub max_dist: f32,
    pub umbrella_id: Option<u32>,
    pub visible: bool,
    pub dist: f32,
    pub keep_alive: i32,
    pub invisible_time: i32,
    pub node: usize,
    pub target: Vec3,
    pub node_width: f32,
    pub fall_speed: f32,
    pub no_ground_count: i32,
    pub prev_node: usize,
    pub way: [Vec3; 3],
    pub way_dir: Vec3,
    pub num_way: i32,
    pub detour: bool,
    pub has_base: bool,
    pub alpha: f32,
    pub alpha_dir: i32,
    pub coll: DynCollObject,
    pub inv_matrix: Mat4,
    pub coll_wait: i32,
    pub in_coll: bool,
    pub scale: f32,
    pub model_type: [u8; 3],
    pub energy: f32,
    pub anim: i32,
    pub anim_next: i32,
    pub anim_after: i32,
    pub anim_once: bool,
    pub anim_after_once: bool,
    pub anim_time: i32,
    pub anim_end: Vec3,
    pub ground_timer: i32,
    pub has_neck_pose: bool,
    pub look_at_frame: Option<u32>,
    pub neck_reset: bool,
    pub wait_time: i32,
    pub line_walk: bool,
    pub running: bool,
    pub turning: bool,
    pub fleeing: bool,
    pub panic_time: i32,
    pub mega_panic: u8,
    pub made_human: bool,
    pub car_id: Option<u32>,
    pub hit_car_id: Option<u32>,
    pub hit_wait: bool,
    pub walk: i32,
    pub target_human_id: Option<u32>,
    pub using_object: UsingObject,
    pub web_flags: u16,
    pub voice: u8,
    pub greet_timer: i32,
    pub may_greet: bool,
    pub greeted: bool,
    pub waving: bool,
    pub on_sidewalk: bool,
}

/// Parameters for `TrafficElement::hit` / `TrafficElement::create_mafianos`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PedHitParams {
    pub hit_type: i32,
    pub hit_dir: Vec3,
    pub part: u32,
    pub attacker_id: Option<u32>,
    pub hit_damage: f32,
}

enum PedAvoidOutcome {
    Clear,
    Blocked,
    AbortTick,
}

impl Default for TrafficElement {
    fn default() -> Self {
        Self::new()
    }
}

impl TrafficElement {
    /// Port of `C_traffic_element::C_traffic_element` (`Game.exe` RVA `0x513a0`, VA `0x004513a0`).
    pub fn new() -> Self {
        Self {
            dead: false,
            generator_id: None,
            machine_idx: None,
            active: false,
            pos: Vec3::ZERO,
            dir: Vec3::UNIT_Z,
            velocity: Vec3::ZERO,
            anim_pos: Vec3::ZERO,
            frame_id: None,
            dog_head_id: None,
            max_dist: 90.0,
            umbrella_id: None,
            visible: false,
            dist: 0.0,
            keep_alive: 0,
            invisible_time: 0,
            node: 0,
            target: Vec3::ZERO,
            node_width: 1.0,
            fall_speed: -1.0,
            no_ground_count: 0,
            prev_node: 0,
            way: [Vec3::ZERO; 3],
            way_dir: Vec3::UNIT_Z,
            num_way: -1,
            detour: false,
            has_base: false,
            alpha: 1.0,
            alpha_dir: 0,
            coll: DynCollObject::default(),
            inv_matrix: Mat4::IDENTITY,
            coll_wait: 0,
            in_coll: false,
            scale: 1.0,
            model_type: [0, 0, 0],
            energy: 60.0,
            anim: 0,
            anim_next: 0,
            anim_after: 0,
            anim_once: false,
            anim_after_once: true,
            anim_time: 0,
            anim_end: Vec3::ZERO,
            ground_timer: 0,
            has_neck_pose: false,
            look_at_frame: None,
            neck_reset: false,
            wait_time: 0,
            line_walk: false,
            running: false,
            turning: false,
            fleeing: false,
            panic_time: 0,
            mega_panic: 0,
            made_human: false,
            car_id: None,
            hit_car_id: None,
            hit_wait: false,
            walk: 0,
            target_human_id: None,
            using_object: UsingObject::default(),
            web_flags: WEBF_PEDESTRIAN,
            voice: HUMAN_VOICE_TRAFFIC_MALE,
            greet_timer: 0,
            may_greet: false,
            greeted: false,
            waving: false,
            on_sidewalk: false,
        }
    }

    pub fn end_mavani_na_taxi(&mut self, anims: &mut [AnimMachine]) {
        if let Some(midx) = self.machine_idx {
            if let Some(m) = anims.get_mut(midx) {
                if m.ext_id == WAVE_ANIM_ID {
                    m.del_extended_anim(4.0);
                }
            }
        }
        self.waving = false;
    }

    /// Helper: `C_traffic_element::SetNewNode` (used by `ObejdiTuPicovinu`, `Tick`, `AddFreePersonFromCar`).
    pub fn set_new_node(
        &mut self,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) -> bool {
        if self.num_way > -1 {
            self.num_way -= 1;
            if self.num_way < 0 {
                if self.target_human_id.is_some() {
                    self.running = false;
                    self.wait_time = 3000;
                    let vid = world.rng.rnd_int(3) + VOICE_CALL_POLICE;
                    gen.element_new_scream(
                        self.voice as usize,
                        vid,
                        self.pos,
                        ScreamRange::new(1.0, 30.0, 0.4, 0.5),
                        world,
                    );
                    self.target_human_id = None;
                    return true;
                }
                if self.car_id.is_some() {
                    self.set_alpha(1.0, world);
                    self.car_id = None;
                    return true;
                }
                if self.detour {
                    if let Some(wn) = world.web_path.nodes.get(self.node) {
                        self.target = wn.pos;
                        self.node_width = wn.width_m();
                    }
                    return true;
                }
                if let Some(n) = world.web_path.get_near_node(self.pos, -1.0, self.web_flags) {
                    self.node = n;
                    if let Some(wn) = world.web_path.nodes.get(n) {
                        self.target = wn.pos;
                        self.node_width = wn.width_m();
                    }
                    return true;
                }
            } else if let Some(wp) = self.way.get(self.num_way as usize) {
                self.target = *wp;
            }
            return true;
        }

        let Some(cur_node) = world.web_path.nodes.get(self.node) else {
            return false;
        };
        let conns = cur_node.conns.clone();

        if self.fleeing {
            let away = self.pos - gen.last_panic;
            let mut best = 10.0_f32;
            for conn in conns.iter().rev() {
                if (self.web_flags & conn.flags) != 0 {
                    if let Some(other) = world.web_path.nodes.get(conn.node) {
                        let a = (other.pos - self.pos).angle_to(away);
                        if a < best {
                            best = a;
                            self.prev_node = self.node;
                            self.node = conn.node;
                            self.target = other.pos;
                        }
                    }
                }
            }
            if best > 5.0 {
                std::mem::swap(&mut self.node, &mut self.prev_node);
                if let Some(wn) = world.web_path.nodes.get(self.node) {
                    self.target = wn.pos;
                }
            }
        } else {
            let mut cnt = 0_i32;
            for conn in conns.iter().rev() {
                if (self.web_flags & conn.flags) != 0 && conn.node != self.prev_node {
                    cnt += 1;
                }
            }
            if cnt > 0 {
                let mut r = world.rng.rnd_int(cnt);
                for conn in conns.iter().rev() {
                    if (self.web_flags & conn.flags) != 0 && conn.node != self.prev_node {
                        if r == 0 {
                            self.prev_node = self.node;
                            self.node = conn.node;
                            if let Some(wn) = world.web_path.nodes.get(self.node) {
                                self.target = wn.pos;
                            }
                            break;
                        }
                        r -= 1;
                    }
                }
            } else {
                std::mem::swap(&mut self.node, &mut self.prev_node);
                if let Some(wn) = world.web_path.nodes.get(self.node) {
                    self.target = wn.pos;
                }
            }
        }

        if let (Some(n_cur), Some(n_prev)) = (
            world.web_path.nodes.get(self.node),
            world.web_path.nodes.get(self.prev_node),
        ) {
            let d = n_cur.pos - n_prev.pos;
            let mut side = Vec3::new(-d.z, 0.0, d.x);
            side.normalize();
            self.node_width = n_cur.width_m();
            let offset = world.rng.rnd_f32() * self.node_width * 0.9;
            self.target += side * offset;
            if (n_cur.flags & WEBF_PEDESTRIAN) != 0 {
                self.web_flags = WEBF_PEDESTRIAN;
            }
        }
        true
    }

    /// Port of `C_traffic_element::ObejdiTuPicovinu` (`Game.exe` RVA `0x51400`, VA `0x00451400`).
    ///
    /// Computes a 2-waypoint detour to the side of the obstacle closer to the
    /// walking web segment `(prev_node -> target)` for `ACTOR_PLAYER` / `ACTOR_ENTITY`.
    pub fn obejdi_tu_picovinu(
        &mut self,
        actor_type: Option<i32>,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) -> bool {
        if self.num_way > -1 {
            if self.target_human_id.is_none() {
                return self.car_id.is_none();
            }
            return false;
        }
        let Some(atype) = actor_type else {
            return false;
        };
        if atype != ACTOR_PLAYER && atype != ACTOR_ENTITY {
            return false;
        }
        let mut fwd = self.target - self.pos;
        fwd.normalize();
        let mut side = Vec3::new(fwd.z, fwd.y, -fwd.x);
        fwd *= 2.0;
        side *= 1.5;

        let node_pos = world
            .web_path
            .nodes
            .get(self.prev_node)
            .map(|n| n.pos)
            .unwrap_or(self.pos);
        let np = Vec2::new(node_pos.x, node_pos.z);
        let left = Vec2::new(self.pos.x + side.x, self.pos.z + side.z);
        let right = Vec2::new(self.pos.x - side.x, self.pos.z - side.z);
        let to_target = Vec2::new(self.target.x - np.x, self.target.z - np.y);
        let dl = left.distance_to_line(np, to_target).abs();
        let dr = right.distance_to_line(np, to_target).abs();
        if dr < dl {
            side *= -1.0;
        }
        self.way[1] = self.pos + side;
        self.way[0] = self.pos + side + fwd;
        self.num_way = 2;
        self.detour = true;
        for i in (0..2).rev() {
            let from = self.way[i] + Vec3::new(0.0, 1.0, 0.0);
            if let Some((mut hit, _)) = world.test_ground(from, -3.0) {
                hit.y += 0.05;
                self.way[i] = hit;
            }
        }
        self.set_new_node(gen, world);
        true
    }

    /// Port of `C_traffic_element::MavaNaTaxi` (`Game.exe` RVA `0x51ff0`, VA `0x00451ff0`).
    ///
    /// Turns a waving pedestrian toward the player's taxi; once slow (`< 0.5`)
    /// and within `10 m` (`dist_sq < 100.0`), converts the pedestrian into a
    /// taxi-passenger `C_entity` with computed fare/time script parameters.
    pub fn mava_na_taxi(
        &mut self,
        time_ms: u32,
        self_idx: usize,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) {
        let taxi_info = world.player_car_id.and_then(|cid| {
            let a = world.find_actor(cid)?;
            if a.actor_type == ACTOR_CAR {
                Some((a.pos, a.speed))
            } else {
                None
            }
        });
        let (Some(_player_id), Some((taxi_pos, taxi_speed))) = (world.player_actor_id, taxi_info)
        else {
            self.end_mavani_na_taxi(&mut gen.anims);
            return;
        };

        let Some(fid) = self.frame_id else {
            self.end_mavani_na_taxi(&mut gen.anims);
            return;
        };
        let frame_pos = world
            .find_frame(fid)
            .map(|f| f.world_pos())
            .unwrap_or(self.pos);
        let sec = time_ms as f32 * 0.001;
        let turn = sec * 3.0;
        let to_car = taxi_pos - frame_pos;
        let angle = angle_to2(
            Vec2::new(to_car.x, to_car.z),
            Vec2::new(self.dir.x, self.dir.z),
        );
        let fa = angle.abs();
        if fa <= turn || fa < 0.01 {
            self.dir = Vec3::new(to_car.x, 0.0, to_car.z).normalized();
            self.anim_next = ANIM_BREATH01A;
        } else if angle > 0.0 {
            self.anim_next = ANIM_RIGHT1;
            rotate_dir(&mut self.dir, -turn);
        } else {
            self.anim_next = ANIM_LEFT1;
            rotate_dir(&mut self.dir, turn);
        }

        // Matches original Game.exe verbatim (`mafia-re/game/ai/C_person_traffic.cpp:1840`),
        // which assigns `dir = to_car` immediately after computing the turn animation above.
        if to_car.is_finite() {
            self.dir = to_car;
        }
        if let Some(frm) = world.find_frame_mut(fid) {
            frm.dir = self.dir;
            frm.update();
            frm.tick_count = frm.tick_count.saturating_add(1);
        }
        self.set_anim(&mut gen.anims, world);
        if let Some(midx) = self.machine_idx {
            if let Some(m) = gen.anims.get_mut(midx) {
                if m.active {
                    m.tick(time_ms);
                }
            }
        }

        if taxi_speed < 0.5 && to_car.square() < 100.0 {
            let mut male = true;
            if let Some(prop) = world
                .find_frame(fid)
                .and_then(|f| f.back1_property.as_deref())
            {
                let b = prop.as_bytes();
                if b.len() >= 3 && b[0].wrapping_sub(b'A') == 1 {
                    male = false;
                }
            }
            world.del_shadow(fid);
            let dup_id = world.duplicate_frame(fid);
            let shadow_model = if self.model_type[0] == 1 {
                SHADOW_MODEL_WOMAN
            } else {
                SHADOW_MODEL_MAN
            };
            world.add_shadow(fid, shadow_model);
            if let Some(new_model_id) = dup_id {
                if let Some(nf) = world.find_frame_mut(new_model_id) {
                    nf.on = true;
                    nf.update();
                }
                let entity_id = world.alloc_actor_id();
                let voice_base = if male {
                    HUMAN_VOICE_TRAFFIC_MALE
                } else {
                    HUMAN_VOICE_TRAFFIC_FEMALE
                };
                let voice_type = voice_base.wrapping_add(world.rng.rnd_int(3) as u8);

                let script_source = if let Some(template) = world.taxi_script_template.clone() {
                    let mut chosen_idx = 0usize;
                    if !world.taxi_points.is_empty() {
                        let mut tries = 0;
                        while tries < 10 {
                            tries += 1;
                            chosen_idx = world.rng.rnd_int(world.taxi_points.len() as i32) as usize;
                            if let Some(tp) = world.taxi_points.get(chosen_idx) {
                                if (frame_pos - tp.pos).square() > 250_000.0 {
                                    break;
                                }
                            }
                        }
                    }
                    let tp_name = world
                        .taxi_points
                        .get(chosen_idx)
                        .map(|t| t.name.clone())
                        .unwrap_or_else(|| "taxi_dst".to_string());
                    let raw_total: f32 = world
                        .taxi_points
                        .get(chosen_idx)
                        .map(|tp| (tp.pos - frame_pos).magnitude())
                        .unwrap_or(1000.0);
                    let total = finite_or(raw_total, 1000.0).max(1.0);
                    let t = 20i32.saturating_sub((total * (-1.0 / 13.8)) as i32);
                    let minutes = (t / 60).saturating_add(1).saturating_mul(60);
                    let d2 = ((total as i32) / 1000)
                        .saturating_add(1)
                        .saturating_mul(200);
                    Some(format!(
                        "{}:dst={},min={},fare={}",
                        template, tp_name, minutes, d2
                    ))
                } else {
                    None
                };

                world.spawned_entities.push(SpawnedEntity {
                    actor_id: entity_id,
                    model_id: new_model_id,
                    name: "taxi_passenger".to_string(),
                    human_type: HUMAN_TYPE_CIVILIAN,
                    voice_type,
                    morale: 0.5,
                    aggresivity: 0.5,
                    sight: 0.5,
                    speed: 1.0,
                    shooting: 0.5,
                    energy: 100.0,
                    score_bonus: false,
                    item: None,
                    script_source,
                    traffic_element_idx: Some(self_idx),
                    hit_forwarded: false,
                    physics_weight: None,
                    physics_friction: None,
                    group_id: None,
                    seat_index: None,
                    under_attack_by: None,
                });
                world.taxi_passenger_id = Some(entity_id);
            }
            self.waving = false;
            self.deactivate(self_idx, gen, world);
            gen.taxi_timer = 20_000;
        } else if self.dist > self.max_dist * self.max_dist {
            self.deactivate(self_idx, gen, world);
        }
    }

    fn end_of_anim(&mut self, world: &mut PedestrianWorld) {
        if self.energy > 0.0 {
            if !self.fleeing || self.mega_panic == 0 {
                self.anim_once = false;
                self.anim_next = if self.running { ANIM_RUN1 } else { ANIM_WALK1 };
                return;
            }
            match self.mega_panic {
                1 => {
                    self.anim_next = ANIM_TRAFFIC_PANIKA_DREP_DOLU;
                    self.anim_after = ANIM_TRAFFIC_PANIKA_DREP_STATIV;
                }
                2 => {
                    self.anim_next = ANIM_TRAFFIC_PANIKA_NA4_DOLU;
                    self.anim_after = ANIM_TRAFFIC_PANIKA_NA4_STATIV;
                }
                3 => {
                    self.anim_next = ANIM_TRAFFIC_PANIKA_LEH_DOLU;
                    self.anim_after = ANIM_TRAFFIC_PANIKA_LEH_STATIV;
                }
                _ => {}
            }
            self.anim_after_once = false;
            self.anim_once = false;
        } else {
            if let Some(fid) = self.frame_id {
                world.dyn_erase(fid);
                world.del_shadow(fid);
            }
            self.in_coll = false;
            self.dead = true;
            self.anim_once = false;
        }
    }

    pub fn deactivate(
        &mut self,
        self_idx: usize,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) {
        self.active = false;
        if let Some(fid) = self.frame_id {
            if let Some(frm) = world.find_frame_mut(fid) {
                frm.anim_stopped = true;
                frm.on = false;
            }
            world.del_shadow(fid);
            world.dyn_erase(fid);
            world.del_using_object(fid);
        }
        if let Some(midx) = self.machine_idx {
            if let Some(m) = gen.anims.get_mut(midx) {
                m.stop_anims();
            }
            self.machine_idx = None;
        }
        gen.del_element(self_idx);
        self.in_coll = false;
        if let Some(dh) = self.dog_head_id.take() {
            world.released_models.push(dh);
        }
        if let Some(umb) = self.umbrella_id.take() {
            world.released_models.push(umb);
        }
        if self.generator_id.is_some() {
            gen.num_active = gen.num_active.saturating_sub(1);
        } else {
            self.destroy_model(world);
        }
    }

    /// Port of `C_traffic_element::Tick` (`Game.exe` RVA `0x52cd0`, VA `0x00452cd0`).
    ///
    /// Advances pedestrian state by `time_ms`: falling, hit recovery, taxi waving,
    /// alpha fade, animation/track collision, panic/mega-panic, neck look-at,
    /// car avoidance, crossing turns, ground probing, obstacle/pedestrian steering,
    /// walking, and greeting.
    pub fn tick(
        &mut self,
        time_ms: u32,
        self_idx: usize,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) {
        let dt_ms = time_ms.min(i32::MAX as u32) as i32;
        if self.dist < 400.0 && self.alpha < 1.0 {
            self.alpha = 1.0;
            self.set_alpha(1.0, world);
        }

        let Some(fid) = self.frame_id else {
            if self.in_coll {
                self.in_coll = false;
            }
            return;
        };
        if !self.active {
            if self.in_coll {
                world.dyn_erase(fid);
                self.in_coll = false;
            }
            return;
        }
        if self.dead {
            if self.dist > self.max_dist * self.max_dist {
                self.deactivate(self_idx, gen, world);
            }
            return;
        }

        if self.fall_speed > 0.0 {
            self.tick_falling(time_ms, fid, self_idx, gen, world);
            return;
        }
        if self.hit_wait {
            self.tick_hit_wait(time_ms, fid, self_idx, gen, world);
            return;
        }
        if !self.in_coll && self.energy > 0.0 && self.try_start_slow_car_hit(gen, world) {
            return;
        }
        if self.waving {
            if !world.shvestky_active {
                return;
            }
            if world.player_wanted_count > 0 {
                self.end_mavani_na_taxi(&mut gen.anims);
                return;
            }
            self.mava_na_taxi(time_ms, self_idx, gen, world);
            return;
        }

        // Parked car drove away
        if let Some(cid) = self.car_id {
            if world
                .find_actor(cid)
                .map(|c| c.seat0_mass > 0.01)
                .unwrap_or(false)
            {
                self.car_id = None;
                self.num_way = 0;
                self.set_new_node(gen, world);
            }
        }

        self.velocity = Vec3::ZERO;
        if self.keep_alive > 0 {
            self.keep_alive -= 1;
        }
        if !self.tick_visibility_and_fade(time_ms, fid, self_idx, gen, world) {
            return;
        }
        if !self.tick_animation(time_ms, fid, gen, world) {
            return;
        }
        if self.fleeing && !self.tick_fleeing(dt_ms, gen, world) {
            return;
        }
        if self.energy < 0.0 {
            return;
        }

        let fms = time_ms as f32;
        let t = fms * 0.001;
        if (self.neck_reset || self.look_at_frame.is_some()) && self.has_neck_pose {
            self.tick_neck_look_at(fms, fid, world);
        }
        if self.try_dodge_approaching_car(gen, world) {
            return;
        }
        if self.wait_time > 0 {
            self.anim_next = ANIM_BREATH01A;
            self.wait_time = self.wait_time.saturating_sub(dt_ms).max(0);
            return;
        }
        if self.line_walk && !self.tick_line_walk(t, world) {
            return;
        }
        if self.turning && !self.tick_turning(t) {
            return;
        }
        if !self.tick_ground_probe(dt_ms, gen, world) {
            return;
        }
        if !self.line_walk
            && !self.turning
            && !self.tick_navigation(t, dt_ms, self_idx, gen, world)
        {
            return;
        }

        self.update_model(world);
    }

    fn tick_falling(
        &mut self,
        time_ms: u32,
        fid: u32,
        self_idx: usize,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) {
        let tt = time_ms as f32 * 0.001;
        self.fall_speed += 8.9 * tt;
        let dy = self.fall_speed * tt;
        if let Some((hit_pos, mat)) = world.test_ground(self.pos, -dy) {
            if mat == MAT_WATER_DEATH {
                if world.particles_option >= OPTION_MEDIUM {
                    world.splash_particles.push(hit_pos);
                }
                if world.game_sounds_option >= OPTION_MEDIUM
                    && (world.camera_pos - self.pos).square() < 900.0
                {
                    world.splash_sounds.push(hit_pos);
                }
                self.pos.y -= dy;
            } else {
                self.fall_speed = -1.0;
                self.pos.y = hit_pos.y;
                self.no_ground_count = 0;
            }
        } else {
            self.pos.y -= dy;
        }
        self.update_model(world);
        if let Some(frm) = world.find_frame_mut(fid) {
            frm.tick_count = frm.tick_count.saturating_add(1);
        }
        if let Some(midx) = self.machine_idx {
            if let Some(m) = gen.anims.get_mut(midx) {
                if m.active {
                    m.tick(time_ms);
                }
            }
        }
        if self.fall_speed > 50.0 {
            self.deactivate(self_idx, gen, world);
        }
    }

    fn tick_hit_wait(
        &mut self,
        time_ms: u32,
        fid: u32,
        self_idx: usize,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) {
        let dt_ms = time_ms.min(i32::MAX as u32) as i32;
        if let Some(midx) = self.machine_idx {
            if let Some(m) = gen.anims.get_mut(midx) {
                if m.active {
                    m.tick(time_ms);
                }
            }
        }
        if let Some(frm) = world.find_frame_mut(fid) {
            frm.tick_count = frm.tick_count.saturating_add(1);
        }
        if self.wait_time > 0 {
            self.wait_time = self.wait_time.saturating_sub(dt_ms).max(0);
            return;
        }
        self.hit_wait = false;
        for a in &world.actors {
            if a.actor_type == ACTOR_CAR
                && a.act_state != ACTSTATE_NONE
                && (a.pos - self.pos).square() < 16.0
            {
                self.hit_wait = true;
                break;
            }
        }
        if self.hit_wait {
            self.wait_time = world.rng.rnd_int(200) + 500;
        } else {
            self.anim_after = 0;
            self.anim_next = ANIM_TRAFFIC_PANIKA_LEH_NAHORU;
            self.set_anim(&mut gen.anims, world);
        }
        if self.dist > self.max_dist * self.max_dist {
            self.deactivate(self_idx, gen, world);
        }
    }

    /// Run over by a slow car after losing collision; returns `true` when triggered.
    fn try_start_slow_car_hit(
        &mut self,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) -> bool {
        let Some(hc_id) = self.hit_car_id else {
            return false;
        };
        let Some(hc) = world.find_actor(hc_id) else {
            return false;
        };
        let owner = hc.driver_owner_id;
        if !(hc.speed < 10.0 && (self.pos - hc.pos).square() < 4.0) {
            return false;
        }
        self.anim_next = ANIM_TRAFFIC_PANIKA_LEH_STATIV;
        if let Some(midx) = self.machine_idx {
            if let Some(m) = gen.anims.get_mut(midx) {
                m.prev_track = -1;
                m.track = -1;
            }
        }
        self.coll_wait = 2;
        self.set_anim(&mut gen.anims, world);
        self.hit_wait = true;
        self.wait_time = 1000;
        if world.shvestky_active {
            world.next_na_sracky_calls.push(owner);
        }
        true
    }

    /// Updates alpha fade, visibility timer, and distance culling.
    /// Returns `false` if the pedestrian was deactivated.
    fn tick_visibility_and_fade(
        &mut self,
        time_ms: u32,
        fid: u32,
        self_idx: usize,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) -> bool {
        let dt_ms = time_ms.min(i32::MAX as u32) as i32;
        if self.alpha_dir != 0 {
            self.alpha += self.alpha_dir as f32 * time_ms as f32 * 0.001;
            if self.alpha > 1.0 {
                self.alpha = 1.0;
                self.alpha_dir = 0;
            } else if self.alpha < 0.0 {
                self.alpha = 0.0;
                self.alpha_dir = 0;
                self.deactivate(self_idx, gen, world);
                return false;
            }
            self.set_alpha(self.alpha, world);
        }

        let frame_rn = world.find_frame(fid).map(|f| f.render_number).unwrap_or(0);
        self.visible = world.render_number == frame_rn;
        if self.visible {
            self.invisible_time = 0;
        } else {
            self.invisible_time = self.invisible_time.saturating_add(dt_ms);
        }
        if !self.visible
            && self.generator_id.is_none()
            && self.keep_alive == 0
            && self.invisible_time > 10_000
        {
            self.deactivate(self_idx, gen, world);
            return false;
        }
        if self.alpha_dir >= 0 && self.keep_alive == 0 && self.dist > self.max_dist * self.max_dist
        {
            if self.visible {
                self.alpha_dir = -1;
            } else {
                self.deactivate(self_idx, gen, world);
                return false;
            }
        }
        true
    }

    /// Advances animation machine, track collision, frame tick, and one-shot animation timer.
    /// Returns `false` if `tick` should return early.
    fn tick_animation(
        &mut self,
        time_ms: u32,
        fid: u32,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) -> bool {
        let dt_ms = time_ms.min(i32::MAX as u32) as i32;
        if self.anim_next != self.anim {
            self.set_anim(&mut gen.anims, world);
        }

        let mut has_track = false;
        if let Some(midx) = self.machine_idx {
            if let Some(m) = gen.anims.get_mut(midx) {
                if m.active {
                    let r = m.tick(time_ms);
                    if m.track != -1 || m.prev_track != -1 {
                        has_track = true;
                        let mv = self.pos - self.anim_pos;
                        if mv.square() > 0.0049 {
                            if let Some(mut hp) = world.sphere_coll_hit {
                                hp.y -= 0.6;
                                m.track_offset += hp - self.pos;
                                self.pos = hp;
                            }
                        }
                        self.update_model(world);
                    }
                    if (r & ANIMTICK_END) != 0 {
                        if self.anim_after == 0 {
                            self.end_of_anim(world);
                            return false;
                        }
                        self.anim_next = self.anim_after;
                        self.anim_after = 0;
                        self.anim_once = self.anim_after_once;
                    }
                }
            }
        }

        if self.visible || has_track || self.anim_once {
            if let Some(frm) = world.find_frame_mut(fid) {
                frm.tick_count = frm.tick_count.saturating_add(1);
                if self.dog_head_id.is_some() && frm.neck_scale.x > 0.02 {
                    frm.neck_scale = Vec3::new(0.01, 0.01, 0.01);
                }
            }
        }

        if has_track {
            self.update_model(world);
            return false;
        }

        if self.anim_once {
            self.anim_time = self.anim_time.saturating_sub(dt_ms);
            if self.anim_time <= 0 {
                self.end_of_anim(world);
            }
            return false;
        }

        true
    }

    /// Updates panic / mega-panic state while fleeing.
    /// Returns `false` if mega-panic holds the pedestrian in place for this tick.
    fn tick_fleeing(
        &mut self,
        dt_ms: i32,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) -> bool {
        let d2 = (gen.last_panic - self.pos).square();
        if self.mega_panic == 0 {
            if d2 < 625.0 && world.rng.rnd_int(100) == 0 {
                let posture = (world.rng.rnd_int(3) + 1) as u8;
                self.set_mega_panic(posture, &mut gen.anims, world);
            }
            if self.mega_panic == 0 && world.rng.rnd_int(100) == 0 {
                if world.rng.rnd_int(10) == 0 {
                    let vid = world.rng.rnd_int(4) + VOICE_PANIC_B3;
                    gen.element_new_scream(
                        self.voice as usize,
                        vid,
                        self.pos,
                        ScreamRange::new(1.0, 45.0, 0.3, 0.3),
                        world,
                    );
                } else {
                    let vid = world.rng.rnd_int(4) + VOICE_PANIC_42;
                    gen.element_new_scream(
                        self.voice as usize,
                        vid,
                        self.pos,
                        ScreamRange::new(1.0, 55.0, 0.3, 0.3),
                        world,
                    );
                }
            }
        }
        self.panic_time = self.panic_time.saturating_sub(dt_ms);
        if self.panic_time <= 0 || d2 > 2500.0 {
            self.fleeing = false;
            self.running = false;
        }
        if self.mega_panic != 0 {
            if !self.fleeing {
                match self.mega_panic {
                    1 => self.anim_next = ANIM_TRAFFIC_PANIKA_DREP_NAHORU,
                    2 => self.anim_next = ANIM_TRAFFIC_PANIKA_NA4_NAHORU,
                    3 => self.anim_next = ANIM_TRAFFIC_PANIKA_LEH_NAHORU,
                    _ => {}
                }
            }
            return false;
        }
        true
    }

    /// Interpolates neck look-at direction toward `look_at_frame` or back to forward.
    fn tick_neck_look_at(&mut self, fms: f32, fid: u32, world: &mut PedestrianWorld) {
        let mut look = Vec3::UNIT_Z;
        if let Some(target_fid) = self.look_at_frame {
            if let Some(tf) = world.find_frame(target_fid) {
                let target_pos = tf.world_pos();
                if let Some(my_frm) = world.find_frame(fid) {
                    let mut m = my_frm.matrix;
                    m.m[3][0] = 0.0;
                    m.m[3][1] = 0.0;
                    m.m[3][2] = 0.0;
                    let inv = m.inverse();
                    look = (target_pos - (my_frm.world_pos() + my_frm.neck_pos))
                        .rotate_by_matrix(&inv);
                }
            }
        }
        let cur = world
            .find_frame(fid)
            .map(|f| f.neck_pose_dir)
            .unwrap_or(Vec3::UNIT_Z);
        let mut turn = true;
        let mut ang = cur.angle_to(look);
        if ang < 0.1 {
            if let Some(frm) = world.find_frame_mut(fid) {
                frm.neck_pose_dir = look.normalized();
            }
            self.neck_reset = false;
            turn = false;
        }
        if look.angle_to(Vec3::UNIT_Z) > 1.3 {
            look = Vec3::UNIT_Z;
            self.look_at_frame = None;
            self.neck_reset = true;
            ang = cur.angle_to(look);
            if ang < 0.1 {
                turn = false;
            }
        }
        if turn && ang > MRG_ZERO {
            let f = (fms * (PI / 1000.0) / ang).clamp(0.0, 1.0);
            let g = 1.0 - f;
            let blended = (cur.normalized() * g + look.normalized() * f).normalized();
            if let Some(frm) = world.find_frame_mut(fid) {
                frm.neck_pose_dir = blended;
            }
        }
    }

    /// Approaching car dodge (`ChcesMeSejmout`); returns `true` if a jump-aside started.
    fn try_dodge_approaching_car(
        &mut self,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) -> bool {
        let mut near_car: Option<(Vec3, Vec3)> = None;
        for a in world.actors.iter().rev() {
            if a.actor_type == ACTOR_CAR && a.chces_me_sejmout_hit {
                if gen.t_horn > 0 {
                    near_car = Some((a.pos, a.velocity));
                    break;
                }
                let mut r = 900.0_f32;
                let ca = self.dir.angle_to(a.dir);
                if ca < FRAC_PI_4 {
                    r = 540.0;
                }
                if ca < 3.0 * FRAC_PI_4 {
                    r *= 0.8;
                }
                if (a.pos - self.pos).square() <= r {
                    near_car = Some((a.pos, a.velocity));
                    break;
                }
            } else if a.actor_type == ACTOR_TRAFFIC_CAR && a.chces_me_sejmout_hit {
                if gen.t_horn > 0 {
                    near_car = Some((a.pos, a.velocity));
                    break;
                }
                let mut r = 400.0_f32;
                let ca = self.dir.angle_to(a.dir);
                if ca < FRAC_PI_4 {
                    r = 200.0;
                }
                if ca < 3.0 * FRAC_PI_4 {
                    r *= 0.75;
                }
                if (a.pos - self.pos).square() <= r {
                    near_car = Some((a.pos, a.velocity));
                    break;
                }
            }
        }
        let no_active_track = self
            .machine_idx
            .and_then(|idx| gen.anims.get(idx))
            .map(|m| m.track == -1 && m.prev_track == -1)
            .unwrap_or(true);
        let Some((car_pos, cd)) = near_car else {
            return false;
        };
        if !no_active_track || self.anim_once {
            return false;
        }
        let ca = self.dir.angle_to(cd);
        if ca < FRAC_PI_4 {
            self.anim_next = ANIM_USKOK_LEFT_BACK;
        } else if ca > 3.0 * FRAC_PI_4 {
            self.anim_next = ANIM_USKOK_RIGHT_FRONT;
        } else if angle_to2(Vec2::new(self.dir.x, self.dir.z), Vec2::new(cd.x, cd.z)) > 0.0 {
            self.anim_next = ANIM_USKOK_BACK_RIGHT;
        } else {
            self.anim_next = ANIM_USKOK_FRONT_LEFT;
        }
        let pp = Vec2::new(self.pos.x, self.pos.z);
        let cp2 = Vec2::new(car_pos.x, car_pos.z);
        let mut side = Vec2::new(-cd.z, cd.x);
        side.normalize();
        if side.dot(pp) - cp2.dot(side) < 0.0 {
            self.anim_next += 1;
        }
        if self.anim != self.anim_next {
            self.set_anim(&mut gen.anims, world);
        }
        let vid = world.rng.rnd_int(6) + VOICE_JUMP_ASIDE;
        gen.element_new_scream(
            self.voice as usize,
            vid,
            self.pos,
            ScreamRange::new(5.0, 40.0, 0.5, 0.4),
            world,
        );
        true
    }

    /// Advances sidestepping off the path centerline; returns `false` when finished and waiting.
    fn tick_line_walk(&mut self, t: f32, world: &mut PedestrianWorld) -> bool {
        self.anim_next = ANIM_STRAFL1;
        if let (Some(na), Some(nb)) = (
            world.web_path.nodes.get(self.prev_node),
            world.web_path.nodes.get(self.node),
        ) {
            let mut seg = nb.pos - na.pos;
            seg.normalize();
            let mv = Vec3::new(-self.dir.z, 0.0, self.dir.x) * t;
            let np = mv + self.pos;
            let dl = np.distance_to_line(na.pos, seg);
            self.pos = np;
            if dl > self.node_width {
                self.line_walk = false;
                self.wait_time = world.rng.rnd_int(500) + 500;
                return false;
            }
        }
        true
    }

    /// Rotates at a crossing until aligned perpendicular to target; returns `false` when aligned.
    fn tick_turning(&mut self, t: f32) -> bool {
        let a = angle_to2(
            Vec2::new(-(self.target.z - self.pos.z), self.target.x - self.pos.x),
            Vec2::new(self.dir.x, self.dir.z),
        );
        let mut lim = t * 3.0;
        if a.abs() <= lim || a.abs() < 0.01 {
            self.wait_time = 10_000;
            return false;
        }
        if a > 0.0 {
            self.anim_next = ANIM_RIGHT1;
            lim = -lim;
        } else {
            self.anim_next = ANIM_LEFT1;
        }
        rotate_dir(&mut self.dir, lim);
        true
    }

    /// Periodic ground probe; returns `false` if waiting for a fast oncoming car off-sidewalk.
    fn tick_ground_probe(
        &mut self,
        dt_ms: i32,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) -> bool {
        self.ground_timer = self.ground_timer.saturating_sub(dt_ms);
        if self.ground_timer >= 0 {
            return true;
        }
        self.ground_timer = world.rng.rnd_int(100) + 100;
        let from = Vec3::new(self.pos.x, self.pos.y + 1.0, self.pos.z);
        if let Some((hp, mat)) = world.test_ground(from, -2.5) {
            self.pos = hp;
            self.on_sidewalk = mat == MAT_SIDEWALK;
            if mat == MAT_WATER_DEATH {
                self.fall_speed = 0.5;
                self.no_ground_count = 0;
            } else if !self.on_sidewalk {
                for a in world.actors.iter().rev() {
                    if a.actor_type == ACTOR_TRAFFIC_CAR {
                        if let Some((_, cspeed)) = a.possible_coll_hit_car {
                            if cspeed > 5.0 {
                                self.wait_time = 3000;
                                return false;
                            }
                        }
                    }
                }
                self.no_ground_count = 0;
            } else {
                self.no_ground_count = 0;
            }
        } else {
            self.no_ground_count += 1;
            if self.no_ground_count > 3 {
                self.fall_speed = 0.1;
                self.anim_next = ANIM_PLACHTENI;
                self.set_anim(&mut gen.anims, world);
            }
        }
        true
    }

    fn reverse_current_segment(&mut self, world: &PedestrianWorld) {
        std::mem::swap(&mut self.node, &mut self.prev_node);
        if let Some(wn) = world.web_path.nodes.get(self.node) {
            self.target = wn.pos;
            self.node_width = wn.width_m();
        }
    }

    /// Steers along the current web-path segment, applies obstacle/car/pedestrian avoidance,
    /// advances position, and updates the greeting timer. Returns `false` on early tick exit.
    fn tick_navigation(
        &mut self,
        t: f32,
        dt_ms: i32,
        self_idx: usize,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) -> bool {
        let mut spd = (if self.running { 4.0 } else { 1.4 }) * t * self.scale;
        let mut d = self.target - self.pos;
        let tol = if self.num_way > -1 {
            0.3
        } else {
            self.node_width
        };
        if tol * tol > d.square() {
            let is_crossing = world
                .web_path
                .nodes
                .get(self.node)
                .map(|n| (n.flags & WEBF_CROSSING) != 0)
                .unwrap_or(false);
            if self.generator_id.is_some()
                && is_crossing
                && !is_police_kind(self.model_type[2])
                && self.model_type[2] != TRAFFIC_KIND_MAFIOSO
            {
                self.turning = true;
                return false;
            }
            if !self.set_new_node(gen, world) {
                self.deactivate(self_idx, gen, world);
            }
            return false;
        }

        d.normalize();
        let mut lim = t * 3.0;
        let ang = angle_to2(Vec2::new(d.x, d.z), Vec2::new(self.dir.x, self.dir.z));
        let aang = ang.abs();
        if aang <= lim || aang < 0.01 {
            self.dir = Vec3::new(d.x, 0.0, d.z).normalized();
        } else if ang > 0.0 {
            lim = -lim;
            self.anim_next = ANIM_RIGHT1;
            rotate_dir(&mut self.dir, lim);
        } else {
            self.anim_next = ANIM_LEFT1;
            rotate_dir(&mut self.dir, lim);
        }

        if aang < 1.0 {
            self.velocity = (d * spd).normalized() * (self.scale * 5.0);
            let actors_snapshot = world.actors.clone();
            let mut skip_ped_avoid = false;

            match self.avoid_actors_and_railways(&actors_snapshot, gen, world) {
                PedAvoidOutcome::AbortTick => return false,
                PedAvoidOutcome::Blocked => {
                    spd = 0.0;
                    skip_ped_avoid = true;
                }
                PedAvoidOutcome::Clear => {}
            }

            if !skip_ped_avoid {
                match self.avoid_nearby_cars(&actors_snapshot, aang, gen, world) {
                    PedAvoidOutcome::AbortTick => return false,
                    PedAvoidOutcome::Blocked => {
                        spd = 0.0;
                        skip_ped_avoid = true;
                    }
                    PedAvoidOutcome::Clear => {}
                }
            }

            if !skip_ped_avoid && self.avoid_nearby_pedestrians(d, t, self_idx, gen, world) {
                spd = 0.0;
            }

            self.pos += d * spd;
            self.anim_next = if self.running { ANIM_RUN1 } else { ANIM_WALK1 };
            if self.greet_timer > 0 {
                self.greet_timer = self.greet_timer.saturating_sub(dt_ms);
            } else {
                self.greet_timer = world.rng.rnd_int(100) + 1500;
                if world.rng.rnd_int(10) == 0 {
                    self.karle_hoj(gen, world);
                }
            }
        }

        true
    }

    fn avoid_actors_and_railways(
        &mut self,
        actors: &[WorldActor],
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) -> PedAvoidOutcome {
        let probe_x = self.dir.x * 0.5 + self.pos.x;
        let probe_z = self.dir.z * 0.5 + self.pos.z;

        for a in actors.iter().rev() {
            if a.act_state != ACTSTATE_ACTIVE {
                continue;
            }
            if a.actor_type == ACTOR_PLAYER || a.actor_type == ACTOR_ENTITY {
                let dx = probe_x - a.pos.x;
                let dz = probe_z - a.pos.z;
                let pd2 = dz * dz + dx * dx;
                if pd2 >= 0.25 {
                    continue;
                }
                if self.fleeing {
                    if self.mega_panic != 0 {
                        return PedAvoidOutcome::Clear;
                    }
                    let posture = (world.rng.rnd_int(3) + 1) as u8;
                    self.set_mega_panic(posture, &mut gen.anims, world);
                    return PedAvoidOutcome::AbortTick;
                }
                if self.look_at_frame.is_none() {
                    self.look_at_frame = a.neck_frame_id;
                }
                if pd2 < 0.09 && self.detour {
                    self.num_way = 0;
                    self.detour = false;
                    self.set_new_node(gen, world);
                }
                if pd2 < 0.04 && self.obejdi_tu_picovinu(Some(a.actor_type), gen, world) {
                    return PedAvoidOutcome::Clear;
                }
                if self.detour {
                    self.num_way = 0;
                    self.detour = false;
                    self.set_new_node(gen, world);
                }
                self.wait_time = 1000;
                if !self.greeted {
                    self.may_greet = false;
                    if world.rng.rnd_int(10) == 0 {
                        let vid = if world.rng.rnd_int(3) == 0 {
                            world.rng.rnd_int(7) + VOICE_BLOCKED_C1
                        } else {
                            world.rng.rnd_int(2) + VOICE_BLOCKED_A8
                        };
                        gen.element_new_scream(
                            self.voice as usize,
                            vid,
                            self.pos,
                            ScreamRange::new(1.0, 25.0, 0.4, 0.3),
                            world,
                        );
                    }
                }
                return PedAvoidOutcome::Blocked;
            } else if a.actor_type == ACTOR_RAILWAY && !a.is_metro {
                let rv = Vec3::new(probe_x - a.pos.x, 0.0, probe_z - a.pos.z);
                if rv.x * rv.x + rv.z * rv.z >= 25.0 {
                    continue;
                }
                let to_target = self.target - self.pos;
                if rv.angle_to(to_target) <= FRAC_PI_2 {
                    continue;
                }
                if self.fleeing {
                    if self.mega_panic == 0 {
                        let posture = (world.rng.rnd_int(3) + 1) as u8;
                        self.set_mega_panic(posture, &mut gen.anims, world);
                        return PedAvoidOutcome::AbortTick;
                    }
                    continue;
                }
                self.wait_time = 0;
                self.reverse_current_segment(world);
            }
        }
        PedAvoidOutcome::Clear
    }

    fn avoid_nearby_cars(
        &mut self,
        actors: &[WorldActor],
        aang: f32,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) -> PedAvoidOutcome {
        for a in actors.iter().rev() {
            if a.act_state == ACTSTATE_NONE || a.actor_type != ACTOR_CAR {
                continue;
            }
            if self.car_id == Some(a.id) {
                continue;
            }
            let d3 = a.pos - self.pos;
            if d3.square() >= 9.0 {
                continue;
            }
            let cdir = a.dir.normalized();
            if !(d3.angle_to(cdir) < 1.5 && aang < 0.5) {
                continue;
            }
            if !a.hierarchy_coll_hit {
                continue;
            }
            self.hit_car_id = None;
            if self.fleeing && self.mega_panic == 0 {
                let posture = (world.rng.rnd_int(3) + 1) as u8;
                self.set_mega_panic(posture, &mut gen.anims, world);
                return PedAvoidOutcome::AbortTick;
            }
            let mut blocked = false;
            if !is_police_kind(self.model_type[2]) {
                self.wait_time = 1000;
                blocked = true;
                if !self.greeted {
                    self.may_greet = false;
                    if (a.driver_owner_id.is_some() || a.seat0_mass != 0.0)
                        && world.rng.rnd_int(10) == 0
                    {
                        let vid = world.rng.rnd_int(7) + VOICE_BLOCKED_C1;
                        gen.element_new_scream(
                            self.voice as usize,
                            vid,
                            self.pos,
                            ScreamRange::new(1.0, 25.0, 0.4, 0.3),
                            world,
                        );
                    }
                }
            }
            // Matches original Game.exe verbatim (`mafia-re/game/ai/C_person_traffic.cpp:2816-2818`):
            // the original binary checks `!= TRAFFIC_KIND_POLICE_D` (where `== 3` would be the police pair).
            if world.rng.rnd_int(3) == 0
                || self.model_type[2] == TRAFFIC_KIND_POLICE_B
                || self.model_type[2] != TRAFFIC_KIND_POLICE_D
            {
                self.wait_time = 0;
                self.reverse_current_segment(world);
            }
            return if blocked {
                PedAvoidOutcome::Blocked
            } else {
                PedAvoidOutcome::Clear
            };
        }
        PedAvoidOutcome::Clear
    }

    /// Avoids pedestrians directly ahead or nearby; returns `true` if forward speed should be zeroed.
    fn avoid_nearby_pedestrians(
        &mut self,
        d: Vec3,
        t: f32,
        self_idx: usize,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) -> bool {
        let ahead_coll = gen.is_near_element_before_for(self_idx, self);
        if ahead_coll.is_some() {
            let is_crossing = world
                .web_path
                .nodes
                .get(self.node)
                .map(|n| (n.flags & WEBF_CROSSING) != 0)
                .unwrap_or(false);
            if is_crossing {
                self.reverse_current_segment(world);
                return false;
            }
            self.line_walk = true;
            return true;
        }
        if let Some(other_idx) = gen.is_possible_coll_elem_for(self_idx, self) {
            if self.look_at_frame.is_none() {
                if let Some(ofid) = gen.elements.get(other_idx).and_then(|o| o.frame_id) {
                    self.look_at_frame = world.find_frame(ofid).and_then(|f| f.neck_frame_id);
                }
            }
            let side = Vec3::new(-d.z * (t * 0.5), 0.0, d.x * (t * 0.5));
            if let (Some(na), Some(nb)) = (
                world.web_path.nodes.get(self.prev_node),
                world.web_path.nodes.get(self.node),
            ) {
                let seg = (nb.pos - na.pos).normalized();
                let np = self.pos + side;
                if np.distance_to_line(na.pos, seg) <= self.node_width {
                    self.pos = np;
                }
            }
        }
        false
    }

    /// Port of `C_traffic_element::UpdateModel` (`Game.exe` RVA `0x564f0`, VA `0x004564f0`).
    pub fn update_model(&mut self, world: &mut PedestrianWorld) {
        let Some(fid) = self.frame_id else {
            return;
        };
        if let Some(frm) = world.find_frame_mut(fid) {
            frm.pos = self.pos;
            frm.dir = self.dir;
            frm.update();
            let wp = frm.world_pos();
            self.coll.bsphere_pos = Vec3::new(wp.x, wp.y + 0.9, wp.z);
            self.inv_matrix = frm.matrix.inverse();
            self.coll.inv_matrix = self.inv_matrix;
        }
        if self.coll_wait == 0 && self.in_coll {
            world.dyn_coll_updates = world.dyn_coll_updates.saturating_add(1);
        }
    }

    /// Port of `C_traffic_element::SetModel` (`Game.exe` RVA `0x56630`, VA `0x00456630`).
    pub fn set_model(&mut self, model_id: u32, world: &mut PedestrianWorld) -> bool {
        if self.frame_id.is_some() {
            return false;
        }
        self.max_dist = 90.0;
        self.active = false;
        self.generator_id = None;
        self.frame_id = Some(model_id);
        let don_ocas = world.don_ocas_actor_id;

        let mut wpos = Vec3::ZERO;
        let mut mat = Mat4::IDENTITY;
        self.scale = 1.0;
        self.model_type = [0, 0, 0];

        if let Some(frm) = world.find_frame_mut(model_id) {
            frm.actor_owner = Some(don_ocas);
            self.has_base = frm.has_base_visual;
            frm.has_neck_pose = true;
            self.has_neck_pose = true;
            if let Some(prop) = frm.back1_property.clone() {
                if prop.is_ascii() && prop.len() == 6 {
                    let upper = prop.to_ascii_uppercase();
                    let ub = upper.as_bytes();
                    if let Some(Ok(pct)) = upper.get(3..6).map(str::parse::<i32>) {
                        let s = pct as f32 / 100.0;
                        if s.is_finite() && s > 0.0 {
                            self.scale = s;
                            frm.scale = Vec3::new(s, s, s);
                            frm.update();
                        }
                    }
                    self.model_type[0] = ub[0].wrapping_sub(b'A');
                    self.model_type[1] = ub[1].wrapping_sub(b'A');
                    self.model_type[2] = ub[2].wrapping_sub(b'A');
                }
            }
            wpos = frm.world_pos();
            mat = frm.matrix;
        }

        self.inv_matrix = mat.inverse();
        self.coll = DynCollObject {
            coll_type: DYNCOLL_OBB,
            bsphere_pos: Vec3::new(wpos.x, wpos.y + 0.9, wpos.z),
            bsphere_radius: self.scale * 1.15,
            bbox_min: Vec3::new(-0.5, 0.0, -0.5),
            bbox_max: Vec3::new(0.5, 1.8, 0.5),
            inv_matrix: self.inv_matrix,
            owner_actor_id: don_ocas,
            flags: DYNCOLLF_HUMAN,
            frame_id: model_id,
        };
        self.using_object = UsingObject {
            pos: Vec3::new(0.0, 1.0, 0.0),
            radius_sq: 0.7,
            flags: 0,
            frame_id: model_id,
            actor_id: don_ocas,
            item_id: GAMEITEM_SPECIAL_ACTION,
            ammo_loaded: USING_ACTION_TALK,
        };
        true
    }

    /// Port of `C_traffic_element::SetAlpha` (`Game.exe` RVA `0x56ea0`, VA `0x00456ea0`).
    pub fn set_alpha(&mut self, alpha: f32, world: &mut PedestrianWorld) {
        let a = finite_or(alpha, 1.0);
        if self.has_base {
            if let Some(fid) = self.frame_id {
                if let Some(frm) = world.find_frame_mut(fid) {
                    frm.base_alpha = a;
                }
            }
        }
    }

    /// Port of `C_traffic_element::DestroyModel` (`Game.exe` RVA `0x56ec0`, VA `0x00456ec0`).
    pub fn destroy_model(&mut self, world: &mut PedestrianWorld) {
        if let Some(fid) = self.frame_id {
            if let Some(frm) = world.find_frame_mut(fid) {
                frm.actor_owner = None;
                if self.has_neck_pose {
                    frm.has_neck_pose = false;
                }
                frm.anim_stopped = true;
                frm.parent_id = None;
            }
            self.has_neck_pose = false;
            if self.generator_id.is_some() {
                world.stored_models.push(fid);
            } else {
                world.released_models.push(fid);
                self.frame_id = None;
            }
            world.del_using_object(fid);
        }
    }

    /// Helper: `C_traffic_element::ActivateFree` (used by `AddFreePersonFromCar`).
    pub fn activate_free(
        &mut self,
        both_nets: bool,
        look_ahead: bool,
        self_idx: usize,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) -> bool {
        let Some(fid) = self.frame_id else {
            return false;
        };
        if both_nets {
            self.web_flags = WEBF_PEDESTRIAN | WEBF_WALK_AREA;
        }
        if let Some(frm) = world.find_frame(fid) {
            self.pos = frm.pos;
            self.dir = Vec3::new(frm.dir.x, 0.0, frm.dir.z).normalized();
        }
        let search_pos = if look_ahead {
            self.pos + self.dir * 5.0
        } else {
            self.pos
        };
        let Some(found_node) = world
            .web_path
            .get_near_node(search_pos, -1.0, self.web_flags)
        else {
            return false;
        };
        let Some(wn) = world.web_path.nodes.get(found_node) else {
            return false;
        };
        if wn.conns.is_empty() {
            return false;
        }
        self.node = found_node;
        self.dog_head_id = None;
        self.umbrella_id = None;
        self.waving = false;
        let mut prev: Option<usize> = None;
        let mut best = 10.0_f32;
        for conn in wn.conns.iter().rev() {
            if let Some(other) = world.web_path.nodes.get(conn.node) {
                let to = other.pos - wn.pos;
                let me = self.pos - wn.pos;
                let ang = to.angle_to(me);
                if ang < best {
                    best = ang;
                    prev = Some(conn.node);
                }
            }
        }
        self.prev_node = prev.unwrap_or(wn.conns[0].node);
        self.node_width = wn.width_m();
        self.target = wn.pos;
        self.active = true;
        self.keep_alive = 2;
        if let Some(frm) = world.find_frame_mut(fid) {
            frm.on = true;
            frm.pos = self.pos;
            frm.dir = self.dir;
            frm.update();
            frm.tick_count = frm.tick_count.saturating_add(1);
            frm.neck_scale = Vec3::new(1.0, 1.0, 1.0);
        }
        self.machine_idx = gen.add_element(self_idx);
        if let Some(midx) = self.machine_idx {
            if let Some(m) = gen.anims.get_mut(midx) {
                m.init_for_element(self_idx, Some(fid));
            }
        }
        self.ground_timer = 0;
        self.running = false;
        self.anim_next = ANIM_WALK1;
        self.anim = 0;
        self.anim_after = 0;
        self.anim_once = false;
        self.anim_after_once = true;
        self.num_way = -1;
        self.detour = false;
        self.fall_speed = -1.0;
        self.no_ground_count = 0;
        self.alpha = 1.0;
        self.set_alpha(1.0, world);
        self.alpha_dir = 0;
        self.energy = (world.rng.rnd_int(20) + 60) as f32;
        self.dead = false;
        self.look_at_frame = None;
        self.neck_reset = false;
        self.wait_time = 0;
        self.line_walk = false;
        self.turning = false;
        self.fleeing = false;
        self.car_id = None;
        self.target_human_id = None;
        self.invisible_time = 0;
        self.made_human = false;
        self.walk = world.rng.rnd_int(if is_police_kind(self.model_type[2]) {
            2
        } else {
            5
        });
        world.dyn_insert(fid);
        self.in_coll = true;
        self.coll_wait = 0;
        self.hit_car_id = None;
        self.hit_wait = false;
        if !is_police_kind(self.model_type[2]) {
            let base = if self.model_type[0] == 1 {
                HUMAN_VOICE_TRAFFIC_FEMALE
            } else {
                HUMAN_VOICE_TRAFFIC_MALE
            };
            self.voice = base.wrapping_add(world.rng.rnd_int(3) as u8);
            self.may_greet = true;
        } else {
            self.voice = HUMAN_VOICE_POLICE.wrapping_add(world.rng.rnd_int(2) as u8);
            self.may_greet = false;
        }
        self.greet_timer = 0;
        self.greeted = false;
        let shadow_model = if self.model_type[0] == 1 {
            SHADOW_MODEL_WOMAN
        } else {
            SHADOW_MODEL_MAN
        };
        world.add_shadow(fid, shadow_model);
        world.add_using_object(fid);
        if self.generator_id.is_some() {
            gen.num_active = gen.num_active.saturating_add(1);
        }
        true
    }

    fn place_ok(
        &mut self,
        forced: bool,
        gen: &TrafficGenerator,
        world: &mut PedestrianWorld,
    ) -> bool {
        let Some(start) = world.web_path.get_near_node(self.pos, -1.0, self.web_flags) else {
            return false;
        };
        let Some(from_node) = world.web_path.nodes.get(start) else {
            return false;
        };
        let from_pos = from_node.pos;
        let conns = from_node.conns.clone();
        let mut best = 10.0_f32;
        let mut to_pos: Option<Vec3> = None;
        for conn in conns.iter().rev() {
            if (self.web_flags & conn.flags) != 0 {
                if let Some(other) = world.web_path.nodes.get(conn.node) {
                    let ang = self.dir.angle_to(other.pos - from_pos);
                    if ang < best {
                        best = ang;
                        to_pos = Some(other.pos);
                        self.node = conn.node;
                        self.node_width = other.width_m();
                    }
                }
            }
        }
        let Some(target_pos) = to_pos else {
            return false;
        };
        self.prev_node = start;
        self.target = target_pos;
        let d1 = (self.pos - from_pos).magnitude();
        let mut way_vec = target_pos - from_pos;
        let mut t = way_vec.magnitude();
        if t > d1 {
            t = d1;
        }
        t *= world.rng.rnd_f32();
        way_vec.normalize();
        self.pos = from_pos + way_vec * t;
        if gen.get_near_element_dist2(self.pos) < 4.0 {
            return false;
        }
        for a in world.actors.iter().rev() {
            if (a.pos - self.pos).square() < 25.0 {
                return false;
            }
        }
        if !forced && self.generator_id.is_some() {
            let mut sp = finite_or(world.player_speed, 0.0);
            if sp > 30.0 {
                sp = 30.0;
            } else if sp < 5.0 {
                sp = 0.0;
            }
            let r = sp / 30.0;
            let kk = r * 0.3 + 1.0;
            let mut d = world.camera_pos - self.pos;
            d.y = 0.0;
            if d.magnitude() < kk * gen.activate_min {
                return false;
            }
        }
        true
    }

    /// Port of `C_traffic_element::Activate` (`Game.exe` RVA `0x577f0`, VA `0x004577f0`).
    pub fn activate(
        &mut self,
        forced: bool,
        near_dist: f32,
        far_dist: f32,
        self_idx: usize,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) -> bool {
        let Some(fid) = self.frame_id else {
            return false;
        };
        self.web_flags = WEBF_PEDESTRIAN;
        let mut angle = 1.0 - (world.rng.rnd_f32() * FRAC_PI_2).cos();
        let mut speed = finite_or(world.player_speed, 0.0);
        if speed > 30.0 {
            speed = 30.0;
        } else if speed < 5.0 {
            speed = 0.0;
        }
        let r = speed / 30.0;
        let k = r * 0.3 + 1.0;
        let nd = finite_or(near_dist, 50.0) * k;
        let fd = finite_or(far_dist, 90.0) * k;
        let tt = (30.0 - speed) / 30.0;
        angle = tt * angle * PI;
        let sign = if world.rng.rnd_int(2) == 0 { 1.0 } else { -1.0 };
        angle *= sign;

        let mut dir = -world.camera_dir;
        dir.y = 0.0;
        dir.normalize();
        let q = Quat::make(Vec3::UNIT_Y, angle);
        dir = dir.rotate_by_matrix(&q.rotation_matrix());
        self.dir = dir;

        self.walk = world.rng.rnd_int(if is_police_kind(self.model_type[2]) {
            2
        } else {
            5
        });
        let dist_cam = if forced {
            world.rng.rnd_f32() * (fd - 5.0) + 5.0
        } else {
            world.rng.rnd_f32() * (fd - nd) + nd
        };
        self.pos = world.camera_pos - self.dir * dist_cam;
        let a = world.rng.rnd_f32() * TAU;
        self.dog_head_id = None;
        self.umbrella_id = None;
        self.waving = false;
        self.dir = Vec3::new(a.cos(), 0.0, a.sin());

        if !self.place_ok(forced, gen, world) {
            return false;
        }

        self.active = true;
        self.keep_alive = 2;
        if self.generator_id.is_some() {
            gen.num_active = gen.num_active.saturating_add(1);
        }
        if let Some(frm) = world.find_frame_mut(fid) {
            frm.on = true;
            frm.pos = self.pos;
            frm.dir = self.dir;
            frm.update();
            frm.tick_count = frm.tick_count.saturating_add(1);
            frm.neck_pose_dir = Vec3::UNIT_Z;
            frm.neck_scale = Vec3::new(1.0, 1.0, 1.0);
        }
        self.machine_idx = gen.add_element(self_idx);
        if let Some(midx) = self.machine_idx {
            if let Some(m) = gen.anims.get_mut(midx) {
                m.init_for_element(self_idx, Some(fid));
            }
        }
        self.ground_timer = 0;
        self.running = false;
        self.anim_next = ANIM_WALK1;
        self.anim = 0;
        self.anim_after = 0;
        self.anim_once = false;
        self.anim_after_once = true;
        self.alpha = 0.0;
        self.set_alpha(0.0, world);
        self.alpha_dir = 1;
        self.energy = (world.rng.rnd_int(20) + 60) as f32;
        self.dead = false;
        self.num_way = -1;
        self.detour = false;
        self.invisible_time = 0;
        self.fall_speed = -1.0;
        self.no_ground_count = 0;
        self.look_at_frame = None;
        self.neck_reset = false;
        self.wait_time = 0;
        self.line_walk = false;
        self.turning = false;
        self.fleeing = false;
        self.car_id = None;
        self.target_human_id = None;
        self.made_human = false;
        world.dyn_insert(fid);
        self.in_coll = true;
        self.coll_wait = 0;
        self.hit_car_id = None;
        self.hit_wait = false;
        if !is_police_kind(self.model_type[2]) {
            let base = if self.model_type[0] == 1 {
                HUMAN_VOICE_TRAFFIC_FEMALE
            } else {
                HUMAN_VOICE_TRAFFIC_MALE
            };
            self.voice = base.wrapping_add(world.rng.rnd_int(3) as u8);
            self.may_greet = true;
        } else {
            self.voice = HUMAN_VOICE_POLICE.wrapping_add(world.rng.rnd_int(2) as u8);
            self.may_greet = false;
        }
        self.greet_timer = 0;
        self.greeted = false;
        world.add_using_object(fid);

        let is_civilian =
            !is_police_kind(self.model_type[2]) && self.model_type[2] != TRAFFIC_KIND_MAFIOSO;
        if is_civilian && world.rng.rnd_int(5000) == 0 {
            world.next_frame_id = world.next_frame_id.wrapping_add(1);
            let dh_id = world.next_frame_id;
            let mut dh = ModelFrame::new(dh_id, "hlavapsa", "hlavapsa.i3d");
            dh.pos = Vec3::new(0.0, 10.0, 10.0);
            dh.scale = Vec3::new(100.0, 100.0, 100.0);
            dh.parent_id = Some(fid);
            world.add_frame(dh);
            if let Some(frm) = world.find_frame_mut(fid) {
                frm.neck_scale = Vec3::new(0.01, 0.01, 0.01);
            }
            self.dog_head_id = Some(dh_id);
        }

        let has_r_hand = world.find_frame(fid).map(|f| f.has_r_hand).unwrap_or(false);
        if world.weather_rain_on && world.rng.rnd_int(5) != 0 && has_r_hand && is_civilian {
            world.next_frame_id = world.next_frame_id.wrapping_add(1);
            let umb_id = world.next_frame_id;
            let mut umb = ModelFrame::new(umb_id, "umbrella", "9dest.i3d");
            umb.pos = Vec3::new(0.093, -0.013, 0.346);
            umb.rot = Quat::make(Vec3::new(1.0, 0.0, 0.0), -FRAC_PI_2);
            umb.parent_id = Some(fid);
            world.add_frame(umb);
            self.umbrella_id = Some(umb_id);
            if let Some(midx) = self.machine_idx {
                if let Some(m) = gen.anims.get_mut(midx) {
                    m.set_extended_anim("destnik01.i3d", 0xffff);
                }
            }
        }

        let shadow_model = if self.model_type[0] == 1 {
            SHADOW_MODEL_WOMAN
        } else {
            SHADOW_MODEL_MAN
        };
        world.add_shadow(fid, shadow_model);
        true
    }

    /// Port of `C_traffic_element::Hit` (`Game.exe` RVA `0x588d0`, VA `0x004588d0`),
    /// including inlined `HitFall`, `HitStroke`, and `HitGun`.
    pub fn hit(
        &mut self,
        params: PedHitParams,
        self_idx: usize,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) {
        if self.energy < 0.0 {
            return;
        }
        if self.model_type[2] == TRAFFIC_KIND_MAFIOSO {
            self.create_mafianos(params, self_idx, gen, world);
            return;
        }
        self.may_greet = false;
        let hit_damage = finite_or(params.hit_damage, 0.0);
        let attacker = params
            .attacker_id
            .and_then(|aid| world.find_actor(aid).cloned());

        let mut apply_damage = true;
        if params.hit_type == HIT_IN_CAR {
            apply_damage = false;
            if let Some(ref act) = attacker {
                if act.actor_type == ACTOR_CAR && act.driver_owner_id == world.player_actor_id {
                    apply_damage = true;
                }
            }
        }
        if apply_damage {
            self.energy -= hit_damage;
        }
        if self.energy < 0.5 {
            self.energy = -1.0;
            if self.in_coll {
                if let Some(fid) = self.frame_id {
                    world.dyn_erase(fid);
                }
                self.in_coll = false;
            }
            if world.score_on {
                if let Some(ref act) = attacker {
                    let by_player = (act.actor_type == ACTOR_CAR
                        && act.driver_owner_id == world.player_actor_id)
                        || (act.actor_type == ACTOR_PLAYER
                            && Some(act.id) == world.player_actor_id);
                    if by_player && self.model_type[2] == TRAFFIC_KIND_MAFIOSO {
                        world.score = world.score.saturating_add(500);
                    }
                }
            }
        }

        let mut fall = false;
        let mut stroke = false;
        match params.hit_type {
            HIT_IN_CAR => {
                if hit_damage > 16.0 {
                    fall = true;
                    if let Some(ref act) = attacker {
                        if act.actor_type == ACTOR_CAR {
                            self.hit_car_id = Some(act.id);
                        }
                    }
                } else if self.energy > 0.5 {
                    let has_track = self
                        .machine_idx
                        .and_then(|i| gen.anims.get(i))
                        .map(|m| m.track != -1)
                        .unwrap_or(false);
                    if has_track {
                        return;
                    }
                    let angle = self.dir.angle_to(params.hit_dir);
                    if angle < FRAC_PI_4 {
                        self.anim_next = ANIM_USKOK_LEFT_BACK;
                    } else if angle > 3.0 * FRAC_PI_4 {
                        self.anim_next = ANIM_USKOK_RIGHT_FRONT;
                    } else {
                        let look = Vec2::new(self.dir.x, self.dir.z);
                        let h = Vec2::new(params.hit_dir.x, params.hit_dir.z);
                        if angle_to2(look, h) > 0.0 {
                            self.anim_next = ANIM_USKOK_BACK_RIGHT;
                        } else {
                            self.anim_next = ANIM_USKOK_FRONT_LEFT;
                        }
                    }
                    if let Some(ref act) = attacker {
                        let d2 = Vec2::new(params.hit_dir.x, params.hit_dir.z);
                        let p = Vec2::new(act.pos.x, act.pos.z);
                        let hp = Vec2::new(self.pos.x, self.pos.z);
                        if hp.distance_to_line(p, d2) < 0.0 {
                            self.anim_next += 1;
                        }
                    }
                    if self.anim != self.anim_next {
                        self.set_anim(&mut gen.anims, world);
                    }
                    return;
                }
            }
            HIT_STROKE => {
                stroke = true;
            }
            HIT_EXPLOSION => {
                fall = true;
            }
            HIT_SHOT => {
                let jitter = Vec3::new(
                    world.rng.rnd_f32(),
                    world.rng.rnd_f32(),
                    world.rng.rnd_f32(),
                ) * 0.3;
                let blood_dir = (params.hit_dir + jitter).normalized() * 3.0;
                let blood_pos = Vec3::new(self.pos.x, self.pos.y + 1.0, self.pos.z);
                if world.game_effects_option >= OPTION_MEDIUM {
                    world.blood_events.push((blood_pos, blood_dir));
                }
            }
            _ => {}
        }

        if self.energy < 0.05 {
            self.energy = 0.0;
            if let Some(ref act) = attacker {
                let by_player = Some(act.id) == world.player_actor_id
                    || (act.actor_type == ACTOR_CAR
                        && act.driver_owner_id == world.player_actor_id);
                if by_player {
                    if let Some(fname) = self
                        .frame_id
                        .and_then(|fid| world.find_frame(fid))
                        .map(|f| f.file_name.clone())
                    {
                        world.npc_kill_events.push(fname);
                    }
                }
            }
            if let Some(fid) = self.frame_id {
                world.del_using_object(fid);
            }
        }

        self.anim = 0;
        self.anim_after = 0;

        if fall {
            // Inlined HitFall
            self.drop_umbrella(&mut gen.anims, world);
            if let Some(fid) = self.frame_id {
                world.dyn_erase(fid);
            }
            self.in_coll = false;
            let angle = params.hit_dir.angle_to(self.dir);
            if angle < FRAC_PI_4 {
                self.coll_wait = 2;
                self.dir = params.hit_dir;
                self.anim_next = if self.energy > 0.0 {
                    ANIM_SMRT_PAD_DOPREDU_C
                } else if world.rng.rnd_int(2) != 0 {
                    ANIM_SMRT_PAD_DOPREDU_A
                } else {
                    ANIM_SMRT_PAD_DOPREDU_B
                };
            } else {
                self.coll_wait = 3;
                if angle > 3.0 * FRAC_PI_4 {
                    self.dir = -params.hit_dir;
                    self.anim_next = ANIM_SMRT_PAD_DOZADU;
                } else {
                    let look = Vec2::new(self.dir.x, self.dir.z);
                    let h = Vec2::new(params.hit_dir.x, params.hit_dir.z);
                    if angle_to2(look, h) > 0.0 {
                        self.anim_next = ANIM_SMRT_PAD_VLEVO;
                    } else {
                        self.anim_next = ANIM_SMRT_PAD_VPRAVO;
                    }
                }
                self.anim_after = if self.energy > 0.0 {
                    ANIM_SMRT_PAD_END_VSTAVANI
                } else if world.rng.rnd_int(2) != 0 {
                    ANIM_SMRT_PAD_END_A
                } else {
                    ANIM_SMRT_PAD_END_B
                };
                self.anim_after_once = true;
            }
            self.dir.y = 0.0;
            self.dir.normalize();
            if let Some(fid) = self.frame_id {
                if let Some(frm) = world.find_frame_mut(fid) {
                    frm.dir = self.dir;
                    frm.update();
                }
            }
        } else if stroke {
            // Inlined HitStroke
            if self.energy > 0.0 {
                if params.part == HIT_PART_HEAD {
                    let angle = params.hit_dir.angle_to(self.dir);
                    if angle < FRAC_PI_4 {
                        self.anim_next = ANIM_ZASAH_SM_HLAVA_B;
                    } else if angle > 3.0 * FRAC_PI_4 {
                        self.anim_next = ANIM_BOJ_ZASAH_HL_D;
                    } else {
                        let look = Vec2::new(self.dir.x, self.dir.z);
                        let h = Vec2::new(params.hit_dir.x, params.hit_dir.z);
                        if angle_to2(look, h) > 0.0 {
                            self.anim_next = ANIM_BOJ_ZASAH_HL_L;
                        } else {
                            self.anim_next = ANIM_BOJ_ZASAH_HL_R;
                        }
                    }
                } else {
                    let look = Vec2::new(self.dir.x, self.dir.z);
                    let h = Vec2::new(params.hit_dir.x, params.hit_dir.z);
                    if angle_to2(look, h) > 0.0 {
                        self.anim_next = ANIM_BOJ_ZASAH_BR_R;
                    } else {
                        self.anim_next = ANIM_BOJ_ZASAH_BR_L;
                    }
                }
            } else {
                self.drop_umbrella(&mut gen.anims, world);
                self.anim_next = get_anim_id_for_death(
                    params.part,
                    self.mega_panic == 0,
                    self.dir,
                    params.hit_dir,
                );
            }
            self.anim_once = true;
            gen.last_panic = self.pos;
            let vid = world.rng.rnd_int(7) + VOICE_HIT;
            gen.element_new_scream(
                self.voice as usize,
                vid,
                self.pos,
                ScreamRange::new(1.0, 25.0, 0.4, 0.3),
                world,
            );
        } else {
            // Inlined HitGun
            if self.energy > 0.0 {
                let angle = params.hit_dir.angle_to(self.dir);
                match params.part {
                    HIT_PART_HAND_R => {
                        self.anim_next = if angle < FRAC_PI_2 {
                            ANIM_ZASAH_SM_RAMENO_BR
                        } else {
                            ANIM_ZASAH_SM_RAMENO_FR
                        };
                    }
                    HIT_PART_HAND_L => {
                        self.anim_next = if angle < FRAC_PI_2 {
                            ANIM_ZASAH_SM_RAMENO_BL
                        } else {
                            ANIM_ZASAH_SM_RAMENO_FL
                        };
                    }
                    HIT_PART_LEG_R => self.anim_next = ANIM_ZASAH_SM_NOHA_R,
                    HIT_PART_LEG_L => self.anim_next = ANIM_ZASAH_SM_NOHA_L,
                    HIT_PART_BODY => {
                        self.anim_next = if angle < FRAC_PI_2 {
                            ANIM_ZASAH_SM_ZADA
                        } else {
                            ANIM_ZASAH_SM_BRICHO
                        };
                    }
                    HIT_PART_HEAD => {
                        self.anim_next = if angle < FRAC_PI_2 {
                            ANIM_ZASAH_SM_HLAVA_B
                        } else {
                            ANIM_ZASAH_SM_HLAVA_F
                        };
                    }
                    _ => {}
                }
            } else {
                self.drop_umbrella(&mut gen.anims, world);
                self.anim_next = get_anim_id_for_death(
                    params.part,
                    self.mega_panic == 0,
                    self.dir,
                    params.hit_dir,
                );
            }
            self.anim_once = true;
            let vid = world.rng.rnd_int(7) + VOICE_HIT;
            gen.element_new_scream(
                self.voice as usize,
                vid,
                self.pos,
                ScreamRange::new(1.0, 25.0, 0.4, 0.3),
                world,
            );
        }
    }

    /// Port of `C_traffic_element::SetAnim` (`Game.exe` RVA `0x59450`, VA `0x00459450`).
    pub fn set_anim(&mut self, anims: &mut [AnimMachine], world: &mut PedestrianWorld) {
        let Some(midx) = self.machine_idx else {
            return;
        };
        if self.anim_next == self.anim || midx >= anims.len() {
            return;
        }
        if self.coll_wait == 1 && !self.dead && self.energy > 0.1 {
            if let Some(fid) = self.frame_id {
                world.dyn_insert(fid);
            }
            self.in_coll = true;
            self.hit_car_id = None;
        }
        if self.coll_wait > 0 {
            self.coll_wait -= 1;
        }
        self.anim_pos = self.pos;
        self.anim = self.anim_next;

        let (name, length_ms, track_id, track_end) = if self.anim_next == ANIM_WALK1 {
            let walk_name = if self.model_type[0] == 1 {
                "walk woman1.i3d"
            } else {
                match self.walk {
                    0 => "ChuzeRuceZaZady1.i3d",
                    1 => "ChuzeVychazkova.i3d",
                    2 => "ChuzeDelnasTaska.i3d",
                    3 => "ChuzeRukaVKapse.i3d",
                    _ => "ChuzeSpech.i3d",
                }
            };
            (walk_name.to_string(), 1000u32, -1i32, Vec3::ZERO)
        } else if let Some(entry) = world.anim_info(self.anim_next) {
            (
                entry.name.clone(),
                entry.length_ms,
                entry.track_id,
                entry.track_end,
            )
        } else {
            return;
        };

        let machine = &mut anims[midx];
        machine.set_anim(&name, self.anim_once, length_ms, track_id);
        if machine.track != -1 {
            let rot_mat = self
                .frame_id
                .and_then(|fid| world.find_frame(fid))
                .map(|f| f.rot.rotation_matrix())
                .unwrap_or(Mat4::IDENTITY);
            self.anim_end = track_end.rotate_by_matrix(&rot_mat);
        }
        if self.anim_once {
            self.anim_time = if machine.anim_length_ms > 250 {
                (machine.anim_length_ms - 250) as i32
            } else {
                machine.anim_length_ms as i32
            };
        }
    }

    /// Port of `C_traffic_element::SetPanic` (`Game.exe` RVA `0x59650`, VA `0x00459650`).
    pub fn set_panic(&mut self, last_panic: Vec3, world: &mut PedestrianWorld) {
        if self.target_human_id.is_none()
            && !is_police_kind(self.model_type[2])
            && self.model_type[2] != TRAFFIC_KIND_MAFIOSO
        {
            self.running = true;
            self.panic_time = world.rng.rnd_int(5000) + 20_000;
            if !self.fleeing {
                self.fleeing = true;
                self.mega_panic = 0;
                if let Some(prev) = world.web_path.nodes.get(self.prev_node) {
                    let next_pos = prev.pos;
                    if (self.pos - last_panic).angle_to(self.target - next_pos) > FRAC_PI_2 {
                        self.target = next_pos;
                        std::mem::swap(&mut self.node, &mut self.prev_node);
                        if let Some(cur) = world.web_path.nodes.get(self.node) {
                            self.node_width = cur.width_m();
                        }
                    }
                }
            }
        }
    }

    /// Port of `C_traffic_element::SetMegaPanic` (`Game.exe` RVA `0x597b0`, VA `0x004597b0`).
    pub fn set_mega_panic(
        &mut self,
        posture: u8,
        anims: &mut [AnimMachine],
        world: &mut PedestrianWorld,
    ) {
        if self.dead || self.energy < 0.1 {
            return;
        }
        self.drop_umbrella(anims, world);
        self.mega_panic = posture;
        match self.mega_panic {
            1 => {
                self.anim_next = ANIM_TRAFFIC_PANIKA_DREP_DOLU;
                self.anim_after = ANIM_TRAFFIC_PANIKA_DREP_STATIV;
            }
            2 => {
                self.anim_next = ANIM_TRAFFIC_PANIKA_NA4_DOLU;
                self.anim_after = ANIM_TRAFFIC_PANIKA_NA4_STATIV;
            }
            3 => {
                self.anim_next = ANIM_TRAFFIC_PANIKA_LEH_DOLU;
                self.anim_after = ANIM_TRAFFIC_PANIKA_LEH_STATIV;
            }
            _ => {}
        }
        self.anim_after_once = false;
    }

    /// Port of `C_traffic_element::PlayerNaMneMluvi` (`Game.exe` RVA `0x59850`, VA `0x00459850`).
    pub fn player_na_mne_mluvi(&mut self, gen: &mut TrafficGenerator, world: &mut PedestrianWorld) {
        if self.greeted {
            let vid = world.rng.rnd_int(6) + VOICE_HELLO_AA;
            gen.element_new_scream(
                self.voice as usize,
                vid,
                self.pos,
                ScreamRange::new(1.0, 15.0, 0.4, 0.3),
                world,
            );
        } else {
            let vid = world.rng.rnd_int(7) + VOICE_GREET_BA;
            gen.element_new_scream(
                self.voice as usize,
                vid,
                self.pos,
                ScreamRange::new(1.0, 15.0, 0.4, 0.3),
                world,
            );
            self.may_greet = false;
        }
    }

    /// Port of `C_traffic_element::Karle_hoj` (`Game.exe` RVA `0x598d0`, VA `0x004598d0`).
    pub fn karle_hoj(&mut self, gen: &mut TrafficGenerator, world: &mut PedestrianWorld) {
        if !self.may_greet || self.fleeing {
            return;
        }
        let Some(player_id) = world.player_actor_id else {
            return;
        };
        let Some(player) = world.find_actor(player_id).cloned() else {
            return;
        };
        let my_parent = self
            .frame_id
            .and_then(|fid| world.find_frame(fid))
            .and_then(|f| f.parent_id);
        if player.parent_id != my_parent {
            return;
        }
        if world.shvestky_active && world.player_wanted_count != 0 {
            return;
        }
        if !world.police_can_greet {
            return;
        }
        if world.player_car_id.is_some() {
            return;
        }
        self.greeted = true;
        let d = player.pos - self.pos;
        if d.square() < 25.0 && d.angle_to(self.dir) < 2.0 {
            let vid = world.rng.rnd_int(6) + VOICE_HELLO_AA;
            gen.element_new_scream(
                self.voice as usize,
                vid,
                self.pos,
                ScreamRange::new(1.0, 15.0, 0.4, 0.3),
                world,
            );
            self.look_at_frame = player.neck_frame_id;
        }
    }

    /// Port of `C_traffic_element::DropUmbrella` (`Game.exe` RVA `0x59a50`, VA `0x00459a50`).
    pub fn drop_umbrella(&mut self, anims: &mut [AnimMachine], world: &mut PedestrianWorld) {
        let Some(umb_id) = self.umbrella_id.take() else {
            return;
        };
        if let Some(uf) = world.find_frame_mut(umb_id) {
            uf.parent_id = Some(0);
            uf.sector_id = 0;
        }
        let phys_id = world.alloc_actor_id();
        world.spawned_entities.push(SpawnedEntity {
            actor_id: phys_id,
            model_id: umb_id,
            name: "dropped_umbrella".to_string(),
            human_type: 0,
            voice_type: 0,
            morale: 0.0,
            aggresivity: 0.0,
            sight: 0.0,
            speed: 0.0,
            shooting: 0.0,
            energy: 0.0,
            score_bonus: false,
            item: None,
            script_source: None,
            traffic_element_idx: None,
            hit_forwarded: false,
            physics_weight: Some(5.0),
            physics_friction: Some(0.45),
            group_id: None,
            seat_index: None,
            under_attack_by: None,
        });
        if let Some(midx) = self.machine_idx {
            if let Some(m) = anims.get_mut(midx) {
                m.del_extended_anim(0.0);
            }
        }
        world.released_models.push(umb_id);
    }

    /// Port of `C_traffic_element::CreateMafianos` (`Game.exe` RVA `0x59b90`, VA `0x00459b90`).
    pub fn create_mafianos(
        &mut self,
        params: PedHitParams,
        self_idx: usize,
        gen: &mut TrafficGenerator,
        world: &mut PedestrianWorld,
    ) {
        let Some(fid) = self.frame_id else {
            return;
        };
        self.set_alpha(1.0, world);
        world.del_shadow(fid);
        let dup_id = world.duplicate_frame(fid);
        let shadow_model = if self.model_type[0] != 1 {
            SHADOW_MODEL_MAN
        } else {
            SHADOW_MODEL_WOMAN
        };
        world.add_shadow(fid, shadow_model);

        let Some(new_model_id) = dup_id else {
            return;
        };
        if let Some(nf) = world.find_frame_mut(new_model_id) {
            nf.pos = self.pos;
            nf.dir = self.dir;
            nf.update();
        }
        let entity_id = world.alloc_actor_id();
        let voice_type = (world.rng.rnd_int(5) + 12) as u8;
        let traffic_link = if self.generator_id.is_some() {
            Some(self_idx)
        } else {
            None
        };

        self.made_human = true;
        self.deactivate(self_idx, gen, world);
        world.do_rici_actors.push(entity_id);

        world.spawned_entities.push(SpawnedEntity {
            actor_id: entity_id,
            model_id: new_model_id,
            name: "mafianos".to_string(),
            human_type: HUMAN_TYPE_MAFIA,
            voice_type,
            morale: 1.0,
            aggresivity: 1.0,
            sight: 0.5,
            speed: 1.1,
            shooting: 0.5,
            energy: 200.0,
            score_bonus: true,
            item: Some(GameItem {
                id: GAMEITEM_THOMPSON,
                ammo_loaded: 50,
                ammo_spare: 300,
            }),
            script_source: None,
            traffic_element_idx: traffic_link,
            hit_forwarded: params.hit_type != HIT_IN_CAR,
            physics_weight: None,
            physics_friction: None,
            group_id: None,
            seat_index: None,
            under_attack_by: params.attacker_id,
        });
    }
}

// ============================================================================
// C_traffic_generator (12 assigned functions)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreamRange {
    pub near_range: f32,
    pub far_range: f32,
    pub mid: f32,
    pub mid_vol: f32,
}

impl ScreamRange {
    pub const fn new(near_range: f32, far_range: f32, mid: f32, mid_vol: f32) -> Self {
        Self {
            near_range,
            far_range,
            mid,
            mid_vol,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoliceActionRequest {
    pub human_actor_id: u32,
    pub human_pos: Vec3,
    pub mode: u32,
    pub known: bool,
    pub range: f32,
    pub in_front: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrafficGenerator {
    pub elements: Vec<TrafficElement>,
    /// Active element indices into `elements` (mirrors `C_traffic_generator::array`).
    pub array: Vec<usize>,
    /// Animation machine pool (mirrors `C_traffic_generator::anims`).
    pub anims: Vec<AnimMachine>,
    pub all_visible: bool,
    pub global_valid_scream: bool,
    pub last_panic: Vec3,
    pub t_horn: i32,
    pub t_scream: i32,
    pub taxi_timer: i32,
    pub num_active: i32,
    pub activate_min: f32,
    pub activate_max: f32,
}

impl Default for TrafficGenerator {
    fn default() -> Self {
        Self::new()
    }
}

/// Sphere-sweep collision helper (`ElemSphere`, radius `0.6`, `rr = 0.36`).
fn elem_sphere(center: Vec3, pos: Vec3, move_v: Vec3, dir: Vec3) -> f32 {
    let d = center - pos;
    let v = move_v - dir;
    let rr = 0.36_f32;
    let dd = d.dot(d);
    if !dd.is_finite() {
        return -1.0;
    }
    if dd <= rr {
        return 0.0;
    }
    let a = v.dot(v);
    if !a.is_finite() || a <= 0.0 {
        return -1.0;
    }
    let b = v.dot(d) * 2.0;
    let disc = b * b - (dd - rr) * a * 4.0;
    if !disc.is_finite() || disc < 0.0 {
        return disc;
    }
    let s = disc.sqrt();
    let inv = 1.0 / (a * 2.0);
    let t1 = (s - b) * inv;
    let t2 = (-b - s) * inv;
    t1.min(t2)
}

impl TrafficGenerator {
    pub fn new() -> Self {
        Self {
            elements: Vec::new(),
            array: Vec::new(),
            anims: Vec::new(),
            all_visible: true,
            global_valid_scream: true,
            last_panic: Vec3::ZERO,
            t_horn: 0,
            t_scream: 0,
            taxi_timer: 0,
            num_active: 0,
            activate_min: 50.0,
            activate_max: 90.0,
        }
    }

    fn is_possible_coll_elem_for(&self, self_idx: usize, elem: &TrafficElement) -> Option<usize> {
        let pos = elem.pos + Vec3::new(0.0, 1.0, 0.0);
        let mut best = 1.0_f32;
        let mut ret: Option<usize> = None;
        for &o_idx in self.array.iter().rev() {
            if o_idx == self_idx {
                continue;
            }
            let Some(o) = self.elements.get(o_idx) else {
                continue;
            };
            if o.active && o.frame_id.is_some() && !o.dead {
                let oc = o.pos + Vec3::new(0.0, 1.0, 0.0);
                if (pos - oc).square() < 100.0 {
                    let t = elem_sphere(oc, pos, o.velocity, elem.velocity);
                    if t < best && t >= 0.0 {
                        best = t;
                        ret = Some(o_idx);
                    }
                }
            }
        }
        ret
    }

    /// Port of `C_traffic_generator::IsPossibleCollElem` (`Game.exe` RVA `0x4e9c0`, VA `0x0044e9c0`).
    pub fn is_possible_coll_elem(&self, elem_idx: usize) -> Option<usize> {
        let elem = self.elements.get(elem_idx)?;
        self.is_possible_coll_elem_for(elem_idx, elem)
    }

    /// Port of `C_traffic_generator::AddElement` (`Game.exe` RVA `0x4ebe0`, VA `0x0044ebe0`).
    ///
    /// Adds `elem_idx` to the active `array` and returns its assigned `AnimMachine`
    /// index, or `None` if already present.
    pub fn add_element(&mut self, elem_idx: usize) -> Option<usize> {
        for &existing in self.array.iter().rev() {
            if existing == elem_idx {
                return None;
            }
        }
        self.array.push(elem_idx);
        if self.anims.len() < self.array.len() {
            self.anims.push(AnimMachine::new());
            return Some(self.anims.len() - 1);
        }
        Some(self.array.len() - 1)
    }

    /// Port of `C_traffic_generator::DelElement` (`Game.exe` RVA `0x4ed00`, VA `0x0044ed00`).
    ///
    /// Removes `elem_idx` from `array` by swapping with the last active element and
    /// swapping its `AnimMachine` slot to the end of the active range.
    pub fn del_element(&mut self, elem_idx: usize) {
        let last = self.array.len().saturating_sub(1);
        for i in (0..self.array.len()).rev() {
            if self.array[i] == elem_idx {
                if i < self.anims.len() && last < self.anims.len() {
                    self.anims.swap(i, last);
                }
                let moved = self.array[last];
                self.array[i] = moved;
                self.array.pop();
                if let Some(removed_elem) = self.elements.get_mut(elem_idx) {
                    removed_elem.machine_idx = None;
                }
                if i != last {
                    if let Some(moved_elem) = self.elements.get_mut(moved) {
                        moved_elem.machine_idx = Some(i);
                    }
                }
                return;
            }
        }
    }

    /// Port of `C_traffic_generator::FizlosNamakatDoAkce` (`Game.exe` RVA `0x4fde0`, VA `0x0044fde0`).
    ///
    /// Converts nearby active police pedestrians (within `range`, optionally in
    /// front cone and with clear line of sight) into armed police `C_entity`
    /// actors and alerts the police action board (`MamProVasAkciHosi`).
    pub fn fizlos_namakat_do_akce(
        &mut self,
        req: PoliceActionRequest,
        actors: &mut Vec<u32>,
        world: &mut PedestrianWorld,
    ) {
        if !self.all_visible || !req.human_pos.is_finite() {
            return;
        }
        let range = finite_or(req.range, 0.0);
        let active_snapshot = self.array.clone();
        for elem_idx in active_snapshot.into_iter().rev() {
            let Some(elem) = self.elements.get(elem_idx) else {
                continue;
            };
            if !elem.active || elem.dead || elem.made_human || !is_police_kind(elem.model_type[2]) {
                continue;
            }
            let Some(fid) = elem.frame_id else {
                continue;
            };
            let (ped_pos, ped_dir) = world
                .find_frame(fid)
                .map(|f| (f.world_pos(), f.world_dir()))
                .unwrap_or((elem.pos, elem.dir));
            if !ped_pos.is_finite() || !ped_dir.is_finite() {
                continue;
            }
            let d = req.human_pos - ped_pos;
            let dist = d.magnitude();
            let reach = if req.in_front {
                let ang = d.angle_to(ped_dir);
                if ang.is_finite() && ang < FRAC_PI_2 {
                    ang.cos() * (range - 10.0) + 10.0
                } else {
                    0.0
                }
            } else {
                range
            };
            if !dist.is_finite() || !reach.is_finite() || dist >= reach {
                continue;
            }
            if dist > 1.0 && world.los_blocked {
                continue;
            }

            let is_woman = elem.model_type[0] == 1;
            let has_gen = elem.generator_id.is_some();
            let pos = elem.pos;
            let dir = elem.dir;

            if let Some(e_mut) = self.elements.get_mut(elem_idx) {
                e_mut.set_alpha(1.0, world);
            }
            world.del_shadow(fid);
            let dup_id = world.duplicate_frame(fid);
            let shadow_model = if is_woman {
                SHADOW_MODEL_WOMAN
            } else {
                SHADOW_MODEL_MAN
            };
            world.add_shadow(fid, shadow_model);

            let Some(new_model_id) = dup_id else {
                continue;
            };
            if let Some(nf) = world.find_frame_mut(new_model_id) {
                nf.pos = pos;
                nf.dir = dir;
                nf.update();
            }
            let entity_id = world.alloc_actor_id();
            let voice = HUMAN_VOICE_POLICE.wrapping_add(world.rng.rnd_int(2) as u8);
            world.spawned_entities.push(SpawnedEntity {
                actor_id: entity_id,
                model_id: new_model_id,
                name: "police_from_traffic".to_string(),
                human_type: HUMAN_TYPE_POLICE,
                voice_type: voice,
                morale: 1.0,
                aggresivity: 1.0,
                sight: 0.6,
                speed: 0.9,
                shooting: 0.5,
                energy: 100.0,
                score_bonus: false,
                item: Some(GameItem {
                    id: GAMEITEM_SW_MP,
                    ammo_loaded: 6,
                    ammo_spare: 30,
                }),
                script_source: None,
                traffic_element_idx: if has_gen { Some(elem_idx) } else { None },
                hit_forwarded: false,
                physics_weight: None,
                physics_friction: None,
                group_id: None,
                seat_index: None,
                under_attack_by: None,
            });
            actors.push(entity_id);
            world.do_rici_actors.push(entity_id);

            let mut elem_taken = self.elements[elem_idx].clone();
            elem_taken.made_human = true;
            elem_taken.deactivate(elem_idx, self, world);
            self.elements[elem_idx] = elem_taken;
        }

        if !actors.is_empty() {
            world.police_action_calls.push(PoliceActionCall {
                target_human_id: req.human_actor_id,
                mode: req.mode,
                actors: actors.clone(),
                known: req.known,
                reach: 200.0,
            });
        }
    }

    /// Port of `C_traffic_generator::Fire` (`Game.exe` RVA `0x50780`, VA `0x00450780`).
    pub fn fire(&mut self, pos: Vec3, range_sq: f32, damage: f32, world: &mut PedestrianWorld) {
        if !self.all_visible {
            return;
        }
        let r_sq = finite_or(range_sq, 0.0);
        let active_snapshot = self.array.clone();
        for elem_idx in active_snapshot.into_iter().rev() {
            let Some(elem) = self.elements.get(elem_idx) else {
                continue;
            };
            if !elem.active {
                continue;
            }
            let dir = elem.pos - pos;
            if dir.square() <= r_sq {
                let mut e = self.elements[elem_idx].clone();
                e.hit(
                    PedHitParams {
                        hit_type: HIT_FIRE,
                        hit_dir: dir,
                        part: HIT_PART_BODY,
                        attacker_id: None,
                        hit_damage: damage,
                    },
                    elem_idx,
                    self,
                    world,
                );
                self.elements[elem_idx] = e;
            }
        }
    }

    /// Port of `C_traffic_generator::GetElemFromFrame` (`Game.exe` RVA `0x50830`, VA `0x00450830`).
    pub fn get_elem_from_frame(&self, frame_id: u32) -> Option<usize> {
        for &elem_idx in self.array.iter().rev() {
            if let Some(e) = self.elements.get(elem_idx) {
                if e.frame_id == Some(frame_id) {
                    return Some(elem_idx);
                }
            }
        }
        None
    }

    /// Port of `C_traffic_generator::GetNearElementDist2` (`Game.exe` RVA `0x508a0`, VA `0x004508a0`).
    pub fn get_near_element_dist2(&self, pos: Vec3) -> f32 {
        let mut best = 1e30_f32;
        for &elem_idx in self.array.iter().rev() {
            if let Some(e) = self.elements.get(elem_idx) {
                if e.active && !e.dead {
                    let d = (pos - e.pos).square();
                    if d < best {
                        best = d;
                    }
                }
            }
        }
        best
    }

    fn is_near_element_before_for(&self, self_idx: usize, elem: &TrafficElement) -> Option<usize> {
        let mut ahead = elem.pos + elem.dir * 0.5;
        ahead.y = 0.0;
        for &other_idx in self.array.iter().rev() {
            if other_idx == self_idx {
                continue;
            }
            let Some(o) = self.elements.get(other_idx) else {
                continue;
            };
            if !o.active || o.dead {
                continue;
            }
            let p = Vec3::new(o.pos.x, 0.0, o.pos.z);
            if (ahead - p).square() < 0.25 {
                return Some(other_idx);
            }
        }
        None
    }

    /// Port of `C_traffic_generator::IsNearElementBefore` (`Game.exe` RVA `0x50920`, VA `0x00450920`).
    pub fn is_near_element_before(&self, elem_idx: usize) -> Option<usize> {
        let elem = self.elements.get(elem_idx)?;
        self.is_near_element_before_for(elem_idx, elem)
    }

    /// Port of `C_traffic_generator::NewPanic(I3D_frame *)` (`Game.exe` RVA `0x50a30`, VA `0x00450a30`).
    pub fn new_panic_frame(&mut self, frame_id: u32, world: &mut PedestrianWorld) {
        if let Some(elem_idx) = self.get_elem_from_frame(frame_id) {
            let last_panic = self.last_panic;
            if let Some(e) = self.elements.get_mut(elem_idx) {
                e.end_mavani_na_taxi(&mut self.anims);
                if e.active && !e.dead {
                    e.set_panic(last_panic, world);
                }
            }
        }
    }

    /// Port of `C_traffic_generator::RailwayInStation` (`Game.exe` RVA `0x50a60`, VA `0x00450a60`).
    pub fn railway_in_station(&mut self, entries: &[RailEntry], world: &mut PedestrianWorld) {
        for entry in entries.iter().rev() {
            let away = -entry.dir;
            let mut best: Option<usize> = None;
            let mut best_dist2 = 225.0_f32;
            for &elem_idx in self.array.iter().rev() {
                let Some(e) = self.elements.get(elem_idx) else {
                    continue;
                };
                if e.active
                    && !e.dead
                    && !e.fleeing
                    && e.generator_id.is_some()
                    && e.num_way < 0
                    && !is_police_kind(e.model_type[2])
                    && e.model_type[2] != TRAFFIC_KIND_MAFIOSO
                    && e.dog_head_id.is_none()
                {
                    let d = e.pos - entry.pos;
                    let dist2 = d.square();
                    if dist2 < best_dist2
                        && (e.pos.y - entry.pos.y).abs() < 2.0
                        && away.angle_to(d) < 1.3
                    {
                        best_dist2 = dist2;
                        best = Some(elem_idx);
                    }
                }
            }

            if let Some(best_idx) = best {
                let Some(fid) = self.elements[best_idx].frame_id else {
                    continue;
                };
                let is_woman = self.elements[best_idx].model_type[0] == 1;
                self.elements[best_idx].set_alpha(1.0, world);
                world.del_shadow(fid);
                let dup_id = world.duplicate_frame(fid);
                let shadow_model = if is_woman {
                    SHADOW_MODEL_WOMAN
                } else {
                    SHADOW_MODEL_MAN
                };
                world.add_shadow(fid, shadow_model);
                if let Some(new_model_id) = dup_id {
                    if let Some(nf) = world.find_frame_mut(new_model_id) {
                        nf.user_data = 0;
                        nf.update();
                    }
                    if world.rail_accept_board {
                        world
                            .rail_boarded
                            .push((new_model_id, entry.wagon, entry.entry));
                        let mut e = self.elements[best_idx].clone();
                        e.deactivate(best_idx, self, world);
                        self.elements[best_idx] = e;
                    } else {
                        if let Some(nf) = world.find_frame_mut(new_model_id) {
                            nf.parent_id = None;
                        }
                        world.released_models.push(new_model_id);
                    }
                }
            }
        }
    }

    /// Port of `C_traffic_generator::AddFreePersonFromCar` (`Game.exe` RVA `0x50f80`, VA `0x00450f80`).
    pub fn add_free_person_from_car(
        &mut self,
        model_id: u32,
        pos_pt: Vec3,
        dir_pt: Vec3,
        world: &mut PedestrianWorld,
    ) -> Option<usize> {
        if let Some(frm) = world.find_frame_mut(model_id) {
            frm.pos += Vec3::new(0.0, 0.5, 0.0);
            frm.update();
        }
        let mut e = TrafficElement::new();
        if !e.set_model(model_id, world) {
            return None;
        }
        let idx = self.elements.len();
        self.elements.push(e);
        let mut elem = self.elements[idx].clone();
        elem.activate_free(true, false, idx, self, world);
        elem.way[0] = dir_pt;
        elem.way[1] = pos_pt;
        elem.num_way = 2;
        elem.detour = false;
        elem.set_new_node(self, world);
        self.elements[idx] = elem;
        Some(idx)
    }

    /// Port of `C_traffic_generator::ElementNewScream` (`Game.exe` RVA `0x510b0`, VA `0x004510b0`).
    pub fn element_new_scream(
        &mut self,
        voice_type: usize,
        id: i32,
        pos: Vec3,
        range: ScreamRange,
        world: &mut PedestrianWorld,
    ) -> bool {
        if !self.global_valid_scream || !world.sound_enabled || self.t_scream > 100 {
            return false;
        }
        if !pos.is_finite() || !world.camera_pos.is_finite() {
            return false;
        }
        let dx = world.camera_pos.x - pos.x;
        let dz = world.camera_pos.z - pos.z;
        let far_r = finite_or(range.far_range, 0.0);
        let dist_sq = dx * dx + dz * dz;
        let max_sq = far_r * far_r;
        if !dist_sq.is_finite() || !max_sq.is_finite() || dist_sq > max_sq {
            return false;
        }
        self.t_scream = self.t_scream.saturating_add(500);
        let adjusted = id.checked_sub(2);
        let Some(adj_i32) = adjusted else {
            return false;
        };
        if adj_i32 < 0 {
            return false;
        }
        let voice_idx = adj_i32 as usize;
        let Some(voice_def) = world.voices.get(voice_idx) else {
            return false;
        };
        let Some(&sound_id) = voice_def.sounds.get(voice_type) else {
            return false;
        };
        if sound_id == 0 {
            return false;
        }
        let sound_file = format!("{:08}.wav", sound_id);
        world.screams.push(ScreamEvent {
            voice_type,
            voice_id: id,
            sound_file,
            pos,
            near_range: finite_or(range.near_range, 1.0),
            far_range: far_r,
            mid: finite_or(range.mid, 0.5),
            mid_vol: finite_or(range.mid_vol, 0.5),
            volume: world.speech_volume,
        });
        true
    }
}

// ============================================================================
// Road Network, Driver, and Traffic Car Types (`C_trf_c.h` / `C_trf_c.cpp`)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RoadLane {
    pub count: [u8; 2],
    pub lane_type: u8,
    pub width: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoadLanes {
    pub cross: u16,
    pub distance: f32,
    pub angle: f32,
    pub priority: bool,
    pub capacity: u16,
    pub count: u16,
    pub lane: [RoadLane; 4],
}

impl Default for RoadLanes {
    fn default() -> Self {
        Self {
            cross: NEARNODE_NONE,
            distance: 0.0,
            angle: 0.0,
            priority: false,
            capacity: 4,
            count: 0,
            lane: [RoadLane::default(); 4],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoadCrossing {
    pub pos: Vec3,
    pub semaphore: bool,
    pub speed: f32,
    pub conns: [u16; 4],
    pub lanes: [RoadLanes; 4],
}

impl Default for RoadCrossing {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            semaphore: false,
            speed: 13.3,
            conns: [NEARNODE_NONE; 4],
            lanes: [RoadLanes::default(); 4],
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
            speed: 13.3,
            conns: [NEARNODE_NONE; 2],
            cross0: NEARNODE_NONE,
            cross1: NEARNODE_NONE,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct RoadNetwork {
    pub crossings: Vec<RoadCrossing>,
    pub nodes: Vec<RoadNode>,
}

impl RoadNetwork {
    pub fn get_near_node(&self, pos: Vec3) -> Option<u16> {
        let mut best: Option<u16> = None;
        let mut best_sq = f32::MAX;
        for (idx, n) in self.nodes.iter().enumerate() {
            let d2 = (n.pos - pos).square();
            if d2 < best_sq {
                best_sq = d2;
                best = Some(idx as u16);
            }
        }
        best
    }

    /// Walks road nodes from `start_node` in `dir` until reaching a crossing.
    pub fn npc_find_path_from_node_to_cross(
        &self,
        start_node: u16,
        dir: Vec3,
        out_path: &mut Vec<CarPathNode>,
    ) -> bool {
        out_path.clear();
        let start_idx = (start_node & NEARNODE_INDEX) as usize;
        let Some(sn) = self.nodes.get(start_idx) else {
            return false;
        };

        // Choose neighbor aligned with `dir`
        let mut next_conn = NEARNODE_NONE;
        let mut best_dot = f32::NEG_INFINITY;
        for &c in &sn.conns {
            if c == NEARNODE_NONE {
                continue;
            }
            let c_pos = self.node_or_cross_pos(c);
            let Some(cp) = c_pos else {
                continue;
            };
            let dot = (cp - sn.pos).normalized().dot(dir);
            if dot > best_dot {
                best_dot = dot;
                next_conn = c;
            }
        }
        if next_conn == NEARNODE_NONE {
            return false;
        }

        // Find road lanes for the segment from the crossing behind `start_node`
        let mut seg_lanes = RoadLanes::default();
        if let Some(c0) = self.crossings.get(sn.cross0 as usize) {
            for rl in &c0.lanes {
                if rl.cross == sn.cross1 {
                    seg_lanes = *rl;
                    break;
                }
            }
        }
        if seg_lanes.cross == NEARNODE_NONE {
            if let Some(c1) = self.crossings.get(sn.cross1 as usize) {
                for rl in &c1.lanes {
                    if rl.cross == sn.cross0 {
                        seg_lanes = *rl;
                        break;
                    }
                }
            }
        }

        out_path.push(CarPathNode {
            road_node: start_node | NEARNODE_FLAG,
            lanes: seg_lanes,
            ..CarPathNode::default()
        });

        let mut prev = start_node | NEARNODE_FLAG;
        let mut curr = next_conn;
        for _ in 0..MAX_GRAPH_STEPS {
            out_path.push(CarPathNode {
                road_node: curr,
                lanes: seg_lanes,
                ..CarPathNode::default()
            });
            if (curr & NEARNODE_FLAG) == 0 {
                return out_path.len() >= 2;
            }
            let idx = (curr & NEARNODE_INDEX) as usize;
            let Some(nd) = self.nodes.get(idx) else {
                return false;
            };
            let nxt = if nd.conns[0] == prev {
                nd.conns[1]
            } else {
                nd.conns[0]
            };
            if nxt == NEARNODE_NONE {
                return false;
            }
            prev = curr;
            curr = nxt;
        }
        false
    }

    pub fn node_or_cross_pos(&self, idx: u16) -> Option<Vec3> {
        if idx == NEARNODE_NONE {
            return None;
        }
        if (idx & NEARNODE_FLAG) != 0 {
            self.nodes
                .get((idx & NEARNODE_INDEX) as usize)
                .map(|n| n.pos)
        } else {
            self.crossings.get(idx as usize).map(|c| c.pos)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LockCross {
    pub first: [[u8; 4]; 4],
    pub second: [[u8; 4]; 4],
    pub crossing: u16,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaneCountRef {
    pub crossing: u16,
    pub conn: usize,
    pub lane_idx: usize,
    pub slot: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CarPathNode {
    pub pos: [Vec3; 4],
    pub distance: [f32; 4],
    pub lane: [u8; 4],
    pub cur_lane: u8,
    pub num_lanes: u8,
    pub num_type2: u8,
    pub speed: f32,
    pub reach_radius: f32,
    pub priority: bool,
    pub straight_count_ref: Option<LaneCountRef>,
    pub turn_count_ref: Option<LaneCountRef>,
    pub road_node: u16,
    pub lanes: RoadLanes,
    pub fixed: bool,
}

impl Default for CarPathNode {
    fn default() -> Self {
        Self {
            pos: [Vec3::ZERO; 4],
            distance: [0.0; 4],
            lane: [0, 1, 2, 3],
            cur_lane: 0,
            num_lanes: 1,
            num_type2: 1,
            speed: 13.3,
            reach_radius: 1.5,
            priority: false,
            straight_count_ref: None,
            turn_count_ref: None,
            road_node: NEARNODE_NONE,
            lanes: RoadLanes::default(),
            fixed: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CarDriver {
    pub car_id: Option<u32>,
    pub path: Vec<CarPathNode>,
    pub lock_crosses: Vec<LockCross>,
    pub next_node: usize,
    pub stop_node: i32,
    pub road_crossing: u16,
    pub road_conn: usize,
    pub end_conn: usize,
    pub end_lane: usize,
    pub state: u32,
    pub traffic_orders: u32,
    pub flags: u32,
    pub path_ending: bool,
}

impl Default for CarDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl CarDriver {
    pub fn new() -> Self {
        Self {
            car_id: None,
            path: Vec::new(),
            lock_crosses: Vec::new(),
            next_node: 1,
            stop_node: -1,
            road_crossing: 0,
            road_conn: 4,
            end_conn: 0,
            end_lane: 0,
            state: 0,
            traffic_orders: 0,
            flags: 0,
            path_ending: false,
        }
    }

    pub fn reset(&mut self) {
        self.state = 0;
        self.flags = 0;
        self.traffic_orders = 0;
        self.path_ending = false;
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CarNameEntry {
    pub name: String,
    pub weight: f32,
    pub max_colors: i32,
    pub police: bool,
    pub no_lane_change: bool,
    pub mafia: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CarState {
    pub id: u32,
    pub frame_id: u32,
    pub model_name: String,
    pub color: u8,
    pub act_state: i32,
    pub pos: Vec3,
    pub dir: Vec3,
    pub rot: Quat,
    pub velocity: Vec3,
    pub angular_velocity: Vec3,
    pub speed: f32,
    pub tank_size: f32,
    pub fuel: f32,
    pub main_lights: bool,
    pub engine_on: bool,
    pub locked: bool,
    pub lock_count: u32,
    pub enter_protect: bool,
    pub enter_protect_seat0: bool,
    pub driver_flag: bool,
    pub driver_killed: bool,
    pub police_car: bool,
    pub mafia_car: bool,
    pub traffic_car: bool,
    pub temporary: bool,
    pub not_saved: bool,
    pub reset_at_rest: bool,
    pub dyn_colls_off: bool,
    pub cut_time: i32,
    pub entry_pos: Vec3,
    pub door0_open: f32,
    pub owners: Vec<Option<u32>>,
    pub seat_masses: Vec<f32>,
    pub seat_positions: Vec<Vec3>,
    pub seat0_props: (bool, bool, bool, bool),
    pub tck_place: (Vec3, Vec3),
    pub driven_by_player: bool,
    pub chces_me_sejmout_radius_sq: f32,
    pub active_car: bool,
    pub update_count: u32,
}

impl CarState {
    pub fn new(id: u32, frame_id: u32, model_name: &str) -> Self {
        Self {
            id,
            frame_id,
            model_name: model_name.to_string(),
            color: 0,
            act_state: ACTSTATE_ACTIVE,
            pos: Vec3::ZERO,
            dir: Vec3::UNIT_Z,
            rot: Quat::IDENTITY,
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            speed: 0.0,
            tank_size: 40.0,
            fuel: 40.0,
            main_lights: false,
            engine_on: false,
            locked: false,
            lock_count: 0,
            enter_protect: true,
            enter_protect_seat0: true,
            driver_flag: false,
            driver_killed: false,
            police_car: false,
            mafia_car: false,
            traffic_car: true,
            temporary: false,
            not_saved: false,
            reset_at_rest: true,
            dyn_colls_off: false,
            cut_time: 0,
            entry_pos: Vec3::new(0.0, -900_000.0, 0.0),
            door0_open: 0.0,
            owners: vec![None, None],
            seat_masses: vec![0.0, 0.0],
            seat_positions: vec![Vec3::new(-0.4, 0.5, 0.0), Vec3::new(0.4, 0.5, 0.0)],
            seat0_props: (false, true, false, false),
            tck_place: (Vec3::new(-1.2, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0)),
            driven_by_player: false,
            chces_me_sejmout_radius_sq: 4.0,
            active_car: true,
            update_count: 0,
        }
    }

    /// Behavioral test for `C_car::ChcesMeSejmout(pos, range)`:
    /// true when `pos` lies within the car's swept front danger zone.
    pub fn chces_me_sejmout(&self, pos: Vec3, _extra_range: f32) -> bool {
        if !self.active_car || self.speed < 0.5 {
            return false;
        }
        let d = pos - self.pos;
        d.square() <= self.chces_me_sejmout_radius_sq && d.dot(self.dir.normalized()) >= 0.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MafianEntry {
    pub car_id: u32,
    pub human1_id: u32,
    pub human2_id: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PoliceReport {
    pub attacker_id: u32,
    pub car_id: u32,
    pub force: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CarHuntOrder {
    pub car_id: u32,
    pub target_id: u32,
    pub flags: u32,
    pub speed_limit: i32,
}

/// Port of `C_traffic_car::S_ELEMENT`.
#[derive(Debug, Clone, PartialEq)]
pub struct TrafficCarElement {
    pub id: u32,
    pub active: bool,
    pub frame_id: Option<u32>,
    pub orig_frame_id: Option<u32>,
    pub car_id: u32,
    pub orig_car_id: Option<u32>,
    pub driver: Option<CarDriver>,
    pub camera_dist: f32,
    pub driver_model_id: Option<u32>,
    pub passenger_model_id: Option<u32>,
    pub anims: AnimMachine,
    pub door_anim_on: bool,
    pub driver_out: bool,
    pub getting_in: bool,
    pub no_lane_change: bool,
    pub police: bool,
    pub swapped: bool,
    pub taken_over: bool,
    pub picked: u8,
    pub external: bool,
    pub mafia: bool,
    pub destroyed: bool,
}

impl TrafficCarElement {
    pub fn new(id: u32, car_id: u32, frame_id: u32) -> Self {
        Self {
            id,
            active: false,
            frame_id: Some(frame_id),
            orig_frame_id: None,
            car_id,
            orig_car_id: None,
            driver: Some(CarDriver {
                car_id: Some(car_id),
                ..CarDriver::new()
            }),
            camera_dist: 0.0,
            driver_model_id: None,
            passenger_model_id: None,
            anims: AnimMachine::new(),
            door_anim_on: false,
            driver_out: false,
            getting_in: false,
            no_lane_change: false,
            police: false,
            swapped: false,
            taken_over: false,
            picked: 0,
            external: false,
            mafia: false,
            destroyed: false,
        }
    }

    /// Port of `C_traffic_car::S_ELEMENT::~S_ELEMENT` (`Game.exe` RVA `0xab900`, VA `0x004ab900`).
    ///
    /// Runs the embedded `C_animations_machine_de_luxe` teardown and marks the
    /// traffic car element inactive and destroyed.
    pub fn destroy(&mut self) {
        self.anims.stop_anims();
        self.anims.model_id = None;
        self.anims.element_idx = None;
        self.active = false;
        self.destroyed = true;
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrafficCarWorld {
    pub roads: RoadNetwork,
    pub cars: Vec<CarState>,
    pub frames: Vec<ModelFrame>,
    pub actors: Vec<WorldActor>,
    pub player_actor_id: Option<u32>,
    pub free_police_pool: Vec<u32>,
    pub los_blocked: bool,
    pub free_temp_car_accepts: bool,
    pub free_temp_actor_accepts: bool,
    pub radar_cars: Vec<(u32, u32)>,
    pub driver_men: Vec<u32>,
    pub del_driver_men: Vec<u32>,
    pub del_shadows: Vec<(u32, u32)>,
    pub released_frames: Vec<u32>,
    pub removed_temp_actors: Vec<u32>,
    pub invalidated_car_damage: Vec<u32>,
    pub do_rici_actors: Vec<u32>,
    pub police_reports: Vec<PoliceReport>,
    pub car_hunts: Vec<CarHuntOrder>,
    pub spawned_entities: Vec<SpawnedEntity>,
    pub ejected_humans: Vec<u32>,
    pub invalidated_police_actors: Vec<u32>,
    pub beep_count: u32,
    pub next_group_id: u32,
    pub next_car_id: u32,
    pub next_frame_id: u32,
    pub next_actor_id: u32,
    pub rng: TrafficRng,
}

impl Default for TrafficCarWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl TrafficCarWorld {
    pub fn new() -> Self {
        Self {
            roads: RoadNetwork::default(),
            cars: Vec::new(),
            frames: Vec::new(),
            actors: Vec::new(),
            player_actor_id: None,
            free_police_pool: Vec::new(),
            los_blocked: false,
            free_temp_car_accepts: false,
            free_temp_actor_accepts: true,
            radar_cars: Vec::new(),
            driver_men: Vec::new(),
            del_driver_men: Vec::new(),
            del_shadows: Vec::new(),
            released_frames: Vec::new(),
            removed_temp_actors: Vec::new(),
            invalidated_car_damage: Vec::new(),
            do_rici_actors: Vec::new(),
            police_reports: Vec::new(),
            car_hunts: Vec::new(),
            spawned_entities: Vec::new(),
            ejected_humans: Vec::new(),
            invalidated_police_actors: Vec::new(),
            beep_count: 0,
            next_group_id: 1,
            next_car_id: 2000,
            next_frame_id: 3000,
            next_actor_id: 4000,
            rng: TrafficRng::new(42),
        }
    }

    pub fn find_car(&self, car_id: u32) -> Option<&CarState> {
        self.cars.iter().find(|c| c.id == car_id)
    }

    pub fn find_car_mut(&mut self, car_id: u32) -> Option<&mut CarState> {
        self.cars.iter_mut().find(|c| c.id == car_id)
    }

    pub fn find_frame(&self, frame_id: u32) -> Option<&ModelFrame> {
        self.frames.iter().find(|f| f.id == frame_id)
    }

    pub fn find_frame_mut(&mut self, frame_id: u32) -> Option<&mut ModelFrame> {
        self.frames.iter_mut().find(|f| f.id == frame_id)
    }

    pub fn find_actor(&self, actor_id: u32) -> Option<&WorldActor> {
        self.actors.iter().find(|a| a.id == actor_id)
    }

    pub fn del_driver_man(&mut self, model_id: u32) {
        self.driver_men.retain(|&id| id != model_id);
        self.del_driver_men.push(model_id);
    }

    pub fn alloc_frame(&mut self, name: &str, file_name: &str) -> u32 {
        self.next_frame_id = self.next_frame_id.wrapping_add(1);
        let id = self.next_frame_id;
        self.frames.push(ModelFrame::new(id, name, file_name));
        id
    }

    pub fn alloc_car_id(&mut self) -> u32 {
        self.next_car_id = self.next_car_id.wrapping_add(1);
        self.next_car_id
    }

    pub fn alloc_actor_id(&mut self) -> u32 {
        self.next_actor_id = self.next_actor_id.wrapping_add(1);
        self.next_actor_id
    }
}

/// Request struct for `TrafficCar::hulaaaaa_muf` (`0xb8940`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoliceTakeoverRequest {
    pub target_actor_id: Option<u32>,
    pub max_cars: i32,
    pub in_front: bool,
    pub filter_car_id: Option<u32>,
    pub range_sq: f32,
}

// ============================================================================
// C_traffic_car (15 assigned functions, including S_ELEMENT::~S_ELEMENT above)
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct TrafficCar {
    pub names: Vec<CarNameEntry>,
    pub elems: Vec<Option<TrafficCarElement>>,
    /// Active traffic element IDs (mirrors `C_traffic_car::v_elems`).
    pub v_elems: Vec<u32>,
    /// Parked traffic element IDs (mirrors `C_traffic_car::v_elems_parking`).
    pub v_elems_parking: Vec<u32>,
    /// External traffic cars awaiting activation (mirrors `C_traffic_car::v_elems_external`).
    pub v_elems_external: Vec<TrafficCarElement>,
    /// Hijacked/ejected cars (mirrors `C_traffic_car::v_car_corovacka`).
    pub v_car_corovacka: Vec<u32>,
    /// Active mafia chase squads (mirrors `C_traffic_car::v_mafian`).
    pub v_mafian: Vec<MafianEntry>,
    pub num_active: i32,
    pub chlupac_count: i32,
    pub mafian_count: i32,
    pub cores_count: i32,
    pub cam_pos: Vec3,
    pub cam_dir: Vec3,
    pub reach: f32,
    pub reach_min: f32,
    pub reach_max: f32,
    pub remove_dist: f32,
    pub destroyed: bool,
}

impl Default for TrafficCar {
    fn default() -> Self {
        Self::new()
    }
}

fn roll_mafia_weapon(rng: &mut TrafficRng) -> GameItem {
    let roll = rng.rand_u32() % 100;
    if roll < 30 {
        GameItem {
            id: GAMEITEM_SW_MP,
            ammo_loaded: 6,
            ammo_spare: 30,
        }
    } else if roll < 60 {
        GameItem {
            id: GAMEITEM_COLT_1911,
            ammo_loaded: 7,
            ammo_spare: 35,
        }
    } else if roll < 80 {
        GameItem {
            id: GAMEITEM_SW_MAGNUM,
            ammo_loaded: 6,
            ammo_spare: 30,
        }
    } else if roll < 90 {
        GameItem {
            id: GAMEITEM_THOMPSON,
            ammo_loaded: 50,
            ammo_spare: 200,
        }
    } else {
        GameItem {
            id: GAMEITEM_SAWED_OFF,
            ammo_loaded: 8,
            ammo_spare: 32,
        }
    }
}

impl TrafficCar {
    pub fn new() -> Self {
        Self {
            names: Vec::new(),
            elems: Vec::new(),
            v_elems: Vec::new(),
            v_elems_parking: Vec::new(),
            v_elems_external: Vec::new(),
            v_car_corovacka: Vec::new(),
            v_mafian: Vec::new(),
            num_active: 0,
            chlupac_count: 0,
            mafian_count: 0,
            cores_count: 0,
            cam_pos: Vec3::ZERO,
            cam_dir: Vec3::UNIT_Z,
            reach: 160.0,
            reach_min: 150.0,
            reach_max: 170.0,
            remove_dist: 180.0,
            destroyed: false,
        }
    }

    pub fn add_slot(&mut self, elem: TrafficCarElement) -> usize {
        let id = elem.id;
        let is_active = elem.active;
        let slot = self.elems.len();
        self.elems.push(Some(elem));
        if is_active {
            self.v_elems.push(id);
            self.num_active = self.num_active.saturating_add(1);
        }
        slot
    }

    fn find_slot_by_elem_id(&self, elem_id: u32) -> Option<usize> {
        self.elems
            .iter()
            .position(|slot| slot.as_ref().map(|e| e.id == elem_id).unwrap_or(false))
    }

    fn find_active_slot_by_car(&self, car_id: u32) -> Option<usize> {
        for &eid in self.v_elems.iter().rev() {
            if let Some(slot) = self.find_slot_by_elem_id(eid) {
                if let Some(ref e) = self.elems[slot] {
                    if e.car_id == car_id {
                        return Some(slot);
                    }
                }
            }
        }
        None
    }

    /// Port of `C_traffic_car::`scalar deleting destructor'` (`Game.exe` RVA `0xaa810`, VA `0x004aa810`).
    ///
    /// Executes `C_traffic_car::~C_traffic_car()` (releasing `names`), marks the
    /// actor destroyed, and returns whether the MSVC deleting bit (`flags & 1`) was set.
    pub fn scalar_deleting_destructor(&mut self, flags: u32) -> bool {
        self.names.clear();
        self.destroyed = true;
        (flags & 1) != 0
    }

    /// Port of `C_traffic_car::DeactivateElem` (`Game.exe` RVA `0xab140`, VA `0x004ab140`).
    pub fn deactivate_elem(
        &mut self,
        index: usize,
        game_done: bool,
        world: &mut TrafficCarWorld,
    ) -> bool {
        let Some(slot_ref) = self.elems.get(index) else {
            return false;
        };
        if slot_ref.is_none() {
            return false;
        }

        // First clear all crossing locks via `clear_blocking`
        let lock_count = self.elems[index]
            .as_ref()
            .and_then(|e| e.driver.as_ref())
            .map(|d| d.lock_crosses.len())
            .unwrap_or(0);
        for lock_idx in (0..lock_count).rev() {
            self.clear_blocking(index, lock_idx, &mut world.roads);
        }

        let Some(mut elem) = self.elems[index].take() else {
            return false;
        };

        // Remove from v_car_corovacka
        if let Some(pos) = self
            .v_car_corovacka
            .iter()
            .rposition(|&cid| cid == elem.car_id)
        {
            self.v_car_corovacka.remove(pos);
        }

        if let Some(car) = world.find_car_mut(elem.car_id) {
            car.main_lights = false;
            car.update_count = car.update_count.saturating_add(1);
        }

        if let Some(ref mut drv) = elem.driver {
            drv.stop_node = -1;
            drv.lock_crosses.clear();

            if drv.road_conn < 4 {
                if let Some(cr) = world.roads.crossings.get_mut(drv.road_crossing as usize) {
                    cr.lanes[drv.road_conn].count = cr.lanes[drv.road_conn].count.saturating_sub(1);
                }
            }

            if !drv.path.is_empty() {
                let last = drv.path.len() - 1;
                for j in 0..last {
                    let rn = drv.path[j].road_node;
                    if (rn & NEARNODE_FLAG) == 0 && rn != drv.road_crossing {
                        let next_rn = drv.path[j + 1].road_node;
                        if let Some(cr) = world.roads.crossings.get_mut(rn as usize) {
                            for k in 0..4 {
                                if cr.conns[k] == next_rn {
                                    cr.lanes[k].count = cr.lanes[k].count.saturating_sub(1);
                                    break;
                                }
                            }
                        }
                    }
                }
                let last_rn = drv.path[last].road_node;
                if drv.end_conn < 4 {
                    if let Some(cr) = world.roads.crossings.get_mut(last_rn as usize) {
                        cr.lanes[drv.end_conn].count =
                            cr.lanes[drv.end_conn].count.saturating_sub(1);
                    }
                }
            }

            if !elem.swapped {
                if let Some(car) = world.find_car_mut(elem.car_id) {
                    car.active_car = false;
                }
                if let Some(fid) = elem.frame_id {
                    if let Some(frm) = world.find_frame_mut(fid) {
                        frm.on = false;
                    }
                }
                drv.reset();
            }
            drv.path.clear();
        }

        elem.active = false;
        self.num_active = self.num_active.saturating_sub(1);

        if let Some(pos) = self.v_elems.iter().rposition(|&eid| eid == elem.id) {
            self.v_elems.remove(pos);
        }
        if let Some(pos) = self.v_elems_parking.iter().rposition(|&eid| eid == elem.id) {
            self.v_elems_parking.remove(pos);
        }

        if let Some(fid) = elem.frame_id {
            world.del_shadows.push((fid, SHADOW_TYPE_CAR));
        }

        if let Some(pm) = elem.passenger_model_id {
            if !elem.police && !elem.mafia {
                world.del_driver_man(pm);
                if let Some(pf) = world.find_frame_mut(pm) {
                    pf.parent_id = None;
                }
                world.released_frames.push(pm);
                elem.passenger_model_id = None;
            } else if let Some(dm) = elem.driver_model_id {
                world.del_driver_man(dm);
            }
        } else if let Some(dm) = elem.driver_model_id {
            world.del_driver_man(dm);
        }

        if elem.door_anim_on && !elem.getting_in {
            if let Some(am) = elem.anims.model_id {
                world.released_frames.push(am);
            }
        }

        if elem.swapped {
            if let Some(orig_fid) = elem.orig_frame_id {
                if let Some(dm) = elem.driver_model_id {
                    if let Some(df) = world.find_frame_mut(dm) {
                        df.parent_id = Some(orig_fid);
                    }
                }
            }
            if !game_done {
                world.removed_temp_actors.push(elem.car_id);
            }
            if let Some(oc) = elem.orig_car_id {
                elem.car_id = oc;
            }
            if let Some(of) = elem.orig_frame_id {
                elem.frame_id = Some(of);
            }
            elem.swapped = false;
        }

        if world.player_actor_id.is_some() {
            world.invalidated_car_damage.push(elem.car_id);
        }

        if let Some(car) = world.find_car_mut(elem.car_id) {
            car.entry_pos = Vec3::new(0.0, -900_000.0, 0.0);
            while car.locked {
                car.lock_count = car.lock_count.saturating_sub(1);
                if car.lock_count == 0 {
                    car.locked = false;
                }
            }
            car.enter_protect = true;
        }
        elem.taken_over = false;

        if elem.external {
            elem.driver = None;
            if let Some(dm) = elem.driver_model_id.take() {
                world.del_driver_man(dm);
                if let Some(df) = world.find_frame_mut(dm) {
                    df.parent_id = None;
                }
                world.released_frames.push(dm);
            }
            if let Some(pm) = elem.passenger_model_id.take() {
                if let Some(pf) = world.find_frame_mut(pm) {
                    pf.parent_id = None;
                }
                world.released_frames.push(pm);
            }
            if let Some(car) = world.find_car_mut(elem.car_id) {
                if !car.owners.is_empty() {
                    car.owners[0] = None;
                }
                if car.owners.len() > 1 {
                    car.owners[1] = None;
                }
                car.traffic_car = false;
            }
            if !world.free_temp_car_accepts {
                world.do_rici_actors.push(elem.car_id);
            }
            elem.destroy();
        }
        true
    }

    fn is_in_reach(&self, pos: Vec3, radius: f32) -> bool {
        let diff = pos - self.cam_pos;
        let dist = diff.magnitude();
        let angle = self.cam_dir.angle_to(diff);
        let factor = if angle < 1.571 {
            (1.0 - angle.sin()) * 0.3 + 0.7
        } else {
            0.7
        };
        (radius * factor) as f64 > dist as f64
    }

    fn find_last_crossing(
        &self,
        crossing: &mut u16,
        dir_out: &mut i32,
        roads: &RoadNetwork,
        rng: &mut TrafficRng,
    ) -> bool {
        let mut visited: Vec<u16> = vec![*crossing];
        let Some(start_cr) = roads.crossings.get(*crossing as usize) else {
            return false;
        };
        let mut pos = start_cr.pos;

        for _ in 0..MAX_GRAPH_STEPS {
            let mut best = PI;
            let mut second = PI;
            let mut cross = [0u16; 4];
            let mut to = [Vec3::ZERO; 4];
            let mut count = 0usize;
            let Some(cr) = roads.crossings.get(*crossing as usize) else {
                return false;
            };
            for lane in &cr.lanes {
                if lane.cross != NEARNODE_NONE {
                    if let Some(nc) = roads.crossings.get(lane.cross as usize) {
                        cross[count] = lane.cross;
                        to[count] = nc.pos - pos;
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
            if second_dir >= 0 && rng.rnd_f32() > 0.65 {
                first_dir = second_dir;
            }
            let old = *crossing;
            let next = cross[first_dir as usize];
            let Some(next_cr) = roads.crossings.get(next as usize) else {
                return false;
            };
            let mut k: i32 = -1;
            for idx in (0..4).rev() {
                if next_cr.lanes[idx].cross == old {
                    k = idx as i32;
                    break;
                }
            }
            *dir_out = k;
            if *dir_out < 0 {
                return false;
            }
            *crossing = next;
            visited.push(next);
            pos = next_cr.pos;
            if !self.is_in_reach(pos, self.reach) {
                return true;
            }
        }
        false
    }

    fn find_nodes_index(
        &self,
        node: &mut u16,
        crossing: &mut u16,
        dir: usize,
        roads: &RoadNetwork,
    ) -> bool {
        let Some(cr) = roads.crossings.get(*crossing as usize) else {
            return false;
        };
        if dir >= 4 {
            return false;
        }
        *node = cr.conns[dir];
        if *node == NEARNODE_NONE {
            return false;
        }
        let n_idx = (*node & NEARNODE_INDEX) as usize;
        let Some(nd0) = roads.nodes.get(n_idx) else {
            return false;
        };
        let second = usize::from(nd0.conns[0] == *crossing);
        *crossing = *node;
        *node = nd0.conns[second];

        for _ in 0..MAX_GRAPH_STEPS {
            let node_idx = (*node & NEARNODE_INDEX) as usize;
            let cross_idx = (*crossing & NEARNODE_INDEX) as usize;
            let (Some(n_cur), Some(c_cur)) =
                (roads.nodes.get(node_idx), roads.nodes.get(cross_idx))
            else {
                return false;
            };
            if self.is_in_reach(n_cur.pos, self.reach) {
                return true;
            }
            if self.is_in_reach(c_cur.pos, self.reach) {
                return true;
            }
            let first = n_cur.conns[0];
            if (first & NEARNODE_FLAG) == 0 || (n_cur.conns[1] & NEARNODE_FLAG) == 0 {
                return false;
            }
            if first == *crossing {
                *crossing = *node;
                *node = n_cur.conns[1];
            } else {
                *crossing = *node;
                *node = n_cur.conns[0];
            }
        }
        false
    }

    /// Port of `C_traffic_car::GetNewPosInfo` (`Game.exe` RVA `0xaf1c0`, VA `0x004af1c0`),
    /// including inlined `FindNodesIndex`, `FindLastCrossing`, and `IsInReach`.
    pub fn get_new_pos_info(
        &self,
        roads: &RoadNetwork,
        rng: &mut TrafficRng,
    ) -> Option<(u16, u16)> {
        let near_node = (roads.get_near_node(self.cam_pos)? & NEARNODE_INDEX) as usize;
        let nd = roads.nodes.get(near_node)?;
        if nd.cross0 == NEARNODE_NONE || nd.cross1 == NEARNODE_NONE {
            return None;
        }
        let c0 = roads.crossings.get(nd.cross0 as usize)?;
        let c1 = roads.crossings.get(nd.cross1 as usize)?;
        let v0 = c0.pos - nd.pos;
        let v1 = c1.pos - nd.pos;
        let mut cross = if self.cam_dir.angle_to(v0) < self.cam_dir.angle_to(v1) {
            nd.cross0
        } else {
            nd.cross1
        };

        let mut node = 0u16;
        let mut dir: i32 = -1;
        let cross_pos = roads.crossings.get(cross as usize)?.pos;
        if self.is_in_reach(cross_pos, self.reach) {
            if !self.find_last_crossing(&mut cross, &mut dir, roads, rng) {
                return None;
            }
        } else {
            node = if nd.cross0 == cross {
                nd.cross1
            } else {
                nd.cross0
            };
            let cr = roads.crossings.get(cross as usize)?;
            for i in (0..4).rev() {
                if cr.lanes[i].cross == node {
                    dir = i as i32;
                    break;
                }
            }
        }
        if !(0..=3).contains(&dir) {
            return None;
        }
        let mut crossing = cross;
        if self.find_nodes_index(&mut node, &mut crossing, dir as usize, roads) {
            Some((node, crossing))
        } else {
            None
        }
    }

    /// Port of `C_traffic_car::PrepareNextDir` (`Game.exe` RVA `0xb30b0`, VA `0x004b30b0`).
    pub fn prepare_next_dir(
        &mut self,
        index: usize,
        count_road: bool,
        roads: &mut RoadNetwork,
        rng: &mut TrafficRng,
    ) -> bool {
        let Some(Some(elem)) = self.elems.get_mut(index) else {
            return false;
        };
        let Some(ref mut drv) = elem.driver else {
            return false;
        };
        if drv.path.len() < 2 {
            return false;
        }
        let path_len = drv.path.len();
        let cross = drv.path[path_len - 1].road_node;
        let prev = drv.path[path_len - 2].road_node;
        let (Some(cr_copy), Some(pn)) = (
            roads.crossings.get(cross as usize).copied(),
            roads.nodes.get((prev & NEARNODE_INDEX) as usize).copied(),
        ) else {
            return false;
        };

        let dir = Vec2::new(cr_copy.pos.x - pn.pos.x, cr_copy.pos.z - pn.pos.z);
        let mut prev_idx: usize = 0;
        let mut conn_idx = [0usize; 4];
        let mut order = [0usize; 4];
        let mut angles = [0.0_f32; 4];
        let mut ratios = [0.0_f32; 4];
        let mut n = 0usize;

        for i in 0..4 {
            if cr_copy.lanes[i].cross != NEARNODE_NONE
                && cr_copy.conns[i] != prev
                && cr_copy.conns[i] != NEARNODE_NONE
            {
                let count = cr_copy.lanes[i]
                    .lane
                    .iter()
                    .filter(|l| l.lane_type == LANE_TRAFFIC)
                    .count();
                if count > 0 {
                    let conn_node_idx = (cr_copy.conns[i] & NEARNODE_INDEX) as usize;
                    let conn_pos = roads
                        .nodes
                        .get(conn_node_idx)
                        .map(|nd| nd.pos)
                        .unwrap_or(cr_copy.pos);
                    conn_idx[n] = i;
                    let v = Vec2::new(conn_pos.x - cr_copy.pos.x, conn_pos.z - cr_copy.pos.z);
                    angles[n] = angle_to2(v, dir);
                    let used = cr_copy.lanes[i].count as usize + 1;
                    let capacity = cr_copy.lanes[i].capacity as usize;
                    ratios[n] = if used > capacity && capacity > 0 {
                        used as f32 / capacity as f32
                    } else if used > capacity {
                        used as f32
                    } else {
                        0.0
                    };
                    if n > 0 {
                        let mut ins = 0usize;
                        for j in (0..n).rev() {
                            if ratios[order[j]] <= ratios[n] {
                                ins = j + 1;
                                break;
                            }
                        }
                        for k in (ins + 1..=n).rev() {
                            order[k] = order[k - 1];
                        }
                        order[ins] = n;
                    } else {
                        order[0] = 0;
                    }
                    n += 1;
                }
            } else if cr_copy.conns[i] == prev {
                prev_idx = i;
            }
        }

        if n == 0 {
            let mut k = 0usize;
            for i in (0..4).rev() {
                if cr_copy.conns[i] == prev {
                    k = i;
                    break;
                }
            }
            drv.end_conn = k;
            let mut lane = drv.path[path_len - 1].cur_lane as usize;
            let count = cr_copy.lanes[k]
                .lane
                .iter()
                .filter(|l| l.lane_type == LANE_TRAFFIC)
                .count();
            if count > 0 && lane > count - 1 {
                lane = count - 1;
            }
            drv.end_lane = lane;
            if count_road {
                if let Some(cr) = roads.crossings.get_mut(cross as usize) {
                    cr.lanes[k].count = cr.lanes[k].count.saturating_add(1);
                }
            }
            return true;
        }

        let mut z = 0usize;
        while z < n && ratios[order[z]] <= 0.0 {
            z += 1;
        }
        let choice = if z == 0 {
            order[0]
        } else {
            order[(rng.rand_u32() as usize) % z]
        };
        let conn = conn_idx[choice];
        drv.end_conn = conn;
        let mut lane = drv.path[path_len - 1].cur_lane as usize;
        let mut lane_list = [0u8; 4];
        let mut count = 0usize;
        for j in 0..4 {
            if cr_copy.lanes[conn].lane[j].lane_type == LANE_TRAFFIC {
                lane_list[count] = j as u8;
                count += 1;
            }
        }

        let mut score = 0i32;
        if n == 3 {
            for j in (0..n).rev() {
                if j != choice {
                    if angles[choice] <= angles[j] {
                        score -= 1;
                    }
                    if angles[choice] >= angles[j] {
                        score += 1;
                    }
                }
            }
        } else if n == 2 {
            let other = 1 - choice;
            if angles[choice].abs() > angles[other].abs() {
                score = if angles[choice] > angles[other] {
                    1
                } else {
                    -1
                };
            } else if (angles[choice].abs() - angles[other].abs()).abs() < 0.35 {
                score = if angles[choice] > 0.0 { 1 } else { -1 };
            }
        }

        if score > 0 {
            let num_t2 = drv.path[path_len - 1].num_type2 as i32;
            let l = (num_t2 - 1).clamp(0, 3) as usize;
            drv.path[path_len - 2].cur_lane = l as u8;
            drv.path[path_len - 1].cur_lane = l as u8;
            let l_idx = (drv.path[path_len - 2].lane[l] as usize).min(3);
            drv.path[path_len - 2].straight_count_ref = Some(LaneCountRef {
                crossing: cross,
                conn: prev_idx,
                lane_idx: l_idx,
                slot: 1,
            });
            drv.path[path_len - 2].turn_count_ref = Some(LaneCountRef {
                crossing: cross,
                conn: prev_idx,
                lane_idx: l_idx,
                slot: 0,
            });
            lane = 3;
            drv.state &= !DRIVER_STATE_TURN_LEFT;
            drv.state |= DRIVER_STATE_TURN_RIGHT;
        } else if score < 0 {
            lane = 0;
            drv.path[path_len - 2].cur_lane = 0;
            drv.path[path_len - 1].cur_lane = 0;
            let l_idx = (drv.path[path_len - 2].lane[0] as usize).min(3);
            drv.path[path_len - 2].straight_count_ref = Some(LaneCountRef {
                crossing: cross,
                conn: prev_idx,
                lane_idx: l_idx,
                slot: 1,
            });
            drv.path[path_len - 2].turn_count_ref = Some(LaneCountRef {
                crossing: cross,
                conn: prev_idx,
                lane_idx: l_idx,
                slot: 0,
            });
            drv.state &= !DRIVER_STATE_TURN_RIGHT;
            drv.state |= DRIVER_STATE_TURN_LEFT;
        } else {
            drv.state &= !DRIVER_STATE_TURN_RIGHT;
            drv.state &= !DRIVER_STATE_TURN_LEFT;
            let safe_lane = lane.min(3);
            let l_idx = (drv.path[path_len - 2].lane[safe_lane] as usize).min(3);
            drv.path[path_len - 2].straight_count_ref = Some(LaneCountRef {
                crossing: cross,
                conn: prev_idx,
                lane_idx: l_idx,
                slot: 1,
            });
            drv.path[path_len - 2].turn_count_ref = Some(LaneCountRef {
                crossing: cross,
                conn: prev_idx,
                lane_idx: l_idx,
                slot: 0,
            });
            if count > 0
                && safe_lane < count
                && drv.path[path_len - 2].lane[safe_lane] > lane_list[safe_lane]
                && count - 1 > safe_lane
            {
                for (k, &ll) in lane_list.iter().enumerate().take(count).skip(safe_lane + 1) {
                    if drv.path[path_len - 2].lane[safe_lane] == ll {
                        lane = k;
                        break;
                    }
                }
            }
        }

        if count > 0 && lane > count - 1 {
            lane = count - 1;
        }
        drv.end_lane = lane;
        if count_road {
            if let Some(cr) = roads.crossings.get_mut(cross as usize) {
                cr.lanes[conn].count = cr.lanes[conn].count.saturating_add(1);
            }
        }
        true
    }

    /// Port of `C_traffic_car::ClearBlocking` (`Game.exe` RVA `0xb3e10`, VA `0x004b3e10`).
    pub fn clear_blocking(&self, index: usize, lock_idx: usize, roads: &mut RoadNetwork) -> bool {
        let Some(Some(elem)) = self.elems.get(index) else {
            return false;
        };
        let Some(ref drv) = elem.driver else {
            return false;
        };
        let Some(lock) = drv.lock_crosses.get(lock_idx) else {
            return false;
        };
        let Some(crossing) = roads.crossings.get_mut(lock.crossing as usize) else {
            return false;
        };
        for j in (0..4).rev() {
            for k in (0..4).rev() {
                if lock.first[j][k] != 0 {
                    crossing.lanes[j].lane[k].count[1] =
                        crossing.lanes[j].lane[k].count[1].saturating_sub(1);
                }
                if lock.second[j][k] != 0 {
                    crossing.lanes[j].lane[k].count[0] =
                        crossing.lanes[j].lane[k].count[0].saturating_sub(1);
                }
            }
        }
        true
    }

    /// Port of `C_traffic_car::ChodDoRici` (`Game.exe` RVA `0xb8550`, VA `0x004b8550`).
    ///
    /// A pedestrian model walks into a parked or hijacked traffic car and takes
    /// the driver seat, starting the door-open & enter animation.
    pub fn chod_do_rici(
        &mut self,
        model_id: u32,
        car_id: u32,
        world: &mut TrafficCarWorld,
    ) -> bool {
        let Some(slot) = self.find_active_slot_by_car(car_id) else {
            return false;
        };
        let elem_id = match self.elems[slot].as_ref() {
            Some(e) => e.id,
            None => return false,
        };

        if let Some(p_idx) = self.v_elems_parking.iter().rposition(|&eid| eid == elem_id) {
            self.v_elems_parking.remove(p_idx);
        } else if let Some(c_idx) = self.v_car_corovacka.iter().rposition(|&cid| cid == car_id) {
            self.v_car_corovacka.remove(c_idx);
        } else {
            return false;
        }

        let Some(Some(elem)) = self.elems.get_mut(slot) else {
            return false;
        };
        elem.getting_in = true;
        elem.driver_out = false;
        if let Some(old_pm) = elem.passenger_model_id.take() {
            world.del_driver_man(old_pm);
            if let Some(pf) = world.find_frame_mut(old_pm) {
                pf.parent_id = None;
            }
            world.released_frames.push(old_pm);
        }
        elem.passenger_model_id = Some(model_id);

        if let Some(ref mut drv) = elem.driver {
            drv.traffic_orders &= !DRIVER_ORDER_PARK;
            drv.flags &= !DRIVER_FLAGS_PARKED;
            if let Some(n) = drv.path.get_mut(drv.next_node) {
                if n.cur_lane > 0 {
                    n.cur_lane -= 1;
                }
            }
            if drv.next_node > 0 {
                if let Some(prev_n) = drv.path.get_mut(drv.next_node - 1) {
                    if prev_n.cur_lane > 0 {
                        prev_n.cur_lane -= 1;
                    }
                }
            }
        }

        let place_info = if let Some(car) = world.find_car_mut(car_id) {
            if !car.owners.is_empty() {
                car.owners[0] = None;
            }
            if !car.seat_masses.is_empty() {
                car.seat_masses[0] = 10.0;
            }
            car.door0_open = 1.0;
            car.enter_protect_seat0 = false;
            car.locked = true;
            car.lock_count = car.lock_count.saturating_add(1);
            car.driver_flag = true;
            Some((car.tck_place.0, car.tck_place.1))
        } else {
            None
        };

        if let Some((pos, dir)) = place_info {
            if let Some(mf) = world.find_frame_mut(model_id) {
                mf.pos = pos;
                mf.dir = dir;
                mf.update();
            }
            elem.anims.init_for_model(model_id);
            elem.anims.set_anim("AutoSmNas FL.i3d", true, 1200, -1);
            elem.door_anim_on = true;
        }
        true
    }

    /// Port of `C_traffic_car::HulaaaaaMuf` (`Game.exe` RVA `0xb8940`, VA `0x004b8940`).
    ///
    /// Converts up to `max_cars` active police traffic cars within `range_sq`
    /// (and optionally in front with clear LOS) into active chase police cars.
    pub fn hulaaaaa_muf(
        &mut self,
        req: PoliceTakeoverRequest,
        cars_out: &mut Vec<u32>,
        world: &mut TrafficCarWorld,
    ) {
        let mut remaining = req.max_cars;
        let range_sq = finite_or(req.range_sq, 0.0);
        let target_pos = req
            .target_actor_id
            .and_then(|aid| world.find_actor(aid))
            .map(|a| a.pos);

        let v_snapshot = self.v_elems.clone();
        for eid in v_snapshot.into_iter().rev() {
            if remaining <= 0 {
                break;
            }
            let Some(slot) = self.find_slot_by_elem_id(eid) else {
                continue;
            };
            let Some(Some(elem)) = self.elems.get(slot) else {
                continue;
            };
            if !elem.police || !elem.active || elem.frame_id.is_none() {
                continue;
            }
            let Some(src_car) = world.find_car(elem.car_id).cloned() else {
                continue;
            };
            if let Some(filter_cid) = req.filter_car_id {
                if elem.car_id != filter_cid && !src_car.driver_killed {
                    continue;
                }
            }
            if let Some(w_pos) = target_pos {
                if !w_pos.is_finite() || !src_car.pos.is_finite() {
                    continue;
                }
                let d = w_pos - src_car.pos;
                let dist_sq = d.square();
                if !dist_sq.is_finite() || dist_sq > range_sq {
                    continue;
                }
                if req.in_front {
                    let dot = d.dot(src_car.dir);
                    if !src_car.dir.is_finite() || !dot.is_finite() || dot < 0.0 {
                        continue;
                    }
                }
                if world.los_blocked {
                    continue;
                }
            }

            let frame_pos = elem
                .frame_id
                .and_then(|fid| world.find_frame(fid))
                .map(|f| (f.pos, f.rot))
                .unwrap_or((src_car.pos, src_car.rot));

            let new_car_id = if let Some(pooled_cid) = world.free_police_pool.pop() {
                let mut need_beep = false;
                let mut pooled_fid: Option<u32> = None;
                if let Some(pc) = world.find_car_mut(pooled_cid) {
                    if pc.act_state == ACTSTATE_NONE {
                        need_beep = true;
                    }
                    pooled_fid = Some(pc.frame_id);
                    pc.pos = frame_pos.0;
                    pc.rot = frame_pos.1;
                }
                if need_beep {
                    world.beep_count = world.beep_count.saturating_add(1);
                }
                if let Some(pfid) = pooled_fid {
                    if let Some(pf) = world.find_frame_mut(pfid) {
                        pf.on = true;
                        pf.parent_id = Some(0);
                        pf.pos = frame_pos.0;
                        pf.rot = frame_pos.1;
                    }
                }
                pooled_cid
            } else {
                let model_file = format!("{}0{}.i3d", src_car.model_name, src_car.color);
                let car_name = format!("Police auto{}", self.cores_count);
                self.cores_count = self.cores_count.saturating_add(1);
                let new_fid = world.alloc_frame(&car_name, &model_file);
                if let Some(nf) = world.find_frame_mut(new_fid) {
                    nf.parent_id = Some(0);
                    nf.pos = frame_pos.0;
                    nf.rot = frame_pos.1;
                    nf.on = true;
                }
                let cid = world.alloc_car_id();
                let mut new_car = CarState::new(cid, new_fid, &src_car.model_name);
                new_car.color = src_car.color;
                new_car.pos = frame_pos.0;
                new_car.rot = frame_pos.1;
                new_car.not_saved = true;
                new_car.temporary = true;
                new_car.police_car = true;
                world.cars.push(new_car);
                cid
            };

            if let Some(nc) = world.find_car_mut(new_car_id) {
                nc.fuel = nc.tank_size;
                nc.velocity = src_car.velocity;
                nc.angular_velocity = src_car.angular_velocity;
                nc.reset_at_rest = false;
                nc.engine_on = true;
            }
            if let Some(Some(e_mut)) = self.elems.get_mut(slot) {
                e_mut.taken_over = true;
            }
            if let Some(oc) = world.find_car_mut(src_car.id) {
                oc.main_lights = false;
            }
            self.chlupac_count = self.chlupac_count.saturating_add(1);
            cars_out.push(new_car_id);
            remaining -= 1;
        }
    }

    /// Port of `C_traffic_car::CoDelasTyCuraku` (`Game.exe` RVA `0xb9460`, VA `0x004b9460`).
    pub fn co_delas_ty_curaku(
        &self,
        car_id: u32,
        attacker_id: u32,
        force: f32,
        world: &mut TrafficCarWorld,
    ) -> bool {
        for &eid in self.v_elems.iter().rev() {
            if let Some(slot) = self.find_slot_by_elem_id(eid) {
                if let Some(Some(elem)) = self.elems.get(slot) {
                    if elem.car_id == car_id && elem.police && !elem.taken_over {
                        world.police_reports.push(PoliceReport {
                            attacker_id,
                            car_id,
                            force: finite_or(force, 0.0),
                        });
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Port of `C_traffic_car::CoDelasTyCuraku1` (`Game.exe` RVA `0xb94d0`, VA `0x004b94d0`).
    pub fn co_delas_ty_curaku1(
        &mut self,
        car_id: u32,
        attacker_id: u32,
        force: f32,
        world: &mut TrafficCarWorld,
    ) -> bool {
        let mut trigger_krles = false;
        let mut matched_mafia = false;
        for &eid in self.v_elems.iter().rev() {
            if let Some(slot) = self.find_slot_by_elem_id(eid) {
                if let Some(Some(elem)) = self.elems.get(slot) {
                    if elem.car_id == car_id {
                        let is_player = if let Some(car) = world.find_car(attacker_id) {
                            car.driven_by_player
                        } else {
                            Some(attacker_id) == world.player_actor_id
                        };
                        if elem.mafia && is_player && !elem.taken_over {
                            matched_mafia = true;
                            if finite_or(force, 0.0) > 5.0 {
                                trigger_krles = true;
                            }
                            break;
                        }
                    }
                }
            }
        }
        if trigger_krles {
            self.krles(car_id, attacker_id, world);
        }
        matched_mafia && trigger_krles
    }

    /// Port of `C_traffic_car::MafianVystrik` (`Game.exe` RVA `0xb9580`, VA `0x004b9580`).
    pub fn mafian_vystrik(&mut self) {
        self.mafian_count -= 1;
        if self.mafian_count < 0 {
            self.mafian_count = 0;
        }
    }

    fn chlupatej_vystrik(&mut self) {
        self.chlupac_count -= 1;
        if self.chlupac_count < 0 {
            self.chlupac_count = 0;
        }
    }

    /// Port of `C_traffic_car::Krles` (`Game.exe` RVA `0xb95a0`, VA `0x004b95a0`).
    ///
    /// Replaces a hit mafia traffic car with a temporary mafia chase car and
    /// spawns 1 or 2 armed mafiosi (`mafian0`, optional `mafian1`) hunting the attacker.
    pub fn krles(
        &mut self,
        car_id: u32,
        attacker_act_id: u32,
        world: &mut TrafficCarWorld,
    ) -> bool {
        let mut spawned = false;
        let v_snapshot = self.v_elems.clone();
        for eid in v_snapshot.into_iter().rev() {
            let Some(slot) = self.find_slot_by_elem_id(eid) else {
                continue;
            };
            let Some(Some(elem)) = self.elems.get(slot) else {
                continue;
            };
            if elem.car_id != car_id {
                continue;
            }
            let Some(src_car) = world.find_car(car_id).cloned() else {
                continue;
            };
            if src_car.driver_killed {
                return false;
            }

            let frame_pos = elem
                .frame_id
                .and_then(|fid| world.find_frame(fid))
                .map(|f| (f.pos, f.rot))
                .unwrap_or((src_car.pos, src_car.rot));
            let has_passenger = elem.passenger_model_id.is_some();

            let model_file = format!("{}0{}.i3d", src_car.model_name, src_car.color);
            let car_name = format!("Mafian car{}", self.cores_count);
            self.cores_count = self.cores_count.saturating_add(1);
            let new_fid = world.alloc_frame(&car_name, &model_file);
            if let Some(nf) = world.find_frame_mut(new_fid) {
                nf.parent_id = Some(0);
                nf.pos = frame_pos.0;
                nf.rot = frame_pos.1;
                nf.on = true;
            }
            let new_cid = world.alloc_car_id();
            let mut new_car = CarState::new(new_cid, new_fid, &src_car.model_name);
            new_car.color = src_car.color;
            new_car.pos = frame_pos.0;
            new_car.rot = frame_pos.1;
            new_car.not_saved = true;
            new_car.temporary = true;
            new_car.fuel = new_car.tank_size;
            new_car.velocity = src_car.velocity;
            new_car.angular_velocity = src_car.angular_velocity;
            new_car.reset_at_rest = false;
            new_car.engine_on = true;
            new_car.mafia_car = true;

            if let Some(Some(e_mut)) = self.elems.get_mut(slot) {
                e_mut.taken_over = true;
            }
            if let Some(oc) = world.find_car_mut(car_id) {
                oc.dyn_colls_off = true;
                oc.main_lights = false;
            }

            let attacker = if let Some(ac) = world.find_car(attacker_act_id) {
                ac.owners
                    .first()
                    .and_then(|&o| o)
                    .unwrap_or(attacker_act_id)
            } else {
                attacker_act_id
            };

            let group_id = world.next_group_id;
            world.next_group_id = world.next_group_id.wrapping_add(1);

            let m0_fid = world.alloc_frame("mafian0", "mafian0.i3d");
            let m0_id = world.alloc_actor_id();
            let item0 = roll_mafia_weapon(&mut world.rng);
            let voice0 = HUMAN_VOICE_POLICE.wrapping_add(world.rng.rnd_int(2) as u8);
            new_car.owners[0] = Some(m0_id);
            new_car.seat_masses[0] = 80.0;
            world.spawned_entities.push(SpawnedEntity {
                actor_id: m0_id,
                model_id: m0_fid,
                name: "mafian0".to_string(),
                human_type: HUMAN_TYPE_MAFIA,
                voice_type: voice0,
                morale: 1.0,
                aggresivity: 1.0,
                sight: 0.5,
                speed: 1.1,
                shooting: 0.9,
                energy: 100.0,
                score_bonus: true,
                item: Some(item0),
                script_source: None,
                traffic_element_idx: None,
                hit_forwarded: false,
                physics_weight: None,
                physics_friction: None,
                group_id: Some(group_id),
                seat_index: Some(0),
                under_attack_by: Some(attacker),
            });

            let human2_id = if has_passenger {
                let m1_fid = world.alloc_frame("mafian1", "mafian1.i3d");
                let m1_id = world.alloc_actor_id();
                let item1 = roll_mafia_weapon(&mut world.rng);
                let voice1 = HUMAN_VOICE_POLICE.wrapping_add(world.rng.rnd_int(2) as u8);
                if new_car.owners.len() > 1 {
                    new_car.owners[1] = Some(m1_id);
                    new_car.seat_masses[1] = 80.0;
                }
                world.spawned_entities.push(SpawnedEntity {
                    actor_id: m1_id,
                    model_id: m1_fid,
                    name: "mafian1".to_string(),
                    human_type: HUMAN_TYPE_MAFIA,
                    voice_type: voice1,
                    morale: 1.0,
                    aggresivity: 1.0,
                    sight: 0.5,
                    speed: 1.1,
                    shooting: 0.9,
                    energy: 100.0,
                    score_bonus: true,
                    item: Some(item1),
                    script_source: None,
                    traffic_element_idx: None,
                    hit_forwarded: false,
                    physics_weight: None,
                    physics_friction: None,
                    group_id: Some(group_id),
                    seat_index: Some(1),
                    under_attack_by: Some(attacker),
                });
                Some(m1_id)
            } else {
                None
            };

            world.cars.push(new_car);
            self.v_mafian.push(MafianEntry {
                car_id: new_cid,
                human1_id: m0_id,
                human2_id,
            });
            world.car_hunts.push(CarHuntOrder {
                car_id: new_cid,
                target_id: attacker,
                flags: SLEDF_ROBERTEK,
                speed_limit: 20,
            });
            self.mafian_count = self.mafian_count.saturating_add(1);
            spawned = true;
        }
        spawned
    }

    /// Port of `C_traffic_car::ChcesMeSejmout` (`Game.exe` RVA `0xbad30`, VA `0x004bad30`).
    pub fn chces_me_sejmout(&self, pos: Vec3, world: &TrafficCarWorld) -> Option<u32> {
        for &eid in self.v_elems.iter().rev() {
            if let Some(slot) = self.find_slot_by_elem_id(eid) {
                if let Some(Some(elem)) = self.elems.get(slot) {
                    if elem.active {
                        if let Some(car) = world.find_car(elem.car_id) {
                            if car.chces_me_sejmout(pos, 0.0) {
                                return Some(car.id);
                            }
                        }
                    }
                }
            }
        }
        None
    }

    /// Port of `C_traffic_car::DostalJsemRanuKachlou` (`Game.exe` RVA `0xbadd0`, VA `0x004badd0`).
    ///
    /// Kills a traffic car's driver or passenger model when struck, immediately
    /// ticking `"smrt auto ridic01.I3D"` to its end and setting `driver_killed`
    /// if the driver model was hit.
    pub fn dostal_jsem_ranu_kachlou(
        &mut self,
        car_id: u32,
        hit_frame_id: u32,
        world: &mut TrafficCarWorld,
    ) -> bool {
        let Some(slot) = self.find_active_slot_by_car(car_id) else {
            return false;
        };
        let Some(Some(elem)) = self.elems.get_mut(slot) else {
            return false;
        };
        let is_driver = elem.driver_model_id == Some(hit_frame_id);
        let is_passenger = elem.passenger_model_id == Some(hit_frame_id);
        if !is_driver && !is_passenger {
            return false;
        }
        world.del_driver_man(hit_frame_id);
        elem.anims.init_for_model(hit_frame_id);
        let death_len = 1000u32;
        elem.anims
            .set_anim("smrt auto ridic01.I3D", true, death_len, -1);
        elem.anims.tick(death_len);
        if is_driver {
            if let Some(car) = world.find_car_mut(car_id) {
                car.driver_killed = true;
            }
        }
        true
    }

    /// Port of `C_traffic_car::NoTakMiTedaDajTuPleckuJaJuOdvezu` (`Game.exe` RVA `0xbaec0`, VA `0x004baec0`).
    ///
    /// Absorbs an external police car back into the traffic car system: verifies
    /// a valid road path ahead with at least one traffic lane, creates driver/passenger
    /// seat models (`trf_car_driver1` / `trf_car_driver2`), ejects seated AI humans,
    /// invalidates the car with police AI, and queues it into `v_elems_external`.
    pub fn no_tak_mi_teda_daj_tu_plecku_ja_ju_odvezu(
        &mut self,
        car_id: u32,
        world: &mut TrafficCarWorld,
    ) -> bool {
        if self.v_elems.is_empty() {
            return false;
        }
        if self.v_elems_external.iter().any(|e| e.car_id == car_id) {
            return true;
        }
        for &eid in self.v_elems.iter().rev() {
            if let Some(slot) = self.find_slot_by_elem_id(eid) {
                if let Some(Some(e)) = self.elems.get(slot) {
                    if e.car_id == car_id || e.orig_car_id == Some(car_id) {
                        return true;
                    }
                }
            }
        }

        self.chlupatej_vystrik();

        let Some(car_snap) = world.find_car(car_id).cloned() else {
            return false;
        };
        let Some(near_idx) = world.roads.get_near_node(car_snap.pos) else {
            return false;
        };
        let mut node = near_idx | NEARNODE_FLAG;
        let Some(nd) = world.roads.nodes.get((node & NEARNODE_INDEX) as usize) else {
            return false;
        };
        let mut next = nd.conns[0];
        if (next & NEARNODE_FLAG) == 0 {
            next = nd.conns[1];
        }
        if (next & NEARNODE_FLAG) == 0 {
            return false;
        }
        let (Some(from_nd), Some(to_nd)) = (
            world.roads.nodes.get((node & NEARNODE_INDEX) as usize),
            world.roads.nodes.get((next & NEARNODE_INDEX) as usize),
        ) else {
            return false;
        };
        let mut dir = from_nd.pos - to_nd.pos;
        if car_snap.dir.dot(dir) < 0.0 {
            dir = -dir;
            std::mem::swap(&mut node, &mut next);
        }
        dir.normalize();

        let mut test_path = Vec::new();
        if !world
            .roads
            .npc_find_path_from_node_to_cross(next & NEARNODE_INDEX, dir, &mut test_path)
        {
            return false;
        }
        let type2 = test_path
            .first()
            .map(|p| {
                p.lanes
                    .lane
                    .iter()
                    .filter(|l| l.lane_type == LANE_TRAFFIC)
                    .count()
            })
            .unwrap_or(0);
        if type2 == 0 {
            return false;
        }
        let _ = world.rng.rand_u32();
        let last_rn = test_path
            .last()
            .map(|p| p.road_node)
            .unwrap_or(NEARNODE_NONE);
        let Some(end_nd) = world.roads.nodes.get((node & NEARNODE_INDEX) as usize) else {
            return false;
        };
        let cross = if last_rn == end_nd.cross0 {
            end_nd.cross1
        } else {
            end_nd.cross0
        };
        if cross == NEARNODE_NONE {
            return false;
        }

        let elem_id = world.alloc_actor_id();
        let mut elem = TrafficCarElement::new(elem_id, car_id, car_snap.frame_id);
        elem.no_lane_change = true;
        elem.external = true;
        elem.police = true;

        if let Some(car) = world.find_car_mut(car_id) {
            car.cut_time = 42;
            car.police_car = true;
            car.traffic_car = true;
        }
        world.radar_cars.push((car_id, TRAFFIC_RADAR_POLICE));
        world.do_rici_actors.retain(|&id| id != car_id);
        for owner in car_snap.owners.iter().rev().flatten() {
            world.do_rici_actors.retain(|&id| id != *owner);
        }

        if car_snap.owners.first().and_then(|&o| o).is_some() {
            let dm_id = world.alloc_frame("trf_car_driver1", "pol01.i3d");
            if let Some(df) = world.find_frame_mut(dm_id) {
                df.on = true;
                df.parent_id = Some(car_snap.frame_id);
                df.pos = car_snap
                    .seat_positions
                    .first()
                    .copied()
                    .unwrap_or(Vec3::ZERO);
                df.dir = Vec3::UNIT_Z;
                df.tick_count = df.tick_count.saturating_add(1);
                df.anim_stopped = true;
                df.update();
            }
            elem.driver_model_id = Some(dm_id);
        }

        if car_snap.owners.get(1).and_then(|&o| o).is_some() {
            let pm_id = world.alloc_frame("trf_car_driver2", "pol11.i3d");
            if let Some(pf) = world.find_frame_mut(pm_id) {
                pf.on = true;
                pf.parent_id = Some(car_snap.frame_id);
                pf.pos = car_snap
                    .seat_positions
                    .get(1)
                    .copied()
                    .unwrap_or(Vec3::ZERO);
                pf.dir = Vec3::UNIT_Z;
                pf.tick_count = pf.tick_count.saturating_add(1);
                pf.anim_stopped = true;
                pf.update();
            }
            elem.passenger_model_id = Some(pm_id);
        }

        let seat_count = car_snap.owners.len();
        for seat_idx in (0..seat_count).rev() {
            let owner = car_snap.owners[seat_idx];
            if let Some(human_id) = owner {
                world.ejected_humans.push(human_id);
                if world.free_temp_actor_accepts {
                    world.invalidated_police_actors.push(human_id);
                } else {
                    world.removed_temp_actors.push(human_id);
                }
            }
            if let Some(car) = world.find_car_mut(car_id) {
                if seat_idx < car.owners.len() {
                    car.owners[seat_idx] = None;
                }
                if owner.is_some() && seat_idx < car.seat_masses.len() {
                    car.seat_masses[seat_idx] = 10.0;
                }
            }
        }
        world.invalidated_police_actors.push(car_id);
        self.v_elems_external.push(elem);
        true
    }
}

// ============================================================================
// Unit Tests (covering all 44 ported Game.exe functions + edge cases)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn make_simple_web() -> WebPath {
        WebPath {
            nodes: vec![
                WebNode {
                    pos: Vec3::new(0.0, 0.0, 0.0),
                    flags: WEBF_PEDESTRIAN,
                    width_cm: 150,
                    conns: vec![WebConn {
                        node: 1,
                        flags: WEBF_PEDESTRIAN,
                    }],
                },
                WebNode {
                    pos: Vec3::new(0.0, 0.0, 20.0),
                    flags: WEBF_PEDESTRIAN,
                    width_cm: 150,
                    conns: vec![
                        WebConn {
                            node: 0,
                            flags: WEBF_PEDESTRIAN,
                        },
                        WebConn {
                            node: 2,
                            flags: WEBF_PEDESTRIAN,
                        },
                    ],
                },
                WebNode {
                    pos: Vec3::new(20.0, 0.0, 20.0),
                    flags: WEBF_PEDESTRIAN | WEBF_CROSSING,
                    width_cm: 200,
                    conns: vec![WebConn {
                        node: 1,
                        flags: WEBF_PEDESTRIAN,
                    }],
                },
            ],
        }
    }

    fn make_voices() -> Vec<VoiceDef> {
        let mut voices = Vec::new();
        for i in 0..220u32 {
            let mut sounds = vec![0u32; 40];
            for (v, s) in sounds.iter_mut().enumerate() {
                *s = (i + 1) * 100 + v as u32;
            }
            voices.push(VoiceDef { sounds });
        }
        voices
    }

    fn make_road_network() -> RoadNetwork {
        let mut traffic_lanes = RoadLanes {
            cross: 1,
            distance: 50.0,
            angle: 0.0,
            priority: true,
            capacity: 4,
            count: 0,
            lane: [RoadLane::default(); 4],
        };
        traffic_lanes.lane[0] = RoadLane {
            count: [0, 0],
            lane_type: LANE_TRAFFIC,
            width: 4.0,
        };
        traffic_lanes.lane[1] = RoadLane {
            count: [0, 0],
            lane_type: LANE_TRAFFIC,
            width: 4.0,
        };

        let mut c0 = RoadCrossing {
            pos: Vec3::new(0.0, 0.0, 0.0),
            semaphore: false,
            speed: 13.3,
            conns: [NEARNODE_FLAG, NEARNODE_NONE, NEARNODE_NONE, NEARNODE_NONE],
            lanes: [RoadLanes::default(); 4],
        };
        c0.lanes[0] = traffic_lanes;

        let mut c1 = RoadCrossing {
            pos: Vec3::new(0.0, 0.0, 100.0),
            semaphore: false,
            speed: 13.3,
            conns: [
                NEARNODE_FLAG | 1,
                NEARNODE_FLAG | 2,
                NEARNODE_FLAG | 3,
                NEARNODE_NONE,
            ],
            lanes: [RoadLanes::default(); 4],
        };
        c1.lanes[0] = RoadLanes {
            cross: 0,
            ..traffic_lanes
        };
        c1.lanes[1] = RoadLanes {
            cross: 2,
            ..traffic_lanes
        };
        c1.lanes[2] = RoadLanes {
            cross: 3,
            ..traffic_lanes
        };

        let mut c2 = RoadCrossing {
            pos: Vec3::new(100.0, 0.0, 100.0),
            semaphore: false,
            speed: 13.3,
            conns: [
                NEARNODE_FLAG | 2,
                NEARNODE_NONE,
                NEARNODE_NONE,
                NEARNODE_NONE,
            ],
            lanes: [RoadLanes::default(); 4],
        };
        c2.lanes[0] = RoadLanes {
            cross: 1,
            ..traffic_lanes
        };

        let mut c3 = RoadCrossing {
            pos: Vec3::new(-100.0, 0.0, 100.0),
            semaphore: false,
            speed: 13.3,
            conns: [
                NEARNODE_FLAG | 3,
                NEARNODE_NONE,
                NEARNODE_NONE,
                NEARNODE_NONE,
            ],
            lanes: [RoadLanes::default(); 4],
        };
        c3.lanes[0] = RoadLanes {
            cross: 1,
            ..traffic_lanes
        };

        RoadNetwork {
            crossings: vec![c0, c1, c2, c3],
            nodes: vec![
                RoadNode {
                    pos: Vec3::new(0.0, 0.0, 30.0),
                    speed: 13.3,
                    conns: [0, NEARNODE_FLAG | 1],
                    cross0: 0,
                    cross1: 1,
                },
                RoadNode {
                    pos: Vec3::new(0.0, 0.0, 70.0),
                    speed: 13.3,
                    conns: [NEARNODE_FLAG, 1],
                    cross0: 0,
                    cross1: 1,
                },
                RoadNode {
                    pos: Vec3::new(50.0, 0.0, 100.0),
                    speed: 13.3,
                    conns: [1, 2],
                    cross0: 1,
                    cross1: 2,
                },
                RoadNode {
                    pos: Vec3::new(-50.0, 0.0, 100.0),
                    speed: 13.3,
                    conns: [1, 3],
                    cross0: 1,
                    cross1: 3,
                },
            ],
        }
    }

    #[test]
    fn test_element_ctor_set_model_alpha_update_destroy() {
        let mut world = PedestrianWorld::new();
        let mut frame = ModelFrame::new(10, "ped1", "civil01.i3d");
        frame.back1_property = Some("aab105".to_string());
        world.add_frame(frame);

        let mut elem = TrafficElement::new();
        assert!(!elem.active);
        assert!(elem.frame_id.is_none());
        assert!(elem.set_model(10, &mut world));
        // Second call must reject since frame is already set
        assert!(!elem.set_model(10, &mut world));
        assert!((elem.scale - 1.05).abs() < 1e-5);
        assert_eq!(elem.model_type, [0, 0, TRAFFIC_KIND_POLICE_B]);
        assert_eq!(elem.using_object.item_id, GAMEITEM_SPECIAL_ACTION);
        assert_eq!(elem.using_object.ammo_loaded, USING_ACTION_TALK);

        elem.set_alpha(0.45, &mut world);
        assert!((world.find_frame(10).unwrap().base_alpha - 0.45).abs() < 1e-5);

        elem.pos = Vec3::new(5.0, 0.0, 7.0);
        elem.dir = Vec3::new(1.0, 0.0, 0.0);
        elem.in_coll = true;
        elem.update_model(&mut world);
        assert_eq!(world.dyn_coll_updates, 1);
        assert!((elem.coll.bsphere_pos.y - 0.9).abs() < 1e-5);

        elem.destroy_model(&mut world);
        assert!(elem.frame_id.is_none());
        assert_eq!(world.released_models, vec![10]);
    }

    #[test]
    fn test_generator_add_del_lookup_dist_and_collision() {
        let mut gen = TrafficGenerator::new();
        let mut e0 = TrafficElement::new();
        e0.active = true;
        e0.frame_id = Some(100);
        e0.pos = Vec3::new(0.0, 0.0, 0.0);
        e0.dir = Vec3::new(0.0, 0.0, 1.0);
        e0.velocity = Vec3::new(0.0, 0.0, 5.0);

        let mut e1 = TrafficElement::new();
        e1.active = true;
        e1.frame_id = Some(101);
        e1.pos = Vec3::new(0.0, 0.0, 0.6);
        e1.dir = Vec3::new(0.0, 0.0, -1.0);
        e1.velocity = Vec3::new(0.0, 0.0, -5.0);

        gen.elements.push(e0);
        gen.elements.push(e1);

        assert_eq!(gen.add_element(0), Some(0));
        assert_eq!(gen.add_element(0), None); // duplicate rejected
        assert_eq!(gen.add_element(1), Some(1));

        assert_eq!(gen.get_elem_from_frame(101), Some(1));
        assert_eq!(gen.get_elem_from_frame(999), None);
        assert!((gen.get_near_element_dist2(Vec3::new(0.0, 0.0, 1.6)) - 1.0).abs() < 1e-4);
        assert_eq!(gen.is_near_element_before(0), Some(1));
        assert_eq!(gen.is_possible_coll_elem(0), Some(1));

        gen.del_element(0);
        assert_eq!(gen.array, vec![1]);
        assert_eq!(gen.get_elem_from_frame(100), None);
    }

    #[test]
    fn test_activate_panic_megapanic_umbrella_and_set_anim() {
        let mut world = PedestrianWorld::new();
        world.web_path = make_simple_web();
        world.weather_rain_on = true;
        world.camera_pos = Vec3::new(0.0, 0.0, -60.0);
        world.camera_dir = Vec3::new(0.0, 0.0, 1.0);
        world.add_frame(ModelFrame::new(20, "ped_act", "civ.i3d"));

        let mut gen = TrafficGenerator::new();
        let mut elem = TrafficElement::new();
        elem.set_model(20, &mut world);
        elem.generator_id = Some(1);
        gen.elements.push(elem);

        let mut e = gen.elements[0].clone();
        assert!(e.activate(true, 50.0, 90.0, 0, &mut gen, &mut world));
        assert!(e.active);
        assert_eq!(gen.num_active, 1);

        e.set_anim(&mut gen.anims, &mut world);
        assert_eq!(e.anim, ANIM_WALK1);

        // Force umbrella for drop test if RNG rolled no-umbrella
        if e.umbrella_id.is_none() {
            world.add_frame(ModelFrame::new(999, "umb", "9dest.i3d"));
            e.umbrella_id = Some(999);
        }
        e.set_mega_panic(2, &mut gen.anims, &mut world);
        assert_eq!(e.mega_panic, 2);
        assert_eq!(e.anim_next, ANIM_TRAFFIC_PANIKA_NA4_DOLU);
        assert_eq!(e.anim_after, ANIM_TRAFFIC_PANIKA_NA4_STATIV);
        assert!(e.umbrella_id.is_none());
        assert!(world
            .spawned_entities
            .iter()
            .any(|s| s.name == "dropped_umbrella" && s.physics_weight == Some(5.0)));

        e.fleeing = false;
        e.set_panic(Vec3::new(0.0, 0.0, 50.0), &mut world);
        assert!(e.fleeing);
        assert!(e.running);
        assert!(e.panic_time >= 20_000);
        gen.elements[0] = e;

        gen.new_panic_frame(20, &mut world);
        assert!(gen.elements[0].fleeing);
    }

    #[test]
    fn test_obejdi_tu_picovinu_and_add_free_person_from_car() {
        let mut world = PedestrianWorld::new();
        world.web_path = make_simple_web();
        world.add_frame(ModelFrame::new(30, "free_ped", "civ.i3d"));

        let mut gen = TrafficGenerator::new();
        let idx = gen
            .add_free_person_from_car(
                30,
                Vec3::new(2.0, 0.0, 3.0),
                Vec3::new(4.0, 0.0, 5.0),
                &mut world,
            )
            .expect("free person created");
        assert!(gen.elements[idx].active);
        assert_eq!(gen.elements[idx].num_way, 1);

        // Reset way so obejdi_tu_picovinu builds a fresh detour around player
        let mut e = gen.elements[idx].clone();
        e.num_way = -1;
        e.pos = Vec3::new(0.0, 0.0, 5.0);
        e.target = Vec3::new(0.0, 0.0, 20.0);
        e.prev_node = 0;
        assert!(e.obejdi_tu_picovinu(Some(ACTOR_PLAYER), &mut gen, &mut world));
        assert!(e.detour);
        assert_eq!(e.num_way, 1);
        // While already detouring without a target car, returns true
        assert!(e.obejdi_tu_picovinu(Some(ACTOR_CAR), &mut gen, &mut world));
        // When not detouring (`num_way == -1`), non-human actor types return false
        e.num_way = -1;
        assert!(!e.obejdi_tu_picovinu(Some(ACTOR_CAR), &mut gen, &mut world));
    }

    #[test]
    fn test_hit_fire_and_create_mafianos() {
        let mut world = PedestrianWorld::new();
        world.voices = make_voices();
        world.score_on = true;
        world.player_actor_id = Some(50);
        world.actors.push(WorldActor::new(
            50,
            ACTOR_PLAYER,
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::UNIT_Z,
        ));
        world.add_frame(ModelFrame::new(40, "civ", "civ.i3d"));
        let mut maf_frame = ModelFrame::new(41, "maf", "maf.i3d");
        maf_frame.back1_property = Some("AAE100".to_string());
        world.add_frame(maf_frame);

        let mut gen = TrafficGenerator::new();
        let mut civ = TrafficElement::new();
        civ.set_model(40, &mut world);
        civ.active = true;
        civ.energy = 20.0;
        civ.pos = Vec3::new(1.0, 0.0, 0.0);
        gen.elements.push(civ);
        gen.add_element(0);

        let mut maf = TrafficElement::new();
        maf.set_model(41, &mut world);
        maf.active = true;
        maf.pos = Vec3::new(2.0, 0.0, 0.0);
        gen.elements.push(maf);
        gen.add_element(1);

        // Fire hits both: civ takes damage, maf spawns armed mafioso with Thompson
        gen.fire(Vec3::ZERO, 25.0, 10.0, &mut world);
        assert!((gen.elements[0].energy - 10.0).abs() < 1e-4);
        assert!(!gen.elements[1].active);
        assert!(gen.elements[1].made_human);
        assert!(world.spawned_entities.iter().any(|s| {
            s.name == "mafianos"
                && s.human_type == HUMAN_TYPE_MAFIA
                && s.item.as_ref().map(|i| i.id) == Some(GAMEITEM_THOMPSON)
        }));

        // Fatal shot on civ triggers kill event
        let mut c = gen.elements[0].clone();
        c.hit(
            PedHitParams {
                hit_type: HIT_SHOT,
                hit_dir: Vec3::UNIT_Z,
                part: HIT_PART_HEAD,
                attacker_id: Some(50),
                hit_damage: 50.0,
            },
            0,
            &mut gen,
            &mut world,
        );
        assert_eq!(c.energy, 0.0);
        assert!(!world.blood_events.is_empty());
        assert_eq!(world.npc_kill_events, vec!["civ.i3d".to_string()]);
    }

    #[test]
    fn test_talk_greet_scream_and_taxi_waving() {
        let mut world = PedestrianWorld::new();
        world.voices = make_voices();
        world.player_actor_id = Some(1);
        world.actors.push(WorldActor::new(
            1,
            ACTOR_PLAYER,
            Vec3::new(0.0, 0.0, 2.0),
            Vec3::UNIT_Z,
        ));
        world.add_frame(ModelFrame::new(60, "ped_greet", "civ.i3d"));

        let mut gen = TrafficGenerator::new();
        let mut elem = TrafficElement::new();
        elem.set_model(60, &mut world);
        elem.active = true;
        elem.may_greet = true;
        elem.pos = Vec3::ZERO;
        elem.dir = Vec3::UNIT_Z;
        elem.voice = HUMAN_VOICE_TRAFFIC_MALE;
        gen.elements.push(elem);
        gen.elements[0].machine_idx = gen.add_element(0);

        let mut e = gen.elements[0].clone();
        e.karle_hoj(&mut gen, &mut world);
        assert!(e.greeted);
        assert_eq!(world.screams.len(), 1);

        gen.t_scream = 0;
        e.player_na_mne_mluvi(&mut gen, &mut world);
        assert_eq!(world.screams.len(), 2);

        // Taxi waving -> boarding into spawned civilian taxi passenger
        world.player_car_id = Some(2);
        let mut taxi = WorldActor::new(2, ACTOR_CAR, Vec3::new(0.0, 0.0, 4.0), Vec3::UNIT_Z);
        taxi.speed = 0.2;
        world.actors.push(taxi);
        world.taxi_points.push(TaxiPoint {
            name: "CentralIsland".to_string(),
            pos: Vec3::new(600.0, 0.0, 0.0),
        });
        e.waving = true;
        e.mava_na_taxi(100, 0, &mut gen, &mut world);
        assert!(!e.active);
        assert!(world.taxi_passenger_id.is_some());
        assert_eq!(gen.taxi_timer, 20_000);
    }

    #[test]
    fn test_fizlos_namakat_do_akce_and_railway_in_station() {
        let mut world = PedestrianWorld::new();
        let mut pol_f = ModelFrame::new(70, "pol", "pol.i3d");
        pol_f.pos = Vec3::new(0.0, 0.0, 0.0);
        pol_f.dir = Vec3::UNIT_Z;
        pol_f.back1_property = Some("AAB100".to_string());
        world.add_frame(pol_f);

        let mut civ_f = ModelFrame::new(71, "civ", "civ.i3d");
        civ_f.pos = Vec3::new(10.0, 0.0, 2.0);
        world.add_frame(civ_f);

        let mut gen = TrafficGenerator::new();
        let mut pol = TrafficElement::new();
        pol.set_model(70, &mut world);
        pol.active = true;
        pol.generator_id = Some(1);
        gen.elements.push(pol);
        gen.elements[0].machine_idx = gen.add_element(0);

        let mut civ = TrafficElement::new();
        civ.set_model(71, &mut world);
        civ.active = true;
        civ.generator_id = Some(1);
        civ.pos = Vec3::new(10.0, 0.0, 2.0);
        gen.elements.push(civ);
        gen.elements[1].machine_idx = gen.add_element(1);

        let mut out_actors = Vec::new();
        gen.fizlos_namakat_do_akce(
            PoliceActionRequest {
                human_actor_id: 500,
                human_pos: Vec3::new(0.0, 0.0, 5.0),
                mode: 1,
                known: true,
                range: 30.0,
                in_front: true,
            },
            &mut out_actors,
            &mut world,
        );
        assert_eq!(out_actors.len(), 1);
        assert_eq!(world.police_action_calls.len(), 1);
        assert!(gen.elements[0].made_human);

        let entries = vec![RailEntry {
            wagon: 0,
            entry: 1,
            pos: Vec3::new(10.0, 0.0, 0.0),
            dir: Vec3::new(0.0, 0.0, -1.0),
        }];
        gen.railway_in_station(&entries, &mut world);
        assert_eq!(world.rail_boarded.len(), 1);
        assert!(!gen.elements[1].active);
    }

    #[test]
    fn test_element_tick_walking_and_falling() {
        let mut world = PedestrianWorld::new();
        world.web_path = make_simple_web();
        world.add_frame(ModelFrame::new(80, "walker", "civ.i3d"));

        let mut gen = TrafficGenerator::new();
        let mut elem = TrafficElement::new();
        elem.set_model(80, &mut world);
        elem.active = true;
        elem.pos = Vec3::new(0.0, 0.0, 1.0);
        elem.dir = Vec3::UNIT_Z;
        elem.target = Vec3::new(0.0, 0.0, 20.0);
        elem.node = 1;
        elem.prev_node = 0;
        elem.in_coll = true;
        gen.elements.push(elem);
        gen.elements[0].machine_idx = gen.add_element(0);

        let mut e = gen.elements[0].clone();
        e.tick(100, 0, &mut gen, &mut world);
        assert!(e.pos.z > 1.0);

        // Falling into water triggers splash
        world.ground_y = Some(0.0);
        world.ground_material = MAT_WATER_DEATH;
        e.pos = Vec3::new(0.0, 0.5, 5.0);
        e.fall_speed = 10.0;
        e.tick(100, 0, &mut gen, &mut world);
        assert_eq!(world.splash_particles.len(), 1);
        assert_eq!(world.splash_sounds.len(), 1);
    }

    #[test]
    fn test_traffic_car_lifecycle_road_routing_locks_and_takeovers() {
        let mut world = TrafficCarWorld::new();
        world.roads = make_road_network();
        world.player_actor_id = Some(99);
        world.actors.push(WorldActor::new(
            99,
            ACTOR_PLAYER,
            Vec3::new(0.0, 0.0, 35.0),
            Vec3::UNIT_Z,
        ));

        let mut tc = TrafficCar::new();
        tc.cam_pos = Vec3::new(0.0, 0.0, 30.0);
        tc.cam_dir = Vec3::new(0.0, 0.0, 1.0);
        tc.reach = 50.0;

        // GetNewPosInfo
        let pos_info = tc.get_new_pos_info(&world.roads, &mut world.rng);
        assert!(pos_info.is_some());

        // Set up two traffic cars: one police, one mafia
        let f_pol = world.alloc_frame("trf_pol", "pol0.i3d");
        let f_pol_drv = world.alloc_frame("pol_drv", "pol01.i3d");
        let mut car_pol = CarState::new(100, f_pol, "police");
        car_pol.pos = Vec3::new(0.0, 0.0, 30.0);
        car_pol.speed = 8.0;
        car_pol.chces_me_sejmout_radius_sq = 100.0;
        world.cars.push(car_pol);

        let mut elem_pol = TrafficCarElement::new(1, 100, f_pol);
        elem_pol.active = true;
        elem_pol.police = true;
        elem_pol.driver_model_id = Some(f_pol_drv);
        if let Some(ref mut d) = elem_pol.driver {
            d.path = vec![
                CarPathNode {
                    road_node: NEARNODE_FLAG | 1,
                    cur_lane: 0,
                    num_lanes: 2,
                    num_type2: 2,
                    ..CarPathNode::default()
                },
                CarPathNode {
                    road_node: 1,
                    cur_lane: 0,
                    num_lanes: 2,
                    num_type2: 2,
                    ..CarPathNode::default()
                },
            ];
            let mut lock = LockCross {
                crossing: 1,
                ..LockCross::default()
            };
            lock.first[0][0] = 1;
            lock.second[0][0] = 1;
            world.roads.crossings[1].lanes[0].lane[0].count = [1, 1];
            d.lock_crosses.push(lock);
        }
        let slot_pol = tc.add_slot(elem_pol);

        // PrepareNextDir
        assert!(tc.prepare_next_dir(slot_pol, true, &mut world.roads, &mut world.rng));

        // ClearBlocking
        assert!(tc.clear_blocking(slot_pol, 0, &mut world.roads));
        assert_eq!(world.roads.crossings[1].lanes[0].lane[0].count, [0, 0]);

        // ChcesMeSejmout
        assert_eq!(
            tc.chces_me_sejmout(Vec3::new(0.0, 0.0, 35.0), &world),
            Some(100)
        );

        // CoDelasTyCuraku
        assert!(tc.co_delas_ty_curaku(100, 99, 12.0, &mut world));
        assert_eq!(world.police_reports.len(), 1);

        // HulaaaaaMuf
        let mut police_cars = Vec::new();
        tc.hulaaaaa_muf(
            PoliceTakeoverRequest {
                target_actor_id: Some(99),
                max_cars: 2,
                in_front: true,
                filter_car_id: None,
                range_sq: 1000.0,
            },
            &mut police_cars,
            &mut world,
        );
        assert_eq!(police_cars.len(), 1);
        assert_eq!(tc.chlupac_count, 1);

        // ChodDoRici on parked car
        tc.v_elems_parking.push(1);
        let ped_model = world.alloc_frame("entering_ped", "civ.i3d");
        assert!(tc.chod_do_rici(ped_model, 100, &mut world));
        assert!(tc.elems[slot_pol].as_ref().unwrap().getting_in);

        // DostalJsemRanuKachlou
        assert!(tc.dostal_jsem_ranu_kachlou(100, f_pol_drv, &mut world));
        assert!(world.find_car(100).unwrap().driver_killed);

        // Mafia car -> CoDelasTyCuraku1 -> Krles -> MafianVystrik
        let f_maf = world.alloc_frame("trf_maf", "maf0.i3d");
        let f_maf_drv = world.alloc_frame("maf_drv", "maf01.i3d");
        let f_maf_pas = world.alloc_frame("maf_pas", "maf02.i3d");
        world.cars.push(CarState::new(101, f_maf, "lassiter"));
        let mut elem_maf = TrafficCarElement::new(2, 101, f_maf);
        elem_maf.active = true;
        elem_maf.mafia = true;
        elem_maf.driver_model_id = Some(f_maf_drv);
        elem_maf.passenger_model_id = Some(f_maf_pas);
        tc.add_slot(elem_maf);

        assert!(tc.co_delas_ty_curaku1(101, 99, 10.0, &mut world));
        assert_eq!(tc.mafian_count, 1);
        assert_eq!(tc.v_mafian.len(), 1);
        assert!(tc.v_mafian[0].human2_id.is_some());
        assert_eq!(world.car_hunts.len(), 1);
        tc.mafian_vystrik();
        assert_eq!(tc.mafian_count, 0);
        tc.mafian_vystrik();
        assert_eq!(tc.mafian_count, 0);

        // NoTakMiTedaDajTuPleckuJaJuOdvezu on external police car
        let f_ext = world.alloc_frame("ext_pol", "pol0.i3d");
        let mut car_ext = CarState::new(200, f_ext, "police");
        car_ext.pos = Vec3::new(0.0, 0.0, 30.0);
        car_ext.dir = Vec3::new(0.0, 0.0, 1.0);
        car_ext.owners = vec![Some(701), Some(702)];
        world.cars.push(car_ext);
        assert!(tc.no_tak_mi_teda_daj_tu_plecku_ja_ju_odvezu(200, &mut world));
        assert_eq!(tc.v_elems_external.len(), 1);
        assert_eq!(world.ejected_humans.len(), 2);

        // DeactivateElem + S_ELEMENT::destroy + scalar_deleting_destructor
        assert!(tc.deactivate_elem(slot_pol, false, &mut world));
        assert!(tc.elems[slot_pol].is_none());

        let mut tmp_elem = TrafficCarElement::new(99, 100, f_pol);
        tmp_elem.destroy();
        assert!(tmp_elem.destroyed);

        tc.names.push(CarNameEntry {
            name: "taxi".to_string(),
            weight: 1.0,
            max_colors: 2,
            police: false,
            no_lane_change: false,
            mafia: false,
        });
        assert!(tc.scalar_deleting_destructor(1));
        assert!(tc.names.is_empty());
        assert!(tc.destroyed);
    }

    #[test]
    fn test_nan_and_oob_hardening() {
        let mut world = PedestrianWorld::new();
        let mut gen = TrafficGenerator::new();
        assert_eq!(gen.is_possible_coll_elem(999), None);
        assert_eq!(gen.is_near_element_before(999), None);
        assert!(!gen.element_new_scream(
            0,
            0,
            Vec3::new(f32::NAN, 0.0, 0.0),
            ScreamRange::new(f32::NAN, f32::INFINITY, 0.5, 0.5),
            &mut world,
        ));

        let mut tc = TrafficCar::new();
        let mut cw = TrafficCarWorld::new();
        assert!(!tc.deactivate_elem(42, false, &mut cw));
        assert!(!tc.clear_blocking(42, 0, &mut cw.roads));
        assert!(!tc.prepare_next_dir(42, false, &mut cw.roads, &mut cw.rng));
        assert!(tc.get_new_pos_info(&cw.roads, &mut cw.rng).is_none());
        assert!(!tc.no_tak_mi_teda_daj_tu_plecku_ja_ju_odvezu(999, &mut cw));
    }

    #[test]
    fn test_round1_regressions_utf8_del_element_overflow_nan_crossing_time() {
        // #1: Non-ASCII 6-byte UTF-8 back1_property must not panic in set_model
        let mut world = PedestrianWorld::new();
        let mut frm = ModelFrame::new(500, "utf8_ped", "civ.i3d");
        // "aééa" is 6 UTF-8 bytes with multi-byte boundaries at index 3
        frm.back1_property = Some("aééa".to_string());
        assert_eq!(frm.back1_property.as_ref().unwrap().len(), 6);
        world.add_frame(frm);
        let mut elem = TrafficElement::new();
        assert!(elem.set_model(500, &mut world));
        assert_eq!(elem.scale, 1.0);
        assert_eq!(elem.model_type, [0, 0, 0]);

        // #2: del_element updates moved element's machine_idx so AnimMachine slots never alias
        let mut gen = TrafficGenerator::new();
        let mut e0 = TrafficElement::new();
        e0.active = true;
        let mut e1 = TrafficElement::new();
        e1.active = true;
        let mut e2 = TrafficElement::new();
        e2.active = true;
        gen.elements.push(e0);
        gen.elements.push(e1);
        gen.elements.push(e2);
        gen.elements[0].machine_idx = gen.add_element(0);
        gen.elements[1].machine_idx = gen.add_element(1);
        assert_eq!(gen.elements[0].machine_idx, Some(0));
        assert_eq!(gen.elements[1].machine_idx, Some(1));
        gen.anims[1].ext_id = 777;
        gen.del_element(0);
        // Element 1 was swapped from slot 1 to slot 0 along with its AnimMachine
        assert_eq!(gen.elements[0].machine_idx, None);
        assert_eq!(gen.elements[1].machine_idx, Some(0));
        assert_eq!(gen.anims[0].ext_id, 777);
        // Adding element 2 gets slot 1 without aliasing element 1's slot 0
        gen.elements[2].machine_idx = gen.add_element(2);
        assert_eq!(gen.elements[2].machine_idx, Some(1));
        assert_ne!(gen.elements[1].machine_idx, gen.elements[2].machine_idx);

        // #16: mava_na_taxi extreme distance must not overflow i32 arithmetic
        let mut taxi_world = PedestrianWorld::new();
        taxi_world.web_path = make_simple_web();
        taxi_world.player_actor_id = Some(1);
        taxi_world.player_car_id = Some(2);
        taxi_world
            .actors
            .push(WorldActor::new(1, ACTOR_PLAYER, Vec3::ZERO, Vec3::UNIT_Z));
        let mut taxi = WorldActor::new(2, ACTOR_CAR, Vec3::new(1.0, 0.0, 0.0), Vec3::UNIT_Z);
        taxi.speed = 0.0;
        taxi_world.actors.push(taxi);
        taxi_world.taxi_script_template = Some("tpl".to_string());
        taxi_world.taxi_points.push(TaxiPoint {
            name: "far".to_string(),
            pos: Vec3::new(1e30, 0.0, 0.0),
        });
        taxi_world.add_frame(ModelFrame::new(600, "waver", "civ.i3d"));
        let mut taxi_gen = TrafficGenerator::new();
        let mut waver = TrafficElement::new();
        waver.set_model(600, &mut taxi_world);
        waver.active = true;
        waver.waving = true;
        taxi_gen.elements.push(waver);
        taxi_gen.elements[0].machine_idx = taxi_gen.add_element(0);
        let mut w_copy = taxi_gen.elements[0].clone();
        w_copy.mava_na_taxi(100, 0, &mut taxi_gen, &mut taxi_world);
        assert!(taxi_world.taxi_passenger_id.is_some());

        // #18: NaN guards in fizlos_namakat_do_akce, element_new_scream, and hulaaaaa_muf
        let mut nan_world = PedestrianWorld::new();
        nan_world.sound_enabled = true;
        nan_world.voices.push(VoiceDef { sounds: vec![123] });
        nan_world.add_frame(ModelFrame::new(700, "pol", "pol.i3d"));
        let mut nan_gen = TrafficGenerator::new();
        nan_gen.all_visible = true;
        nan_gen.global_valid_scream = true;
        let mut pol = TrafficElement::new();
        pol.set_model(700, &mut nan_world);
        pol.active = true;
        pol.model_type[2] = TRAFFIC_KIND_POLICE_B;
        nan_gen.elements.push(pol);
        nan_gen.elements[0].machine_idx = nan_gen.add_element(0);
        let mut converted = Vec::new();
        nan_gen.fizlos_namakat_do_akce(
            PoliceActionRequest {
                human_actor_id: 500,
                human_pos: Vec3::new(f32::NAN, 0.0, 0.0),
                mode: 1,
                known: true,
                range: 50.0,
                in_front: false,
            },
            &mut converted,
            &mut nan_world,
        );
        assert!(converted.is_empty());
        assert!(!nan_gen.element_new_scream(
            0,
            2,
            Vec3::new(f32::NAN, 0.0, 0.0),
            ScreamRange::new(1.0, 100.0, 0.5, 0.5),
            &mut nan_world,
        ));
        assert!(nan_world.screams.is_empty());

        let mut tc = TrafficCar::new();
        let mut cw = TrafficCarWorld::new();
        let pf = cw.alloc_frame("pcar", "pol.i3d");
        let pcar = CarState::new(10, pf, "police");
        cw.cars.push(pcar);
        cw.actors.push(WorldActor::new(
            99,
            ACTOR_PLAYER,
            Vec3::new(f32::NAN, 0.0, 0.0),
            Vec3::UNIT_Z,
        ));
        let mut pelem = TrafficCarElement::new(1, 10, pf);
        pelem.police = true;
        pelem.active = true;
        tc.elems.push(Some(pelem));
        tc.v_elems.push(1);
        let mut taken = Vec::new();
        tc.hulaaaaa_muf(
            PoliceTakeoverRequest {
                target_actor_id: Some(99),
                range_sq: 10_000.0,
                in_front: true,
                max_cars: 2,
                filter_car_id: None,
            },
            &mut taken,
            &mut cw,
        );
        assert!(taken.is_empty());

        // #28: no_tak_mi_teda_daj_tu_plecku_ja_ju_odvezu rejects node whose conns are both crossings
        let mut cw2 = TrafficCarWorld::new();
        cw2.roads.nodes.push(RoadNode {
            pos: Vec3::ZERO,
            speed: 13.3,
            conns: [0, 1], // neither has NEARNODE_FLAG
            cross0: 0,
            cross1: 1,
        });
        let f_bad = cw2.alloc_frame("bad_pol", "pol.i3d");
        let c_bad = CarState::new(300, f_bad, "police");
        cw2.cars.push(c_bad);
        assert!(!tc.no_tak_mi_teda_daj_tu_plecku_ja_ju_odvezu(300, &mut cw2));

        // #29: Huge time_ms > i32::MAX must clamp instead of wrapping negative
        let mut t_world = PedestrianWorld::new();
        t_world.web_path = make_simple_web();
        t_world.render_number = 99;
        t_world.add_frame(ModelFrame::new(800, "tm_ped", "civ.i3d"));
        let mut t_gen = TrafficGenerator::new();
        let mut te = TrafficElement::new();
        te.set_model(800, &mut t_world);
        te.active = true;
        te.wait_time = 500;
        te.invisible_time = 100;
        t_gen.elements.push(te);
        t_gen.elements[0].machine_idx = t_gen.add_element(0);
        let mut te_copy = t_gen.elements[0].clone();
        te_copy.tick(u32::MAX, 0, &mut t_gen, &mut t_world);
        // Invisible ped clamps invisible_time upward to i32::MAX (> 10_000) and deactivates
        assert!(!te_copy.active);
        // Visible ped clamps wait_time downward to 0 (instead of wrapping -1 and incrementing)
        let mut vis_frame = ModelFrame::new(801, "tm_vis", "civ.i3d");
        vis_frame.render_number = 99;
        t_world.add_frame(vis_frame);
        let mut te2 = TrafficElement::new();
        te2.set_model(801, &mut t_world);
        te2.active = true;
        te2.wait_time = 500;
        t_gen.elements.push(te2);
        t_gen.elements[1].machine_idx = t_gen.add_element(1);
        let mut te2_copy = t_gen.elements[1].clone();
        te2_copy.tick(u32::MAX, 1, &mut t_gen, &mut t_world);
        assert_eq!(te2_copy.wait_time, 0);
    }
}
