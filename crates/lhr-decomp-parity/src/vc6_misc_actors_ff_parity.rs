#![forbid(unsafe_code)]
//! Day 2 VC6 Parity Port — Pumper, ActorShot, Irenka, Actor, Clock & ForceFeedback Manager (`Game.exe`).
//!
//! Faithful pure-std behavioral ports of all 20 missing VC6-matched functions across:
//! - `game/actors/C_pumper.cpp` (6 functions):
//!   - `C_pumper::SaveData` (`0x0047c780`, RVA `0x7c780`)
//!   - `C_pumper::DuplicateFrom` (`0x0047ca60`, RVA `0x7ca60`)
//!   - `C_pumper::GameDone` (`0x0047e6e0`, RVA `0x7e6e0`)
//!   - `C_pumper::AI` (`0x0047ea30`, RVA `0x7ea30`)
//!   - `C_pumper::Update` (`0x0047f560`, RVA `0x7f560`)
//!   - `pumper_notify_callback` (`0x004809c0`, RVA `0x809c0`)
//! - `game/actors/C_actor_shot.cpp` (4 functions):
//!   - `C_actor_shot::Init` (`0x00566f90`, RVA `0x166f90`)
//!   - `C_actor_shot::Update` (`0x00566fd0`, RVA `0x166fd0`)
//!   - `C_actor_shot::GameInit` (`0x00567330`, RVA `0x167330`)
//!   - `C_actor_shot::GameDone` (`0x005673f0`, RVA `0x1673f0`)
//! - `game/actors/C_irenka.cpp` (3 functions):
//!   - `C_irenka::AI` (`0x004458b0`, RVA `0x458b0`)
//!   - `C_irenka::GameInit` (`0x004458c0`, RVA `0x458c0`)
//!   - `C_irenka::GameDone` (`0x00445b70`, RVA `0x45b70`)
//! - `game/actors/C_actor.cpp` (2 functions):
//!   - `C_actor::PlayRecord` (`0x00404f40`, RVA `0x4f40`)
//!   - `C_actor::PlaceAtTime` (`0x004054c0`, RVA `0x54c0`)
//! - `game/actors/c_clock.cpp` (1 function):
//!   - `C_clock::GameDone` (`0x0056afd0`, RVA `0x16afd0`)
//! - `game/input/C_ff_manager.cpp` (4 functions):
//!   - `C_ff_manager::S_constant_effect::Update` (`0x00444530`, RVA `0x44530`)
//!   - `C_ff_manager::S_ramp_effect::Update` (`0x00444550`, RVA `0x44550`)
//!   - `C_ff_manager::S_periodic_effect::Update` (`0x004445e0`, RVA `0x445e0`)
//!   - `C_ff_manager::S_condition_effect::Update` (`0x00444610`, RVA `0x44610`)

use std::f32::consts::{FRAC_PI_4, PI};
use std::ops::{Add, AddAssign, Mul, MulAssign, Sub, SubAssign};

// ============================================================================
// Constants (exact Game.exe / LS3DF / IJoy / mafia-re VC6 values)
// ============================================================================

/// Zero-epsilon matching LS3DF `MRG_ZERO` (`ls3df.h`).
pub const MRG_ZERO: f32 = 1.0e-8;

/// Quaternion SLERP linear-fallback threshold (`DELTA`, `I3d_math.cpp:20`).
pub const QUAT_SLERP_DELTA: f32 = 0.0001;

/// Safety bound for frame hierarchy parent walks.
const MAX_PARENT_WALK_DEPTH: usize = 256;

// Actor types (`C_actor.h:16-55`)
pub const ACTOR_ACTOR: i32 = 1;
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_PUMPER: i32 = 0x19;
pub const ACTOR_IRENKA: i32 = 0x1f;
pub const ACTOR_ACTOR_SHOT: i32 = 0x21;
pub const ACTOR_CLOCK: i32 = 0x22;

// Actor states (`C_actor.h:65-67`)
pub const ACTSTATE_ACTIVE: i32 = 0;
pub const ACTSTATE_INACTIVE: i32 = 1;
pub const ACTSTATE_NONE: i32 = 2;

// Frame types (`I3d_common.h:71-90`)
pub const FRAME_VISUAL: u32 = 1;
pub const FRAME_SOUND: u32 = 4;
pub const FRAME_SECTOR: u32 = 5;
pub const FRAME_MODEL: u32 = 9;

// Frame enumeration & link flags (`I3d_common.h:221-319`)
pub const ENUMF_TARGET: u32 = 0x40;
pub const ENUMF_ALL: u32 = 0xffff;
pub const I3DLINK_UPDMATRIX: u32 = 0x1;
pub const CBM_ANIMNOTE: u32 = 0x200;

// Animation options (`I3d_interpolator.h:6-10`)
pub const I3DANIMOP_NONE: u32 = 0;
pub const I3DANIMOP_ONCE: u32 = 1;
pub const I3DANIMOP_LOOP: u32 = 2;

// Cutscene actor record flags (`C_actor.h:133-138`)
pub const ACTOR_REC_ANIM: u32 = 0x7ff;
pub const ACTOR_REC_ANIMATED: u32 = 0x1000;
pub const ACTOR_REC_LOOP: u32 = 0x2000;
pub const ACTOR_REC_CAMERA: u32 = 0x4000;
pub const ACTOR_REC_NO_BLEND: u32 = 0x8000;
pub const ACTOR_REC_ANIM_TIME_SHIFT: u32 = 16;

// Collision types & flags (`g_colls.h:41-125`)
pub const COLF_ALL: u32 = 0xffff_ffff;
pub const DYNCOLL_OBB: u32 = 0x40;
pub const DYNCOLL_SPHERE: u32 = 0x42;
pub const DYNCOLLF_LOWER: u32 = 0x1;
pub const DYNCOLLF_UPPER: u32 = 0x2;
pub const DYNCOLLF_BOX: u32 = 0x1000;
pub const DYNCOLLF_DOG_PUMPER: u32 = 0x0010_0000;
pub const DYNCOLLF_TRACK: u32 = 0x0020_0000;

// Path web flags (`pathweb.h:50`)
pub const WEBF_WALK_AREA: u16 = 0x2;

// Item & fire-action constants (`g_material.h:126-195`)
pub const ITEMF_CLOSE_RANGE: u32 = 0x2;
pub const FIRE_ACTION_RELOAD: i32 = 1;
pub const FIRE_ACTION_CARTRIDGE: i32 = 2;
pub const FIRE_ACTION_END: i32 = 3;
pub const FIRE_ACTION_RESTART: i32 = 4;

// Base animation IDs (`C_actor.h:545-580`)
pub const ANIM_INFO_END: u32 = 0xffff;
pub const ANIM_BREATH01A: u32 = 0x1;
pub const ANIM_WALK1: u32 = 0x6;
pub const ANIM_LEFT1: u32 = 0x8;
pub const ANIM_RIGHT1: u32 = 0x9;
pub const ANIM_PUMPAR: u32 = 0x153;

// Pumper states (`C_pumper.h:22-39`)
pub const PUMPER_STATE_WALK: i32 = 0;
pub const PUMPER_STATE_IDLE: i32 = 1;
pub const PUMPER_STATE_TURN: i32 = 2;
pub const PUMPER_STATE_UNKNOWN_3: i32 = 3;
pub const PUMPER_STATE_TALK_PREPARE: i32 = 4;
pub const PUMPER_STATE_PUMP: i32 = 5;
pub const PUMPER_STATE_TALK: i32 = 6;
pub const PUMPER_STATE_START: i32 = 7;
pub const PUMPER_STATE_PLAYER_TALK: i32 = 8;
pub const PUMPER_STATE_PLAYER_REPLY: i32 = 9;
pub const PUMPER_STATE_AT_PUMP: i32 = 0xa;
pub const PUMPER_STATE_NUDA_PLAY: i32 = 0xb;
pub const PUMPER_STATE_NUDA_WAIT: i32 = 0xc;
pub const PUMPER_STATE_SMOKE_LOOP: i32 = 0xd;
pub const PUMPER_STATE_SMOKE_PUFF: i32 = 0xe;
pub const PUMPER_STATE_SMOKE_LIGHT: i32 = 0xf;
pub const PUMPER_STATE_SMOKE_TOSS: i32 = 0x10;
pub const PUMPER_STATE_PANIC: i32 = 0x11;

// Pumper special animations (`C_pumper.h:43-51`)
pub const PUMPER_ANIM_NUDA01: u32 = 0x10000;
pub const PUMPER_ANIM_NUDA02: u32 = 0x10001;
pub const PUMPER_ANIM_NUDA03: u32 = 0x10002;
pub const PUMPER_ANIM_NUDA_STATIV: u32 = 0x10003;
pub const PUMPER_ANIM_KURAK_ZAPALENI: u32 = 0x10004;
pub const PUMPER_ANIM_KURAK_ZAHOZENI: u32 = 0x10005;
pub const PUMPER_ANIM_KURAK_POTAHNUTI: u32 = 0x10006;
pub const PUMPER_ANIM_KURAK_LOOP: u32 = 0x10007;
pub const PUMPER_ANIM_TURN1: u32 = 0x10008;

// Pumper speeches (`C_pumper.h:56-58`)
pub const PUMPER_SPEECH_SERVE: i32 = 28_940_023;
pub const PUMPER_SPEECH_PLAYER_START: i32 = 14_940_003;
pub const PUMPER_SPEECH_PLAYER_END: i32 = 9_990_501;

// Pumper animation notes (`C_pumper.h:61-79`)
pub const PUMPER_NOTE_STEP_R: u32 = 1;
pub const PUMPER_NOTE_STEP_L: u32 = 2;
pub const PUMPER_NOTE_START_FUEL: u32 = 0x2a;
pub const PUMPER_NOTE_END_FUEL: u32 = 0x2b;
pub const PUMPER_NOTE_SOUND_1: u32 = 0x2e;
pub const PUMPER_NOTE_SOUND_5: u32 = 0x2f;
pub const PUMPER_NOTE_SOUND_2: u32 = 0x30;
pub const PUMPER_NOTE_SOUND_4: u32 = 0x31;
pub const PUMPER_NOTE_CIGARO_BOX_ON: u32 = 0x3c;
pub const PUMPER_NOTE_CIGARO_ON: u32 = 0x3d;
pub const PUMPER_NOTE_SMOKE: u32 = 0x3e;
pub const PUMPER_NOTE_CIGARO_BOX_OFF: u32 = 0x3f;
pub const PUMPER_NOTE_CIGARO_OFF: u32 = 0x40;
pub const PUMPER_NOTE_BREATH: u32 = 0x41;
pub const PUMPER_NOTE_CIGARO_BOX_TO_X: u32 = 0x42;
pub const PUMPER_NOTE_X_TO_CIGARO_BOX: u32 = 0x43;
pub const PUMPER_NOTE_CIGARO_TO_X: u32 = 0x44;
pub const PUMPER_NOTE_X_TO_CIGARO: u32 = 0x45;

// Pumper particle effects (`C_pumper.h:82-84`)
pub const PUMPER_PARTICLE_CIGARO: i32 = 0x18;
pub const PUMPER_PARTICLE_BREATH: i32 = 0x19;
pub const PUMPER_PARTICLE_XCIGARO: i32 = 0x27;

// Pumper sounds & data constants (`C_pumper.h:88-105`, `C_pumper.cpp:25`)
pub const PUMPER_SOUND_FIRST: i32 = 0x78;
pub const PUMPER_SOUND_FIRST_ID: i32 = 30;
pub const PUMPER_SOUND_FUEL: usize = 3;
pub const PUMPER_NUM_SOUNDS: usize = 6;
pub const PUMPER_DATA_VERSION: u8 = 1;
pub const PUMPER_FUEL_PRICE: i32 = 500;
pub const PUMPER_PANIC_RECOVERY_DIST: f32 = 200.0;

// Force-feedback effect types (`IJoy/ijoy.h:131-145`)
pub const FF_CONSTANT_FORCE: i32 = 0;
pub const FF_RAMP_FORCE: i32 = 1;
pub const FF_SQUARE: i32 = 2;
pub const FF_SINE: i32 = 3;
pub const FF_TRIANGLE: i32 = 4;
pub const FF_SAWTOOTH_UP: i32 = 5;
pub const FF_SAWTOOTH_DOWN: i32 = 6;
pub const FF_SPRING: i32 = 7;
pub const FF_DAMPER: i32 = 8;
pub const FF_INERTIA: i32 = 9;
pub const FF_FRICTION: i32 = 10;
pub const FF_FILE: i32 = 11;
pub const FF_NONE: i32 = 12;

// ============================================================================
// Core Math Types & Helpers (`S_vector2`, `S_vector`, `S_quat`, `S_matrix`, `S_timer`)
// ============================================================================

/// 2D vector matching LS3DF `S_vector2`.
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
}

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

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    /// Exact LS3DF `S_vector::Magnitude` (`I3d_math.h:254`).
    #[inline]
    pub fn magnitude(self) -> f32 {
        let sq = self.x * self.x + self.y * self.y + self.z * self.z;
        if !sq.is_finite() || sq < MRG_ZERO {
            return 0.0;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return 1.0;
        }
        sq.sqrt()
    }

    /// Exact LS3DF `S_vector::Normalize` (`I3d_math.h:335`).
    pub fn normalize(&mut self) {
        let sq = self.x * self.x + self.y * self.y + self.z * self.z;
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

    /// Row-vector rotation by upper 3x3 of `m` (`S_vector::RotateByMatrix`).
    #[inline]
    pub fn rotate_by_matrix(self, m: &Mat4) -> Self {
        Self {
            x: self.x * m.m[0][0] + self.y * m.m[1][0] + self.z * m.m[2][0],
            y: self.x * m.m[0][1] + self.y * m.m[1][1] + self.z * m.m[2][1],
            z: self.x * m.m[0][2] + self.y * m.m[1][2] + self.z * m.m[2][2],
        }
    }

    /// Row-vector affine transform (`S_vector::operator*(const S_matrix &)`).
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

/// Quaternion matching LS3DF `S_quat` (`s` scalar, `v` vector).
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

    /// Exact LS3DF `S_quat::Slerp` (`I3d_math.cpp:1221`).
    /// `shorten` is ignored, matching LS3DF (the shorter arc is always taken).
    pub fn slerp(self, q: Self, t: f32, _shorten: bool) -> Self {
        let mut cosom =
            self.v.x * q.v.x + self.v.y * q.v.y + self.v.z * q.v.z + self.s * q.s;
        let to1 = if cosom < 0.0 {
            cosom = -cosom;
            [-q.v.x, -q.v.y, -q.v.z, -q.s]
        } else {
            [q.v.x, q.v.y, q.v.z, q.s]
        };

        let (scale0, scale1) = if (1.0 - cosom) > QUAT_SLERP_DELTA {
            let omega = cosom.clamp(-1.0, 1.0).acos();
            let sinom = omega.sin();
            if sinom.abs() < MRG_ZERO {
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
    pub fn from_translation(t: Vec3) -> Self {
        let mut mat = Self::IDENTITY;
        mat.m[3][0] = t.x;
        mat.m[3][1] = t.y;
        mat.m[3][2] = t.z;
        mat
    }

    /// Exact LS3DF `S_matrix::Inverse` (`I3d_math.cpp:251`), returning identity on singular matrices.
    pub fn inverted(&self) -> (Self, bool) {
        let mat = self.m;
        let m00 = mat[1][1] * mat[2][2] - mat[2][1] * mat[1][2];
        let m10 = mat[2][2] * mat[1][0] - mat[2][0] * mat[1][2];
        let m20 = mat[2][1] * mat[1][0] - mat[1][1] * mat[2][0];
        let det = mat[0][0] * m00 - m10 * mat[0][1] + m20 * mat[0][2];
        if !det.is_finite() || det.abs() < MRG_ZERO {
            return (Self::IDENTITY, false);
        }
        let inv_det = 1.0 / det;
        let mut out = Self::IDENTITY;
        out.m[0][0] = inv_det * m00;
        out.m[0][1] = -(mat[2][2] * mat[0][1] - mat[2][1] * mat[0][2]) * inv_det;
        out.m[0][2] = (mat[1][2] * mat[0][1] - mat[0][2] * mat[1][1]) * inv_det;
        out.m[0][3] = 0.0;

        out.m[1][0] = -inv_det * m10;
        out.m[1][1] = (mat[0][0] * mat[2][2] - mat[0][2] * mat[2][0]) * inv_det;
        out.m[1][2] = -(mat[0][0] * mat[1][2] - mat[0][2] * mat[1][0]) * inv_det;
        out.m[1][3] = 0.0;

        out.m[2][0] = inv_det * m20;
        out.m[2][1] = -(mat[2][1] * mat[0][0] - mat[2][0] * mat[0][1]) * inv_det;
        out.m[2][2] = (mat[1][1] * mat[0][0] - mat[1][0] * mat[0][1]) * inv_det;
        out.m[2][3] = 0.0;

        out.m[3][0] = -(mat[3][0] * out.m[0][0] + mat[3][1] * out.m[1][0] + mat[3][2] * out.m[2][0]);
        out.m[3][1] = -(mat[3][0] * out.m[0][1] + mat[3][1] * out.m[1][1] + mat[3][2] * out.m[2][1]);
        out.m[3][2] = -(mat[3][0] * out.m[0][2] + mat[3][1] * out.m[1][2] + mat[3][2] * out.m[2][2]);
        out.m[3][3] = 1.0;
        (out, true)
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

/// Periodic millisecond timer matching `S_timer` (`tools.h:18-40`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timer {
    pub time: u32,
    pub period: u32,
}

impl Default for Timer {
    fn default() -> Self {
        Self {
            time: 0,
            period: 200,
        }
    }
}

impl Timer {
    #[inline]
    pub fn reset(&mut self, period: u32) {
        self.time = 0;
        self.period = period;
    }

    #[inline]
    pub fn tick(&mut self, dt: u32) -> bool {
        self.time = self.time.saturating_add(dt);
        if self.time <= self.period {
            return false;
        }
        self.time -= self.period;
        true
    }
}

/// Exact `Ease` from `game/mission/C_recorder.cpp:46` (`0x00598410`).
pub fn ease(u: f32, mut a: f32, mut b: f32) -> f32 {
    let s = a + b;
    if s < 0.001 {
        return u;
    }
    if s > 1.0 {
        a /= s;
        b /= s;
    }
    let k = 1.0 / (2.0 - a - b);
    if u < a {
        return k / a * u * u;
    }
    if u < 1.0 - b {
        return k * (2.0 * u - a);
    }
    let inv_u = 1.0 - u;
    1.0 - k / b * inv_u * inv_u
}

/// Exact `AngleTo2` from `game/actors/C_actor.cpp:1765` (`0x00408490`).
pub fn angle_to_2(a: Vec2, b: Vec2) -> f32 {
    let aa = a.y.atan2(a.x);
    let ab = b.y.atan2(b.x);
    let mut angle = ab - aa;
    if angle < -PI {
        angle += PI * 2.0;
    }
    if angle > PI {
        angle -= PI * 2.0;
    }
    angle
}

/// Exact `RotateDir` from `game/actors/C_actor.cpp:1779` (`0x004084d0`).
pub fn rotate_dir(v: &mut Vec3, angle: f32) {
    let mut m = Mat4::IDENTITY;
    let s = angle.sin();
    let c = angle.cos();
    m.m[0][0] = c;
    m.m[2][2] = c;
    m.m[0][2] = s;
    m.m[2][0] = -s;
    *v = v.rotate_by_matrix(&m);
    v.y = 0.0;
    v.normalize();
}

/// Faithful C `atoi` parser used by `C_actor_shot::SetWeapon`.
pub fn parse_c_atoi(s: &str) -> i32 {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() {
        return 0;
    }
    let mut neg = false;
    if bytes[i] == b'-' {
        neg = true;
        i += 1;
    } else if bytes[i] == b'+' {
        i += 1;
    }
    let mut acc: i64 = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        acc = acc.saturating_mul(10).saturating_add(i64::from(bytes[i] - b'0'));
        i += 1;
    }
    if neg {
        (-acc).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
    } else {
        acc.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
    }
}

// ============================================================================
// Strong Identifiers & Shared Dynamic Collision / Actor Base
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct FrameId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ActorId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct AnimSetId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SoundId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct CollId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct CarId(pub u32);

/// Moving object collision entry matching `tDynamicCollObject` (`g_colls.h:112`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DynamicCollObject {
    pub kind: u32,
    pub frame: Option<FrameId>,
    pub flags: u32,
    pub bsphere: BSphere,
    pub bbox: BBox,
    pub matrix: Mat4,
    pub inv_matrix: Mat4,
    pub owner: Option<ActorId>,
}

/// Particle spawn request matching `C_effects::CreateParticle` parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParticleSpawnRequest {
    pub effect_id: i32,
    pub pos: Vec3,
    pub dir: Vec3,
    pub flags: u32,
    pub parent: Option<FrameId>,
}

/// Common base actor state (`C_actor`, `C_actor.h:350-405`).
#[derive(Debug, Clone, PartialEq)]
pub struct ActorBase {
    pub actor_id: ActorId,
    pub actor_type: i32,
    pub subtype: i32,
    pub number: i32,
    pub act_state: i32,
    pub act_flags: i32,
    pub pos: Vec3,
    pub dir: Vec3,
    pub saved_pos: Vec3,
    pub saved_rot: Quat,
    pub saved_parent: Option<FrameId>,
    pub saved_on: bool,
    pub alive: bool,
    pub dead: bool,
    pub rendered: bool,
    pub frame_actor_set: bool,
    pub not_saved: bool,
    pub own_frame: bool,
    pub frame: Option<FrameId>,
}

impl ActorBase {
    pub fn new(actor_id: ActorId, actor_type: i32) -> Self {
        Self {
            actor_id,
            actor_type,
            subtype: 1,
            number: 0,
            act_state: ACTSTATE_ACTIVE,
            act_flags: 0,
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            saved_pos: Vec3::ZERO,
            saved_rot: Quat::IDENTITY,
            saved_parent: None,
            saved_on: false,
            alive: false,
            dead: false,
            rendered: false,
            frame_actor_set: false,
            not_saved: false,
            own_frame: false,
            frame: None,
        }
    }

    /// Base `C_actor::Init` (`C_actor.cpp:942`).
    pub fn init<H: ActorFrameHost + ?Sized>(&mut self, frm: Option<FrameId>, host: &mut H) -> bool {
        let Some(frm) = frm else {
            return false;
        };
        if let Some(existing) = host.frame_actor(frm) {
            if existing != self.actor_id {
                return false;
            }
        }
        self.frame = Some(frm);
        host.clear_frame_user_data(frm);
        self.number = host.next_actor_number();
        self.own_frame = false;
        if let Some(target_e) = host.find_child_frame(frm, "targetE", ENUMF_TARGET) {
            host.frame_set_on(target_e, false);
        }
        if let Some(target_n) = host.find_child_frame(frm, "targetN", ENUMF_TARGET) {
            host.frame_set_on(target_n, false);
        }
        self.act_state = ACTSTATE_ACTIVE;
        true
    }

    /// Base `C_actor::GameInit` (`C_actor.cpp:1004`).
    pub fn game_init<H: ActorFrameHost + ?Sized>(&mut self, host: &mut H) {
        self.act_state = ACTSTATE_ACTIVE;
        self.not_saved = self.actor_type == ACTOR_ACTOR;
        if let Some(frm) = self.frame {
            if self.actor_type == ACTOR_CAR {
                if let Some(parent) = host.frame_parent(frm) {
                    if host.frame_type(parent) != FRAME_SECTOR {
                        let primary = host.primary_sector();
                        host.frame_link_to(frm, primary, I3DLINK_UPDMATRIX);
                        let raised = host.frame_world_pos(frm) + Vec3::new(0.0, 1.0, 0.0);
                        host.set_frame_sector_pos(frm, raised);
                    }
                }
            }
            if host.frame_actor(frm).is_some() {
                self.frame_actor_set = false;
            } else {
                self.frame_actor_set = true;
                host.set_frame_actor(frm, Some(self.actor_id));
            }
            self.saved_on = host.frame_is_on(frm);
            self.saved_pos = host.frame_pos(frm);
            self.saved_rot = host.frame_rot(frm);
            self.saved_parent = host.frame_parent(frm);
            if self.actor_type != ACTOR_ACTOR && self.actor_type != ACTOR_ACTOR_SHOT {
                if let Some(parent) = host.frame_parent(frm) {
                    if host.frame_type(parent) == FRAME_SECTOR {
                        let wpos = host.frame_world_pos(frm);
                        host.set_frame_sector_pos(frm, wpos);
                    }
                }
            }
            if self.actor_type != ACTOR_ACTOR
                && self.actor_type != ACTOR_ACTOR_SHOT
                && host.frame_type(frm) == FRAME_MODEL
            {
                let direct_parent = host.frame_parent(frm);
                let mut cursor = direct_parent;
                let mut depth = 0;
                while let Some(curr) = cursor {
                    if host.frame_type(curr) == FRAME_SECTOR || depth >= MAX_PARENT_WALK_DEPTH {
                        break;
                    }
                    cursor = host.frame_parent(curr);
                    depth += 1;
                }
                if let Some(sector) = cursor {
                    if host.frame_type(sector) == FRAME_SECTOR && Some(sector) != direct_parent {
                        host.frame_link_to(frm, Some(sector), I3DLINK_UPDMATRIX);
                        host.frame_update(frm);
                    }
                }
            }
            self.pos = host.frame_pos(frm);
            self.dir = host.frame_dir(frm);
        } else {
            self.pos = Vec3::ZERO;
            self.dir = Vec3::new(0.0, 0.0, 1.0);
        }
        self.dead = false;
        self.alive = true;
        self.rendered = false;
        if self.actor_type == ACTOR_ACTOR {
            if let Some(frm) = self.frame {
                host.debustize_frame(frm);
                host.no_shadow_frame(frm);
            }
        }
    }

    /// Base `C_actor::GameDone` (`C_actor.cpp:1070`).
    pub fn game_done<H: ActorFrameHost + ?Sized>(&mut self, host: &mut H) {
        let Some(frm) = self.frame else {
            return;
        };
        host.frame_set_on(frm, true);
        host.frame_link_to(frm, self.saved_parent, 0);
        host.frame_set_pos(frm, self.saved_pos);
        host.frame_set_rot(frm, self.saved_rot);
        host.frame_update(frm);
        host.frame_set_on(frm, self.saved_on);
        if self.frame_actor_set && host.frame_actor(frm).is_some() {
            host.set_frame_actor(frm, None);
        }
    }

    /// Base `C_actor::SetActState` (`C_actor.cpp:1265`).
    pub fn set_act_state<H: ActorFrameHost + ?Sized>(&mut self, state: i32, host: &mut H) {
        if self.act_state == ACTSTATE_NONE || self.act_state == state {
            return;
        }
        host.mark_act_state_changed();
        self.act_state = state;
    }
}

/// Shared scene/frame lifecycle host for `C_actor` base operations.
pub trait ActorFrameHost {
    fn frame_actor(&self, frm: FrameId) -> Option<ActorId>;
    fn set_frame_actor(&mut self, frm: FrameId, actor: Option<ActorId>);
    fn clear_frame_user_data(&mut self, frm: FrameId);
    fn next_actor_number(&mut self) -> i32;
    fn find_child_frame(&self, parent: FrameId, name: &str, flags: u32) -> Option<FrameId>;
    fn frame_type(&self, frm: FrameId) -> u32;
    fn frame_is_on(&self, frm: FrameId) -> bool;
    fn frame_set_on(&mut self, frm: FrameId, on: bool);
    fn frame_parent(&self, frm: FrameId) -> Option<FrameId>;
    fn frame_link_to(&mut self, frm: FrameId, parent: Option<FrameId>, flags: u32);
    fn frame_pos(&self, frm: FrameId) -> Vec3;
    fn frame_set_pos(&mut self, frm: FrameId, pos: Vec3);
    fn frame_rot(&self, frm: FrameId) -> Quat;
    fn frame_set_rot(&mut self, frm: FrameId, rot: Quat);
    fn frame_dir(&self, frm: FrameId) -> Vec3;
    fn frame_world_pos(&self, frm: FrameId) -> Vec3;
    fn frame_update(&mut self, frm: FrameId);
    fn primary_sector(&self) -> Option<FrameId>;
    fn set_frame_sector_pos(&mut self, frm: FrameId, pos: Vec3);
    fn debustize_frame(&mut self, frm: FrameId);
    fn no_shadow_frame(&mut self, frm: FrameId);
    fn mark_act_state_changed(&mut self);
}

// ============================================================================
// PART 1: `C_actor` Cutscene Playback (`C_actor.cpp`: 2 functions)
// ============================================================================

/// Cutscene keyframe record matching `S_actor_record` (`C_actor.h:113-130`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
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

/// Actor cutscene record sequence matching `C_cutscene_records` (`C_recorder.h:69`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CutsceneRecords {
    pub entries: Vec<ActorRecord>,
    pub cur_index: Option<usize>,
    pub next_index: Option<usize>,
    pub last_key_time: i32,
}

/// Host interface for `C_actor::PlayRecord` and `C_actor::PlaceAtTime`.
pub trait ActorCutsceneHost {
    fn frame_type(&self, frm: FrameId) -> u32;
    fn frame_parent(&self, frm: FrameId) -> Option<FrameId>;
    fn frame_set_pos(&mut self, frm: FrameId, pos: Vec3);
    fn frame_set_rot(&mut self, frm: FrameId, rot: Quat);
    fn frame_world_pos(&self, frm: FrameId) -> Vec3;
    fn frame_world_rot(&self, frm: FrameId) -> Quat;
    fn frame_update(&mut self, frm: FrameId);
    fn scene_set_frame_sector(&mut self, frm: FrameId);
    /// Returns `(anim_set_id, end_time)` for cutscene animation index `idx`.
    fn cutscene_get_anim(&self, idx: u32) -> Option<(AnimSetId, u32)>;
    fn anim_set_options(&mut self, anim: AnimSetId, options: u32);
    fn model_set_animation(
        &mut self,
        frm: FrameId,
        anim: AnimSetId,
        channel: u32,
        blend: f32,
        options: u32,
    );
    fn model_set_anim_time(&mut self, frm: FrameId, channel: u32, time: i32);
    fn model_tick(&mut self, frm: FrameId, time: i32);
    fn cutscene_set_camera_placed(&mut self, pos: Vec3, rot: Quat);
}

/// Behavioral port of `C_actor` cutscene playback (`game/actors/C_actor.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct ActorCutsceneCore {
    pub base: ActorBase,
    pub records: Option<CutsceneRecords>,
}

impl ActorCutsceneCore {
    pub fn new(actor_id: ActorId, actor_type: i32) -> Self {
        Self {
            base: ActorBase::new(actor_id, actor_type),
            records: None,
        }
    }

    fn apply_record_animation(
        rec: &ActorRecord,
        time: i32,
        frm: FrameId,
        host: &mut dyn ActorCutsceneHost,
    ) {
        let flags = rec.anim;
        if let Some((anim_set, end_time)) = host.cutscene_get_anim(flags & ACTOR_REC_ANIM) {
            let start = (rec.anim >> ACTOR_REC_ANIM_TIME_SHIFT).wrapping_mul(40);
            let raw = start
                .wrapping_sub(rec.time as u32)
                .wrapping_add(time as u32);
            let t = if (flags & ACTOR_REC_LOOP) != 0 {
                host.anim_set_options(anim_set, I3DANIMOP_LOOP);
                if end_time > 0 {
                    raw % end_time
                } else {
                    0
                }
            } else {
                host.anim_set_options(anim_set, I3DANIMOP_ONCE);
                raw
            };
            host.model_set_animation(frm, anim_set, 0, 1.0, I3DANIMOP_NONE);
            host.model_set_anim_time(frm, 0, t as i32);
        }
        host.model_tick(frm, 0);
        host.frame_update(frm);
    }

    /// `C_actor::PlayRecord` (`0x00404f40`, RVA `0x4f40`, `game/actors/C_actor.cpp:687`).
    ///
    /// Plays the current record's animation on a model frame starting from the
    /// encoded 40 ms animation offset shifted by `(time - rec.time)`.
    pub fn play_record(&self, time: i32, host: &mut dyn ActorCutsceneHost) {
        let Some(records) = self.records.as_ref() else {
            return;
        };
        let Some(cur_idx) = records.cur_index else {
            return;
        };
        let Some(rec) = records.entries.get(cur_idx) else {
            return;
        };
        if (rec.anim & ACTOR_REC_ANIMATED) == 0 {
            return;
        }
        let Some(frm) = self.base.frame else {
            return;
        };
        if host.frame_type(frm) != FRAME_MODEL {
            return;
        }
        Self::apply_record_animation(rec, time, frm, host);
    }

    /// `C_actor::PlaceAtTime` (`0x004054c0`, RVA `0x54c0`, `game/actors/C_actor.cpp:775`).
    ///
    /// Jumps a plain `ACTOR_ACTOR` to `time` along its cutscene records using
    /// Hermite position interpolation and eased SLERP rotation, updates model
    /// animation and frame sector, and records camera placement if tagged.
    pub fn place_at_time(&self, time: i32, host: &mut dyn ActorCutsceneHost) -> bool {
        let Some(records) = self.records.as_ref() else {
            return true;
        };
        if self.base.actor_type != ACTOR_ACTOR || records.entries.is_empty() {
            return true;
        }
        let Some(frm) = self.base.frame else {
            return true;
        };

        let mut prev_idx = 0usize;
        for (idx, rec) in records.entries.iter().enumerate() {
            if rec.time > records.last_key_time {
                break;
            }
            if rec.time <= time {
                prev_idx = idx;
            }
            if rec.time >= records.last_key_time {
                break;
            }
        }
        let prev = records.entries[prev_idx];
        let next_idx = if prev.time < records.last_key_time && prev_idx + 1 < records.entries.len()
        {
            prev_idx + 1
        } else {
            prev_idx
        };
        let next = records.entries[next_idx];

        if time > prev.time && (prev.anim & ACTOR_REC_NO_BLEND) == 0 {
            if next_idx != prev_idx && time <= next.time {
                let dt = next.time - prev.time;
                let f = if dt != 0 {
                    (time - prev.time) as f32 / dt as f32
                } else {
                    0.0
                };
                let t = ease(f, prev.rot_ease_from, next.rot_ease_to);
                let s = ease(f, prev.ease_from, next.ease_to);
                let s2 = s * s;
                let s3 = s2 * s;
                let mut pos = prev.pos * (2.0 * s3 - 3.0 * s2 + 1.0);
                pos += next.pos * (3.0 * s2 - 2.0 * s3);
                pos += prev.tangent_out * (s3 - 2.0 * s2 + s);
                pos += next.tangent_in * (s3 - s2);
                host.frame_set_pos(frm, pos);
                let rot = prev.rot.slerp(next.rot, t, true);
                host.frame_set_rot(frm, rot);
            } else {
                host.frame_set_pos(frm, next.pos);
                host.frame_set_rot(frm, next.rot);
            }
        } else {
            host.frame_set_pos(frm, prev.pos);
            host.frame_set_rot(frm, prev.rot);
        }

        if (prev.anim & ACTOR_REC_ANIMATED) != 0 && host.frame_type(frm) == FRAME_MODEL {
            Self::apply_record_animation(&prev, time, frm, host);
        }

        host.frame_update(frm);
        let needs_sector = match host.frame_parent(frm) {
            None => true,
            Some(parent) => host.frame_type(parent) == FRAME_SECTOR,
        };
        if needs_sector {
            host.scene_set_frame_sector(frm);
        }
        if (prev.anim & ACTOR_REC_CAMERA) != 0 {
            let wpos = host.frame_world_pos(frm);
            let wrot = host.frame_world_rot(frm);
            host.cutscene_set_camera_placed(wpos, wrot);
        }
        true
    }
}

// ============================================================================
// PART 2: `C_clock` (`c_clock.cpp`: 1 function)
// ============================================================================

/// Behavioral port of `C_clock` (`game/actors/c_clock.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct ClockCore {
    pub base: ActorBase,
    pub hand_hour: Option<FrameId>,
    pub hand_minute: Option<FrameId>,
    pub hand_second: Option<FrameId>,
    pub elapsed: u32,
    pub angle_hour: f32,
    pub angle_minute: f32,
}

impl ClockCore {
    pub fn new(actor_id: ActorId) -> Self {
        Self {
            base: ActorBase::new(actor_id, ACTOR_CLOCK),
            hand_hour: None,
            hand_minute: None,
            hand_second: None,
            elapsed: 0,
            angle_hour: 0.0,
            angle_minute: 0.0,
        }
    }

    /// `C_clock::GameDone` (`0x0056afd0`, RVA `0x16afd0`, `game/actors/c_clock.cpp:70`).
    ///
    /// Restores the clock's scene frame placement, visibility, and actor link
    /// by delegating directly to `C_actor::GameDone`.
    pub fn game_done(&mut self, host: &mut dyn ActorFrameHost) {
        self.base.game_done(host);
    }
}

// ============================================================================
// PART 3: `C_irenka` Road-Block Spike Strip (`C_irenka.cpp`: 3 functions)
// ============================================================================

/// Host interface for `C_irenka`.
pub trait IrenkaHost: ActorFrameHost {
    fn frame_hr_bound_volume(&self, frm: FrameId) -> BVolume;
    fn frame_world_scale(&self, frm: FrameId) -> Vec3;
    fn frame_matrix(&self, frm: FrameId) -> Mat4;
    fn frame_release(&mut self, frm: FrameId);
    fn dyn_insert(&mut self, coll: &DynamicCollObject) -> CollId;
    fn dyn_erase(&mut self, coll_id: CollId);
}

/// Behavioral port of `C_irenka` (`game/actors/C_irenka.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct IrenkaCore {
    pub base: ActorBase,
    pub road_block: bool,
    pub coll: DynamicCollObject,
    pub coll_id: Option<CollId>,
    pub inv_matrix: Mat4,
    pub line_start: Vec2,
    pub line_end: Vec2,
}

impl IrenkaCore {
    pub fn new(actor_id: ActorId) -> Self {
        Self {
            base: ActorBase::new(actor_id, ACTOR_IRENKA),
            road_block: false,
            coll: DynamicCollObject::default(),
            coll_id: None,
            inv_matrix: Mat4::IDENTITY,
            line_start: Vec2::ZERO,
            line_end: Vec2::ZERO,
        }
    }

    /// `C_irenka::AI` (`0x004458b0`, RVA `0x458b0`, `game/actors/C_irenka.cpp:25`).
    ///
    /// Spike strips have no per-tick AI; they transition immediately to `ACTSTATE_INACTIVE`.
    pub fn ai(&mut self, _time: u32, host: &mut dyn IrenkaHost) {
        self.base.set_act_state(ACTSTATE_INACTIVE, host);
    }

    /// `C_irenka::GameInit` (`0x004458c0`, RVA `0x458c0`, `game/actors/C_irenka.cpp:33`).
    ///
    /// Initializes the narrowed `[-0.05..0.05] x [0..1]` OBB collision volume,
    /// its scaled bounding sphere raised by `+0.5` along Y, registers it in the
    /// dynamic collision grid, and sets the initial strip endpoint components
    /// (preserving the VC6 quirk where only `line_start.x` and `line_end.y` are written).
    pub fn game_init(&mut self, host: &mut dyn IrenkaHost) {
        self.base.game_init(host);
        self.road_block = false;
        self.coll = DynamicCollObject::default();
        self.coll.kind = DYNCOLL_OBB;
        self.coll.frame = self.base.frame;
        self.coll.owner = Some(self.base.actor_id);

        if let Some(frm) = self.base.frame {
            let mut bvol = host.frame_hr_bound_volume(frm);
            bvol.bbox.min.x = -0.05;
            bvol.bbox.max.x = 0.05;
            bvol.bbox.min.y = 0.0;
            bvol.bbox.max.y = 1.0;
            self.coll.bbox = bvol.bbox;

            let scale = host.frame_world_scale(frm);
            let mx = scale.x.max(scale.y.max(scale.z));
            let diag = (bvol.bbox.max - bvol.bbox.min).magnitude();
            self.coll.bsphere.radius = diag * mx * 0.5;

            let frame_mat = host.frame_matrix(frm);
            let mut sphere_pos = bvol.bsphere.pos;
            sphere_pos.y += 0.5;
            self.coll.bsphere.pos = sphere_pos.transform_by_matrix(&frame_mat);

            self.coll.flags = DYNCOLLF_BOX;
            self.coll.matrix = frame_mat;
            let (inv, _) = frame_mat.inverted();
            self.inv_matrix = inv;
            self.coll.inv_matrix = inv;
            self.coll_id = Some(host.dyn_insert(&self.coll));

            let start = Vec3::new(0.0, 0.0, bvol.bbox.min.z).transform_by_matrix(&frame_mat);
            let end = Vec3::new(0.0, 0.0, bvol.bbox.max.z).transform_by_matrix(&frame_mat);
            // VC6 exact behavior: writes `line_start.x` and `line_end.y`, leaving
            // `line_start.y` and `line_end.x` untouched until `Activate`.
            self.line_start.x = start.x;
            self.line_end.y = end.z;
        }
        self.base.not_saved = true;
    }

    /// `C_irenka::GameDone` (`0x00445b70`, RVA `0x45b70`, `game/actors/C_irenka.cpp:74`).
    ///
    /// Restores base actor state, unlinks and releases the frame if spawned by a
    /// police road block, and erases the dynamic collision entry.
    pub fn game_done(&mut self, host: &mut dyn IrenkaHost) {
        self.base.game_done(host);
        if self.road_block {
            if let Some(frm) = self.base.frame {
                host.frame_link_to(frm, None, 0);
                host.frame_release(frm);
            }
        }
        if let Some(cid) = self.coll_id.take() {
            host.dyn_erase(cid);
        }
    }
}

// ============================================================================
// PART 4: `C_actor_shot` Scripted Weapon Shooter (`C_actor_shot.cpp`: 4 functions)
// ============================================================================

/// Weapon fire step matching `S_fire_action` (`g_material.h:169`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FireAction {
    pub action: i32,
    pub time: u16,
}

/// Item table fields consumed by `C_actor_shot` (`S_item_def`, `g_material.h:204`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShotItemDef {
    pub flags: u32,
    pub sound: u32,
    pub range: f32,
    pub power: f32,
    pub fire: [FireAction; 6],
}

impl Default for ShotItemDef {
    fn default() -> Self {
        Self {
            flags: 0,
            sound: 0,
            range: 0.0,
            power: 0.0,
            fire: [FireAction {
                action: FIRE_ACTION_END,
                time: 0,
            }; 6],
        }
    }
}

/// Parameters forwarded to `C_game::NewShoot`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShootRequest {
    pub pos: Vec3,
    pub dir: Vec3,
    pub power: f32,
    pub muzzle: i32,
    pub frame: FrameId,
    pub shots: i32,
}

/// Host interface for `C_actor_shot`.
pub trait ActorShotHost: ActorFrameHost {
    fn item_def(&self, weapon: i32) -> Option<ShotItemDef>;
    fn create_sound_frame(&mut self) -> Option<SoundId>;
    fn sound_set_on(&mut self, snd: SoundId, on: bool, restart: bool);
    fn sound_is_playing(&self, snd: SoundId, check_paused: bool) -> bool;
    fn sound_set_curr_time(&mut self, snd: SoundId, time: u32);
    fn sound_set_pos(&mut self, snd: SoundId, pos: Vec3);
    fn sound_link_to(&mut self, snd: SoundId, parent: Option<FrameId>, flags: u32);
    fn sound_update(&mut self, snd: SoundId);
    fn sound_release(&mut self, snd: SoundId);
    fn sound_table_construct(&mut self, snd: SoundId, sound_id: u32) -> bool;
    fn frame_world_dir(&self, frm: FrameId) -> Vec3;
    fn frame_property(&self, frm: FrameId) -> &str;
    fn is_night_mission(&self) -> bool;
    fn add_shoot_light(&mut self, pos: Vec3, radius: f32, duration: u32, flags: u32);
    fn new_shoot(&mut self, req: ShootRequest);
    fn create_particle(&mut self, req: ParticleSpawnRequest) -> i32;
    fn destroy_particle(&mut self, particle_id: i32);
}

/// Behavioral port of `C_actor_shot` (`game/actors/C_actor_shot.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct ActorShotCore {
    pub base: ActorBase,
    pub sound: Option<SoundId>,
    pub weapon: i32,
    pub shot_time: i32,
    pub firing: bool,
    pub muzzle: i32,
    pub shoots: bool,
    pub particle: i32,
}

impl ActorShotCore {
    pub fn new(actor_id: ActorId) -> Self {
        Self {
            base: ActorBase::new(actor_id, ACTOR_ACTOR_SHOT),
            sound: None,
            weapon: -1,
            shot_time: -1,
            firing: false,
            muzzle: 0,
            shoots: false,
            particle: -1,
        }
    }

    /// Helper matching `C_actor_shot::SetWeapon` (`0x00567430`, `C_actor_shot.cpp:150`).
    pub fn set_weapon(&mut self, new_weapon: i32, host: &mut dyn ActorShotHost) {
        if self.weapon == new_weapon {
            return;
        }
        self.weapon = new_weapon;
        if let Some(snd) = self.sound {
            host.sound_set_on(snd, false, false);
            if let Some(item) = host.item_def(self.weapon) {
                host.sound_table_construct(snd, item.sound);
            }
        }
        if let Some(frm) = self.base.frame {
            self.muzzle = parse_c_atoi(host.frame_property(frm));
            if host.is_night_mission() {
                self.muzzle = self.muzzle.wrapping_add(1);
            }
        }
    }

    /// `C_actor_shot::Init` (`0x00566f90`, RVA `0x166f90`, `game/actors/C_actor_shot.cpp:51`).
    pub fn init(&mut self, frm: Option<FrameId>, host: &mut dyn ActorShotHost) -> bool {
        if frm.is_none() || !self.base.init(frm, host) {
            return false;
        }
        self.particle = -1;
        true
    }

    /// `C_actor_shot::Update` (`0x00566fd0`, RVA `0x166fd0`, `game/actors/C_actor_shot.cpp:65`).
    ///
    /// Fires when `firing` is enabled and `shot_time < 0`: sums non-reload fire-action
    /// durations, restarts/enables the weapon sound, spawns a `7.0`-radius `50` ms shoot
    /// light, and either calls `NewShoot` (10 pellets if `ITEMF_CLOSE_RANGE`, else 1) or
    /// spawns the muzzle particle. Otherwise decrements `shot_time` by `time`.
    pub fn update(&mut self, time: u32, host: &mut dyn ActorShotHost) {
        if !self.firing {
            return;
        }
        let Some(frm) = self.base.frame else {
            return;
        };
        if self.shot_time < 0 {
            let item = host.item_def(self.weapon).unwrap_or_default();
            self.shot_time = 0;
            for step in &item.fire {
                if step.action == FIRE_ACTION_END {
                    break;
                }
                if step.action != FIRE_ACTION_RELOAD {
                    self.shot_time = self.shot_time.wrapping_add(i32::from(step.time));
                }
            }
            if let Some(snd) = self.sound {
                if host.sound_is_playing(snd, false) {
                    host.sound_set_curr_time(snd, 0);
                } else {
                    host.sound_set_on(snd, true, true);
                }
            }
            let pos = host.frame_world_pos(frm);
            host.add_shoot_light(pos, 7.0, 50, 0);
            if self.shoots {
                let shot_dir = host.frame_world_dir(frm) * item.range;
                let shots = if (item.flags & ITEMF_CLOSE_RANGE) != 0 {
                    10
                } else {
                    1
                };
                host.new_shoot(ShootRequest {
                    pos,
                    dir: shot_dir,
                    power: item.power,
                    muzzle: self.muzzle,
                    frame: frm,
                    shots,
                });
            } else if self.muzzle > 0 {
                host.create_particle(ParticleSpawnRequest {
                    effect_id: self.muzzle,
                    pos: Vec3::ZERO,
                    dir: Vec3::new(0.0, 0.0, 1.0),
                    flags: 0,
                    parent: Some(frm),
                });
            }
        } else {
            self.shot_time = self.shot_time.wrapping_sub(time as i32);
        }
    }

    /// `C_actor_shot::GameInit` (`0x00567330`, RVA `0x167330`, `game/actors/C_actor_shot.cpp:104`).
    pub fn game_init(&mut self, host: &mut dyn ActorShotHost) {
        self.base.game_init(host);
        self.firing = false;
        self.weapon = -1;
        self.shot_time = -1;
        self.sound = host.create_sound_frame();
        if let Some(snd) = self.sound {
            host.sound_set_on(snd, false, false);
            host.sound_set_pos(snd, Vec3::ZERO);
            host.sound_link_to(snd, self.base.frame, 0);
            host.sound_update(snd);
        }
        self.set_weapon(0, host);
        self.base.not_saved = true;
    }

    /// `C_actor_shot::GameDone` (`0x005673f0`, RVA `0x1673f0`, `game/actors/C_actor_shot.cpp:123`).
    pub fn game_done(&mut self, host: &mut dyn ActorShotHost) {
        self.base.game_done(host);
        if let Some(snd) = self.sound.take() {
            host.sound_set_on(snd, false, false);
            host.sound_release(snd);
        }
        if self.particle >= 0 {
            host.destroy_particle(self.particle);
        }
    }
}

// ============================================================================
// PART 5: `C_pumper` Petrol Pump Attendant (`C_pumper.cpp`: 6 functions)
// ============================================================================

/// Path web connection (`C_web_connection`, `pathweb.h:68`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WebConn {
    pub node: u16,
    pub flags: u16,
}

/// Path web node (`C_web_node`, `pathweb.h:111`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WebNode {
    pub id: u16,
    pub flags: u16,
    pub pos: Vec3,
    pub conns: Vec<WebConn>,
}

/// Animation machine playback request (`C_animations_machine_de_luxe::SetAnim`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PumperAnimRequest {
    pub name: &'static str,
    pub once: bool,
    pub start: f32,
    pub use_track: bool,
}

/// Host interface for `C_pumper` and `pumper_notify_callback`.
pub trait PumperHost: ActorFrameHost {
    fn scene_find_frame(&self, name: &str, flags: u32) -> Option<FrameId>;
    fn frame_set_dir(&mut self, frm: FrameId, dir: Vec3, roll: f32);
    fn frame_matrix(&self, frm: FrameId) -> Mat4;
    fn frame_hr_bound_volume(&self, frm: FrameId) -> BVolume;
    fn frame_tick(&mut self, frm: FrameId, time: u32);
    fn frame_release(&mut self, frm: FrameId);
    fn frame_stop_animation(&mut self, frm: FrameId, channel: u32);
    fn frame_set_anim_time(&mut self, frm: FrameId, channel: u32, time: i32);
    fn frame_clear_callback(&mut self, frm: FrameId, msg: u32);
    fn active_camera_world_pos(&self) -> Vec3;

    fn anim_index_for_id(&self, anim_id: u32) -> Option<u32>;
    fn anim_name_for_index(&self, index: u32) -> Option<&'static str>;
    fn anims_set_anim(&mut self, req: PumperAnimRequest);
    fn anims_is_active(&self) -> bool;
    fn anims_tick(&mut self, time: u32);
    fn anims_get_active_time(&self) -> (u32, u32);

    fn dyn_insert(&mut self, coll: &DynamicCollObject) -> CollId;
    fn dyn_update(&mut self, coll_id: CollId, bsphere_pos: Vec3);
    fn dyn_erase(&mut self, coll_id: CollId);
    fn test_ground_line(
        &mut self,
        exclude: &[CollId],
        origin: Vec3,
        dir: Vec3,
        flags: u32,
    ) -> Option<Vec3>;

    fn frm_act_buff_get_sound(&mut self, actor: ActorId, slot: usize) -> Option<SoundId>;
    fn frm_act_buff_store_sound(&mut self, actor: ActorId, slot: usize, snd: SoundId);
    fn create_sound_frame(&mut self) -> Option<SoundId>;
    fn sound_table_construct(&mut self, snd: SoundId, sound_id: u32) -> bool;
    fn sound_release(&mut self, snd: SoundId);
    fn sound_set_on(&mut self, snd: SoundId, on: bool);
    fn sound_set_loop(&mut self, snd: SoundId, looping: bool);
    fn sound_link_to(&mut self, snd: SoundId, parent: Option<FrameId>, flags: u32);

    fn create_particle(&mut self, req: ParticleSpawnRequest) -> i32;
    fn destroy_particle(&mut self, particle_id: i32);

    fn web_find_node_by_id(&self, node_id: i32) -> Option<usize>;
    fn web_node(&self, idx: usize) -> Option<&WebNode>;

    fn dabing_is_speaking(&self, channel: i32) -> bool;
    fn dabing_get_free_channel(&mut self) -> i32;
    fn dabing_set_model(&mut self, channel: i32, frm: Option<FrameId>);
    fn dabing_speak(&mut self, channel: i32, speech_id: i32, looped: bool, flags: u32);
    fn player_frame(&self) -> Option<FrameId>;

    fn car_get_tank_fuel(&self, car: CarId) -> f32;
    fn car_get_tank_size(&self, car: CarId) -> f32;
    fn car_set_fuel(&mut self, car: CarId, fuel: f32);
    fn car_finish_service(&mut self, car: CarId);
    fn camera_pop_mode(&mut self, instant: bool);

    fn game_get_score(&self) -> i32;
    fn game_set_score(&mut self, score: i32);

    fn spawn_panic_pedestrian(&mut self, src_frame: FrameId) -> Option<FrameId>;
    fn rnd(&mut self, n: i32) -> i32;
}

/// Behavioral port of `C_pumper` (`game/actors/C_pumper.cpp`, `C_pumper.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct PumperCore {
    pub base: ActorBase,
    pub walk_speed: f32,
    pub unknown_74: f32,
    pub home_node_id: i32,
    pub pump_node_id: i32,
    pub id: i32,
    pub dabing_id: i32,
    pub sound_ids: [i32; PUMPER_NUM_SOUNDS],
    pub cigaro_particle: i32,
    pub breath_particle: i32,
    pub xcigaro_particle: i32,
    pub particle_timer: Timer,
    pub sounds: [Option<SoundId>; PUMPER_NUM_SOUNDS],
    pub unknown_cc: f32,
    pub state: i32,
    pub anim: u32,
    pub next_anim: u32,
    pub anim_once: bool,
    pub anim_use_track: bool,
    pub node: Option<usize>,
    pub last_node: Option<usize>,
    pub pump_frame: Option<FrameId>,
    pub camera_frame: Option<FrameId>,
    pub colls: [Option<CollId>; 2],
    pub coll_objs: [Option<DynamicCollObject>; 2],
    pub ground_timer: Timer,
    pub dabing_channel: i32,
    pub hadice: Option<FrameId>,
    pub cigaro: Option<FrameId>,
    pub cigaro_box: Option<FrameId>,
    pub xcigaro: Option<FrameId>,
    pub xcigaro_box: Option<FrameId>,
    pub pumpa_pumpa: Option<FrameId>,
    pub car: Option<CarId>,
    pub pump_time: u32,
    pub fuel_rate: f32,
    pub pumping: bool,
    pub wait_timer: Timer,
    pub repeats: u8,
    pub inv_matrix: Mat4,
    pub hadice_parent: Option<FrameId>,
}

impl PumperCore {
    /// Matches `C_pumper::C_pumper()` (`0x0047c540`, `C_pumper.cpp:29`).
    pub fn new(actor_id: ActorId, breath_anim_idx: u32) -> Self {
        let mut sound_ids = [0i32; PUMPER_NUM_SOUNDS];
        for (i, slot) in sound_ids.iter_mut().enumerate() {
            *slot = PUMPER_SOUND_FIRST + i as i32;
        }
        sound_ids[0] = PUMPER_SOUND_FIRST_ID;
        let mut wait_timer = Timer::default();
        wait_timer.reset(0);
        Self {
            base: ActorBase::new(actor_id, ACTOR_PUMPER),
            walk_speed: 2.0,
            unknown_74: 0.5,
            home_node_id: 666,
            pump_node_id: 667,
            id: 0,
            dabing_id: 301_004,
            sound_ids,
            cigaro_particle: -1,
            breath_particle: -1,
            xcigaro_particle: -1,
            particle_timer: Timer::default(),
            sounds: [None; PUMPER_NUM_SOUNDS],
            unknown_cc: 0.0,
            state: PUMPER_STATE_IDLE,
            anim: breath_anim_idx,
            next_anim: breath_anim_idx,
            anim_once: true,
            anim_use_track: false,
            node: None,
            last_node: None,
            pump_frame: None,
            camera_frame: None,
            colls: [None; 2],
            coll_objs: [None; 2],
            ground_timer: Timer::default(),
            dabing_channel: 0,
            hadice: None,
            cigaro: None,
            cigaro_box: None,
            xcigaro: None,
            xcigaro_box: None,
            pumpa_pumpa: None,
            car: None,
            pump_time: 0,
            fuel_rate: 0.0,
            pumping: false,
            wait_timer,
            repeats: 0,
            inv_matrix: Mat4::IDENTITY,
            hadice_parent: None,
        }
    }

    /// `C_pumper::SaveData` (`0x0047c780`, RVA `0x7c780`, `game/actors/C_pumper.cpp:90`).
    ///
    /// Serializes `PUMPER_DATA_VERSION` (`u8`), `home_node_id`, `pump_node_id`,
    /// `dabing_id`, `id`, and the 6 `sound_ids` in little-endian layout (41 bytes).
    pub fn save_data(&self, chunk: &mut Vec<u8>) -> bool {
        chunk.push(PUMPER_DATA_VERSION);
        chunk.extend_from_slice(&self.home_node_id.to_le_bytes());
        chunk.extend_from_slice(&self.pump_node_id.to_le_bytes());
        chunk.extend_from_slice(&self.dabing_id.to_le_bytes());
        chunk.extend_from_slice(&self.id.to_le_bytes());
        for sound_id in self.sound_ids {
            chunk.extend_from_slice(&sound_id.to_le_bytes());
        }
        true
    }

    /// `C_pumper::DuplicateFrom` (`0x0047ca60`, RVA `0x7ca60`, `game/actors/C_pumper.cpp:118`).
    ///
    /// Copies `home_node_id`, `pump_node_id`, `dabing_id`, and `sound_ids` from `src`,
    /// intentionally leaving `self.id` unchanged.
    pub fn duplicate_from(&mut self, src: &Self) {
        self.home_node_id = src.home_node_id;
        self.pump_node_id = src.pump_node_id;
        self.dabing_id = src.dabing_id;
        self.sound_ids = src.sound_ids;
    }

    /// `C_pumper::GameDone` (`0x0047e6e0`, RVA `0x7e6e0`, `game/actors/C_pumper.cpp:380`).
    ///
    /// Cleans up collisions, hose animation, sounds, notify callback, active particles,
    /// and owned cigarette models, re-enables the scene's original `_pumpa_*` cigarette
    /// models by ID, and links `hadice` back to `hadice_parent`.
    pub fn game_done(&mut self, host: &mut dyn PumperHost) {
        self.base.game_done(host);
        self.release_colls(host);
        if let Some(hadice) = self.hadice {
            host.frame_stop_animation(hadice, 0);
        }
        self.release_sounds(host);
        if let Some(frm) = self.base.frame {
            if let Some(notify) = host.find_child_frame(frm, "notify", ENUMF_ALL) {
                host.frame_clear_callback(notify, CBM_ANIMNOTE);
            }
        }
        if self.cigaro_particle != -1 {
            host.destroy_particle(self.cigaro_particle);
        }
        if self.breath_particle != -1 {
            host.destroy_particle(self.breath_particle);
        }
        if self.xcigaro_particle != -1 {
            host.destroy_particle(self.xcigaro_particle);
        }
        if let Some(cigaro) = self.cigaro {
            host.frame_release(cigaro);
        }
        if let Some(xcigaro) = self.xcigaro {
            host.frame_release(xcigaro);
        }
        if let Some(cigaro_box) = self.cigaro_box {
            host.frame_release(cigaro_box);
        }
        if let Some(xcigaro_box) = self.xcigaro_box {
            host.frame_release(xcigaro_box);
        }

        let id = self.id;
        let name_cigaro = format!("_pumpa_cigaro{id}");
        self.cigaro = host.scene_find_frame(&name_cigaro, ENUMF_ALL);
        let name_cigaro_box = format!("_pumpa_cigaro_box{id}");
        self.cigaro_box = host.scene_find_frame(&name_cigaro_box, ENUMF_ALL);
        let name_xcigaro = format!("_pumpa_xcigaro{id}");
        self.xcigaro = host.scene_find_frame(&name_xcigaro, ENUMF_ALL);
        let name_xcigaro_box = format!("_pumpa_xcigaro_box{id}");
        self.xcigaro_box = host.scene_find_frame(&name_xcigaro_box, ENUMF_ALL);

        if let Some(cigaro) = self.cigaro {
            host.frame_set_on(cigaro, true);
        }
        if let Some(cigaro_box) = self.cigaro_box {
            host.frame_set_on(cigaro_box, true);
        }
        if let Some(xcigaro) = self.xcigaro {
            host.frame_set_on(xcigaro, true);
        }
        if let Some(xcigaro_box) = self.xcigaro_box {
            host.frame_set_on(xcigaro_box, true);
        }

        if let (Some(hadice), Some(parent)) = (self.hadice, self.hadice_parent) {
            host.frame_link_to(hadice, Some(parent), I3DLINK_UPDMATRIX);
            let wpos = host.frame_world_pos(hadice);
            host.set_frame_sector_pos(hadice, wpos);
        }
    }

    /// `C_pumper::AI` (`0x0047ea30`, RVA `0x7ea30`, `game/actors/C_pumper.cpp:466`).
    ///
    /// Runs the attendant state machine (idle/boredom/smoking timers, animation
    /// completion transitions, path walking, fuel pumping, dialogue waiting, and
    /// out-of-sight `> 200.0` m panic recovery), followed by animation selection and ticking.
    pub fn ai(&mut self, time: u32, host: &mut dyn PumperHost) {
        match self.state {
            PUMPER_STATE_IDLE | PUMPER_STATE_NUDA_WAIT | PUMPER_STATE_SMOKE_LOOP => {
                if self.wait_timer.tick(time) {
                    self.choose_next_action(host);
                }
            }
            PUMPER_STATE_TURN
            | PUMPER_STATE_UNKNOWN_3
            | PUMPER_STATE_NUDA_PLAY
            | PUMPER_STATE_SMOKE_PUFF
            | PUMPER_STATE_SMOKE_LIGHT
            | PUMPER_STATE_SMOKE_TOSS => {
                let (anim_time, anim_length) = host.anims_get_active_time();
                if anim_time.saturating_add(250) > anim_length {
                    self.choose_next_action(host);
                }
            }
            PUMPER_STATE_WALK => {
                self.ai_walk(time, host);
            }
            PUMPER_STATE_TALK_PREPARE | PUMPER_STATE_AT_PUMP => {
                self.choose_next_action(host);
            }
            PUMPER_STATE_PUMP => {
                if let Some(hadice) = self.hadice {
                    host.frame_tick(hadice, time);
                }
                let (anim_time, anim_length) = host.anims_get_active_time();
                if anim_time.saturating_add(250) > anim_length {
                    self.choose_next_action(host);
                }
                if self.pumping {
                    if let Some(car) = self.car {
                        let new_fuel =
                            host.car_get_tank_fuel(car) + (time as f32) * self.fuel_rate;
                        host.car_set_fuel(car, new_fuel);
                    }
                }
            }
            PUMPER_STATE_TALK
            | PUMPER_STATE_START
            | PUMPER_STATE_PLAYER_TALK
            | PUMPER_STATE_PLAYER_REPLY => {
                if !host.dabing_is_speaking(self.dabing_channel) {
                    self.choose_next_action(host);
                }
            }
            PUMPER_STATE_PANIC => {
                let Some(pumpa) = self.pumpa_pumpa else {
                    return;
                };
                if !host.frame_is_on(pumpa) {
                    return;
                }
                let Some(frm) = self.base.frame else {
                    return;
                };
                let delta = host.active_camera_world_pos() - host.frame_world_pos(frm);
                if !matches!(
                    delta.magnitude().partial_cmp(&PUMPER_PANIC_RECOVERY_DIST),
                    Some(std::cmp::Ordering::Greater)
                ) {
                    return;
                }
                let bvol = host.frame_hr_bound_volume(frm);
                self.state = PUMPER_STATE_IDLE;
                if let Some(breath_idx) = host.anim_index_for_id(ANIM_BREATH01A) {
                    self.next_anim = breath_idx;
                }
                if let Some(home_idx) = host.web_find_node_by_id(self.home_node_id) {
                    self.last_node = Some(home_idx);
                    if let Some(home_node) = host.web_node(home_idx) {
                        if let Some(conn) = home_node.conns.first() {
                            self.node = Some(usize::from(conn.node));
                        }
                    }
                }
                if let (Some(node_idx), Some(last_idx)) = (self.node, self.last_node) {
                    if let (Some(n), Some(ln)) = (host.web_node(node_idx), host.web_node(last_idx))
                    {
                        self.base.pos = ln.pos;
                        let d = (n.pos - ln.pos).normalized();
                        self.base.dir = d;
                    }
                }
                host.frame_set_on(frm, true);
                host.frame_set_pos(frm, self.base.pos);
                host.frame_set_dir(frm, self.base.dir, 0.0);
                host.frame_update(frm);

                let frame_mat = host.frame_matrix(frm);
                let (inv, _) = frame_mat.inverted();
                self.inv_matrix = inv;

                let half = (bvol.bbox.max - bvol.bbox.min) * 0.5;
                let coll0 = DynamicCollObject {
                    kind: DYNCOLL_SPHERE,
                    frame: Some(frm),
                    flags: DYNCOLLF_DOG_PUMPER | DYNCOLLF_UPPER,
                    bsphere: BSphere {
                        pos: bvol.bbox.min + half,
                        radius: bvol.bsphere.radius,
                    },
                    bbox: BBox::default(),
                    matrix: frame_mat,
                    inv_matrix: inv,
                    owner: Some(self.base.actor_id),
                };
                let coll1 = DynamicCollObject {
                    kind: DYNCOLL_OBB,
                    frame: Some(frm),
                    flags: DYNCOLLF_DOG_PUMPER | DYNCOLLF_LOWER,
                    bsphere: BSphere {
                        pos: self.base.pos,
                        radius: bvol.bsphere.radius,
                    },
                    bbox: bvol.bbox,
                    matrix: frame_mat,
                    inv_matrix: inv,
                    owner: Some(self.base.actor_id),
                };
                self.colls[0] = Some(host.dyn_insert(&coll0));
                self.colls[1] = Some(host.dyn_insert(&coll1));
                self.coll_objs[0] = Some(coll0);
                self.coll_objs[1] = Some(coll1);

                let next_ground = (host.rnd(100).max(0) + 100) as u32;
                self.ground_timer.reset(next_ground);
                self.init_sounds(host);
                self.ground(host);
                return;
            }
            _ => {}
        }

        self.set_anim(0.0, host);
        if host.anims_is_active() {
            host.anims_tick(time);
        }
        if let Some(frm) = self.base.frame {
            host.frame_tick(frm, time);
        }
    }

    /// `C_pumper::Update` (`0x0047f560`, RVA `0x7f560`, `game/actors/C_pumper.cpp:647`).
    ///
    /// Hides the hose and panics if `_pumpa_pumpa%i` is turned off; otherwise syncs
    /// the frame transform, periodically grounds the attendant, updates both dynamic
    /// collision spheres and inverse matrix, and expires timed breath/xcigaro particles.
    pub fn update(&mut self, time: u32, host: &mut dyn PumperHost) {
        if let Some(pumpa) = self.pumpa_pumpa {
            if !host.frame_is_on(pumpa) {
                if let Some(hadice) = self.hadice {
                    host.frame_set_on(hadice, false);
                }
                if self.state != PUMPER_STATE_PANIC {
                    self.pumper_panic(host);
                }
            }
        }
        if self.state == PUMPER_STATE_PANIC {
            return;
        }
        if let Some(frm) = self.base.frame {
            host.frame_set_pos(frm, self.base.pos);
            host.frame_set_dir(frm, self.base.dir, 0.0);
            host.frame_update(frm);
        }
        if self.ground_timer.tick(time) {
            let next_ground = (host.rnd(100).max(0) + 100) as u32;
            self.ground_timer.reset(next_ground);
            self.ground(host);
        }
        if let (Some(c0), Some(c1)) = (self.colls[0], self.colls[1]) {
            if let Some(frm) = self.base.frame {
                let bvol = host.frame_hr_bound_volume(frm);
                let frame_mat = host.frame_matrix(frm);
                let sphere_pos =
                    ((bvol.bbox.max + bvol.bbox.min) * 0.5).transform_by_matrix(&frame_mat);
                if let Some(obj0) = self.coll_objs[0].as_mut() {
                    obj0.bsphere.pos = sphere_pos;
                }
                if let Some(obj1) = self.coll_objs[1].as_mut() {
                    obj1.bsphere.pos = sphere_pos;
                }
                let (inv, _) = frame_mat.inverted();
                self.inv_matrix = inv;
                if self.base.act_state != ACTSTATE_NONE {
                    host.dyn_update(c0, sphere_pos);
                    host.dyn_update(c1, sphere_pos);
                }
            }
        }
        if self.breath_particle != -1 && self.particle_timer.tick(time) {
            host.destroy_particle(self.breath_particle);
            self.breath_particle = -1;
        }
        if self.xcigaro_particle != -1 && self.particle_timer.tick(time) {
            host.destroy_particle(self.xcigaro_particle);
            self.xcigaro_particle = -1;
        }
    }

    // ---- Behavioral helpers faithful to `C_pumper.cpp` ----

    pub fn is_pumping(&self) -> bool {
        matches!(
            self.state,
            PUMPER_STATE_WALK
                | PUMPER_STATE_TURN
                | PUMPER_STATE_UNKNOWN_3
                | PUMPER_STATE_TALK_PREPARE
                | PUMPER_STATE_PUMP
                | PUMPER_STATE_TALK
                | PUMPER_STATE_START
                | PUMPER_STATE_PLAYER_TALK
                | PUMPER_STATE_PLAYER_REPLY
                | PUMPER_STATE_AT_PUMP
        )
    }

    pub fn get_spec_anim_name(id: u32) -> Option<&'static str> {
        match id {
            PUMPER_ANIM_NUDA01 => Some("Nuda01.I3D"),
            PUMPER_ANIM_NUDA02 => Some("Nuda02.I3D"),
            PUMPER_ANIM_NUDA03 => Some("Nuda03.I3D"),
            PUMPER_ANIM_NUDA_STATIV => Some("NudaStativ.I3D"),
            PUMPER_ANIM_KURAK_ZAPALENI => Some("KurakZapaleni.I3D"),
            PUMPER_ANIM_KURAK_ZAHOZENI => Some("KurakZahozeni.I3D"),
            PUMPER_ANIM_KURAK_POTAHNUTI => Some("KurakPotahnuti.I3D"),
            PUMPER_ANIM_KURAK_LOOP => Some("KurakLoop.I3D"),
            PUMPER_ANIM_TURN1 => Some("turn1.I3D"),
            _ => None,
        }
    }

    pub fn set_anim(&mut self, start: f32, host: &mut dyn PumperHost) {
        if self.anim == self.next_anim {
            return;
        }
        let name = if self.next_anim < ANIM_INFO_END {
            host.anim_name_for_index(self.next_anim)
        } else {
            Self::get_spec_anim_name(self.next_anim)
        };
        if let Some(name) = name {
            host.anims_set_anim(PumperAnimRequest {
                name,
                once: self.anim_once,
                start,
                use_track: self.anim_use_track,
            });
        }
        self.anim = self.next_anim;
    }

    pub fn ground(&mut self, host: &mut dyn PumperHost) {
        let mut exclude = Vec::with_capacity(2);
        if let Some(c0) = self.colls[0] {
            exclude.push(c0);
        }
        if let Some(c1) = self.colls[1] {
            exclude.push(c1);
        }
        let origin = self.base.pos + Vec3::new(0.0, 1.0, 0.0);
        let dir = Vec3::new(0.0, -2.5, 0.0);
        let mask = COLF_ALL & !(DYNCOLLF_TRACK | DYNCOLLF_LOWER);
        if let Some(hit) = host.test_ground_line(&exclude, origin, dir, mask) {
            self.base.pos = hit;
        }
    }

    pub fn ai_turn(&mut self, time: u32, target: Vec3, host: &mut dyn PumperHost) -> bool {
        let mut to_target = target - self.base.pos;
        to_target.y = 0.0;
        let mut facing = true;
        let mut cur = self.base.dir;
        cur.y = 0.0;
        let angle = angle_to_2(Vec2::new(to_target.x, to_target.z), Vec2::new(cur.x, cur.z));
        if angle > FRAC_PI_4 {
            if let Some(idx) = host.anim_index_for_id(ANIM_LEFT1) {
                self.next_anim = idx;
            }
            self.anim_once = false;
            self.anim_use_track = false;
            facing = false;
        }
        if angle < -FRAC_PI_4 {
            if let Some(idx) = host.anim_index_for_id(ANIM_RIGHT1) {
                self.next_anim = idx;
            }
            self.anim_once = false;
            self.anim_use_track = false;
            facing = false;
        }
        let sign = if angle > 0.0 { -1.0 } else { 1.0 };
        let step = sign * (time as f32 * 0.001);
        if step.abs() > angle.abs() {
            self.base.dir = to_target;
        } else {
            rotate_dir(&mut cur, step);
            self.base.dir = cur;
        }
        facing
    }

    pub fn ai_walk(&mut self, time: u32, host: &mut dyn PumperHost) {
        let Some(node_idx) = self.node else {
            return;
        };
        let Some(node_pos) = host.web_node(node_idx).map(|n| n.pos) else {
            return;
        };
        let target = Vec3::new(node_pos.x, 0.0, node_pos.z);
        let from = Vec3::new(self.base.pos.x, 0.0, self.base.pos.z);
        if self.ai_turn(time, target, host) {
            if let Some(idx) = host.anim_index_for_id(ANIM_WALK1) {
                self.next_anim = idx;
            }
            self.anim_once = false;
            self.anim_use_track = false;
            let mut to_node = target - from;
            let step = (time as f32 * 0.001) * self.walk_speed;
            if step >= to_node.magnitude() {
                self.base.pos.x = target.x;
                self.base.pos.z = target.z;
                self.choose_next_action(host);
                return;
            }
            to_node.normalize();
            to_node *= step;
            self.base.pos += to_node;
        }
    }

    pub fn next_node(&mut self, host: &dyn PumperHost) {
        let Some(cur_idx) = self.node else {
            return;
        };
        let Some(cur_node) = host.web_node(cur_idx) else {
            return;
        };
        let mut chosen: Option<usize> = None;
        for conn in cur_node.conns.iter().rev() {
            let candidate = usize::from(conn.node);
            if Some(candidate) != self.last_node {
                if let Some(n) = host.web_node(candidate) {
                    if (n.flags & WEBF_WALK_AREA) != 0 {
                        chosen = Some(candidate);
                        break;
                    }
                }
            }
        }
        self.last_node = self.node;
        self.node = chosen;
    }

    pub fn choose_next_action(&mut self, host: &mut dyn PumperHost) {
        match self.state {
            PUMPER_STATE_IDLE => {
                if host.rnd(2) != 0 {
                    self.state = PUMPER_STATE_NUDA_WAIT;
                    self.anim_once = false;
                    self.anim_use_track = false;
                    self.repeats = (host.rnd(3).max(0) + 1) as u8;
                    let wait = (host.rnd(3000).max(0) + 1000) as u32;
                    self.wait_timer.reset(wait);
                    self.next_anim = PUMPER_ANIM_NUDA_STATIV;
                } else {
                    self.state = PUMPER_STATE_SMOKE_LIGHT;
                    self.anim_once = false;
                    self.anim_use_track = false;
                    self.repeats = (host.rnd(3).max(0) + 3) as u8;
                    let wait = host.rnd(400).max(0) as u32;
                    self.wait_timer.reset(wait);
                    self.next_anim = PUMPER_ANIM_KURAK_ZAPALENI;
                }
            }
            PUMPER_STATE_NUDA_WAIT => {
                if self.repeats == 0 {
                    self.state = PUMPER_STATE_IDLE;
                    self.anim_once = false;
                    self.anim_use_track = false;
                    let wait = (host.rnd(3000).max(0) + 1000) as u32;
                    self.wait_timer.reset(wait);
                    if let Some(idx) = host.anim_index_for_id(ANIM_BREATH01A) {
                        self.next_anim = idx;
                    }
                } else {
                    self.repeats -= 1;
                    self.state = PUMPER_STATE_NUDA_PLAY;
                    self.anim_once = true;
                    match host.rnd(3) {
                        0 => {
                            self.anim_use_track = true;
                            self.next_anim = PUMPER_ANIM_NUDA01;
                        }
                        1 => {
                            self.anim_use_track = true;
                            self.next_anim = PUMPER_ANIM_NUDA02;
                        }
                        2 => {
                            self.anim_use_track = false;
                            self.next_anim = PUMPER_ANIM_NUDA03;
                        }
                        _ => {}
                    }
                }
            }
            PUMPER_STATE_SMOKE_LOOP => {
                self.anim_use_track = false;
                if self.repeats == 0 {
                    self.state = PUMPER_STATE_SMOKE_TOSS;
                    self.anim_once = false;
                    self.next_anim = PUMPER_ANIM_KURAK_ZAHOZENI;
                } else {
                    self.repeats -= 1;
                    self.state = PUMPER_STATE_SMOKE_PUFF;
                    self.anim_once = true;
                    self.next_anim = PUMPER_ANIM_KURAK_POTAHNUTI;
                }
            }
            PUMPER_STATE_NUDA_PLAY => {
                self.state = PUMPER_STATE_NUDA_WAIT;
                self.anim_once = false;
                self.anim_use_track = false;
                let wait = (host.rnd(3000).max(0) + 1000) as u32;
                self.wait_timer.reset(wait);
                self.next_anim = PUMPER_ANIM_NUDA_STATIV;
            }
            PUMPER_STATE_SMOKE_PUFF | PUMPER_STATE_SMOKE_LIGHT => {
                self.state = PUMPER_STATE_SMOKE_LOOP;
                self.anim_once = false;
                self.anim_use_track = false;
                self.wait_timer.reset(7500);
                self.next_anim = PUMPER_ANIM_KURAK_LOOP;
            }
            PUMPER_STATE_SMOKE_TOSS => {
                self.state = PUMPER_STATE_IDLE;
                self.anim_once = false;
                self.anim_use_track = false;
                let wait = (host.rnd(3000).max(0) + 1000) as u32;
                self.wait_timer.reset(wait);
                if let Some(idx) = host.anim_index_for_id(ANIM_BREATH01A) {
                    self.next_anim = idx;
                }
            }
            PUMPER_STATE_WALK => {
                let cur_id = self
                    .node
                    .and_then(|idx| host.web_node(idx))
                    .map(|n| i32::from(n.id));
                if cur_id == Some(self.pump_node_id) {
                    self.state = PUMPER_STATE_AT_PUMP;
                    self.anim_once = false;
                    self.anim_use_track = false;
                    if let Some(idx) = host.anim_index_for_id(ANIM_BREATH01A) {
                        self.next_anim = idx;
                    }
                } else if cur_id == Some(self.home_node_id) {
                    self.state = PUMPER_STATE_IDLE;
                    self.anim_once = false;
                    self.anim_use_track = false;
                    if let Some(idx) = host.anim_index_for_id(ANIM_BREATH01A) {
                        self.next_anim = idx;
                    }
                    host.camera_pop_mode(false);
                    std::mem::swap(&mut self.last_node, &mut self.node);
                    if let (Some(n_idx), Some(l_idx)) = (self.node, self.last_node) {
                        if let (Some(n), Some(ln)) = (host.web_node(n_idx), host.web_node(l_idx)) {
                            self.base.dir = n.pos - ln.pos;
                        }
                    }
                    if let Some(car) = self.car.take() {
                        host.car_finish_service(car);
                    }
                    self.ground(host);
                } else {
                    self.next_node(host);
                }
            }
            PUMPER_STATE_AT_PUMP => {
                self.state = PUMPER_STATE_PUMP;
                if let Some(idx) = host.anim_index_for_id(ANIM_PUMPAR) {
                    self.next_anim = idx;
                }
                self.anim_once = true;
                self.anim_use_track = false;
                if let Some(car) = self.car {
                    if self.pump_time > 0 {
                        let missing = host.car_get_tank_size(car) - host.car_get_tank_fuel(car);
                        self.fuel_rate = missing / (self.pump_time as f32);
                    }
                }
                if let Some(hadice) = self.hadice {
                    host.frame_set_anim_time(hadice, 0, 0);
                    host.frame_tick(hadice, 0);
                }
            }
            PUMPER_STATE_PUMP => {
                self.state = PUMPER_STATE_TURN;
                self.anim_once = false;
                self.anim_use_track = true;
                self.next_anim = PUMPER_ANIM_TURN1;
            }
            PUMPER_STATE_TALK_PREPARE => {
                self.state = PUMPER_STATE_TALK;
                if let Some(idx) = host.anim_index_for_id(ANIM_BREATH01A) {
                    self.next_anim = idx;
                }
                self.anim_once = false;
                self.anim_use_track = false;
                self.dabing_channel = host.dabing_get_free_channel();
                host.dabing_set_model(self.dabing_channel, self.base.frame);
                host.dabing_speak(self.dabing_channel, self.dabing_id, false, 0);
            }
            PUMPER_STATE_START => {
                self.state = PUMPER_STATE_PLAYER_TALK;
                self.dabing_channel = host.dabing_get_free_channel();
                let player_frm = host.player_frame();
                host.dabing_set_model(self.dabing_channel, player_frm);
                host.dabing_speak(self.dabing_channel, PUMPER_SPEECH_PLAYER_START, false, 0);
            }
            PUMPER_STATE_PLAYER_TALK => {
                self.state = PUMPER_STATE_WALK;
            }
            PUMPER_STATE_TALK => {
                self.state = PUMPER_STATE_PLAYER_REPLY;
                self.dabing_channel = host.dabing_get_free_channel();
                let player_frm = host.player_frame();
                host.dabing_set_model(self.dabing_channel, player_frm);
                host.dabing_speak(self.dabing_channel, PUMPER_SPEECH_PLAYER_END, false, 0);
            }
            PUMPER_STATE_PLAYER_REPLY => {
                std::mem::swap(&mut self.last_node, &mut self.node);
                self.state = PUMPER_STATE_WALK;
                self.anim_once = false;
                self.anim_use_track = false;
            }
            PUMPER_STATE_TURN => {
                self.state = PUMPER_STATE_TALK_PREPARE;
                if let Some(idx) = host.anim_index_for_id(ANIM_BREATH01A) {
                    self.next_anim = idx;
                }
                self.anim_once = false;
                self.anim_use_track = false;
            }
            _ => {}
        }
    }

    pub fn start_pump_fuel(&mut self, host: &mut dyn PumperHost) {
        self.pumping = true;
        if let Some(snd) = self.sounds[PUMPER_SOUND_FUEL] {
            host.sound_set_loop(snd, true);
            host.sound_set_on(snd, true);
        }
    }

    pub fn end_pump_fuel(&mut self, host: &mut dyn PumperHost) {
        self.pumping = false;
        if let Some(car) = self.car {
            let full = host.car_get_tank_size(car);
            host.car_set_fuel(car, full);
            let score = host.game_get_score();
            host.game_set_score(score.wrapping_sub(PUMPER_FUEL_PRICE));
        }
        self.play_sound(PUMPER_SOUND_FUEL, false, host);
    }

    pub fn play_sound(&self, slot: usize, on: bool, host: &mut dyn PumperHost) {
        if let Some(Some(snd)) = self.sounds.get(slot) {
            host.sound_set_on(*snd, on);
        }
    }

    pub fn init_sounds(&mut self, host: &mut dyn PumperHost) {
        for slot in 0..PUMPER_NUM_SOUNDS {
            self.init_sound(slot, host);
        }
    }

    pub fn init_sound(&mut self, slot: usize, host: &mut dyn PumperHost) {
        if slot >= PUMPER_NUM_SOUNDS || self.sounds[slot].is_some() {
            return;
        }
        if let Some(cached) = host.frm_act_buff_get_sound(self.base.actor_id, slot) {
            self.sounds[slot] = Some(cached);
            return;
        }
        let Some(snd) = host.create_sound_frame() else {
            return;
        };
        if !host.sound_table_construct(snd, self.sound_ids[slot] as u32) {
            host.sound_release(snd);
            return;
        }
        host.sound_set_on(snd, false);
        host.sound_set_loop(snd, false);
        host.sound_link_to(snd, self.base.frame, 0);
        self.sounds[slot] = Some(snd);
    }

    pub fn release_sounds(&mut self, host: &mut dyn PumperHost) {
        for (slot, sound) in self.sounds.iter_mut().enumerate() {
            if let Some(snd) = sound.take() {
                host.frm_act_buff_store_sound(self.base.actor_id, slot, snd);
            }
        }
    }

    pub fn release_colls(&mut self, host: &mut dyn PumperHost) {
        for (cid_slot, obj_slot) in self.colls.iter_mut().zip(self.coll_objs.iter_mut()) {
            if let Some(cid) = cid_slot.take() {
                host.dyn_erase(cid);
            }
            *obj_slot = None;
        }
    }

    pub fn pumper_panic(&mut self, host: &mut dyn PumperHost) -> Option<FrameId> {
        if self.is_pumping() {
            return None;
        }
        self.state = PUMPER_STATE_PANIC;
        if let Some(cigaro) = self.cigaro {
            host.frame_set_on(cigaro, false);
        }
        if let Some(cigaro_box) = self.cigaro_box {
            host.frame_set_on(cigaro_box, false);
        }
        if let Some(xcigaro) = self.xcigaro {
            host.frame_set_on(xcigaro, false);
        }
        if let Some(xcigaro_box) = self.xcigaro_box {
            host.frame_set_on(xcigaro_box, false);
        }
        if self.cigaro_particle != -1 {
            host.destroy_particle(self.cigaro_particle);
        }
        if self.breath_particle != -1 {
            host.destroy_particle(self.breath_particle);
        }
        if self.xcigaro_particle != -1 {
            host.destroy_particle(self.xcigaro_particle);
        }
        let spawned = self
            .base
            .frame
            .and_then(|frm| host.spawn_panic_pedestrian(frm));
        if let Some(frm) = self.base.frame {
            host.frame_set_on(frm, false);
        }
        self.release_colls(host);
        self.release_sounds(host);
        spawned
    }
}

/// `pumper_notify_callback` (`0x004809c0`, RVA `0x809c0`, `game/actors/C_pumper.cpp:1026`).
///
/// Dispatches animation note events (`PUMPER_NOTE_*`) on the attendant's `"notify"`
/// child frame: starts/stops fuel pumping, triggers foley and step sounds, toggles
/// cigarette and cigarette-box models, and spawns/destroys smoke and breath particles.
pub fn pumper_notify_callback(
    frm: Option<FrameId>,
    _message: u32,
    param1: u32,
    _param2: u32,
    pumper: Option<&mut PumperCore>,
    host: &mut dyn PumperHost,
) -> u32 {
    let Some(frm) = frm else {
        return 0;
    };
    let Some(parent) = host.frame_parent(frm) else {
        return 0;
    };
    let Some(parent_actor) = host.frame_actor(parent) else {
        return 0;
    };
    let Some(pumper) = pumper else {
        return 0;
    };
    if pumper.base.actor_id != parent_actor || pumper.base.actor_type != ACTOR_PUMPER {
        return 0;
    }

    match param1 {
        PUMPER_NOTE_START_FUEL => pumper.start_pump_fuel(host),
        PUMPER_NOTE_END_FUEL => pumper.end_pump_fuel(host),
        PUMPER_NOTE_SOUND_2 => pumper.play_sound(2, true, host),
        PUMPER_NOTE_SOUND_4 => pumper.play_sound(4, true, host),
        PUMPER_NOTE_SOUND_1 => pumper.play_sound(1, true, host),
        PUMPER_NOTE_SOUND_5 => pumper.play_sound(5, true, host),
        PUMPER_NOTE_STEP_R | PUMPER_NOTE_STEP_L => pumper.play_sound(0, true, host),
        PUMPER_NOTE_CIGARO_BOX_ON => {
            if let Some(cigaro_box) = pumper.cigaro_box {
                host.frame_set_on(cigaro_box, true);
            }
        }
        PUMPER_NOTE_CIGARO_ON => {
            if let Some(cigaro) = pumper.cigaro {
                host.frame_set_on(cigaro, true);
            }
        }
        PUMPER_NOTE_SMOKE => {
            if let Some(cigaro) = pumper.cigaro {
                pumper.cigaro_particle = host.create_particle(ParticleSpawnRequest {
                    effect_id: PUMPER_PARTICLE_CIGARO,
                    pos: Vec3::new(0.0, 0.0, -0.1),
                    dir: Vec3::new(0.0, 1.0, 0.0),
                    flags: 0,
                    parent: Some(cigaro),
                });
            }
            if let Some(xcigaro) = pumper.xcigaro {
                pumper.xcigaro_particle = host.create_particle(ParticleSpawnRequest {
                    effect_id: PUMPER_PARTICLE_XCIGARO,
                    pos: Vec3::new(0.0, 0.0, -0.1),
                    dir: Vec3::new(0.0, 1.0, 0.0),
                    flags: 0,
                    parent: Some(xcigaro),
                });
            }
            pumper.particle_timer.reset(1000);
        }
        PUMPER_NOTE_CIGARO_BOX_OFF => {
            if let Some(cigaro_box) = pumper.cigaro_box {
                host.frame_set_on(cigaro_box, false);
            }
        }
        PUMPER_NOTE_CIGARO_OFF => {
            if let Some(cigaro) = pumper.cigaro {
                host.frame_set_on(cigaro, false);
                if pumper.cigaro_particle != -1 {
                    host.destroy_particle(pumper.cigaro_particle);
                }
            }
        }
        PUMPER_NOTE_BREATH => {
            let neck = pumper
                .base
                .frame
                .and_then(|f| host.find_child_frame(f, "neck", ENUMF_ALL));
            pumper.breath_particle = host.create_particle(ParticleSpawnRequest {
                effect_id: PUMPER_PARTICLE_BREATH,
                pos: Vec3::ZERO,
                dir: Vec3::new(0.0, 0.0, 1.0),
                flags: 0,
                parent: neck,
            });
            pumper.particle_timer.reset(6500);
        }
        PUMPER_NOTE_CIGARO_BOX_TO_X => {
            if let Some(cigaro_box) = pumper.cigaro_box {
                host.frame_set_on(cigaro_box, false);
            }
            if let Some(xcigaro_box) = pumper.xcigaro_box {
                host.frame_set_on(xcigaro_box, true);
            }
        }
        PUMPER_NOTE_X_TO_CIGARO_BOX => {
            if let Some(xcigaro_box) = pumper.xcigaro_box {
                host.frame_set_on(xcigaro_box, false);
            }
            if let Some(cigaro_box) = pumper.cigaro_box {
                host.frame_set_on(cigaro_box, true);
            }
        }
        PUMPER_NOTE_CIGARO_TO_X => {
            if let Some(cigaro) = pumper.cigaro {
                host.frame_set_on(cigaro, false);
            }
            if let Some(xcigaro) = pumper.xcigaro {
                host.frame_set_on(xcigaro, true);
            }
        }
        PUMPER_NOTE_X_TO_CIGARO => {
            if let Some(xcigaro) = pumper.xcigaro {
                host.frame_set_on(xcigaro, false);
            }
            if let Some(cigaro) = pumper.cigaro {
                host.frame_set_on(cigaro, true);
            }
        }
        _ => {}
    }

    0
}

// ============================================================================
// PART 6: `C_ff_manager` Force-Feedback Effect Updates (`C_ff_manager.cpp`: 4 functions)
// ============================================================================

/// DirectInput condition force parameters (`S_condition`, `IJoy/ijoy.h:168`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FfCondition {
    pub offset: f32,
    pub pos_coeff: f32,
    pub neg_coeff: f32,
    pub pos_sat: f32,
    pub neg_sat: f32,
    pub dead_band: f32,
}

/// Force-feedback envelope (`C_ff_manager::S_envelope`, `C_ff_manager.h:19`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FfEnvelope {
    pub attack_level: f32,
    pub attack_time: u32,
    pub fade_level: f32,
    pub fade_time: u32,
}

/// Base effect metadata (`C_ff_manager::S_effect`, `C_ff_manager.h:33`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FfEffectBase {
    pub envelope: FfEnvelope,
    pub effect_type: i32,
    pub direction: f32,
    pub gain: f32,
    pub duration: u32,
    pub priority: u32,
    pub human: bool,
    pub waiting: bool,
    pub id: i32,
}

/// Device backend interface corresponding to `C_FF_effect` (`IJoy/ijoy.h:247`).
pub trait FfEffectBackend {
    fn set_constant_force(&mut self, magnitude: f32, update: bool) -> bool;
    fn set_ramp_force(&mut self, start: f32, end: f32, update: bool) -> bool;
    fn set_periodic(
        &mut self,
        magnitude: f32,
        offset: f32,
        invert: f32,
        period: u32,
        update: bool,
    ) -> bool;
    fn set_condition(
        &mut self,
        condition_0: Option<&FfCondition>,
        condition_1: Option<&FfCondition>,
        update: bool,
    ) -> bool;
}

/// Constant-force effect (`C_ff_manager::S_constant_effect`, `C_ff_manager.h:67`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FfConstantEffect {
    pub base: FfEffectBase,
    pub magnitude: f32,
}

impl FfConstantEffect {
    pub fn new(
        direction: f32,
        duration: u32,
        gain: f32,
        priority: u16,
        human: bool,
    ) -> Self {
        Self {
            base: FfEffectBase {
                effect_type: FF_CONSTANT_FORCE,
                direction,
                gain,
                duration,
                priority: u32::from(priority),
                human,
                ..Default::default()
            },
            magnitude: 0.0,
        }
    }

    /// `C_ff_manager::S_constant_effect::Update` (`0x00444530`, RVA `0x44530`, `C_ff_manager.cpp:62`).
    pub fn update(&self, effect: Option<&mut dyn FfEffectBackend>) {
        if let Some(eff) = effect {
            eff.set_constant_force(self.magnitude, true);
        }
    }
}

/// Ramp-force effect (`C_ff_manager::S_ramp_effect`, `C_ff_manager.h:81`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FfRampEffect {
    pub base: FfEffectBase,
    pub start: f32,
    pub end: f32,
}

impl FfRampEffect {
    pub fn new(
        direction: f32,
        duration: u32,
        gain: f32,
        priority: u16,
        human: bool,
    ) -> Self {
        Self {
            base: FfEffectBase {
                effect_type: FF_RAMP_FORCE,
                direction,
                gain,
                duration,
                priority: u32::from(priority),
                human,
                ..Default::default()
            },
            start: 0.0,
            end: 0.0,
        }
    }

    /// `C_ff_manager::S_ramp_effect::Update` (`0x00444550`, RVA `0x44550`, `C_ff_manager.cpp:69`).
    pub fn update(&self, effect: Option<&mut dyn FfEffectBackend>) {
        if let Some(eff) = effect {
            eff.set_ramp_force(self.start, self.end, true);
        }
    }
}

/// Periodic-force effect (`C_ff_manager::S_periodic_effect`, `C_ff_manager.h:97`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FfPeriodicEffect {
    pub base: FfEffectBase,
    pub magnitude: f32,
    pub offset: f32,
    pub invert: f32,
    pub period: u32,
}

impl FfPeriodicEffect {
    pub fn new(
        effect_type: i32,
        direction: f32,
        duration: u32,
        gain: f32,
        priority: u16,
        human: bool,
    ) -> Self {
        let valid_type = if matches!(
            effect_type,
            FF_SQUARE | FF_SINE | FF_TRIANGLE | FF_SAWTOOTH_UP | FF_SAWTOOTH_DOWN
        ) {
            effect_type
        } else {
            FF_NONE
        };
        Self {
            base: FfEffectBase {
                effect_type: valid_type,
                direction,
                gain,
                duration,
                priority: u32::from(priority),
                human,
                ..Default::default()
            },
            magnitude: 0.0,
            offset: 0.0,
            invert: 0.0,
            period: 0,
        }
    }

    /// `C_ff_manager::S_periodic_effect::Update` (`0x004445e0`, RVA `0x445e0`, `C_ff_manager.cpp:90`).
    pub fn update(&self, effect: Option<&mut dyn FfEffectBackend>) {
        if let Some(eff) = effect {
            eff.set_periodic(self.magnitude, self.offset, self.invert, self.period, true);
        }
    }
}

/// Condition-force effect (`C_ff_manager::S_condition_effect`, `C_ff_manager.h:111`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FfConditionEffect {
    pub base: FfEffectBase,
    pub condition_0: Option<FfCondition>,
    pub condition_1: Option<FfCondition>,
}

impl FfConditionEffect {
    pub fn new(
        effect_type: i32,
        direction: f32,
        duration: u32,
        gain: f32,
        priority: u16,
        human: bool,
    ) -> Self {
        Self {
            base: FfEffectBase {
                effect_type,
                direction,
                gain,
                duration,
                priority: u32::from(priority),
                human,
                ..Default::default()
            },
            condition_0: None,
            condition_1: None,
        }
    }

    /// `C_ff_manager::S_condition_effect::Update` (`0x00444610`, RVA `0x44610`, `C_ff_manager.cpp:97`).
    pub fn update(&self, effect: Option<&mut dyn FfEffectBackend>) {
        if let Some(eff) = effect {
            eff.set_condition(self.condition_0.as_ref(), self.condition_1.as_ref(), true);
        }
    }
}

// ============================================================================
// Unit Tests (covering all 20 VC6-matched functions)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Debug, Clone)]
    struct MockFrame {
        frame_type: u32,
        on: bool,
        parent: Option<FrameId>,
        pos: Vec3,
        rot: Quat,
        dir: Vec3,
        world_pos: Vec3,
        world_rot: Quat,
        world_dir: Vec3,
        world_scale: Vec3,
        matrix: Mat4,
        bvol: BVolume,
        property: String,
        actor: Option<ActorId>,
        children: HashMap<String, FrameId>,
        updated: u32,
        ticked: Vec<u32>,
        released: bool,
        stopped_anim_channels: Vec<u32>,
        anim_times: Vec<(u32, i32)>,
        cleared_callbacks: Vec<u32>,
        last_link_flags: u32,
    }

    impl Default for MockFrame {
        fn default() -> Self {
            Self {
                frame_type: FRAME_MODEL,
                on: true,
                parent: None,
                pos: Vec3::ZERO,
                rot: Quat::IDENTITY,
                dir: Vec3::new(0.0, 0.0, 1.0),
                world_pos: Vec3::ZERO,
                world_rot: Quat::IDENTITY,
                world_dir: Vec3::new(0.0, 0.0, 1.0),
                world_scale: Vec3::new(1.0, 1.0, 1.0),
                matrix: Mat4::IDENTITY,
                bvol: BVolume::default(),
                property: String::new(),
                actor: None,
                children: HashMap::new(),
                updated: 0,
                ticked: Vec::new(),
                released: false,
                stopped_anim_channels: Vec::new(),
                anim_times: Vec::new(),
                cleared_callbacks: Vec::new(),
                last_link_flags: 0,
            }
        }
    }

    #[derive(Debug, Default)]
    struct MockSound {
        on: bool,
        looping: bool,
        playing: bool,
        curr_time: u32,
        pos: Vec3,
        parent: Option<FrameId>,
        constructed_id: Option<u32>,
        released: bool,
        updated: u32,
    }

    #[derive(Default)]
    struct TestWorld {
        frames: HashMap<FrameId, MockFrame>,
        scene_named_frames: HashMap<String, FrameId>,
        sounds: HashMap<SoundId, MockSound>,
        next_actor_num: i32,
        next_sound_id: u32,
        next_coll_id: u32,
        next_particle_id: i32,
        primary_sector: Option<FrameId>,
        act_state_changed: bool,
        sector_pos_calls: Vec<(FrameId, Vec3)>,
        sector_calls: Vec<FrameId>,
        debustized: Vec<FrameId>,
        no_shadowed: Vec<FrameId>,
        colls: HashMap<CollId, DynamicCollObject>,
        erased_colls: Vec<CollId>,
        updated_colls: Vec<(CollId, Vec3)>,
        ground_hit: Option<Vec3>,
        ground_queries: Vec<(Vec<CollId>, Vec3, Vec3, u32)>,
        items: HashMap<i32, ShotItemDef>,
        night_mission: bool,
        shoot_lights: Vec<(Vec3, f32, u32, u32)>,
        shoots: Vec<ShootRequest>,
        created_particles: Vec<ParticleSpawnRequest>,
        destroyed_particles: Vec<i32>,
        // Pumper-specific mock state
        camera_world_pos: Vec3,
        anim_ids: HashMap<u32, u32>,
        anim_names: HashMap<u32, &'static str>,
        set_anims: Vec<PumperAnimRequest>,
        anims_active: bool,
        anims_ticked: Vec<u32>,
        active_anim_time: (u32, u32),
        web_nodes: Vec<WebNode>,
        speaking_channels: HashMap<i32, bool>,
        next_channel: i32,
        spoken: Vec<(i32, i32)>,
        player_frame: Option<FrameId>,
        car_fuel: HashMap<CarId, (f32, f32)>,
        finished_cars: Vec<CarId>,
        camera_popped: u32,
        score: i32,
        stored_sounds: Vec<(ActorId, usize, SoundId)>,
        panic_spawn_frame: Option<FrameId>,
        panic_spawns: Vec<FrameId>,
        rnd_queue: Vec<i32>,
        sound_construct_ok: bool,
        // Cutscene-specific mock state
        cutscene_anims: HashMap<u32, (AnimSetId, u32)>,
        anim_options_set: Vec<(AnimSetId, u32)>,
        model_anims_set: Vec<(FrameId, AnimSetId, u32, f32, u32)>,
        model_anim_times_set: Vec<(FrameId, u32, i32)>,
        model_ticks: Vec<(FrameId, i32)>,
        camera_placed: Option<(Vec3, Quat)>,
    }

    impl TestWorld {
        fn new() -> Self {
            Self {
                next_sound_id: 100,
                next_coll_id: 1,
                next_particle_id: 50,
                next_channel: 1,
                sound_construct_ok: true,
                ..Default::default()
            }
        }

        fn add_frame(&mut self, id: FrameId, frame: MockFrame) {
            self.frames.insert(id, frame);
        }
    }

    impl ActorFrameHost for TestWorld {
        fn frame_actor(&self, frm: FrameId) -> Option<ActorId> {
            self.frames.get(&frm).and_then(|f| f.actor)
        }
        fn set_frame_actor(&mut self, frm: FrameId, actor: Option<ActorId>) {
            if let Some(f) = self.frames.get_mut(&frm) {
                f.actor = actor;
            }
        }
        fn clear_frame_user_data(&mut self, frm: FrameId) {
            if let Some(f) = self.frames.get_mut(&frm) {
                f.actor = None;
            }
        }
        fn next_actor_number(&mut self) -> i32 {
            self.next_actor_num += 1;
            self.next_actor_num
        }
        fn find_child_frame(&self, parent: FrameId, name: &str, _flags: u32) -> Option<FrameId> {
            self.frames
                .get(&parent)
                .and_then(|f| f.children.get(name).copied())
        }
        fn frame_type(&self, frm: FrameId) -> u32 {
            self.frames.get(&frm).map(|f| f.frame_type).unwrap_or(0)
        }
        fn frame_is_on(&self, frm: FrameId) -> bool {
            self.frames.get(&frm).map(|f| f.on).unwrap_or(false)
        }
        fn frame_set_on(&mut self, frm: FrameId, on: bool) {
            if let Some(f) = self.frames.get_mut(&frm) {
                f.on = on;
            }
        }
        fn frame_parent(&self, frm: FrameId) -> Option<FrameId> {
            self.frames.get(&frm).and_then(|f| f.parent)
        }
        fn frame_link_to(&mut self, frm: FrameId, parent: Option<FrameId>, flags: u32) {
            if let Some(f) = self.frames.get_mut(&frm) {
                f.parent = parent;
                f.last_link_flags = flags;
            }
        }
        fn frame_pos(&self, frm: FrameId) -> Vec3 {
            self.frames.get(&frm).map(|f| f.pos).unwrap_or(Vec3::ZERO)
        }
        fn frame_set_pos(&mut self, frm: FrameId, pos: Vec3) {
            if let Some(f) = self.frames.get_mut(&frm) {
                f.pos = pos;
            }
        }
        fn frame_rot(&self, frm: FrameId) -> Quat {
            self.frames
                .get(&frm)
                .map(|f| f.rot)
                .unwrap_or(Quat::IDENTITY)
        }
        fn frame_set_rot(&mut self, frm: FrameId, rot: Quat) {
            if let Some(f) = self.frames.get_mut(&frm) {
                f.rot = rot;
            }
        }
        fn frame_dir(&self, frm: FrameId) -> Vec3 {
            self.frames
                .get(&frm)
                .map(|f| f.dir)
                .unwrap_or(Vec3::new(0.0, 0.0, 1.0))
        }
        fn frame_world_pos(&self, frm: FrameId) -> Vec3 {
            self.frames
                .get(&frm)
                .map(|f| f.world_pos)
                .unwrap_or(Vec3::ZERO)
        }
        fn frame_update(&mut self, frm: FrameId) {
            if let Some(f) = self.frames.get_mut(&frm) {
                f.updated += 1;
            }
        }
        fn primary_sector(&self) -> Option<FrameId> {
            self.primary_sector
        }
        fn set_frame_sector_pos(&mut self, frm: FrameId, pos: Vec3) {
            self.sector_pos_calls.push((frm, pos));
        }
        fn debustize_frame(&mut self, frm: FrameId) {
            self.debustized.push(frm);
        }
        fn no_shadow_frame(&mut self, frm: FrameId) {
            self.no_shadowed.push(frm);
        }
        fn mark_act_state_changed(&mut self) {
            self.act_state_changed = true;
        }
    }

    impl ActorCutsceneHost for TestWorld {
        fn frame_type(&self, frm: FrameId) -> u32 {
            ActorFrameHost::frame_type(self, frm)
        }
        fn frame_parent(&self, frm: FrameId) -> Option<FrameId> {
            ActorFrameHost::frame_parent(self, frm)
        }
        fn frame_set_pos(&mut self, frm: FrameId, pos: Vec3) {
            ActorFrameHost::frame_set_pos(self, frm, pos);
        }
        fn frame_set_rot(&mut self, frm: FrameId, rot: Quat) {
            ActorFrameHost::frame_set_rot(self, frm, rot);
        }
        fn frame_world_pos(&self, frm: FrameId) -> Vec3 {
            ActorFrameHost::frame_world_pos(self, frm)
        }
        fn frame_world_rot(&self, frm: FrameId) -> Quat {
            self.frames
                .get(&frm)
                .map(|f| f.world_rot)
                .unwrap_or(Quat::IDENTITY)
        }
        fn frame_update(&mut self, frm: FrameId) {
            ActorFrameHost::frame_update(self, frm);
        }
        fn scene_set_frame_sector(&mut self, frm: FrameId) {
            self.sector_calls.push(frm);
        }
        fn cutscene_get_anim(&self, idx: u32) -> Option<(AnimSetId, u32)> {
            self.cutscene_anims.get(&idx).copied()
        }
        fn anim_set_options(&mut self, anim: AnimSetId, options: u32) {
            self.anim_options_set.push((anim, options));
        }
        fn model_set_animation(
            &mut self,
            frm: FrameId,
            anim: AnimSetId,
            channel: u32,
            blend: f32,
            options: u32,
        ) {
            self.model_anims_set
                .push((frm, anim, channel, blend, options));
        }
        fn model_set_anim_time(&mut self, frm: FrameId, channel: u32, time: i32) {
            self.model_anim_times_set.push((frm, channel, time));
        }
        fn model_tick(&mut self, frm: FrameId, time: i32) {
            self.model_ticks.push((frm, time));
        }
        fn cutscene_set_camera_placed(&mut self, pos: Vec3, rot: Quat) {
            self.camera_placed = Some((pos, rot));
        }
    }

    impl IrenkaHost for TestWorld {
        fn frame_hr_bound_volume(&self, frm: FrameId) -> BVolume {
            self.frames.get(&frm).map(|f| f.bvol).unwrap_or_default()
        }
        fn frame_world_scale(&self, frm: FrameId) -> Vec3 {
            self.frames
                .get(&frm)
                .map(|f| f.world_scale)
                .unwrap_or(Vec3::new(1.0, 1.0, 1.0))
        }
        fn frame_matrix(&self, frm: FrameId) -> Mat4 {
            self.frames
                .get(&frm)
                .map(|f| f.matrix)
                .unwrap_or(Mat4::IDENTITY)
        }
        fn frame_release(&mut self, frm: FrameId) {
            if let Some(f) = self.frames.get_mut(&frm) {
                f.released = true;
            }
        }
        fn dyn_insert(&mut self, coll: &DynamicCollObject) -> CollId {
            let cid = CollId(self.next_coll_id);
            self.next_coll_id += 1;
            self.colls.insert(cid, *coll);
            cid
        }
        fn dyn_erase(&mut self, coll_id: CollId) {
            self.colls.remove(&coll_id);
            self.erased_colls.push(coll_id);
        }
    }

    impl ActorShotHost for TestWorld {
        fn item_def(&self, weapon: i32) -> Option<ShotItemDef> {
            self.items.get(&weapon).copied()
        }
        fn create_sound_frame(&mut self) -> Option<SoundId> {
            let id = SoundId(self.next_sound_id);
            self.next_sound_id += 1;
            self.sounds.insert(id, MockSound::default());
            Some(id)
        }
        fn sound_set_on(&mut self, snd: SoundId, on: bool, _restart: bool) {
            if let Some(s) = self.sounds.get_mut(&snd) {
                s.on = on;
                s.playing = on;
            }
        }
        fn sound_is_playing(&self, snd: SoundId, _check_paused: bool) -> bool {
            self.sounds.get(&snd).map(|s| s.playing).unwrap_or(false)
        }
        fn sound_set_curr_time(&mut self, snd: SoundId, time: u32) {
            if let Some(s) = self.sounds.get_mut(&snd) {
                s.curr_time = time;
            }
        }
        fn sound_set_pos(&mut self, snd: SoundId, pos: Vec3) {
            if let Some(s) = self.sounds.get_mut(&snd) {
                s.pos = pos;
            }
        }
        fn sound_link_to(&mut self, snd: SoundId, parent: Option<FrameId>, _flags: u32) {
            if let Some(s) = self.sounds.get_mut(&snd) {
                s.parent = parent;
            }
        }
        fn sound_update(&mut self, snd: SoundId) {
            if let Some(s) = self.sounds.get_mut(&snd) {
                s.updated += 1;
            }
        }
        fn sound_release(&mut self, snd: SoundId) {
            if let Some(s) = self.sounds.get_mut(&snd) {
                s.released = true;
            }
        }
        fn sound_table_construct(&mut self, snd: SoundId, sound_id: u32) -> bool {
            if let Some(s) = self.sounds.get_mut(&snd) {
                s.constructed_id = Some(sound_id);
            }
            self.sound_construct_ok
        }
        fn frame_world_dir(&self, frm: FrameId) -> Vec3 {
            self.frames
                .get(&frm)
                .map(|f| f.world_dir)
                .unwrap_or(Vec3::new(0.0, 0.0, 1.0))
        }
        fn frame_property(&self, frm: FrameId) -> &str {
            self.frames
                .get(&frm)
                .map(|f| f.property.as_str())
                .unwrap_or("")
        }
        fn is_night_mission(&self) -> bool {
            self.night_mission
        }
        fn add_shoot_light(&mut self, pos: Vec3, radius: f32, duration: u32, flags: u32) {
            self.shoot_lights.push((pos, radius, duration, flags));
        }
        fn new_shoot(&mut self, req: ShootRequest) {
            self.shoots.push(req);
        }
        fn create_particle(&mut self, req: ParticleSpawnRequest) -> i32 {
            self.created_particles.push(req);
            let id = self.next_particle_id;
            self.next_particle_id += 1;
            id
        }
        fn destroy_particle(&mut self, particle_id: i32) {
            self.destroyed_particles.push(particle_id);
        }
    }

    impl PumperHost for TestWorld {
        fn scene_find_frame(&self, name: &str, _flags: u32) -> Option<FrameId> {
            self.scene_named_frames.get(name).copied()
        }
        fn frame_set_dir(&mut self, frm: FrameId, dir: Vec3, _roll: f32) {
            if let Some(f) = self.frames.get_mut(&frm) {
                f.dir = dir;
            }
        }
        fn frame_matrix(&self, frm: FrameId) -> Mat4 {
            IrenkaHost::frame_matrix(self, frm)
        }
        fn frame_hr_bound_volume(&self, frm: FrameId) -> BVolume {
            IrenkaHost::frame_hr_bound_volume(self, frm)
        }
        fn frame_tick(&mut self, frm: FrameId, time: u32) {
            if let Some(f) = self.frames.get_mut(&frm) {
                f.ticked.push(time);
            }
        }
        fn frame_release(&mut self, frm: FrameId) {
            IrenkaHost::frame_release(self, frm);
        }
        fn frame_stop_animation(&mut self, frm: FrameId, channel: u32) {
            if let Some(f) = self.frames.get_mut(&frm) {
                f.stopped_anim_channels.push(channel);
            }
        }
        fn frame_set_anim_time(&mut self, frm: FrameId, channel: u32, time: i32) {
            if let Some(f) = self.frames.get_mut(&frm) {
                f.anim_times.push((channel, time));
            }
        }
        fn frame_clear_callback(&mut self, frm: FrameId, msg: u32) {
            if let Some(f) = self.frames.get_mut(&frm) {
                f.cleared_callbacks.push(msg);
            }
        }
        fn active_camera_world_pos(&self) -> Vec3 {
            self.camera_world_pos
        }
        fn anim_index_for_id(&self, anim_id: u32) -> Option<u32> {
            self.anim_ids.get(&anim_id).copied()
        }
        fn anim_name_for_index(&self, index: u32) -> Option<&'static str> {
            self.anim_names.get(&index).copied()
        }
        fn anims_set_anim(&mut self, req: PumperAnimRequest) {
            self.set_anims.push(req);
        }
        fn anims_is_active(&self) -> bool {
            self.anims_active
        }
        fn anims_tick(&mut self, time: u32) {
            self.anims_ticked.push(time);
        }
        fn anims_get_active_time(&self) -> (u32, u32) {
            self.active_anim_time
        }
        fn dyn_insert(&mut self, coll: &DynamicCollObject) -> CollId {
            IrenkaHost::dyn_insert(self, coll)
        }
        fn dyn_update(&mut self, coll_id: CollId, bsphere_pos: Vec3) {
            self.updated_colls.push((coll_id, bsphere_pos));
        }
        fn dyn_erase(&mut self, coll_id: CollId) {
            IrenkaHost::dyn_erase(self, coll_id);
        }
        fn test_ground_line(
            &mut self,
            exclude: &[CollId],
            origin: Vec3,
            dir: Vec3,
            flags: u32,
        ) -> Option<Vec3> {
            self.ground_queries
                .push((exclude.to_vec(), origin, dir, flags));
            self.ground_hit
        }
        fn frm_act_buff_get_sound(&mut self, _actor: ActorId, _slot: usize) -> Option<SoundId> {
            None
        }
        fn frm_act_buff_store_sound(&mut self, actor: ActorId, slot: usize, snd: SoundId) {
            self.stored_sounds.push((actor, slot, snd));
        }
        fn create_sound_frame(&mut self) -> Option<SoundId> {
            ActorShotHost::create_sound_frame(self)
        }
        fn sound_table_construct(&mut self, snd: SoundId, sound_id: u32) -> bool {
            ActorShotHost::sound_table_construct(self, snd, sound_id)
        }
        fn sound_release(&mut self, snd: SoundId) {
            ActorShotHost::sound_release(self, snd);
        }
        fn sound_set_on(&mut self, snd: SoundId, on: bool) {
            ActorShotHost::sound_set_on(self, snd, on, false);
        }
        fn sound_set_loop(&mut self, snd: SoundId, looping: bool) {
            if let Some(s) = self.sounds.get_mut(&snd) {
                s.looping = looping;
            }
        }
        fn sound_link_to(&mut self, snd: SoundId, parent: Option<FrameId>, flags: u32) {
            ActorShotHost::sound_link_to(self, snd, parent, flags);
        }
        fn create_particle(&mut self, req: ParticleSpawnRequest) -> i32 {
            ActorShotHost::create_particle(self, req)
        }
        fn destroy_particle(&mut self, particle_id: i32) {
            ActorShotHost::destroy_particle(self, particle_id);
        }
        fn web_find_node_by_id(&self, node_id: i32) -> Option<usize> {
            self.web_nodes
                .iter()
                .position(|n| i32::from(n.id) == node_id)
        }
        fn web_node(&self, idx: usize) -> Option<&WebNode> {
            self.web_nodes.get(idx)
        }
        fn dabing_is_speaking(&self, channel: i32) -> bool {
            self.speaking_channels
                .get(&channel)
                .copied()
                .unwrap_or(false)
        }
        fn dabing_get_free_channel(&mut self) -> i32 {
            let ch = self.next_channel;
            self.next_channel += 1;
            ch
        }
        fn dabing_set_model(&mut self, _channel: i32, _frm: Option<FrameId>) {}
        fn dabing_speak(&mut self, channel: i32, speech_id: i32, _looped: bool, _flags: u32) {
            self.spoken.push((channel, speech_id));
        }
        fn player_frame(&self) -> Option<FrameId> {
            self.player_frame
        }
        fn car_get_tank_fuel(&self, car: CarId) -> f32 {
            self.car_fuel.get(&car).map(|c| c.0).unwrap_or(0.0)
        }
        fn car_get_tank_size(&self, car: CarId) -> f32 {
            self.car_fuel.get(&car).map(|c| c.1).unwrap_or(0.0)
        }
        fn car_set_fuel(&mut self, car: CarId, fuel: f32) {
            if let Some(c) = self.car_fuel.get_mut(&car) {
                c.0 = fuel;
            }
        }
        fn car_finish_service(&mut self, car: CarId) {
            self.finished_cars.push(car);
        }
        fn camera_pop_mode(&mut self, _instant: bool) {
            self.camera_popped += 1;
        }
        fn game_get_score(&self) -> i32 {
            self.score
        }
        fn game_set_score(&mut self, score: i32) {
            self.score = score;
        }
        fn spawn_panic_pedestrian(&mut self, src_frame: FrameId) -> Option<FrameId> {
            self.panic_spawns.push(src_frame);
            self.panic_spawn_frame
        }
        fn rnd(&mut self, n: i32) -> i32 {
            if n < 1 {
                return 0;
            }
            if !self.rnd_queue.is_empty() {
                self.rnd_queue.remove(0) % n
            } else {
                0
            }
        }
    }

    #[derive(Default)]
    struct MockFfBackend {
        constant_calls: Vec<(f32, bool)>,
        ramp_calls: Vec<(f32, f32, bool)>,
        periodic_calls: Vec<(f32, f32, f32, u32, bool)>,
        condition_calls: Vec<(Option<FfCondition>, Option<FfCondition>, bool)>,
    }

    impl FfEffectBackend for MockFfBackend {
        fn set_constant_force(&mut self, magnitude: f32, update: bool) -> bool {
            self.constant_calls.push((magnitude, update));
            true
        }
        fn set_ramp_force(&mut self, start: f32, end: f32, update: bool) -> bool {
            self.ramp_calls.push((start, end, update));
            true
        }
        fn set_periodic(
            &mut self,
            magnitude: f32,
            offset: f32,
            invert: f32,
            period: u32,
            update: bool,
        ) -> bool {
            self.periodic_calls
                .push((magnitude, offset, invert, period, update));
            true
        }
        fn set_condition(
            &mut self,
            condition_0: Option<&FfCondition>,
            condition_1: Option<&FfCondition>,
            update: bool,
        ) -> bool {
            self.condition_calls
                .push((condition_0.copied(), condition_1.copied(), update));
            true
        }
    }

    // ---- C_pumper tests (6 functions) ----

    #[test]
    fn pumper_save_data_writes_exact_41_byte_payload() {
        let mut pumper = PumperCore::new(ActorId(1), 0);
        pumper.home_node_id = 700;
        pumper.pump_node_id = 701;
        pumper.dabing_id = 301_999;
        pumper.id = 4;
        pumper.sound_ids = [30, 121, 122, 123, 124, 125];

        let mut buf = Vec::new();
        assert!(pumper.save_data(&mut buf));
        assert_eq!(buf.len(), 41);
        assert_eq!(buf[0], PUMPER_DATA_VERSION);
        assert_eq!(i32::from_le_bytes([buf[1], buf[2], buf[3], buf[4]]), 700);
        assert_eq!(i32::from_le_bytes([buf[5], buf[6], buf[7], buf[8]]), 701);
        assert_eq!(
            i32::from_le_bytes([buf[9], buf[10], buf[11], buf[12]]),
            301_999
        );
        assert_eq!(i32::from_le_bytes([buf[13], buf[14], buf[15], buf[16]]), 4);
        assert_eq!(i32::from_le_bytes([buf[17], buf[18], buf[19], buf[20]]), 30);
        assert_eq!(
            i32::from_le_bytes([buf[37], buf[38], buf[39], buf[40]]),
            125
        );
    }

    #[test]
    fn pumper_duplicate_from_copies_settings_but_preserves_id() {
        let mut src = PumperCore::new(ActorId(1), 0);
        src.home_node_id = 111;
        src.pump_node_id = 222;
        src.dabing_id = 333;
        src.id = 9;
        src.sound_ids = [10, 20, 30, 40, 50, 60];

        let mut dst = PumperCore::new(ActorId(2), 0);
        dst.id = 42;
        dst.duplicate_from(&src);

        assert_eq!(dst.home_node_id, 111);
        assert_eq!(dst.pump_node_id, 222);
        assert_eq!(dst.dabing_id, 333);
        assert_eq!(dst.sound_ids, [10, 20, 30, 40, 50, 60]);
        assert_eq!(dst.id, 42);
    }

    #[test]
    fn pumper_game_done_releases_resources_and_restores_scene_models() {
        let mut world = TestWorld::new();
        let pumper_frm = FrameId(1);
        let notify_frm = FrameId(2);
        let hadice_frm = FrameId(3);
        let hadice_parent = FrameId(4);
        let dyn_cig = FrameId(5);
        let dyn_cig_box = FrameId(6);
        let dyn_xcig = FrameId(7);
        let dyn_xcig_box = FrameId(8);
        let scene_cig = FrameId(9);
        let scene_cig_box = FrameId(10);
        let scene_xcig = FrameId(11);
        let scene_xcig_box = FrameId(12);

        let mut p_frame = MockFrame::default();
        p_frame.children.insert("notify".to_string(), notify_frm);
        p_frame.actor = Some(ActorId(1));
        world.add_frame(pumper_frm, p_frame);
        world.add_frame(notify_frm, MockFrame::default());
        world.add_frame(
            hadice_frm,
            MockFrame {
                world_pos: Vec3::new(3.0, 1.0, 4.0),
                ..Default::default()
            },
        );
        world.add_frame(hadice_parent, MockFrame::default());
        for fid in [
            dyn_cig,
            dyn_cig_box,
            dyn_xcig,
            dyn_xcig_box,
            scene_cig,
            scene_cig_box,
            scene_xcig,
            scene_xcig_box,
        ] {
            world.add_frame(
                fid,
                MockFrame {
                    on: false,
                    ..Default::default()
                },
            );
        }
        world
            .scene_named_frames
            .insert("_pumpa_cigaro2".to_string(), scene_cig);
        world
            .scene_named_frames
            .insert("_pumpa_cigaro_box2".to_string(), scene_cig_box);
        world
            .scene_named_frames
            .insert("_pumpa_xcigaro2".to_string(), scene_xcig);
        world
            .scene_named_frames
            .insert("_pumpa_xcigaro_box2".to_string(), scene_xcig_box);

        let mut pumper = PumperCore::new(ActorId(1), 0);
        pumper.id = 2;
        pumper.base.frame = Some(pumper_frm);
        pumper.base.frame_actor_set = true;
        pumper.hadice = Some(hadice_frm);
        pumper.hadice_parent = Some(hadice_parent);
        pumper.cigaro = Some(dyn_cig);
        pumper.cigaro_box = Some(dyn_cig_box);
        pumper.xcigaro = Some(dyn_xcig);
        pumper.xcigaro_box = Some(dyn_xcig_box);
        pumper.cigaro_particle = 11;
        pumper.breath_particle = 12;
        pumper.xcigaro_particle = 13;
        pumper.colls = [Some(CollId(7)), Some(CollId(8))];
        pumper.sounds[0] = Some(SoundId(201));

        pumper.game_done(&mut world);

        assert_eq!(world.erased_colls, [CollId(7), CollId(8)]);
        assert_eq!(world.frames[&hadice_frm].stopped_anim_channels, [0]);
        assert_eq!(world.stored_sounds, [(ActorId(1), 0, SoundId(201))]);
        assert_eq!(world.frames[&notify_frm].cleared_callbacks, [CBM_ANIMNOTE]);
        assert_eq!(world.destroyed_particles, [11, 12, 13]);
        assert!(world.frames[&dyn_cig].released);
        assert!(world.frames[&dyn_xcig].released);
        assert!(world.frames[&dyn_cig_box].released);
        assert!(world.frames[&dyn_xcig_box].released);
        assert_eq!(pumper.cigaro, Some(scene_cig));
        assert!(world.frames[&scene_cig].on);
        assert!(world.frames[&scene_cig_box].on);
        assert!(world.frames[&scene_xcig].on);
        assert!(world.frames[&scene_xcig_box].on);
        assert_eq!(world.frames[&hadice_frm].parent, Some(hadice_parent));
        assert_eq!(world.frames[&hadice_frm].last_link_flags, I3DLINK_UPDMATRIX);
        assert_eq!(
            world.sector_pos_calls,
            [(hadice_frm, Vec3::new(3.0, 1.0, 4.0))]
        );
    }

    #[test]
    fn pumper_ai_pumping_service_cycle_and_panic_recovery() {
        let mut world = TestWorld::new();
        let pumper_frm = FrameId(1);
        let hadice_frm = FrameId(2);
        let pumpa_frm = FrameId(3);
        let car_id = CarId(5);

        world.add_frame(
            pumper_frm,
            MockFrame {
                world_pos: Vec3::new(0.0, 0.0, 0.0),
                bvol: BVolume {
                    bbox: BBox {
                        min: Vec3::new(-0.5, 0.0, -0.5),
                        max: Vec3::new(0.5, 1.8, 0.5),
                    },
                    bsphere: BSphere {
                        pos: Vec3::ZERO,
                        radius: 1.0,
                    },
                },
                ..Default::default()
            },
        );
        world.add_frame(hadice_frm, MockFrame::default());
        world.add_frame(pumpa_frm, MockFrame::default());
        world.car_fuel.insert(car_id, (10.0, 50.0));
        world.anim_ids.insert(ANIM_BREATH01A, 0);
        world.anim_ids.insert(ANIM_WALK1, 1);
        world.anim_ids.insert(ANIM_PUMPAR, 2);
        world.anim_names.insert(0, "breath01a.i3d");
        world.anim_names.insert(1, "walk1.i3d");
        world.anim_names.insert(2, "pumpar.i3d");
        world.anims_active = true;
        world.active_anim_time = (400, 1000);
        world.web_nodes = vec![
            WebNode {
                id: 666,
                flags: WEBF_WALK_AREA,
                pos: Vec3::new(10.0, 0.0, 0.0),
                conns: vec![WebConn {
                    node: 1,
                    flags: WEBF_WALK_AREA,
                }],
            },
            WebNode {
                id: 667,
                flags: WEBF_WALK_AREA,
                pos: Vec3::new(10.0, 0.0, 5.0),
                conns: vec![WebConn {
                    node: 0,
                    flags: WEBF_WALK_AREA,
                }],
            },
        ];

        let mut pumper = PumperCore::new(ActorId(1), 0);
        pumper.base.frame = Some(pumper_frm);
        pumper.hadice = Some(hadice_frm);
        pumper.pumpa_pumpa = Some(pumpa_frm);
        pumper.car = Some(car_id);
        pumper.pump_time = 2000;
        pumper.state = PUMPER_STATE_AT_PUMP;

        // AT_PUMP transitions to PUMP, computes fuel_rate = (50 - 10) / 2000 = 0.02, resets hose anim
        pumper.ai(16, &mut world);
        assert_eq!(pumper.state, PUMPER_STATE_PUMP);
        assert!((pumper.fuel_rate - 0.02).abs() < 1e-6);
        assert_eq!(world.frames[&hadice_frm].anim_times, [(0, 0)]);
        assert_eq!(world.set_anims.len(), 1);
        assert_eq!(world.set_anims[0].name, "pumpar.i3d");

        // Tick pumping: advances fuel and hose animation.
        pumper.pumping = true;
        pumper.ai(100, &mut world);
        assert!((world.car_fuel[&car_id].0 - 12.0).abs() < 1e-5);
        assert_eq!(world.frames[&hadice_frm].ticked, [0, 100]);
        assert_eq!(world.anims_ticked, [16, 100]);
        assert_eq!(world.frames[&pumper_frm].ticked, [16, 100]);

        // TALK_PREPARE -> TALK speaks dabing_id; WALK arriving at home node finishes car service
        pumper.state = PUMPER_STATE_TALK_PREPARE;
        pumper.ai(16, &mut world);
        assert_eq!(pumper.state, PUMPER_STATE_TALK);
        assert_eq!(world.spoken, [(1, 301_004)]);

        pumper.state = PUMPER_STATE_WALK;
        pumper.node = Some(0);
        pumper.last_node = Some(1);
        pumper.base.pos = Vec3::new(10.0, 0.0, 0.05);
        pumper.base.dir = Vec3::new(0.0, 0.0, -1.0);
        pumper.ai(100, &mut world);
        assert_eq!(pumper.state, PUMPER_STATE_IDLE);
        assert_eq!(world.camera_popped, 1);
        assert_eq!(world.finished_cars, [car_id]);

        // Panic recovery requires camera distance strictly > 200.0 m.
        pumper.state = PUMPER_STATE_PANIC;
        world.camera_world_pos = Vec3::new(200.0, 0.0, 0.0);
        pumper.ai(50, &mut world);
        assert_eq!(pumper.state, PUMPER_STATE_PANIC);

        world.camera_world_pos = Vec3::new(201.0, 0.0, 0.0);
        world.ground_hit = Some(Vec3::new(10.0, 0.25, 0.0));
        pumper.ai(50, &mut world);
        assert_eq!(pumper.state, PUMPER_STATE_IDLE);
        assert!((pumper.base.pos.x - 10.0).abs() < 1e-5);
        assert!((pumper.base.pos.y - 0.25).abs() < 1e-5);
        assert!((pumper.base.dir.z - 1.0).abs() < 1e-5);
        assert!(pumper.colls[0].is_some() && pumper.colls[1].is_some());
        assert!(!world.ground_queries.is_empty());
    }

    #[test]
    fn pumper_update_syncs_frame_colls_particles_and_pump_off_panic() {
        let mut world = TestWorld::new();
        let pumper_frm = FrameId(1);
        let hadice_frm = FrameId(2);
        let pumpa_frm = FrameId(3);

        world.add_frame(
            pumper_frm,
            MockFrame {
                matrix: Mat4::from_translation(Vec3::new(2.0, 0.0, 3.0)),
                bvol: BVolume {
                    bbox: BBox {
                        min: Vec3::new(-1.0, 0.0, -1.0),
                        max: Vec3::new(1.0, 2.0, 1.0),
                    },
                    bsphere: BSphere::default(),
                },
                ..Default::default()
            },
        );
        world.add_frame(hadice_frm, MockFrame::default());
        world.add_frame(pumpa_frm, MockFrame::default());
        world.ground_hit = Some(Vec3::new(2.0, 0.5, 3.0));

        let mut pumper = PumperCore::new(ActorId(1), 0);
        pumper.base.frame = Some(pumper_frm);
        pumper.base.pos = Vec3::new(2.0, 0.0, 3.0);
        pumper.base.dir = Vec3::new(0.0, 0.0, 1.0);
        pumper.hadice = Some(hadice_frm);
        pumper.pumpa_pumpa = Some(pumpa_frm);
        pumper.colls = [Some(CollId(1)), Some(CollId(2))];
        pumper.coll_objs = [
            Some(DynamicCollObject::default()),
            Some(DynamicCollObject::default()),
        ];
        pumper.ground_timer.reset(100);
        pumper.breath_particle = 77;
        pumper.particle_timer.reset(50);

        pumper.update(120, &mut world);
        assert!((pumper.base.pos.y - 0.5).abs() < 1e-5);
        assert_eq!(world.updated_colls.len(), 2);
        assert!((world.updated_colls[0].1.x - 2.0).abs() < 1e-5);
        assert!((world.updated_colls[0].1.y - 1.0).abs() < 1e-5);
        assert!((world.updated_colls[0].1.z - 3.0).abs() < 1e-5);
        assert_eq!(pumper.breath_particle, -1);
        assert_eq!(world.destroyed_particles, [77]);

        // Turning off pumpa_pumpa hides hose and triggers panic.
        if let Some(f) = world.frames.get_mut(&pumpa_frm) {
            f.on = false;
        }
        pumper.update(16, &mut world);
        assert!(!world.frames[&hadice_frm].on);
        assert_eq!(pumper.state, PUMPER_STATE_PANIC);
        assert!(!world.frames[&pumper_frm].on);
        assert_eq!(world.panic_spawns, [pumper_frm]);
    }

    #[test]
    fn pumper_notify_callback_handles_fuel_sounds_cigars_and_particles() {
        let mut world = TestWorld::new();
        let pumper_frm = FrameId(1);
        let notify_frm = FrameId(2);
        let neck_frm = FrameId(3);
        let cig_frm = FrameId(4);
        let cig_box_frm = FrameId(5);
        let xcig_frm = FrameId(6);
        let xcig_box_frm = FrameId(7);
        let car_id = CarId(1);

        let mut p_frame = MockFrame {
            actor: Some(ActorId(9)),
            ..Default::default()
        };
        p_frame.children.insert("neck".to_string(), neck_frm);
        world.add_frame(pumper_frm, p_frame);
        world.add_frame(
            notify_frm,
            MockFrame {
                parent: Some(pumper_frm),
                ..Default::default()
            },
        );
        for fid in [neck_frm, cig_frm, cig_box_frm, xcig_frm, xcig_box_frm] {
            world.add_frame(
                fid,
                MockFrame {
                    on: false,
                    ..Default::default()
                },
            );
        }
        world.car_fuel.insert(car_id, (15.0, 60.0));
        world.score = 1200;
        for sid in 0..PUMPER_NUM_SOUNDS {
            world
                .sounds
                .insert(SoundId(10 + sid as u32), MockSound::default());
        }

        let mut pumper = PumperCore::new(ActorId(9), 0);
        pumper.base.frame = Some(pumper_frm);
        pumper.cigaro = Some(cig_frm);
        pumper.cigaro_box = Some(cig_box_frm);
        pumper.xcigaro = Some(xcig_frm);
        pumper.xcigaro_box = Some(xcig_box_frm);
        pumper.car = Some(car_id);
        for (sid, slot) in pumper.sounds.iter_mut().enumerate() {
            *slot = Some(SoundId(10 + sid as u32));
        }

        assert_eq!(
            pumper_notify_callback(
                Some(notify_frm),
                CBM_ANIMNOTE,
                PUMPER_NOTE_START_FUEL,
                0,
                Some(&mut pumper),
                &mut world
            ),
            0
        );
        assert!(pumper.pumping);
        assert!(world.sounds[&SoundId(13)].looping && world.sounds[&SoundId(13)].on);

        pumper_notify_callback(
            Some(notify_frm),
            CBM_ANIMNOTE,
            PUMPER_NOTE_END_FUEL,
            0,
            Some(&mut pumper),
            &mut world,
        );
        assert!(!pumper.pumping);
        assert!((world.car_fuel[&car_id].0 - 60.0).abs() < 1e-5);
        assert_eq!(world.score, 700);
        assert!(!world.sounds[&SoundId(13)].on);

        pumper_notify_callback(
            Some(notify_frm),
            CBM_ANIMNOTE,
            PUMPER_NOTE_SMOKE,
            0,
            Some(&mut pumper),
            &mut world,
        );
        assert_eq!(pumper.particle_timer.period, 1000);
        assert_eq!(world.created_particles.len(), 2);
        assert_eq!(world.created_particles[0].effect_id, PUMPER_PARTICLE_CIGARO);
        assert_eq!(
            world.created_particles[1].effect_id,
            PUMPER_PARTICLE_XCIGARO
        );

        pumper_notify_callback(
            Some(notify_frm),
            CBM_ANIMNOTE,
            PUMPER_NOTE_CIGARO_TO_X,
            0,
            Some(&mut pumper),
            &mut world,
        );
        assert!(!world.frames[&cig_frm].on);
        assert!(world.frames[&xcig_frm].on);

        pumper_notify_callback(
            Some(notify_frm),
            CBM_ANIMNOTE,
            PUMPER_NOTE_BREATH,
            0,
            Some(&mut pumper),
            &mut world,
        );
        assert_eq!(pumper.particle_timer.period, 6500);
        assert_eq!(world.created_particles[2].parent, Some(neck_frm));
    }

    // ---- C_actor_shot tests (4 functions) ----

    #[test]
    fn actor_shot_init_game_init_update_and_game_done() {
        let mut world = TestWorld::new();
        let shot_frm = FrameId(10);
        let target_e = FrameId(11);
        let mut frm = MockFrame {
            property: "12".to_string(),
            world_pos: Vec3::new(1.0, 2.0, 3.0),
            world_dir: Vec3::new(0.0, 0.0, 1.0),
            ..Default::default()
        };
        frm.children.insert("targetE".to_string(), target_e);
        world.add_frame(shot_frm, frm);
        world.add_frame(target_e, MockFrame::default());
        world.night_mission = true;
        world.items.insert(
            0,
            ShotItemDef {
                flags: ITEMF_CLOSE_RANGE,
                sound: 55,
                range: 30.0,
                power: 45.0,
                fire: [
                    FireAction {
                        action: FIRE_ACTION_CARTRIDGE,
                        time: 80,
                    },
                    FireAction {
                        action: FIRE_ACTION_RELOAD,
                        time: 900,
                    },
                    FireAction {
                        action: FIRE_ACTION_RESTART,
                        time: 120,
                    },
                    FireAction {
                        action: FIRE_ACTION_END,
                        time: 500,
                    },
                    FireAction::default(),
                    FireAction::default(),
                ],
            },
        );

        let mut shot = ActorShotCore::new(ActorId(20));
        assert!(!shot.init(None, &mut world));
        assert!(shot.init(Some(shot_frm), &mut world));
        assert_eq!(shot.particle, -1);
        assert!(!world.frames[&target_e].on);

        shot.game_init(&mut world);
        assert!(!shot.firing);
        assert_eq!(shot.weapon, 0);
        assert_eq!(shot.shot_time, -1);
        assert_eq!(shot.muzzle, 13); // 12 + 1 for night mission
        assert!(shot.base.not_saved);
        let Some(snd_id) = shot.sound else {
            panic!("expected sound to be created in GameInit");
        };
        assert_eq!(world.sounds[&snd_id].pos, Vec3::ZERO);
        assert_eq!(world.sounds[&snd_id].parent, Some(shot_frm));
        assert_eq!(world.sounds[&snd_id].constructed_id, Some(55));
        assert_eq!(world.sounds[&snd_id].updated, 1);

        // Enable firing & shooting: fires 10 pellets, light radius 7.0/50ms, cooldown 80+120=200ms
        shot.firing = true;
        shot.shoots = true;
        shot.update(16, &mut world);
        assert_eq!(shot.shot_time, 200);
        assert_eq!(world.shoot_lights.len(), 1);
        assert_eq!(world.shoot_lights[0], (Vec3::new(1.0, 2.0, 3.0), 7.0, 50, 0));
        assert_eq!(world.shoots.len(), 1);
        assert_eq!(world.shoots[0].shots, 10);
        assert!((world.shoots[0].dir.z - 30.0).abs() < 1e-5);

        // Next tick counts down shot_time
        shot.update(50, &mut world);
        assert_eq!(shot.shot_time, 150);

        // Non-shooting mode with sound already playing restarts sound at 0 and spawns muzzle particle
        if let Some(s) = world.sounds.get_mut(&snd_id) {
            s.curr_time = 250;
        }
        shot.shoots = false;
        shot.shot_time = -1;
        shot.update(16, &mut world);
        assert_eq!(world.sounds[&snd_id].curr_time, 0);
        assert_eq!(world.created_particles.len(), 1);
        assert_eq!(world.created_particles[0].effect_id, 13);

        // GameDone releases sound and destroys active particle
        shot.particle = 88;
        shot.game_done(&mut world);
        assert!(shot.sound.is_none());
        assert!(world.sounds[&snd_id].released);
        assert_eq!(world.destroyed_particles, [88]);
    }

    // ---- C_irenka tests (3 functions) ----

    #[test]
    fn irenka_ai_game_init_and_game_done() {
        let mut world = TestWorld::new();
        let frm = FrameId(30);
        let parent = FrameId(31);
        world.add_frame(parent, MockFrame::default());
        world.add_frame(
            frm,
            MockFrame {
                parent: Some(parent),
                world_scale: Vec3::new(1.0, 2.0, 1.5),
                matrix: Mat4::from_translation(Vec3::new(5.0, 1.0, 10.0)),
                bvol: BVolume {
                    bbox: BBox {
                        min: Vec3::new(-2.0, -3.0, -1.5),
                        max: Vec3::new(2.0, 3.0, 1.5),
                    },
                    bsphere: BSphere {
                        pos: Vec3::new(0.0, 0.0, 0.0),
                        radius: 2.0,
                    },
                },
                ..Default::default()
            },
        );

        let mut irenka = IrenkaCore::new(ActorId(30));
        irenka.base.frame = Some(frm);
        irenka.line_start.y = 99.0;
        irenka.line_end.x = -77.0;

        irenka.game_init(&mut world);
        assert!(!irenka.road_block);
        assert!(irenka.base.not_saved);
        assert_eq!(irenka.coll.kind, DYNCOLL_OBB);
        assert_eq!(irenka.coll.flags, DYNCOLLF_BOX);
        assert!((irenka.coll.bbox.min.x - (-0.05)).abs() < 1e-6);
        assert!((irenka.coll.bbox.max.x - 0.05).abs() < 1e-6);
        assert!((irenka.coll.bbox.max.y - 1.0).abs() < 1e-6);
        // bsphere.pos = (0, 0.5, 0) + translation (5, 1, 10) = (5, 1.5, 10)
        assert!((irenka.coll.bsphere.pos.x - 5.0).abs() < 1e-5);
        assert!((irenka.coll.bsphere.pos.y - 1.5).abs() < 1e-5);
        assert!((irenka.coll.bsphere.pos.z - 10.0).abs() < 1e-5);
        // VC6 quirk: line_start.x and line_end.y set; line_start.y & line_end.x preserved
        assert!((irenka.line_start.x - 5.0).abs() < 1e-5);
        assert!((irenka.line_start.y - 99.0).abs() < 1e-5);
        assert!((irenka.line_end.x - (-77.0)).abs() < 1e-5);
        assert!((irenka.line_end.y - 11.5).abs() < 1e-5);

        // AI sets actor inactive
        irenka.ai(16, &mut world);
        assert_eq!(irenka.base.act_state, ACTSTATE_INACTIVE);
        assert!(world.act_state_changed);

        // GameDone with road_block unlinks & releases frame and erases collision
        irenka.road_block = true;
        let cid = irenka.coll_id;
        irenka.game_done(&mut world);
        assert!(world.frames[&frm].parent.is_none());
        assert!(world.frames[&frm].released);
        assert_eq!(cid.map(|c| world.erased_colls.contains(&c)), Some(true));
    }

    // ---- C_actor cutscene playback tests (2 functions) ----

    #[test]
    fn actor_play_record_sets_loop_and_once_animations() {
        let mut world = TestWorld::new();
        let frm = FrameId(40);
        world.add_frame(frm, MockFrame::default());
        world.cutscene_anims.insert(5, (AnimSetId(500), 1000));

        let mut actor = ActorCutsceneCore::new(ActorId(40), ACTOR_ACTOR);
        actor.base.frame = Some(frm);
        actor.base.game_init(&mut world);
        assert_eq!(world.debustized, [frm]);
        assert_eq!(world.no_shadowed, [frm]);

        // Loop record: anim idx 5, start = 10 * 40 = 400, rec.time = 100, play time = 900 -> (400 - 100 + 900) % 1000 = 200
        let loop_rec = ActorRecord {
            time: 100,
            anim: 5 | ACTOR_REC_ANIMATED | ACTOR_REC_LOOP | (10 << ACTOR_REC_ANIM_TIME_SHIFT),
            ..Default::default()
        };
        actor.records = Some(CutsceneRecords {
            entries: vec![loop_rec],
            cur_index: Some(0),
            next_index: Some(0),
            last_key_time: 100,
        });

        actor.play_record(900, &mut world);
        assert_eq!(world.anim_options_set, [(AnimSetId(500), I3DANIMOP_LOOP)]);
        assert_eq!(
            world.model_anims_set,
            [(frm, AnimSetId(500), 0, 1.0, I3DANIMOP_NONE)]
        );
        assert_eq!(world.model_anim_times_set, [(frm, 0, 200)]);
        assert_eq!(world.model_ticks, [(frm, 0)]);

        // Non-loop record: once option, unclamped time = 400 - 100 + 900 = 1200
        if let Some(recs) = actor.records.as_mut() {
            recs.entries[0].anim = 5 | ACTOR_REC_ANIMATED | (10 << ACTOR_REC_ANIM_TIME_SHIFT);
        }
        actor.play_record(900, &mut world);
        assert_eq!(
            world.anim_options_set.last().copied(),
            Some((AnimSetId(500), I3DANIMOP_ONCE))
        );
        assert_eq!(world.model_anim_times_set.last().copied(), Some((frm, 0, 1200)));
    }

    #[test]
    fn actor_place_at_time_interpolates_spline_sets_sector_and_camera() {
        let mut world = TestWorld::new();
        let frm = FrameId(41);
        let half_turn_q = Quat::new(
            std::f32::consts::FRAC_1_SQRT_2,
            0.0,
            std::f32::consts::FRAC_1_SQRT_2,
            0.0,
        );
        world.add_frame(
            frm,
            MockFrame {
                world_pos: Vec3::new(5.0, 6.0, 7.0),
                world_rot: half_turn_q,
                ..Default::default()
            },
        );
        world.cutscene_anims.insert(3, (AnimSetId(300), 2000));

        let k0 = ActorRecord {
            time: 0,
            pos: Vec3::new(0.0, 0.0, 0.0),
            rot: Quat::IDENTITY,
            tangent_out: Vec3::ZERO,
            tangent_in: Vec3::ZERO,
            ease_to: 0.0,
            ease_from: 0.0,
            rot_ease_to: 0.0,
            rot_ease_from: 0.0,
            anim: 3 | ACTOR_REC_ANIMATED | ACTOR_REC_CAMERA,
            rec_type: 1,
        };
        let k1 = ActorRecord {
            time: 1000,
            pos: Vec3::new(10.0, 0.0, 0.0),
            rot: Quat::new(0.0, 0.0, 1.0, 0.0),
            tangent_out: Vec3::ZERO,
            tangent_in: Vec3::ZERO,
            ease_to: 0.0,
            ease_from: 0.0,
            rot_ease_to: 0.0,
            rot_ease_from: 0.0,
            anim: 0,
            rec_type: 1,
        };

        let mut actor = ActorCutsceneCore::new(ActorId(41), ACTOR_ACTOR);
        actor.base.frame = Some(frm);
        actor.records = Some(CutsceneRecords {
            entries: vec![k0, k1],
            cur_index: Some(0),
            next_index: Some(1),
            last_key_time: 1000,
        });

        assert!(actor.place_at_time(500, &mut world));
        // At s = 0.5 with zero tangents: h1 = 0.5, h2 = 0.5 -> pos.x = 5.0
        assert!((world.frames[&frm].pos.x - 5.0).abs() < 1e-5);
        assert_eq!(world.sector_calls, [frm]);
        assert_eq!(world.camera_placed, Some((Vec3::new(5.0, 6.0, 7.0), half_turn_q)));
        assert_eq!(world.model_anim_times_set, [(frm, 0, 500)]);

        // ACTOR_REC_NO_BLEND keeps prev.pos without interpolating
        if let Some(recs) = actor.records.as_mut() {
            recs.entries[0].anim |= ACTOR_REC_NO_BLEND;
        }
        assert!(actor.place_at_time(500, &mut world));
        assert!((world.frames[&frm].pos.x - 0.0).abs() < 1e-5);
    }

    // ---- C_clock test (1 function) ----

    #[test]
    fn clock_game_done_delegates_to_actor_game_done() {
        let mut world = TestWorld::new();
        let frm = FrameId(50);
        let orig_parent = FrameId(51);
        world.add_frame(orig_parent, MockFrame::default());
        world.add_frame(
            frm,
            MockFrame {
                on: false,
                actor: Some(ActorId(50)),
                ..Default::default()
            },
        );

        let mut clock = ClockCore::new(ActorId(50));
        clock.base.frame = Some(frm);
        clock.base.saved_parent = Some(orig_parent);
        clock.base.saved_pos = Vec3::new(1.0, 2.0, 3.0);
        clock.base.saved_rot = Quat::new(0.0, 1.0, 0.0, 0.0);
        clock.base.saved_on = true;
        clock.base.frame_actor_set = true;

        clock.game_done(&mut world);

        assert_eq!(world.frames[&frm].parent, Some(orig_parent));
        assert_eq!(world.frames[&frm].pos, Vec3::new(1.0, 2.0, 3.0));
        assert!(world.frames[&frm].on);
        assert!(world.frames[&frm].actor.is_none());
        assert_eq!(world.frames[&frm].updated, 1);
    }

    // ---- C_ff_manager effect update tests (4 functions) ----

    #[test]
    fn ff_effect_updates_forward_parameters_to_backend_and_ignore_none() {
        let mut backend = MockFfBackend::default();

        let mut constant = FfConstantEffect::new(0.5, 0, 1.0, 10, true);
        constant.magnitude = 0.75;
        constant.update(None);
        constant.update(Some(&mut backend));
        assert_eq!(backend.constant_calls, [(0.75, true)]);

        let mut ramp = FfRampEffect::new(1.0, 500, 0.8, 5, false);
        ramp.start = -0.25;
        ramp.end = 0.9;
        ramp.update(None);
        ramp.update(Some(&mut backend));
        assert_eq!(backend.ramp_calls, [(-0.25, 0.9, true)]);

        let mut periodic = FfPeriodicEffect::new(FF_SINE, 0.0, 1000, 0.6, 8, true);
        periodic.magnitude = 0.5;
        periodic.offset = 0.1;
        periodic.invert = 0.25;
        periodic.period = 20_000;
        periodic.update(None);
        periodic.update(Some(&mut backend));
        assert_eq!(backend.periodic_calls, [(0.5, 0.1, 0.25, 20_000, true)]);
        let bad_periodic = FfPeriodicEffect::new(FF_SPRING, 0.0, 0, 1.0, 1, true);
        assert_eq!(bad_periodic.base.effect_type, FF_NONE);

        let c0 = FfCondition {
            offset: 0.1,
            pos_coeff: 0.5,
            neg_coeff: -0.5,
            pos_sat: 0.9,
            neg_sat: 0.9,
            dead_band: 0.05,
        };
        let c1 = FfCondition {
            offset: -0.2,
            pos_coeff: 0.3,
            neg_coeff: -0.3,
            pos_sat: 0.8,
            neg_sat: 0.8,
            dead_band: 0.02,
        };
        let mut condition = FfConditionEffect::new(FF_SPRING, 0.0, 0, 1.0, 12, false);
        condition.condition_0 = Some(c0);
        condition.condition_1 = Some(c1);
        condition.update(None);
        condition.update(Some(&mut backend));
        assert_eq!(backend.condition_calls, [(Some(c0), Some(c1), true)]);
    }
}
